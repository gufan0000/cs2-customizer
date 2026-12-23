use model::settings::Settings;
use serde_json::{json, Value};
use settings::{Opened, SetError, Store};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "fanpai-settings-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> PathBuf {
        self.0.join("settings.json")
    }
    fn read(&self) -> Value {
        serde_json::from_slice(&fs::read(self.path()).unwrap()).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn fresh_set_stale_and_legacy() {
    let t = Temp::new();
    let (mut store, opened) = Store::open(&t.0).unwrap();
    assert!(matches!(opened, Opened::Fresh));
    let (base, s) = store.get();
    let mut s = s.clone();
    s.volume.master = 0.75;
    s.general.gsi_port = 0;
    let rev = store.set(base, s).unwrap();
    assert_eq!(store.get().0, rev);
    assert_eq!(store.get().1.general.gsi_port, 3000);
    assert!(matches!(
        store.set(base, Settings::default()),
        Err(SetError::Stale)
    ));
    let legacy = json!({"extra":{"中文":true}});
    store.keep_legacy(&legacy).unwrap();
    let out = fs::read_to_string(t.0.join("legacy.json")).unwrap();
    assert!(out.contains("\n  \"extra\""));
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), legacy);
    let (reopened, state) = Store::open(&t.0).unwrap();
    assert!(matches!(state, Opened::Existing));
    assert_eq!(store.get().1, reopened.get().1);
}

#[test]
fn broken_files_are_renamed_intact() {
    let t = Temp::new();
    let mut backups = vec![];
    for input in [
        "",
        r#"{"general":{"osd":f"#,
        "no",
        "[]",
        "null",
        r#"{"volume":false}"#,
    ] {
        fs::write(t.path(), input).unwrap();
        let (store, state) = Store::open(&t.0).unwrap();
        let Opened::Repaired { backup } = state else {
            panic!()
        };
        backups.push((backup, input));
        assert_eq!(store.get().1, &Settings::default());
        assert_eq!(t.read(), serde_json::to_value(Settings::default()).unwrap());
    }
    for (p, input) in backups {
        assert_eq!(fs::read_to_string(p).unwrap(), input);
    }
}
#[test]
fn interrupted_temp_does_not_replace_main() {
    let t = Temp::new();
    fs::write(t.path(), r#"{"general":{"osd":false}}"#).unwrap();
    fs::write(t.0.join("writing-1.json"), "{").unwrap();
    let (store, state) = Store::open(&t.0).unwrap();
    assert!(matches!(state, Opened::Existing));
    assert!(!store.get().1.general.osd);
}
#[test]
fn future_and_unknown_fields_survive_edits() {
    let t = Temp::new();
    let input = json!({"version":9,"newGroup":[1,2],"general":{"mode":"future","osd":false,"new":true},
 "cues":{"styles":{"roundWin":"a","newCue":"b"}},"killSound":{"perWeapon":{"ak47":"x"}},
 "hud":{"rules":[{"when":"kill","custom":123}]}});
    let bytes = serde_json::to_vec(&input).unwrap();
    fs::write(t.path(), &bytes).unwrap();
    let (mut store, state) = Store::open(&t.0).unwrap();
    assert!(matches!(state, Opened::Existing));
    assert_eq!(fs::read_dir(&t.0).unwrap().count(), 1);
    let (base, s) = store.get();
    assert!(!s.general.osd);
    assert_eq!(s.cues.styles.len(), 1);
    let mut s = s.clone();
    s.version = 1;
    s.general.osd = true;
    s.kill_sound.per_weapon.clear();
    s.cues.styles.clear();
    s.hud.rules[0].color = 7;
    store.set(base, s).unwrap();
    let out = t.read();
    assert_eq!(out["version"], 9);
    assert_eq!(out["general"]["mode"], "future");
    assert_eq!(out["general"]["new"], true);
    assert_eq!(out["newGroup"], json!([1, 2]));
    assert_eq!(out["hud"]["rules"][0]["custom"], 123);
    assert_eq!(out["hud"]["rules"][0]["color"], 7);
    assert_eq!(out["killSound"]["perWeapon"], json!({}));
    assert_eq!(out["cues"]["styles"], json!({"newCue":"b"}));
    let backup = fs::read_dir(&t.0)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("future-"))
        .unwrap();
    assert_eq!(fs::read(backup.path()).unwrap(), bytes);
}

