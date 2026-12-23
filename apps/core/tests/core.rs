use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    hash::{BuildHasher, RandomState},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;

struct Fixture {
    base: PathBuf,
    dir: PathBuf,
    id: String,
    pipe: String,
    child: Option<Child>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.kill();
        if self.dir.parent() == Some(self.base.as_path())
            && self.dir.file_name().unwrap() == self.id.as_str()
        {
            fs::remove_dir_all(&self.dir).unwrap()
        }
    }
}
fn wait<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(v) = check() {
            return v;
        }
        assert!(Instant::now() < until, "timeout");
        thread::sleep(Duration::from_millis(15));
    }
}
impl Fixture {
    fn new() -> Self {
        let mut session = 0;
        unsafe { ProcessIdToSessionId(std::process::id(), &mut session).unwrap() }
        let id = format!(
            "{:016x}{:016x}",
            RandomState::new().hash_one(1),
            RandomState::new().hash_one(2)
        );
        let base = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        let dir = base.join(&id);
        fs::create_dir(&dir).unwrap();
        fs::create_dir_all(dir.join("game-root/game/csgo/cfg")).unwrap();
        let pipe = format!("{}-{session}-test-{id}", model::PIPE_NAME);
        Self {
            base,
            dir,
            id,
            pipe,
            child: None,
        }
    }
    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_fanpai-core"));
        c.env("FANPAI_CORE_TEST", &self.id)
            .env("FANPAI_DATA_DIR", &self.dir)
            .env("LOCALAPPDATA", &self.dir)
            .env("FANPAI_CONFIG_DIR", self.dir.join("legacy"));
        c
    }
    fn start(&mut self) -> Value {
        self.child = Some(self.command().arg("--background").spawn().unwrap());
        let hello = self.call(json!({"cmd":"hello"}));
        let port = hello["status"]["gsiPort"].as_u64().unwrap();
        assert!(!matches!(port, 0 | 3000 | 3001));
        assert_eq!(hello["settings"]["general"]["gsiPort"], port);
        hello
    }
    fn connect(&self) -> File {
        wait(|| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.pipe)
                .ok()
        })
    }
    fn raw(&self, msg: &[u8]) -> Value {
        let mut f = self.connect();
        f.write_all(msg).unwrap();
        let mut line = String::new();
        BufReader::new(f).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    fn call(&self, c: Value) -> Value {
        let v = self.raw(format!("{c}\n").as_bytes());
        assert!(v.get("ok").is_some(), "{v}");
        v["ok"].clone()
    }
    fn set(&self, h: &Value) -> Value {
        self.call(json!({"cmd":"setSettings","base":h["rev"],"settings":h["settings"]}))
    }
    fn kill(&mut self) {
        if let Some(mut p) = self.child.take() {
            let _ = p.kill();
            p.wait().unwrap();
        }
    }
    fn quit(&mut self) {
        let start = Instant::now();
        self.call(json!({"cmd":"quit"}));
        assert!(wait(|| self.child.as_mut().unwrap().try_wait().unwrap()).success());
        eprintln!("quit {:?}", start.elapsed());
        assert!(start.elapsed() < Duration::from_secs(2));
        self.child = None;
    }
    fn gsi(&self, port: u64, kills: u32, hp: u32) {
        let data=json!({
            "provider":{"steamid":"fixture"},
            "map":{"name":"de_test","mode":"competitive","phase":"live","round":1},
            "round":{"phase":"live"},
            "player":{"steamid":"fixture","team":"CT","activity":"playing",
                "state":{"health":hp,"armor":20,"round_kills":kills,"round_killhs":0},
                "match_stats":{"kills":kills,"assists":0,"deaths":0,"mvps":0},
                "weapons":{"weapon_0":{"name":"weapon_ak47","state":"active","ammo_clip":30-kills,"ammo_reserve":90}}}
        }).to_string();
        let mut socket = TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(
            socket,
            "POST / HTTP/1.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            data.len(),
            data
        )
        .unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        assert!(response.contains(" 200 "), "{response}");
    }
}
fn wav() -> Vec<u8> {
    let n = 4800u32;
    let mut v = b"RIFF".to_vec();
    v.extend((36 + n * 2).to_le_bytes());
    v.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    v.extend(48000u32.to_le_bytes());
    v.extend(96000u32.to_le_bytes());
    v.extend(b"\x02\0\x10\0data");
    v.extend((n * 2).to_le_bytes());
    for i in 0..n {
        v.extend((i as i16).to_le_bytes())
    }
    v
}
#[test]
fn pipe_gsi_snapshots_and_crash_recovery() {
    let mut f = Fixture::new();
    let style = f.dir.join("library/audio/kill_sounds/A");
    fs::create_dir_all(&style).unwrap();
    fs::write(style.join("1.wav"), wav()).unwrap();
    let mut h = f.start();
    let port = h["status"]["gsiPort"].as_u64().unwrap();
    assert!(f.raw(b"bad\n").get("err").is_some());
    assert!(f.raw(&vec![b'x'; 4 * 1024 * 1024 + 1]).get("err").is_some());
    let mut listen = f.connect();
    listen.write_all(b"{\"cmd\":\"listen\"}\n").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(listen).lines().map_while(Result::ok) {
            if tx
                .send(serde_json::from_str::<Value>(&line).unwrap())
                .is_err()
            {
                break;
            }
        }
    });
    h["settings"]["killSound"] = json!({"on":true,"style":"A"});
    h["settings"]["general"]["onboarded"] = json!(true);
    h["settings"]["general"]["autostart"] = json!(true);
    h["settings"]["hud"]["on"] = json!(true);
    h["settings"]["hud"]["base"] = json!(2);
    let rev = f.set(&h);
    assert!(f
        .raw(
            format!(
                "{}\n",
                json!({"cmd":"setSettings","base":h["rev"],"settings":{}})
            )
            .as_bytes()
        )
        .get("err")
        .is_some());
    h["rev"] = rev;
    let cfg = f.dir.join("game-root/game/csgo/cfg");
    assert!(!cfg.join("fanpai.cfg").exists());
    f.call(json!({"cmd":"repairGame"}));
    let runtime = cfg.join("fanpai_hud_runtime.cfg");
    assert_eq!(
        fs::read_to_string(&runtime).unwrap().trim(),
        "cl_hud_color 2"
    );
    let snap = f.call(json!({"cmd":"takeSnapshot","name":"one"}));
    h["settings"]["volume"]["master"] = json!(0.5);
    h["rev"] = f.set(&h);
    f.call(json!({"cmd":"restoreSnapshot","id":snap["id"]}));
    let list = f.call(json!({"cmd":"snapshots"}));
    assert!(list[0]["auto"].as_bool().unwrap());
    f.call(json!({"cmd":"deleteSnapshot","id":list[0]["id"]}));
    assert_eq!(
        f.call(json!({"cmd":"snapshots"})).as_array().unwrap().len(),
        1
    );
    assert_eq!(
        f.raw(b"{\"cmd\":\"preview\",\"what\":{\"type\":\"screen\",\"streak\":5,\"headshot\":false}}\n")["err"],
        "画面这一块没能启动。把软件退出再打开；还不行就更新一下显卡驱动"
    );
    f.call(json!({"cmd":"preview","what":{"type":"test"}}));
    f.call(json!({"cmd":"preview","what":{"type":"kill","streak":1,"headshot":false}}));
    let waves = f.call(json!({"cmd":"peaks","kind":"kill","style":"A"}));
    for wave in waves.as_array().unwrap() {
        assert_eq!(wave.as_array().unwrap().len(), 90);
        assert_eq!(wave[89], 255);
        assert!((125..=132).contains(&wave[44].as_u64().unwrap()));
    }
    f.gsi(port, 0, 100);
    f.gsi(port, 1, 60);
    f.gsi(port, 1, 10);
    wait(|| {
        let lines = f.call(json!({"cmd":"recent"}));
        let has = |what: &str| {
            lines
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["what"].as_str().unwrap().contains(what) && v["played"] == true)
        };
        // 试听不算游戏里发生的事，不进记录
        has("一杀").then_some(())
    });
    assert_ne!(
        fs::read_to_string(&runtime).unwrap().trim(),
        "cl_hud_color 2"
    );
    let diagnosis = f.call(json!({"cmd":"diagnose"}));
    assert_eq!(diagnosis["checks"].as_array().unwrap().len(), 9);
    assert_eq!(diagnosis["checks"][4]["id"], "data");
    assert_eq!(diagnosis["checks"][4]["ok"], true);
    f.call(json!({"cmd":"rescan"}));
    let mut silence = wav();
    silence[44..].fill(0);
    silence.extend([0, 0]);
    fs::write(style.join("1.wav"), silence).unwrap();
    f.call(json!({"cmd":"rescan"}));
    f.call(json!({"cmd":"rescan"}));
    let waves = f.call(json!({"cmd":"peaks","kind":"kill","style":"A"}));
    assert_eq!(waves[0][89], 0);
    let mut second = f.command().spawn().unwrap();
    assert!(wait(|| second.try_wait().unwrap()).success());
    let mut libraries = 0;
    let mut pushed = false;
    loop {
        let v = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        if v["type"] == "libraryChanged" {
            libraries += 1
        }
        if v["type"] == "settings" {
            pushed = true
        }
        if v["type"] == "show" {
            break;
        }
    }
    assert!(pushed);
    assert_eq!(libraries, 1);
    assert!(f.child.as_mut().unwrap().try_wait().unwrap().is_none());
    f.kill();
    let h = f.start();
    assert_eq!(h["settings"]["volume"]["master"], 1.0);
    assert_eq!(h["settings"]["killSound"]["style"], "A");
    assert_eq!(
        fs::read_to_string(&runtime).unwrap().trim(),
        "cl_hud_color 2"
    );
    assert_eq!(f.call(json!({"cmd":"snapshots"}))[0]["id"], snap["id"]);
    f.quit();
    assert!(!fs::read_to_string(f.dir.join("logs/core.log"))
        .unwrap()
        .contains("fixture"));
}
#[test]
fn migration_and_map_kit() {
    let mut f = Fixture::new();
    let legacy = f.dir.join("legacy");
    let src = legacy.join("resources/audio/kill_sounds/A");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("1.wav"), wav()).unwrap();
    let raw = br#"{"volume":0.7,"onboarding_completed":true}"#;
    fs::write(legacy.join("config.json"), raw).unwrap();
    let h = f.start();
    assert!(h["imported"].is_object());
    wait(|| {
        f.dir
            .join("library/audio/kill_sounds/A/1.wav")
            .is_file()
            .then_some(())
    });
    f.quit();
    let mut h = f.start();
    assert!(h["imported"].is_object());
    let snap = f.call(json!({"cmd":"takeSnapshot","name":"map"}));
    h["settings"]["general"]["onboarded"] = json!(true);
    h["settings"]["mapKits"] = json!({"on":true,"maps":{"de_test":snap["id"]}});
    h["settings"]["volume"]["master"] = json!(0.3);
    f.set(&h);
    f.gsi(h["status"]["gsiPort"].as_u64().unwrap(), 0, 100);
    wait(|| {
        let next = f.call(json!({"cmd":"hello"}));
        (next["imported"].is_null()
            && next["settings"]["general"]["onboarded"] == true
            && next["settings"]["mapKits"]["on"] == true
            && next["settings"]["volume"]["master"].as_f64().unwrap() > 0.6)
            .then_some(())
    });
    f.quit();
    assert_eq!(fs::read(legacy.join("config.json")).unwrap(), raw);
    assert_eq!(fs::read(src.join("1.wav")).unwrap(), wav());
}

