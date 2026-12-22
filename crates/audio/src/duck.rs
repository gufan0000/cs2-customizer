use crate::{output::with_com, session::find, Duck};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(crate) trait Volume {
    fn id(&self) -> &str;
    fn read(&self) -> Option<f32>;
    fn write(&self, v: f32) -> bool;
}
fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.00001
}

#[derive(Serialize, Deserialize)]
struct Record {
    session: String,
    original: f32,
    /// 这一轮最低压到多少。上次没来得及恢复时，音量还在这两者之间才算是我们压的
    low: f32,
}
impl Record {
    // 换输出设备后旧端点可能暂时不可用。独立保留各会话的恢复记录。
    fn load_all(path: &Path) -> io::Result<Vec<Self>> {
        if fs::metadata(path).is_ok_and(|m| m.len() > 65536) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let records: Vec<Self> = serde_json::from_slice(&bytes)?;
        if records.iter().any(|r| {
            r.session.is_empty() || ![r.original, r.low].iter().all(|v| (0.0..=1.0).contains(v))
        }) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(records)
    }
    fn load(path: &Path, id: &str) -> Option<Self> {
        Self::load_all(path)
            .ok()?
            .into_iter()
            .find(|r| r.session == id)
    }
    fn save(self, path: &Path) -> io::Result<()> {
        let mut records = Self::load_all(path)?;
        records.retain(|r| r.session != self.session);
        records.push(self);
        Self::persist(&records, path)
    }
    fn forget(path: &Path, id: &str) {
        if let Ok(mut records) = Self::load_all(path) {
            records.retain(|r| r.session != id);
            if records.is_empty() {
                let _ = fs::remove_file(path);
            } else {
                let _ = Self::persist(&records, path);
            }
        }
    }
    // 防的是程序中途崩掉，不防断电，所以不强制落盘：打一梭子不该让硬盘跟着忙。
    fn persist(records: &[Self], path: &Path) -> io::Result<()> {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{}.tmp", std::process::id()));
        let tmp = PathBuf::from(name);
        let mut file = fs::File::create_new(&tmp)?;
        let result = (|| {
            let data = serde_json::to_vec(records)?;
            if data.len() > 65536 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            file.write_all(&data)?;
            drop(file);
            fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
    fn recover(&self, path: &Path, v: &impl Volume) {
        if self.session != v.id() {
            return;
        }
        let Some(now) = v.read() else { return };
        let ours = now < self.original && now > self.low - 0.00001;
        if !ours || same(now, self.original) || v.write(self.original) {
            Self::forget(path, v.id());
        }
    }
}
pub fn recover_ducking(journal: &Path) {
    if let Ok(records) = Record::load_all(journal) {
        if records.is_empty() {
            return;
        }
        // 调用者可能已经在 STA 初始化 COM。
        thread::scope(|scope| {
            scope.spawn(|| {
                let _ = with_com(|| {
                    for record in records {
                        if let Some(v) = find(Some(&record.session)) {
                            record.recover(journal, &v)
                        }
                    }
                    Ok(())
                });
            });
        });
    }
}

struct Envelope {
    from: f32,
    peak: f32,
    target: f32,
    start: u64,
    attack: u64,
    peak_ms: u64,
    end: u64,
    release: u64,
}
impl Envelope {
    fn new(d: &Duck, now: u64, from: f32, original: f32) -> Self {
        let (peak, peak_ms) = d.peak();
        let attack = d.attack_ms as u64;
        Self {
            from,
            peak: peak * original,
            target: d.to * original,
            start: now,
            attack,
            peak_ms: peak_ms as u64,
            end: now + attack + d.hold_ms as u64,
            release: d.release_ms as u64,
        }
    }
    fn low(&self) -> f32 {
        self.from.min(self.peak).min(self.target)
    }
    // 返回下次必须更新的间隔。稳定段直接睡至下一阶段。
    fn level(&self, now: u64, original: f32) -> Option<(f32, u64)> {
        let elapsed = now - self.start;
        if now >= self.end + self.release {
            return None;
        }
        if now >= self.end {
            let left = self.end + self.release - now;
            return Some((
                original + (self.target - original) * left as f32 / self.release as f32,
                left.min(10),
            ));
        }
        if elapsed < self.attack {
            return Some((
                self.from + (self.peak - self.from) * elapsed as f32 / self.attack as f32,
                (self.attack - elapsed).min(5),
            ));
        }
        if elapsed < self.attack + self.peak_ms && !same(self.peak, self.target) {
            return Some((
                self.peak,
                (self.attack + self.peak_ms - elapsed).min(self.end - now),
            ));
        }
        Some((self.target, self.end - now))
    }
}

struct Active<'a, V: Volume> {
    path: &'a Path,
    v: V,
    original: f32,
    last: f32,
    env: Envelope,
    /// 恢复记录里写的最低音量；空 = 还没记过
    noted: Option<f32>,
}
impl<'a, V: Volume> Active<'a, V> {
    fn begin(path: &'a Path, v: V, d: &Duck, now: u64) -> Option<Self> {
        if let Some(prev) = Record::load(path, v.id()) {
            prev.recover(path, &v);
            if Record::load(path, v.id()).is_some() {
                return None;
            }
        }
        let original = v.read()?;
        if !(0.0..=1.0).contains(&original) || original == 0. {
            return None;
        }
        Some(Self {
            path,
            v,
            original,
            last: original,
            env: Envelope::new(d, now, original, original),
            noted: None,
        })
    }
    fn retrigger(&mut self, d: &Duck, now: u64) {
        let mut e = Envelope::new(d, now, self.last, self.original);
        e.end = e.end.max(self.env.end);
        e.release = e.release.max(self.env.release);
        self.env = e;
    }
    fn unchanged(&mut self) -> bool {
        let Some(value) = self.v.read() else {
            return false;
        };
        if same(self.last, value) {
            return true;
        }
        // 用户调了音量，就此交还控制权。
        if self.noted.take().is_some() {
            Record::forget(self.path, self.v.id());
        }
        false
    }
    fn tick(&mut self, now: u64) -> Option<u64> {
        let (next, wait) = self.env.level(now, self.original)?;
        if !self.unchanged() {
            return None;
        }
        if !same(self.last, next) {
            let low = self.env.low();
            if self.noted.is_none_or(|n| low < n - 0.00001) {
                let r = Record {
                    session: self.v.id().into(),
                    original: self.original,
                    low,
                };
                r.save(self.path).ok()?;
                self.noted = Some(low);
            }
            if !self.unchanged() || !self.v.write(next) {
                return None;
            }
            self.last = next;
        }
        Some(wait)
    }
}
impl<V: Volume> Drop for Active<'_, V> {
    fn drop(&mut self) {
        if self.noted.is_some()
            && self.unchanged()
            && (same(self.last, self.original) || self.v.write(self.original))
        {
            Record::forget(self.path, self.v.id());
        }
    }
}

#[derive(Default)]
struct Inbox {
    quit: bool,
    release: bool,
    shot: Option<Duck>,
}
pub struct Ducker {
    inbox: Arc<Mutex<Inbox>>,
    thread: Option<JoinHandle<()>>,
}
impl Ducker {
    pub fn start(journal: PathBuf) -> Self {
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let rx = inbox.clone();
        let thread = thread::spawn(move || {
            let _ = with_com(|| {
                let start = Instant::now();
                let mut active = None;
                loop {
                    let msg = std::mem::take(&mut *rx.lock().unwrap());
                    if msg.quit {
                        break;
                    }
                    if msg.release {
                        active = None
                    }
                    let ms = || start.elapsed().as_millis() as u64;
                    if let Some(d) = msg.shot {
                        if active.is_none() {
                            active = find(None).and_then(|v| Active::begin(&journal, v, &d, ms()))
                        } else if let Some(a) = &mut active {
                            a.retrigger(&d, ms())
                        }
                    }
                    let now = ms();
                    match active.as_mut().and_then(|a| a.tick(now)) {
                        Some(wait) => thread::park_timeout(Duration::from_millis(
                            (now + wait).saturating_sub(ms()),
                        )),
                        None => {
                            active = None;
                            thread::park()
                        }
                    }
                }
                Ok(())
            });
        });
        Self {
            inbox,
            thread: Some(thread),
        }
    }
    fn post(&self, update: impl FnOnce(&mut Inbox)) {
        update(&mut self.inbox.lock().unwrap());
        self.thread.as_ref().unwrap().thread().unpark()
    }
    pub fn shot(&self, d: Duck) {
        if (0.0..=1.0).contains(&d.to) {
            self.post(|m| m.shot = Some(d))
        }
    }
    pub fn release_now(&self) {
        self.post(|m| {
            m.release = true;
            m.shot = None
        })
    }
}
impl Drop for Ducker {
    fn drop(&mut self) {
        self.post(|m| m.quit = true);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::duck_for;
    use model::{DuckTune, GunSound};
    use std::cell::Cell;
    struct Fake<'a>(&'a Cell<f32>, &'a Path);
    impl Volume for Fake<'_> {
        fn id(&self) -> &str {
            "fake"
        }
        fn read(&self) -> Option<f32> {
            Some(self.0.get())
        }
        fn write(&self, v: f32) -> bool {
            assert!(Record::load(self.1, self.id()).is_some());
            self.0.set(v);
            true
        }
    }
    fn path(label: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            ".{label}-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    #[test]
    fn profiles_and_user_override() {
        let mut s = GunSound::default();
        let a = duck_for("ak47", &s, true);
        assert!(same(a.to, 0.198) && same(a.peak().0, a.to));
        assert_eq!((a.hold_ms, a.release_ms), (331, 240));
        s.per_weapon_duck.insert(
            "usp".into(),
            DuckTune {
                to: Some(0.5),
                hold_ms: Some(100),
            },
        );
        let d = duck_for("usp", &s, true);
        assert_eq!((d.hold_ms, d.release_ms, d.peak().1), (134, 234, 28));
        assert!(same(d.to, 0.25) && same(d.peak().0, 0.13));
    }
    #[test]
    fn burst_extends_and_drop_restores() {
        let path = path("burst");
        let vol = Cell::new(0.7);
        let s = GunSound::default();
        let d = duck_for("ak47", &s, false);
        let mut a = Active::begin(&path, Fake(&vol, &path), &d, 0).unwrap();
        assert_eq!(a.tick(0), Some(40));
        assert!(same(vol.get(), 0.7 * 0.18 * 0.36));
        a.tick(40);
        assert!(same(vol.get(), 0.7 * 0.18 * 0.70));
        let b = duck_for("ak47", &s, true);
        a.retrigger(&b, 80);
        a.tick(80);
        a.retrigger(&b, 200);
        a.tick(200);
        assert_eq!(a.tick(411), Some(120));
        assert!(same(vol.get(), 0.7 * 0.198));
        a.tick(651);
        assert!(same(vol.get(), 0.7 * (1. + 0.198) / 2.));
        drop(a);
        assert_eq!(vol.get(), 0.7);
        assert!(!path.exists());
    }
    #[test]
    fn manual_change_wins() {
        let path = path("manual");
        let vol = Cell::new(0.6);
        let d = duck_for("awp", &GunSound::default(), false);
        let mut a = Active::begin(&path, Fake(&vol, &path), &d, 0).unwrap();
        a.tick(0);
        vol.set(0.45);
        assert!(a.tick(80).is_none());
        drop(a);
        assert_eq!(vol.get(), 0.45);
        assert!(!path.exists());
    }
    #[test]
    fn crash_recovery_and_bad_journal() {
        let p = path("crash");
        fs::write(&p, b"{").unwrap();
        recover_ducking(&p);
        assert!(Record::load(&p, "fake").is_none());
        let vol = Cell::new(0.9);
        let d = duck_for("glock", &GunSound::default(), false);
        let mut corrupt = Active::begin(&p, Fake(&vol, &p), &d, 0).unwrap();
        assert!(corrupt.tick(0).is_none());
        drop(corrupt);
        assert_eq!(vol.get(), 0.9);
        fs::remove_file(&p).unwrap();
        let mut a = Active::begin(&p, Fake(&vol, &p), &d, 0).unwrap();
        a.tick(0);
        a.noted = None;
        drop(a);
        assert!(vol.get() < 0.1);
        let r = Record::load(&p, "fake").unwrap();
        r.recover(&p, &Fake(&vol, &p));
        assert_eq!(vol.get(), 0.9);
        assert!(!p.exists());
        r.save(&p).unwrap();
        // 比我们压到的最低还低，是用户自己调的
        vol.set(0.02);
        Record::load(&p, "fake")
            .unwrap()
            .recover(&p, &Fake(&vol, &p));
        assert_eq!(vol.get(), 0.02);
        assert!(!p.exists());
    }
    #[test]
    fn unrelated_journal_survives_release() {
        let p = path("devices");
        Record {
            session: "offline".into(),
            original: 1.,
            low: 0.2,
        }
        .save(&p)
        .unwrap();
        let vol = Cell::new(0.8);
        let mut d = duck_for("ak47", &GunSound::default(), true);
        d.attack_ms = 20;
        let mut a = Active::begin(&p, Fake(&vol, &p), &d, 0).unwrap();
        assert_eq!(a.tick(0), Some(5));
        a.tick(10);
        assert!(same(vol.get(), 0.8 * (1. + d.to) / 2.));
        a.tick(20);
        assert!(same(vol.get(), 0.8 * d.to));
        assert!(a
            .tick(20 + d.hold_ms as u64 + d.release_ms as u64)
            .is_none());
        drop(a);
        assert_eq!(vol.get(), 0.8);
        assert!(Record::load(&p, "fake").is_none());
        assert!(Record::load(&p, "offline").is_some());
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn failed_journal_never_ducks() {
        let p = path("missing").join("journal");
        let vol = Cell::new(0.8);
        let d = duck_for("glock", &GunSound::default(), false);
        let mut a = Active::begin(&p, Fake(&vol, &p), &d, 0).unwrap();
        assert!(a.tick(0).is_none());
        assert_eq!(vol.get(), 0.8);
    }
}
