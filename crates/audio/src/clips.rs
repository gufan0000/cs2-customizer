use crate::Clip;
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

struct Entry {
    clip: Arc<Clip>,
    used: u64,
    bytes: usize,
}
#[derive(Default)]
struct Cache {
    bad: HashMap<PathBuf, (u64, std::time::SystemTime)>,
    entries: HashMap<PathBuf, Entry>,
    clock: u64,
    bytes: usize,
}
impl Cache {
    fn hit(&mut self, path: &Path) -> Option<Arc<Clip>> {
        let e = self.entries.get_mut(path)?;
        self.clock += 1;
        e.used = self.clock;
        Some(e.clip.clone())
    }
    fn insert(&mut self, path: &Path, clip: Arc<Clip>, limit: usize, evict: bool) -> Arc<Clip> {
        if let Some(hit) = self.hit(path) {
            return hit;
        }
        let bytes = std::mem::size_of_val(&*clip.frames)
            + std::mem::size_of::<Entry>()
            + std::mem::size_of::<Clip>()
            + path.as_os_str().len()
            + 64;
        if bytes > limit || (!evict && self.bytes > limit - bytes) {
            return clip;
        }
        while self.bytes > limit - bytes {
            let key = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.used)
                .unwrap()
                .0
                .clone();
            self.bytes -= self.entries.remove(&key).unwrap().bytes;
        }
        self.clock += 1;
        self.bytes += bytes;
        self.entries.insert(
            path.to_owned(),
            Entry {
                clip: clip.clone(),
                used: self.clock,
                bytes,
            },
        );
        clip
    }
}

pub struct Clips {
    cache: Mutex<Cache>,
    limit: usize,
}
impl Default for Clips {
    fn default() -> Self {
        Self::new(64 * 1024 * 1024)
    }
}
impl Clips {
    pub fn new(limit_bytes: usize) -> Self {
        Self {
            cache: Mutex::default(),
            limit: limit_bytes,
        }
    }
    /// 同步预热，调用方可在素材加载线程执行。
    pub fn preload(&self, paths: Vec<PathBuf>) {
        for path in paths {
            let _ = self.get(&path);
        }
    }
    /// 事件线程只查现成的，缓存正忙也交给后台处理。
    pub fn cached(&self, path: &Path) -> Option<Arc<Clip>> {
        self.cache.try_lock().ok()?.hit(path)
    }
    pub fn fill(&self, path: &Path) {
        if self.cache.lock().unwrap().entries.contains_key(path) {
            return;
        }
        let _ = self.load(path, false);
    }
    pub fn get(&self, path: &Path) -> io::Result<Arc<Clip>> {
        self.load(path, true)
    }
    fn load(&self, path: &Path, evict: bool) -> io::Result<Arc<Clip>> {
        if let Some(v) = self.cache.lock().unwrap().hit(path) {
            return Ok(v);
        }
        // 文件被换掉后允许重试。失败记录只在加载线程查询。
        let stamp = std::fs::metadata(path)
            .ok()
            .and_then(|m| Some((m.len(), m.modified().ok()?)));
        if let Some(key) = stamp {
            if self.cache.lock().unwrap().bad.get(path) == Some(&key) {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        let (frames, rate) = crate::decode::read(path).inspect_err(|e| {
            if e.kind() == io::ErrorKind::InvalidData {
                if let Some(key) = stamp {
                    let mut cache = self.cache.lock().unwrap();
                    if cache.bad.len() >= 4096 {
                        cache.bad.clear();
                    }
                    cache.bad.insert(path.into(), key);
                }
            }
        })?;
        let gain = normalize(&frames, rate);
        let clip = Arc::new(Clip {
            frames: frames.into_boxed_slice(),
            rate,
            gain,
        });
        Ok(self
            .cache
            .lock()
            .unwrap()
            .insert(path, clip, self.limit, evict))
    }
}

// 对 20ms 窗做绝对门限和相对门限，避免长静音和混响尾巴拉低全段 RMS。
fn normalize(frames: &[[f32; 2]], rate: u32) -> f32 {
    let width = (rate as usize / 50).max(1);
    let energy = frames.chunks(width).map(|w| {
        let sum = w.iter().flatten().map(|x| x * x).sum::<f32>();
        (sum, w.len() as f32 * 2.)
    });
    let mean = |gate: f32| {
        let (sum, n) = energy
            .clone()
            .filter(|(e, n)| *e > gate * n)
            .fold((0., 0.), |(a, b), (e, n)| (a + e, b + n));
        sum / n.max(1.)
    };
    let rms = mean((mean(1e-7) * 0.1).max(1e-7)).sqrt();
    if rms == 0. {
        return 1.;
    }
    let peak = frames.iter().flatten().fold(0f32, |a, x| a.max(x.abs()));
    (0.2 / rms).clamp(0.1, 8.).min(0.99 / peak)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preload_skips_then_demand_evicts_least_recent() {
        let mut c = Cache::default();
        let [a, b, d, e] = ["a", "b", "d", "e"].map(Path::new);
        for (p, n) in [(a, 100), (b, 180), (d, 100)] {
            c.insert(p, Clip::silence(48000, n), 2048, false);
        }
        assert!(c.hit(b).is_none() && c.hit(d).is_some() && c.hit(a).is_some());
        c.insert(e, Clip::silence(48000, 100), 2048, true);
        assert!(c.hit(d).is_none() && c.hit(a).is_some() && c.hit(e).is_some() && c.bytes <= 2048);
    }
    #[test]
    fn lru_and_oversize() {
        let mut c = Cache::default();
        let clip = Clip::silence(48000, 100);
        let [a, b, d] = ["a", "b", "d"].map(Path::new);
        c.insert(a, clip.clone(), 2048, true);
        c.insert(b, clip.clone(), 2048, true);
        assert!(c.hit(a).is_some());
        c.insert(d, clip, 2048, true);
        assert!(c.bytes <= 2048 && c.hit(b).is_none() && c.hit(a).is_some() && c.hit(d).is_some());
        c.insert(b, Clip::silence(48000, 1000), 2048, true);
        assert!(c.hit(b).is_none() && c.bytes <= 2048)
    }
    #[test]
    fn silence_does_not_raise_gain() {
        let mut x = vec![[0.1; 2]; 960];
        let g = normalize(&x, 48000);
        x.resize(48000, [0.; 2]);
        assert!((g - 2.).abs() < 0.001);
        assert_eq!(g, normalize(&x, 48000));
    }

    #[test]
    fn remembers_corrupt_files_until_changed() {
        let base = std::env::temp_dir();
        let path = base.join(format!("bad-clip-{}.wav", std::process::id()));
        let mut f = std::fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut f, b"RIFF").unwrap();
        drop(f);
        let clips = Clips::default();
        assert!(clips.get(&path).is_err());
        assert!(clips.cache.lock().unwrap().bad.contains_key(&path));
        std::fs::write(&path, include_bytes!("../tests/fixtures/tone.mp3")).unwrap();
        assert!(clips.get(&path).is_ok());
        assert_eq!(path.parent(), Some(base.as_path()));
        std::fs::remove_file(path).unwrap();
    }
}