#[test]
fn invalid_cfg_debounce_and_bounded_history() {
    let mut f = Fixture::new();
    let mut h = f.start();
    for _ in 0..24 {
        drop(f.connect())
    }
    let cfg = f.dir.join("game-root/game/csgo/cfg");
    h["settings"]["hud"]["on"] = json!(true);
    h["settings"]["hud"]["refreshKey"] = json!("d");
    let bad = json!({"cmd":"setSettings","base":h["rev"],"settings":h["settings"]});
    assert!(f.raw(format!("{bad}\n").as_bytes())["err"].is_string());
    assert_eq!(f.call(json!({"cmd":"hello"}))["rev"], h["rev"]);
    assert!(!cfg.join("fanpai.cfg").exists());
    h["settings"]["hud"]["refreshKey"] = json!("w");
    h["rev"] = f.set(&h);
    f.call(json!({"cmd":"repairGame"}));
    let file = cfg.join("fanpai.cfg");
    let original = fs::read(&file).unwrap();
    h["settings"]["hud"]["refreshKey"] = json!("a");
    h["rev"] = f.set(&h);
    thread::sleep(Duration::from_millis(1100));
    assert_eq!(fs::read(&file).unwrap(), original);
    h["settings"]["general"]["onboarded"] = json!(true);
    h["settings"]["hud"]["refreshKey"] = json!("w");
    h["rev"] = f.set(&h);
    h["settings"]["hud"]["refreshKey"] = json!("s");
    h["rev"] = f.set(&h);
    thread::sleep(Duration::from_millis(250));
    assert_eq!(fs::read(&file).unwrap(), original);
    wait(|| {
        fs::read_to_string(&file)
            .unwrap()
            .contains("bind s +fp_hud_s")
            .then_some(())
    });
    // Do not drain this subscriber. Filling its pipe must never delay ordinary calls.
    let mut slow = f.connect();
    slow.write_all(b"{\"cmd\":\"listen\"}\n").unwrap();
    for i in 0..26 {
        h["settings"]["general"]["bigText"] = json!(i % 2 == 0);
        h["rev"] = f.set(&h);
    }
    let port = h["settings"]["general"]["gsiPort"].as_u64().unwrap();
    for _ in 0..52 {
        for kills in 0..5 {
            f.gsi(port, kills, 100);
        }
        // 真实游戏不会一口气塞几百个包。积压超过半秒的按迟到处理，不进记录
        f.call(json!({"cmd":"recent"}));
    }
    let recent = wait(|| {
        let recent = f.call(json!({"cmd":"recent"}));
        (recent.as_array().unwrap().len() == 200).then_some(recent)
    });
    assert!(recent
        .as_array()
        .unwrap()
        .iter()
        .all(|line| line["played"] == false));
    f.quit();
}

