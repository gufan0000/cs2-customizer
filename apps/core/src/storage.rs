use model::{Folder, LegacyReport, LogLine};
use serde_json::Value;
use settings::{Opened, Store};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub struct Data {
    pub dir: PathBuf,
    pub store: Store,
    pub imported: Option<LegacyReport>,
    pub legacy: Option<PathBuf>,
}
impl Data {
    pub fn open(dir: PathBuf, legacy: Option<PathBuf>) -> io::Result<Self> {
        let (mut store, opened) = Store::open(&dir)?;
        let report = dir.join("migration.json");
        let pending = dir.join("copy-pending");
        if let (Opened::Fresh, Some(old)) = (opened, legacy.as_ref()) {
            if let Some(raw) = fs::read(old.join("config.json"))
                .ok()
                .and_then(|v| serde_json::from_slice::<Value>(&v).ok())
                .filter(Value::is_object)
            {
                let (mut s, r) = settings::import_legacy(&raw);
                s.general.onboarded = false;
                store.keep_legacy(&raw)?;
                fs::write(&report, serde_json::to_vec(&r)?)?;
                fs::write(&pending, [])?;
                store.set(store.get().0, s).map_err(io::Error::other)?;
                settings::import_kits(&mut store, &raw, old);
            }
        }
        let imported = if store.get().1.general.onboarded {
            None
        } else {
            fs::read(report)
                .ok()
                .and_then(|v| serde_json::from_slice(&v).ok())
        };
        Ok(Self {
            dir,
            store,
            imported,
            legacy: legacy.filter(|_| pending.is_file()),
        })
    }
    pub fn onboard(&mut self) {
        if self.imported.take().is_some() {
            let _ = fs::remove_file(self.dir.join("migration.json"));
        }
    }
}
// Only constant event identifiers reach disk. Never log packets or settings.
pub fn log(dir: &Path, event: &'static str) {
    let now = SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs();
    append(dir, "core", &format!("{now} {event}\n"));
}

fn append(dir: &Path, name: &str, line: &str) {
    if line.len() > 1024 * 1024 {
        return;
    }
    let dir = dir.join("logs");
    let _ = fs::create_dir_all(&dir);
    let file = dir.join(format!("{name}.log"));
    if file
        .metadata()
        .is_ok_and(|m| m.len() + line.len() as u64 > 1024 * 1024)
    {
        let _ = fs::rename(
            dir.join(format!("{name}.1.log")),
            dir.join(format!("{name}.2.log")),
        );
        if fs::rename(&file, dir.join(format!("{name}.1.log"))).is_err() {
            return;
        }
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn detail(dir: &Path, line: &LogLine) {
    // 歌名、方案名等来自用户输入，不能把路径和账号带进日志。
    let result = &line.result;
    let unsafe_text = result.contains(['/', '\\', '\r', '\n'])
        || result.contains("STEAM_")
        || result.contains("[U:")
        || result
            .split(|c: char| !c.is_ascii_digit())
            .any(|n| n.len() >= 8);
    let text = if unsafe_text { "…" } else { result.as_str() };
    append(
        dir,
        "detail",
        &format!("{:.0} {} {}\n", line.at, line.what, text),
    );
}

pub fn panic_log(dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info.payload_as_str().unwrap_or("panic");
        let (file, line) = info.location().map_or(("?", 0), |l| (l.file(), l.line()));
        append(&dir, "panic", &format!("{file}:{line} {message}\n"));
        previous(info);
    }));
}

pub fn folder(dir: &Path, what: Folder) -> io::Result<PathBuf> {
    let path = dir.join(match what {
        Folder::Library => "library",
        Folder::Aim => "library/utility_guides",
        Folder::Logs => "logs",
    });
    fs::create_dir_all(&path)?;
    if what == Folder::Aim {
        for map in [
            "mirage", "dust2", "inferno", "nuke", "ancient", "anubis", "overpass", "train",
            "vertigo",
        ] {
            for team in ["T", "CT"] {
                fs::create_dir_all(path.join(format!("de_{map}")).join(team))?;
            }
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_on_worker() {
        // 隔开全局 hook，避免影响同时运行的测试。
        let exe = std::env::current_exe().unwrap();
        if let Some(dir) = std::env::var_os("FANPAI_PANIC_FIXTURE") {
            panic_log(dir.into());
            assert!(std::thread::spawn(|| panic!("worker fixture"))
                .join()
                .is_err());
            return;
        }
        let dir = exe.with_file_name(format!("panic-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let result = std::process::Command::new(&exe)
            .args(["--exact", "storage::tests::panic_on_worker"])
            .env("FANPAI_PANIC_FIXTURE", &dir)
            .output()
            .unwrap();
        assert!(result.status.success());
        let text = fs::read_to_string(dir.join("logs/panic.log")).unwrap();
        assert!(text.contains("storage.rs:") && text.contains("worker fixture"));
        assert_eq!(dir.parent(), exe.parent());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn local_logs() {
        let base = std::env::current_exe().unwrap();
        let root = base.with_file_name(format!("log-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = folder(&root, Folder::Logs).unwrap();
        let file = dir.join("detail.log");
        for i in 0..3 {
            fs::File::create(&file).unwrap().set_len(1 << 20).unwrap();
            detail(
                &root,
                &LogLine {
                    at: 1000.,
                    what: "测试".into(),
                    result: [r"C:\private\sound", "12345678901234567", "ok"][i].into(),
                    played: true,
                },
            );
            assert_eq!(
                fs::read_to_string(&file).unwrap(),
                if i == 2 {
                    "1000 测试 ok\n"
                } else {
                    "1000 测试 …\n"
                }
            );
        }
        assert!(dir.join("detail.1.log").exists() && dir.join("detail.2.log").exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        assert_eq!(root.parent(), base.parent());
        fs::remove_dir_all(root).unwrap();
    }
}
