use crate::brain::Sound;
use audio::{Audio, Clip, Clips, Ducker, Group, Play};
use model::SoundKind as K;
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, RwLock},
    thread,
};

type Bank = HashMap<PathBuf, Arc<Clip>>;
pub struct Output {
    device: Option<Audio>,
    ducker: Option<Ducker>,
    bank: Arc<RwLock<Bank>>,
    pending: Arc<Mutex<Option<Vec<PathBuf>>>>,
    wake: mpsc::SyncSender<()>,
    clips: Arc<Clips>,
    preview_voice: bool,
}
impl Output {
    pub fn start(dir: &Path, silent: bool) -> Self {
        let journal = dir.join("duck.json");
        if !silent {
            audio::recover_ducking(&journal)
        }
        let bank = Arc::new(RwLock::new(Bank::new()));
        let pending = Arc::new(Mutex::new(None::<Vec<PathBuf>>));
        let (wake, rx) = mpsc::sync_channel(1);
        let clips = Arc::new(Clips::default());
        let (cache, requests, loaded) = (clips.clone(), pending.clone(), bank.clone());
        thread::spawn(move || {
            while rx.recv().is_ok() {
                let Some(paths) = requests.lock().unwrap().take() else {
                    continue;
                };
                let mut next = Bank::new();
                let mut bytes = 0;
                for path in paths {
                    if requests.lock().unwrap().is_some() {
                        break;
                    }
                    cache.preload(vec![path.clone()]);
                    if let Ok(clip) = cache.get(&path) {
                        bytes += clip.frames() * 8;
                        if bytes > 128 * 1024 * 1024 {
                            break;
                        }
                        next.insert(path, clip);
                    }
                }
                if requests.lock().unwrap().is_none() {
                    *loaded.write().unwrap() = next
                }
            }
        });
        Self {
            device: (!silent).then(Audio::start),
            ducker: (!silent).then(|| Ducker::start(journal)),
            bank,
            pending,
            wake,
            clips,
            preview_voice: false,
        }
    }
    pub fn preload(&self, paths: Vec<PathBuf>) {
        *self.pending.lock().unwrap() = Some(paths);
        let _ = self.wake.try_send(());
    }
    pub fn name(&self) -> Option<String> {
        self.device.as_ref().and_then(|a| a.status().device)
    }
    pub fn normalize(&self, on: bool) {
        if let Some(a) = &self.device {
            a.set_normalize(on)
        }
    }
    pub fn stop(&self, g: Group) {
        if let Some(a) = &self.device {
            a.stop(g, 8)
        }
    }
    pub fn stop_preview(&mut self) {
        self.stop(Group::Preview);
        if self.preview_voice {
            self.stop(Group::Voice);
            self.preview_voice = false;
        }
    }
    pub fn duck(&self, duck: audio::Duck) {
        if let Some(d) = &self.ducker {
            d.shot(duck)
        }
    }
    pub fn clear(&mut self) {
        if let Some(a) = &self.device {
            a.stop_all()
        }
        if let Some(d) = &self.ducker {
            d.release_now()
        }
    }
    /// 试放一个文件，不管它属于哪个功能
    pub fn file(&self, path: &Path, gain: f32) -> Result<(), &'static str> {
        let clip = self.clips.get(path).map_err(|_| "decode_failed")?;
        if let Some(a) = &self.device {
            if a.status().sample_rate == 0 {
                return Err("no_device");
            }
            a.play(Play {
                clip,
                group: Group::Preview,
                gain,
                delay_ms: 0,
                repeat: Default::default(),
                fade_in_ms: 0,
            });
        }
        Ok(())
    }
    /// 回来的是放的哪一段，转给队友听时要用
    pub fn play(&mut self, s: Sound, preview: bool) -> Result<Arc<Clip>, &'static str> {
        let clip = match s.path {
            None => Some(tone()),
            Some(ref p) if preview => self.clips.get(p).ok(),
            Some(ref p) => self.bank.read().unwrap().get(p).cloned(),
        }
        .ok_or(if preview {
            "decode_failed"
        } else {
            "not_loaded"
        })?;
        let group = match s.kind {
            K::Voice => {
                self.preview_voice = preview;
                Group::Voice
            }
            _ if preview => Group::Preview,
            K::Kill => Group::Kill,
            K::Gun => Group::Gun,
            K::Reload => Group::Reload,
            K::Switch => Group::Switch,
            K::Death => Group::Death,
            K::Cue | K::Grenade => Group::Cue,
            K::Flash => Group::Flash,
        };
        if let Some(a) = &self.device {
            // The friendly name can still be unavailable after endpoint recovery.
            if a.status().sample_rate == 0 {
                return Err("no_device");
            }
            a.play(Play {
                clip: clip.clone(),
                group,
                gain: s.gain,
                delay_ms: 0,
                repeat: s.repeat,
                fade_in_ms: 0,
            });
            if let Some(duck) = s.duck {
                self.duck(duck)
            }
        }
        Ok(clip)
    }
    pub fn clips(&self) -> Arc<Clips> {
        self.clips.clone()
    }
}
pub fn waves(clips: &Clips, paths: Vec<Option<PathBuf>>) -> Vec<Vec<u8>> {
    let mut memo = HashMap::new();
    paths
        .into_iter()
        .map(|p| {
            memo.entry(p)
                .or_insert_with_key(|p| {
                    p.as_deref()
                        .and_then(|p| peaks(clips, p).ok())
                        .unwrap_or_else(|| vec![0; 90])
                })
                .clone()
        })
        .collect()
}
fn peaks(clips: &Clips, p: &Path) -> io::Result<Vec<u8>> {
    let clip = clips.get(p)?;
    let pcm = clip.pcm();
    let mut bins = [0f32; 90];
    for (i, [l, r]) in pcm.iter().enumerate() {
        let b = &mut bins[i * 90 / pcm.len()];
        *b = b.max(l.abs()).max(r.abs());
    }
    let peak = bins.iter().copied().fold(f32::MIN_POSITIVE, f32::max);
    Ok(bins.map(|v| (v / peak * 255.).round() as u8).to_vec())
}
fn tone() -> Arc<Clip> {
    let n = 5760;
    let pi = std::f32::consts::PI;
    let wave = |i: usize| (pi * i as f32 * 1320. / 48000.).sin() * (pi * i as f32 / n as f32).sin();
    Clip::from_pcm(48000, (0..n).map(|i| [wave(i) * 0.5; 2]).collect())
}
