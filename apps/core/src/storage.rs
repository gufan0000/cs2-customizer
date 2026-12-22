use model::{LegacyReport, Settings, Snapshot};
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
    // Store currently exposes only destructive restore. Validate against its index
    // before opening a snapshot for a map kit or deleting an explicit selection.
    fn snapshot(&self, id: &str) -> io::Result<PathBuf> {
        if id.len() != 32
            || !id.bytes().all(|c| c.is_ascii_hexdigit())
            || !self.store.snapshots().iter().any(|s| s.id == id)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let path = self.dir.join(format!("snapshot-{id}.json"));
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(path)
    }
    pub fn load(&self, id: &str) -> io::Result<Settings> {
        #[derive(serde::Deserialize)]
        struct Saved {
            meta: Snapshot,
            settings: Settings,
        }
        let saved: Saved = serde_json::from_slice(&fs::read(self.snapshot(id)?)?)?;
        if saved.meta.id != id || saved.settings.version > model::SETTINGS_VERSION {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(saved.settings)
    }
    pub fn delete(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.snapshot(id)?)
    }
}
// Only constant event identifiers reach disk. Never log packets or settings.
pub fn log(dir: &Path, event: &'static str) {
    let dir = dir.join("logs");
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("core.log");
    let now = SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs();
    let line = format!("{now} {event}\n");
    if file
        .metadata()
        .is_ok_and(|m| m.len() + line.len() as u64 > 1024 * 1024)
    {
        let _ = fs::rename(dir.join("core.1.log"), dir.join("core.2.log"));
        if fs::rename(&file, dir.join("core.1.log")).is_err() {
            return;
        }
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = f.write_all(line.as_bytes());
    }
}
