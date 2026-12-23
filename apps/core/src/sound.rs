use crate::brain::Sound;
use audio::{Audio, Clip, Clips, Ducker, Group, Play};
use model::{Cue, SoundKind as K};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

fn route(cue: Option<Cue>) -> (Group, u8) {
    use Cue::*;
    match cue {
        Some(BombPlanted | BombExploded | BombDefused) => (Group::Bomb, 0),
        Some(LowHealth) => (Group::LowHealth, 0),
        Some(Assist) => (Group::Assist, 0),
        Some(RoundStart) => (Group::Round, 55),
        Some(RoundAction) => (Group::Round, 60),
        Some(RoundWin | RoundLose) => (Group::Round, 88),
        Some(Mvp) => (Group::Round, 90),
        Some(MatchEnd) => (Group::Round, 92),
        Some(MatchStart | Halftime) => (Group::Round, 70),
        None => (Group::Preview, 0),
    }
}
fn decode(clips: &Clips, s: &Sound) -> Option<Arc<Clip>> {
    s.path
        .iter()
        .chain(&s.fallback)
        .find_map(|path| clips.get(path).ok())
}

const LIMIT: usize = 128 * 1024 * 1024;
pub struct Request {
    pub sound: Sound,
    at: Instant,
    group: Group,
    generation: u64,
}
impl Request {
    fn fresh(&self, now: Instant, generation: u64) -> bool {
        self.generation == generation && now.duration_since(self.at) <= Duration::from_millis(150)
    }
}
#[derive(Default)]
struct Jobs {
    clips: Arc<Clips>,
    demand: std::collections::VecDeque<Request>,
    priority: std::vec::IntoIter<PathBuf>,
    preload: std::vec::IntoIter<PathBuf>,
}
enum Job {
    Play(Request),
    Load(PathBuf, bool),
}
impl Jobs {
    fn next(&mut self) -> Option<Job> {
        self.demand
            .pop_front()
            .map(Job::Play)
            .or_else(|| self.priority.next().map(|p| Job::Load(p, true)))
            .or_else(|| self.preload.next().map(|p| Job::Load(p, false)))
    }
}
pub struct Output {
    device: Option<Audio>,
    ducker: Option<Ducker>,
    pending: Arc<Mutex<Jobs>>,
    wake: mpsc::SyncSender<()>,
    clips: Arc<Clips>,
    preview_voice: bool,
    preview: bool,
    generation: [u64; audio::INTERRUPTS.len()],
    warm: bool,
    tracking: bool,
    held: Option<String>,
}
impl Output {
    pub fn start(dir: &Path, silent: bool, bus: crate::Bus) -> Self {
        let journal = dir.join("duck.json");
        if !silent {
            audio::recover_ducking(&journal)
        }
        let pending = Arc::new(Mutex::new(Jobs::default()));
        let (wake, rx) = mpsc::sync_channel(1);
        let clips = Arc::new(Clips::new(LIMIT));
        pending.lock().unwrap().clips = clips.clone();
        let (requests, tx) = (pending.clone(), bus.clone());
        thread::spawn(move || {
            while rx.recv().is_ok() {
                loop {
                    let (job, cache) = {
                        let mut q = requests.lock().unwrap();
                        (q.next(), q.clips.clone())
                    };
                    match job {
                        None => break,
                        Some(Job::Load(path, false)) => cache.fill(&path),
                        Some(Job::Load(path, true)) => {
                            let _ = cache.get(&path);
                        }
                        Some(Job::Play(r)) => {
                            if let Some(clip) = decode(&cache, &r.sound) {
                                // 消息排队时不把已淘汰的 PCM 留在预算外。
                                let _ = tx.try_send(crate::Msg::Loaded(r, Arc::downgrade(&clip)));
                            }
                        }
                    }
                }
            }
        });
        Self {
            device: (!silent).then(Audio::start),
            ducker: (!silent).then(|| {
                Ducker::with_notify(journal, move || {
                    let _ = bus.try_send(crate::Msg::AudioChanged);
                })
            }),
            pending,
            wake,
            clips,
            preview_voice: false,
            preview: false,
            generation: [0; audio::INTERRUPTS.len()],
            warm: false,
            tracking: false,
            held: None,
        }
    }
    pub fn refresh(&mut self, brain: &crate::Brain) {
        self.clips = Arc::new(Clips::new(LIMIT));
        {
            let mut jobs = self.pending.lock().unwrap();
            jobs.clips = self.clips.clone();
            jobs.demand.clear();
        }
        self.preload(brain);
    }
    pub fn preload(&self, brain: &crate::Brain) {
        let paths = brain.paths();
        let first = self
            .held
            .as_deref()
            .map(|w| brain.held_paths(w))
            .unwrap_or_default();
        let mut jobs = self.pending.lock().unwrap();
        jobs.priority = first.into_iter();
        jobs.preload = paths.into_iter();
        let _ = self.wake.try_send(());
    }
    pub fn follow(&mut self, brain: &crate::Brain, st: &model::GameState, running: bool) {
        let weapon = st.weapon.as_deref().filter(|w| {
            st.alive
                && st.connected
                && !st.spectating
                && model::Weapon::by_id(w).is_some_and(model::Weapon::is_gun)
        });
        if self.held.as_deref() != weapon {
            self.held = weapon.map(str::to_owned);
            let paths = weapon.map(|w| brain.held_paths(w)).unwrap_or_default();
            self.pending.lock().unwrap().priority = paths.into_iter();
            let _ = self.wake.try_send(());
        }
        let enabled = brain.s.gun_sound.on && brain.s.gun_sound.duck;
        let tracking = running && enabled;
        if self.tracking && !tracking {
            if let Some(d) = &self.ducker {
                d.reset_failures()
            }
        }
        self.tracking = tracking;
        let warm = weapon.is_some() && enabled;
        if self.warm != warm {
            self.warm = warm;
            if let Some(d) = &self.ducker {
                d.prepare(warm)
            }
        }
    }
    pub fn duck_failed(&self) -> bool {
        self.tracking && self.ducker.as_ref().is_some_and(Ducker::failed)
    }
    pub fn name(&self) -> Option<String> {
        self.device.as_ref().and_then(|a| a.status().device)
    }
    pub fn normalize(&self, on: bool) {
        if let Some(a) = &self.device {
            a.set_normalize(on)
        }
    }
    pub fn stop(&mut self, g: Group) {
        self.generation[g as usize] += 1;
        if let Some(a) = &self.device {
            a.stop(g, if g == Group::Reload { 60 } else { 8 })
        }
    }
    pub fn stop_preview(&mut self) {
        if std::mem::take(&mut self.preview) {
            self.stop(Group::Preview);
        }
        if self.preview_voice {
            self.stop(Group::Voice);
            self.preview_voice = false;
        }
    }
    pub fn duck(&self, duck: audio::Duck) {
        if let Some(d) = &self.ducker {
            d.shots(duck, 0)
        }
    }
    pub fn clear(&mut self) {
        self.preview = false;
        self.preview_voice = false;
        for g in &mut self.generation {
            *g += 1
        }
        self.pending.lock().unwrap().demand.clear();
        if let Some(a) = &self.device {
            a.stop_all()
        }
        if let Some(d) = &self.ducker {
            d.release_now()
        }
    }
    /// 试放一个文件，不管它属于哪个功能
    pub fn file(&mut self, path: &Path, gain: f32) -> Result<(), &'static str> {
        let clip = self.clips.get(path).map_err(|_| "decode_failed")?;
        self.play_file(clip, gain)
    }
    pub fn begin_file(&mut self) -> u64 {
        self.stop_preview();
        self.preview = true;
        self.generation[Group::Preview as usize]
    }
    pub fn finish_file(&mut self, id: u64, clip: Option<Arc<Clip>>) -> Result<(), &'static str> {
        if id != self.generation[Group::Preview as usize] {
            return Ok(());
        }
        self.preview = false;
        self.play_file(clip.ok_or("decode_failed")?, 1.)
    }
    fn play_file(&mut self, clip: Arc<Clip>, gain: f32) -> Result<(), &'static str> {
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
                priority: 0,
            });
        }
        self.preview = true;
        Ok(())
    }
    /// 回来的是放的哪一段，转给队友听时要用
    pub fn play(&mut self, s: Sound, preview: bool) -> Result<Arc<Clip>, &'static str> {
        let switch = !preview && s.kind == K::Switch;
        let voice = s.kind == K::Voice;
        let result = self.try_play(s, preview);
        if result.is_ok() && preview && !voice {
            self.preview = true;
        }
        if switch && result.is_err() {
            // 补载成功后还要播这次切枪，不能把这次的请求也取消。
            if let Some(a) = &self.device {
                a.stop(Group::Switch, 8);
                a.stop(Group::Gun, 8);
                a.stop(Group::Reload, 8)
            }
        }
        result
    }
    fn try_play(&mut self, s: Sound, preview: bool) -> Result<Arc<Clip>, &'static str> {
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
            K::Cue => route(s.cue).0,
            K::Grenade => Group::Grenade,
            K::Flash => Group::Flash,
        };
        if group != Group::Gun {
            self.generation[group as usize] += 1;
        }
        for g in audio::INTERRUPTS[group as usize] {
            self.generation[*g as usize] += 1;
        }
        let clip = match &s.path {
            None => tone(),
            Some(_) if preview => decode(&self.clips, &s).ok_or("decode_failed")?,
            Some(p) => match self.clips.cached(p) {
                Some(c) => c,
                None => {
                    let mut jobs = self.pending.lock().unwrap();
                    if jobs.demand.len() >= 32 {
                        jobs.demand.pop_front();
                    }
                    jobs.demand.push_back(Request {
                        sound: s,
                        at: Instant::now(),
                        group,
                        generation: self.generation[group as usize],
                    });
                    let _ = self.wake.try_send(());
                    return Err("pending");
                }
            },
        };
        self.submit(s, group, clip)
    }
    pub fn loaded(
        &self,
        r: Request,
        clip: std::sync::Weak<Clip>,
        now: Instant,
    ) -> Option<Arc<Clip>> {
        if !r.fresh(now, self.generation[r.group as usize]) {
            return None;
        }
        self.submit(r.sound, r.group, clip.upgrade()?).ok()
    }
    fn submit(&self, s: Sound, group: Group, clip: Arc<Clip>) -> Result<Arc<Clip>, &'static str> {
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
                priority: route(s.cue).1,
            });
            if let (Some(d), Some(duck)) = (&self.ducker, s.duck) {
                d.shots(duck, if self.tracking { s.repeat.count } else { 0 })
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

#[cfg(test)]
mod tests {
    use super::*;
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
    fn missing_loads_off_thread_and_expired_or_cancelled_stays_silent() {
        let path = std::env::temp_dir().join(format!("load-{}.wav", std::process::id()));
        let mut f = std::fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut f, &wav()).unwrap();
        drop(f);
        let (tx, rx) = mpsc::sync_channel(4);
        let mut out = Output::start(path.parent().unwrap(), true, tx);
        let sound = || Sound {
            kind: K::Switch,
            cue: None,
            fallback: vec![],
            style: String::new(),
            path: Some(path.clone()),
            gain: 1.,
            repeat: Default::default(),
            duck: None,
        };
        assert!(matches!(out.play(sound(), false), Err("pending")));
        let crate::Msg::Loaded(r, clip) = rx.recv_timeout(Duration::from_secs(3)).unwrap() else {
            panic!()
        };
        let now = r.at;
        assert!(out
            .loaded(r, clip.clone(), now + Duration::from_millis(150))
            .is_some());
        assert_eq!(path.parent(), Some(std::env::temp_dir().as_path()));
        std::fs::remove_file(&path).unwrap();
        assert!(out.play(sound(), false).is_ok());
        let r = || Request {
            sound: sound(),
            at: now,
            group: Group::Switch,
            generation: out.generation[Group::Switch as usize],
        };
        assert!(out
            .loaded(r(), clip.clone(), now + Duration::from_millis(151))
            .is_none());
        let cancelled = r();
        out.stop(Group::Switch);
        assert!(out.loaded(cancelled, clip, now).is_none());
    }

    #[test]
    fn corrupt_selected_sound_falls_through() {
        let base = std::env::temp_dir();
        let dir = base.join(format!("fallback-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let bad = dir.join("bad.wav");
        let good = dir.join("good.wav");
        std::fs::write(&bad, b"RIFF").unwrap();
        std::fs::write(&good, wav()).unwrap();
        let clips = Clips::default();
        for kind in [K::Kill, K::Voice] {
            let s = Sound {
                kind,
                style: String::new(),
                path: Some(bad.clone()),
                fallback: vec![bad.clone(), good.clone()],
                cue: None,
                gain: 1.,
                repeat: Default::default(),
                duck: None,
            };
            assert_eq!(decode(&clips, &s).unwrap().pcm().len(), 4800);
        }
        assert_eq!(dir.parent(), Some(base.as_path()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn round_priority_and_separate_cue_routes() {
        use Cue::*;
        for (cue, priority) in [
            (RoundStart, 55),
            (RoundAction, 60),
            (MatchStart, 70),
            (Halftime, 70),
            (RoundWin, 88),
            (RoundLose, 88),
            (Mvp, 90),
            (MatchEnd, 92),
        ] {
            assert_eq!(route(Some(cue)), (Group::Round, priority));
        }
        for bomb in [BombPlanted, BombDefused, BombExploded] {
            assert_eq!(route(Some(bomb)).0, Group::Bomb);
        }
        assert_eq!(route(Some(LowHealth)).0, Group::LowHealth);
        assert_eq!(route(Some(Assist)).0, Group::Assist);
    }
}

#[test]
fn idle_stop_and_cancelled_file() {
    let (tx, _rx) = mpsc::sync_channel(1);
    let mut out = Output::start(Path::new("."), true, tx);
    let first = out.generation;
    out.stop_preview();
    assert_eq!(out.generation, first);
    let id = out.begin_file();
    out.stop_preview();
    let stopped = out.generation;
    assert_ne!(stopped, first);
    out.finish_file(id, Some(Clip::silence(48000, 1))).unwrap();
    out.stop_preview();
    assert_eq!(out.generation, stopped);
}