#[test]
fn folders_places_logs_and_diagnosis() {
    let mut f = Fixture::new();
    let mut h = f.start();
    assert!(f.raw(b"{\"cmd\":\"elevate\"}\n")["err"].is_string());
    for what in ["aim", "library", "logs"] {
        f.call(json!({"cmd":"openFolder","what":what}));
    }
    let root = f.dir.join("library/utility_guides");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 9);
    assert_eq!(f.call(json!({"cmd":"aimPlaces"})), json!([]));
    for side in ["T", "CT", ""] {
        let dir = root.join("de_mirage").join(side);
        assert!(dir.is_dir());
        let dir = dir.join("A");
        fs::create_dir(&dir).unwrap();
        for file in ["烟_站位.jpg", "烟_瞄准.PNG", "火_站位.jpeg"] {
            fs::write(dir.join(file), []).unwrap();
        }
    }
    // 同名的公用烟被两队自己的烟盖住，公用火则只算一次。
    fs::write(root.join("de_mirage/A/火_瞄准.jpg"), []).unwrap();
    assert_eq!(
        f.call(json!({"cmd":"aimPlaces"})),
        json!([{"map":"de_mirage","spots":3}])
    );
    let file = f.dir.join("logs/detail.log");
    let port = h["status"]["gsiPort"].as_u64().unwrap();
    f.gsi(port, 0, 100);
    f.gsi(port, 1, 100);
    wait(|| {
        (!f.call(json!({"cmd":"recent"}))
            .as_array()
            .unwrap()
            .is_empty())
        .then_some(())
    });
    assert!(!file.exists());
    h["settings"]["general"]["debugLog"] = json!(true);
    h["settings"]["killSound"] = json!({"on":true,"style":"CF"});
    f.set(&h);
    let missing = || {
        f.call(json!({"cmd":"diagnose"}))["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["id"] == "missing")
    };
    assert!(missing());
    fs::write(f.dir.join("copy-pending"), []).unwrap();
    assert!(!missing());
    f.gsi(port, 2, 100);
    let text = wait(|| {
        fs::read_to_string(&file)
            .ok()
            .filter(|s| s.contains("双杀"))
    });
    assert!(!text.contains("fixture") && !text.contains("steamid"));
    assert!(text
        .split_whitespace()
        .next()
        .unwrap()
        .parse::<u64>()
        .is_ok());
    f.quit();
}

