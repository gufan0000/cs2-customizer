use crate::brain::Sound;
use audio::{Audio, Clip, Clips, Ducker, Group, Mixer, Play};
use model::SoundKind as K;
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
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
    dir: PathBuf,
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
            dir: dir.to_owned(),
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
    pub fn clear(&mut self) {
        if let Some(a) = &self.device {
            a.stop_all()
        }
        if let Some(d) = &self.ducker {
            d.release_now()
        }
    }
    pub fn play(&mut self, s: Sound, preview: bool) -> Result<(), &'static str> {
        let clip = match s.path {
            None => tone(&self.dir, &self.clips).ok(),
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
                clip,
                group,
                gain: s.gain,
                delay_ms: 0,
                repeat: s.repeat,
                fade_in_ms: 0,
            });
            if let (Some(d), Some(duck)) = (&self.ducker, s.duck) {
                d.shot(duck)
            }
        }
        Ok(())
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
    let frames = clip.frames();
    let mut mixer = Mixer::new(clip.sample_rate());
    mixer.normalize = false;
    // Keep samples in the mixer's linear region.
    mixer.play(Play {
        clip,
        group: Group::Preview,
        gain: 0.01,
        delay_ms: 0,
        repeat: Default::default(),
        fade_in_ms: 0,
    });
    let mut bins = [0f32; 90];
    let mut buf = [0.; 2048];
    for i in (0..frames).step_by(1024) {
        mixer.render(&mut buf, 2);
        for (j, pair) in buf.as_chunks::<2>().0.iter().take(frames - i).enumerate() {
            let b = &mut bins[(i + j) * 90 / frames];
            *b = b.max(pair[0].abs()).max(pair[1].abs());
        }
    }
    let peak = bins.iter().copied().fold(0., f32::max);
    Ok(bins
        .map(|v| {
            if peak == 0. {
                0
            } else {
                (v / peak * 255.).round() as u8
            }
        })
        .to_vec())
}
// Clip has no public PCM constructor. Feed the decoder a short synthesized WAV.
fn tone(dir: &Path, clips: &Clips) -> io::Result<Arc<Clip>> {
    let path = dir.join(format!(".tone-{}.wav", std::process::id()));
    let mut f = fs::File::create_new(&path)?;
    let result = (|| {
        let n = 5760u32;
        let mut data = b"RIFF".to_vec();
        data.extend((36 + n * 2).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes());
        data.extend([1, 0, 1, 0]);
        data.extend(48000u32.to_le_bytes());
        data.extend(96000u32.to_le_bytes());
        data.extend([2, 0, 16, 0]);
        data.extend(b"data");
        data.extend((n * 2).to_le_bytes());
        for i in 0..n {
            let phase = std::f32::consts::PI * i as f32;
            let y = (phase * 1320. / 48000.).sin() * (phase / n as f32).sin();
            data.extend(((y * 16000.) as i16).to_le_bytes());
        }
        f.write_all(&data)?;
        drop(f);
        clips.get(&path)
    })();
    let _ = fs::remove_file(path);
    result
}