#[test]
fn snapshots_cap_restore_and_reject_paths() {
    let t = Temp::new();
    let (mut store, _) = Store::open(&t.0).unwrap();
    let first = store.take_snapshot("../手动", false).unwrap();
    let auto = store.take_snapshot("自动", true).unwrap();
    for _ in 0..19 {
        store.take_snapshot("新", false).unwrap();
    }
    let list = store.snapshots();
    assert_eq!(list.len(), 21);
    assert_eq!(list.last(), Some(&first));
    assert!(store.take_snapshot("满", false).is_err());
    assert_eq!(store.snapshots(), list);
    // 手动的存满了也照样能恢复；自动的只留最近 10 份，手动的一份不少
    for _ in 0..12 {
        store.restore(&first.id).unwrap();
    }
    let list = store.snapshots();
    assert_eq!(list.iter().filter(|s| !s.auto).count(), 20);
    assert_eq!(list.iter().filter(|s| s.auto).count(), 10);
    assert!(!list.contains(&auto));
    for id in [
        "",
        "../settings",
        r"..\settings",
        r"C:\x",
        "foo:bar",
        "..",
        "0123456789012345678901234567890/",
    ] {
        assert!(store.restore(id).is_err());
        assert!(store.rename_snapshot(id, "x").is_err());
        assert!(store.update_snapshot(id).is_err());
    }
    assert_eq!(store.snapshots(), list);
}
#[test]
fn malformed_snapshot_does_not_hide_valid_snapshots() {
    let t = Temp::new();
    let (mut store, _) = Store::open(&t.0).unwrap();
    let good = store.take_snapshot("手动", false).unwrap();
    let bad = store.take_snapshot("损坏", true).unwrap();
    fs::write(t.0.join(format!("snapshot-{}.json", bad.id)), "{").unwrap();
    assert!(store.restore(&bad.id).is_err());
    assert_eq!(store.snapshots(), std::slice::from_ref(&good));
    store.restore(&good.id).unwrap();
}
#[test]
fn known_fields_normalized_on_disk() {
    let t = Temp::new();
    fs::write(
        t.path(),
        r#"{"general":{"gsiPort":0,"unknown":true},"volume":{"master":5}}"#,
    )
    .unwrap();
    let (mut store, _) = Store::open(&t.0).unwrap();
    let (base, s) = store.get();
    store.set(base, s.clone()).unwrap();
    let raw = t.read();
    assert_eq!(raw["general"]["gsiPort"], 3000);
    assert_eq!(raw["volume"]["master"], 1.);
    assert_eq!(raw["general"]["unknown"], true);
}
#[test]
fn restore_is_reversible_across_opens() {
    let t = Temp::new();
    let (mut store, _) = Store::open(&t.0).unwrap();
    let a = store.take_snapshot("原始", false).unwrap();
    let mut s = store.get().1.clone();
    s.general.osd = false;
    store.set(store.get().0, s).unwrap();
    let (mut store, _) = Store::open(&t.0).unwrap();
    let rev = store.restore(&a.id).unwrap();
    assert_eq!(store.get().0, rev);
    assert!(store.get().1.general.osd);
    let undo = store.snapshots().remove(0);
    assert!(undo.auto);
    store.restore(&undo.id).unwrap();
    assert!(!store.get().1.general.osd);
}
#[cfg(windows)]
#[test]
fn sharing_violation_retries_then_preserves_old_on_failure() {
    use std::{os::windows::fs::OpenOptionsExt, thread, time::Duration};
    let t = Temp::new();
    let (mut store, _) = Store::open(&t.0).unwrap();
    let lock = || {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(t.path())
            .unwrap()
    };
    let mut s = store.get().1.clone();
    s.general.osd = false;
    let guard = lock();
    assert!(store.set(0, s.clone()).is_err());
    assert_eq!(store.get().0, 0);
    assert!(store.get().1.general.osd);
    drop(guard);
    assert_eq!(t.read()["general"]["osd"], true);
    assert_eq!(fs::read_dir(&t.0).unwrap().count(), 1);
    let guard = lock();
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(45));
        drop(guard);
    });
    store.set(0, s).unwrap();
    release.join().unwrap();
    assert_eq!(t.read()["general"]["osd"], false);
}

#[test]
fn portable_files() {
    use settings::{export_kit, import_kit, FileError};
    let dir = Temp::new();
    let mut now = Settings::default();
    now.general.game_dir = Some("local".into());
    now.general.autostart = true;
    now.general.gsi_port = 3210;
    now.music.current = Some("local".into());
    now.afterlife.browser = Some("local".into());
    now.soundboard.microphone = Some("local".into());
    now.map_kits.on = true;
    let mut kit: Value = serde_json::from_slice(&export_kit("abc", &now)).unwrap();
    assert!(!kit.to_string().contains("local"));
    let data = &mut kit["settings"];
    data["general"] =
        json!({"gameDir":"X:/foreign","autostart":false,"gsiPort":1,"steamId":"12345678901234567"});
    data["music"]["playlists"] = json!([{"songs":[{"path":"X:/foreign"}]}]);
    data["soundboard"]["slots"] = json!([{"path":"X:/foreign"}]);
    data["afterlife"]["browser"] = json!("X:/foreign");
    data["mapKits"] = json!({"on":false});
    data["volume"]["master"] = json!(42);
    data["killSound"]["on"] = json!(true);
    fs::write(dir.path(), kit.to_string()).unwrap();
    let (name, s) = import_kit(&dir.path(), &now).unwrap();
    assert_eq!(name, "abc");
    assert_eq!(s.general, now.general);
    assert_eq!(s.volume.master, 1.);
    assert!(s.kill_sound.on && s.map_kits.on);
    assert_eq!(s.music.current, now.music.current);
    assert!(!serde_json::to_string(&s).unwrap().contains("foreign"));
    kit["settings"]["general"] = json!(["X:/foreign", 3000]);
    fs::write(dir.path(), kit.to_string()).unwrap();
    assert!(matches!(
        import_kit(&dir.path(), &now),
        Err(FileError::Broken)
    ));
    kit["version"] = json!(9);
    fs::write(dir.path(), kit.to_string()).unwrap();
    assert!(matches!(
        import_kit(&dir.path(), &now),
        Err(FileError::TooNew)
    ));
    for bad in [b"{".as_slice(), b"PK", b"{}"] {
        fs::write(dir.path(), bad).unwrap();
        assert!(import_kit(&dir.path(), &now).is_err())
    }
}