#[test]
fn guard_waits_for_the_right_process() {
    let mut f = Fixture::new();
    f.start();
    let pid = f.child.as_ref().unwrap().id();
    let mut guard = f
        .command()
        .arg("--guard")
        .arg(pid.to_string())
        .arg(&f.dir)
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_millis(150));
    assert!(guard.try_wait().unwrap().is_none());
    f.kill();
    assert!(wait(|| guard.try_wait().unwrap()).success());
}

#[test]
fn game_files_trouble_recovers_without_another_edit() {
    let mut f = Fixture::new();
    let mut h = f.start();
    h["settings"]["general"]["onboarded"] = json!(true);
    h["settings"]["hud"]["on"] = json!(true);
    h["rev"] = f.set(&h);
    f.call(json!({"cmd":"repairGame"}));
    let main = f.dir.join("game-root/game/csgo/cfg/fanpai.cfg");
    assert!(main.starts_with(&f.dir));
    fs::remove_file(&main).unwrap();
    fs::create_dir(&main).unwrap();
    h["settings"]["hud"]["base"] = json!(6);
    f.set(&h);
    let troubles = || f.call(json!({"cmd":"hello"}))["status"]["troubles"].clone();
    wait(|| (troubles() == json!(["gameFiles"])).then_some(()));
    fs::remove_dir(&main).unwrap();
    thread::sleep(Duration::from_secs(2));
    wait(|| (main.is_file() && troubles() == json!([])).then_some(()));
    f.quit();
}

