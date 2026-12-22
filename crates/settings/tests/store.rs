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