#[test]
fn bundle_and_zip() {
    use std::io::Write;
    let dir = Temp::new();
    let mut now = Settings::default();
    now.general.game_dir = Some("local".into());
    let bundle=json!({"schema":"fanpai_preset_bundle","schema_version":2,"items":[{"type":"crosshair","payload":{"crosshair_enabled":true,"csgo_dir":"X:/foreign"}}]}).to_string();
    fs::write(dir.path(), &bundle).unwrap();
    let (_, s) = settings::import_kit(&dir.path(), &now).unwrap();
    assert!(s.crosshair.on);
    assert_eq!(s.general, now.general);
    for extra in [
        "manifest.json",
        "../bad",
        "x\\..\\bad",
        "C:/bad",
        "oversize",
    ] {
        let mut z = zip::ZipWriter::new(fs::File::create(dir.path()).unwrap());
        for (name, body) in [
            ("bundle.json", bundle.as_str()),
            (extra, r#"{"title":"foo"}"#),
        ] {
            z.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(body.as_bytes()).unwrap();
            if name == "oversize" {
                z.write_all(&vec![0; 4 * 1024 * 1024]).unwrap()
            }
        }
        drop(z.finish().unwrap());
        let r = settings::import_kit(&dir.path(), &now);
        if extra == "manifest.json" {
            assert_eq!(r.unwrap(), ("foo".into(), s.clone()))
        } else {
            assert!(r.is_err())
        }
    }
}

#[test]
fn xchr_roundtrip() {
    let now = model::Crosshair {
        on: true,
        on_kill: model::CrosshairKill::Shake,
        ..Default::default()
    };
    let c = settings::import_xchr(br#"{"crosshair_data":[[3,2],[29,29]]}"#, &now).unwrap();
    assert_eq!(c.custom[2].as_bytes()[3], b'1');
    assert!(c.on);
    assert_eq!(c.on_kill, now.on_kill);
    assert_eq!(
        settings::import_xchr(&settings::export_xchr(&c), &Default::default()).unwrap(),
        c
    );
    for bad in [
        "{}",
        r#"{"crosshair_data":[[31,0]]}"#,
        r#"{"crosshair_data":true}"#,
    ] {
        assert!(settings::import_xchr(bad.as_bytes(), &now).is_err())
    }
}

#[test]
fn style_references() {
    use model::{Shelf, SoundKind::*};
    use settings::replace_style;
    let mut s = Settings::default();
    s.kill_sound.style = Some("a".into());
    s.kill_sound
        .per_weapon
        .insert("ak47".into(), Some("a".into()));
    s.kill_icon.style = Some("a".into());
    s.kill_icon.per_style.insert("a".into(), Default::default());
    s.kill_icon.hidden.push("a".into());
    s.cues.styles.insert(model::Cue::Assist, "a".into());
    s.cues.grenades.insert("smokegrenade".into(), "a".into());
    assert_eq!(
        replace_style(&mut s, Shelf::Sound { kind: Kill }, "a", None),
        2
    );
    assert_eq!(s.kill_sound.per_weapon["ak47"], None);
    assert_eq!(replace_style(&mut s, Shelf::Icon, "a", Some("b")), 3);
    assert_eq!(replace_style(&mut s, Shelf::Icon, "b", None), 3);
    for kind in [Cue, Grenade] {
        assert_eq!(replace_style(&mut s, Shelf::Sound { kind }, "a", None), 1)
    }
    assert!(s.cues.styles.is_empty() && s.cues.grenades.is_empty());
}

#[test]
fn external_snapshot() {
    let dir = Temp::new();
    let (mut store, _) = Store::open(&dir.0).unwrap();
    let mut s = Settings::default();
    s.kill_voice.on = true;
    let id = store.add_snapshot("a", &s).unwrap().id;
    assert_eq!(store.load_snapshot(&id).unwrap(), s);
    assert!(!store.get().1.kill_voice.on);
    assert!(store.delete_snapshot("../settings").is_err());
    store.delete_snapshot(&id).unwrap();
    assert!(store.load_snapshot(&id).is_err());
    assert!(store.snapshots().is_empty());
}