#[test]
fn assets_previews_and_links() {
    let mut f = Fixture::new();
    let h = f.start();
    assert_eq!(
        h["links"],
        json!({"source":"https://github.com/gufan0000/cs2-customizer","cable":"https://vb-audio.com/Cable/"})
    );
    let err = |c: Value| {
        let r = f.raw(format!("{c}\n").as_bytes());
        assert!(r["err"].is_string(), "{r}");
        r["err"].clone()
    };
    assert_eq!(
        err(json!({"cmd":"preview","what":{"type":"aim"}})),
        "还没有瞄点图"
    );
    for what in [
        json!({"type":"flash","ms":500}),
        json!({"type":"hint"}),
        json!({"type":"screen","streak":2,"headshot":true}),
    ] {
        assert_eq!(
            err(json!({"cmd":"preview","what":what})),
            "画面这一块没能启动。把软件退出再打开；还不行就更新一下显卡驱动"
        );
    }
    for bad in ["..", "../x", "x\\y", "C:foo", "con", "x."] {
        err(json!({"cmd":"openAim","map":bad}));
        err(json!({"cmd":"flashFile","name":bad}));
    }
    f.call(json!({"cmd":"openAim","map":"de_fixture"}));
    assert!(f.dir.join("library/utility_guides/de_fixture").is_dir());
    let path = f.dir.join("sound.WAV");
    fs::write(&path, wav()).unwrap();
    let preview = |p: &std::path::Path| json!({"cmd":"preview","what":{"type":"file","path":p}});
    f.call(preview(&path));
    f.call(json!({"cmd":"stopPreview"}));
    let bad = f.dir.join("sound.exe");
    fs::write(&bad, wav()).unwrap();
    err(preview(&bad));
    let broken = f.dir.join("broken.mp3");
    fs::write(&broken, b"broken").unwrap();
    err(preview(&broken));
    let installed=f.call(json!({"cmd":"makeStyle","make":{"name":"New","kind":"kill","files":[{"path":path,"level":1,"headshot":false}]}}));
    assert_eq!(installed["name"], "New");
    f.call(json!({"cmd":"openStyle","shelf":installed["shelf"],"name":"New"}));
    let zip = f.dir.join("new.zip");
    f.call(json!({"cmd":"exportStyle","shelf":installed["shelf"],"name":"New","path":zip}));
    assert!(fs::read(zip).unwrap().starts_with(b"PK"));
    let dir = f.dir.join("library/flash_images/Light");
    fs::create_dir_all(&dir).unwrap();
    let png = dir.join("1.png");
    fs::write(
        &png,
        [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 4,
            8, 6, 0, 0, 0, 169, 241, 158, 126, 0, 0, 0, 15, 73, 68, 65, 84, 120, 156, 99, 248, 143,
            6, 24, 72, 23, 0, 0, 120, 60, 63, 193, 88, 238, 41, 168, 0, 0, 0, 0, 73, 69, 78, 68,
            174, 66, 96, 130,
        ],
    )
    .unwrap();
    f.call(json!({"cmd":"rescan"}));
    assert_eq!(
        PathBuf::from(
            f.call(json!({"cmd":"flashFile","name":"Light"}))
                .as_str()
                .unwrap()
        ),
        png
    );
    f.call(json!({"cmd":"editIcon","style":"TestIcon","slot":{"level":1,"headshot":false},"act":{"type":"put","path":png,"cut":{}}}));
    let icons = f.call(json!({"cmd":"iconInfo","style":"TestIcon"}));
    assert_eq!(icons[0]["frames"], 1);
    assert_eq!(
        f.call(json!({"cmd":"library"}))["icons"],
        json!(["TestIcon"])
    );
    for i in 0..5 {
        fs::create_dir_all(f.dir.join(format!("library/kill_icons/Empty{i}"))).unwrap();
    }
    let checks = f.call(json!({"cmd":"diagnose"}));
    let check = checks["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "library")
        .unwrap();
    assert_eq!(check["ok"], false);
    assert_eq!(check["now"].as_str().unwrap().matches("Empty").count(), 3);
    f.quit();
}

#[test]
fn snapshot_update_keeps_original_and_shared_crosshair_notes() {
    let mut f = Fixture::new();
    let mut h = f.start();
    let id = f.call(json!({"cmd":"takeSnapshot","name":"A"}))["id"].clone();
    f.call(json!({"cmd":"renameSnapshot","id":id,"name":"B"}));
    h["settings"]["volume"]["master"] = json!(0.25);
    f.set(&h);
    f.call(json!({"cmd":"updateSnapshot","id":id}));
    let saved = f.call(json!({"cmd":"snapshots"}));
    let list = saved.as_array().unwrap();
    let backup = list
        .iter()
        .find(|v| v["auto"] == true && v["name"] == "B")
        .unwrap();
    assert!(list.iter().any(|v| v["id"] == id && v["name"] == "B"));
    f.call(json!({"cmd":"restoreSnapshot","id":backup["id"]}));
    assert_eq!(
        f.call(json!({"cmd":"hello"}))["settings"]["volume"]["master"],
        1.
    );
    f.call(json!({"cmd":"restoreSnapshot","id":id}));
    assert_eq!(
        f.call(json!({"cmd":"hello"}))["settings"]["volume"]["master"],
        0.25
    );
    let code = f.call(json!({"cmd":"shareCrosshair"}));
    let read = |code: Value| f.call(json!({"cmd":"readCrosshair","code":code}));
    let plain = read(code.clone());
    assert_eq!(plain["notes"], json!([]));
    assert!(plain["crosshair"]["size"].is_number());
    let mut x = cfg::sharecode::decode(code.as_str().unwrap()).unwrap();
    x.follow_recoil = true;
    x.style = 2;
    let custom = read(json!(cfg::sharecode::encode(&x).unwrap()));
    assert_eq!(custom["notes"].as_array().unwrap().len(), 2);
    f.quit();
}
