mod decode;
mod output;
mod state;
pub use decode::songs;
use decode::Track;
use model::{Life, Music, MusicAct, NowPlaying};
use output::{Shared, Sound, Source};
use state::State;
use std::{
    fs, io,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Url,
    Open,
    Format,
    Decode,
}
#[derive(Debug)]
pub enum Report {
    Now(Option<NowPlaying>),
    Failed { title: String, why: Why },
}

enum Command {
    Configure(Music),
    Act(MusicAct),
    Life(Life),
}
pub struct Player {
    tx: Option<SyncSender<Command>>,
    worker: Option<JoinHandle<()>>,
    bus: Shared,
}
impl Player {
    pub fn start(dir: &Path, on: impl Fn(Report) + Send + 'static) -> io::Result<Self> {
        Self::with_output(dir, on, |src| {
            let stream = audio::Stream::start(None, 120, src)?;
            Ok(move || stream.wake())
        })
    }
    fn with_output<W: Fn() + Send + 'static>(
        dir: &Path,
        on: impl Fn(Report) + Send + 'static,
        open: impl FnOnce(Source) -> io::Result<W>,
    ) -> io::Result<Self> {
        let file = dir.join("music-state.json");
        let (tx, rx) = mpsc::sync_channel(32);
        let (init, ready) = mpsc::sync_channel(1);
        let bus = Shared::default();
        let shared = bus.clone();
        let worker = thread::Builder::new().spawn(move || {
            if let Ok(wake) = ready.recv() {
                Worker::new(shared, file, on).run(rx, wake);
            }
        })?;
        let wake = open(Source(bus.clone(), worker.thread().clone()))?;
        init.send(wake).map_err(|_| io::ErrorKind::BrokenPipe)?;
        Ok(Self {
            tx: Some(tx),
            worker: Some(worker),
            bus,
        })
    }
    fn send(&self, c: Command) {
        if self.tx.as_ref().unwrap().send(c).is_ok() {
            self.worker.as_ref().unwrap().thread().unpark();
        }
    }
    pub fn configure(&self, m: &Music) {
        self.send(Command::Configure(m.clone()));
    }
    pub fn act(&self, act: MusicAct) {
        self.send(Command::Act(act));
    }
    pub fn life(&self, life: Life) {
        self.send(Command::Life(life));
    }
    pub fn now(&self) -> Option<NowPlaying> {
        self.bus.lock().unwrap().snapshot()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            if worker.thread().id() != thread::current().id() {
                let _ = worker.join();
            }
        }
    }
}

fn resolve(path: &str) -> Result<PathBuf, Why> {
    if ["http://", "https://"].iter().any(|s| {
        path.get(..s.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(s))
    }) {
        return Err(Why::Url);
    }
    Ok(path.into())
}

struct Worker<F> {
    state: State,
    bus: Shared,
    file: PathBuf,
    on: F,
    track: Option<Track>,
    pending_save: bool,
    wake_needed: bool,
}
impl<F: Fn(Report)> Worker<F> {
    fn new(bus: Shared, file: PathBuf, on: F) -> Self {
        let saved = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        Self {
            state: State::new(saved, seed),
            bus,
            file,
            on,
            track: None,
            pending_save: false,
            wake_needed: false,
        }
    }
    fn save(&self) {
        let Some(song) = self.state.song() else {
            if self.state.revision == 0 {
                return;
            }
            return self.write(b"null");
        };
        let snapshot = self.bus.lock().unwrap().snapshot();
        if let Some(now) = snapshot {
            let bytes = serde_json::to_vec(&(&song.path, now.at_ms)).unwrap();
            self.write(&bytes);
        }
    }
    fn write(&self, data: &[u8]) {
        let temp = self.file.with_extension("json.tmp");
        let _ = fs::create_dir_all(self.file.parent().unwrap())
            .and_then(|_| fs::write(&temp, data))
            .and_then(|_| fs::rename(temp, &self.file));
    }
    fn run(&mut self, rx: Receiver<Command>, wake: impl Fn()) {
        loop {
            match rx.try_recv() {
                Ok(cmd) => {
                    if self.pending_save {
                        self.save();
                        self.pending_save = false;
                    }
                    self.change(Some(cmd), None);
                }
                Err(TryRecvError::Disconnected) => {
                    self.save();
                    break;
                }
                Err(TryRecvError::Empty) => {
                    if self.pending_save && self.bus.lock().unwrap().sound.stopped() {
                        self.save();
                        self.pending_save = false;
                    }
                    match self.pump() {
                        Ok(true) => {}
                        Err(why) => {
                            self.change(None, why);
                        }
                        Ok(false) => thread::park(),
                    }
                }
            }
            if self.wake_needed {
                wake();
                self.wake_needed = false;
            }
        }
    }
    fn change(&mut self, cmd: Option<Command>, failure: Option<Why>) {
        let s = &mut self.state;
        let (rev, playing, volume, index) = (s.revision, s.playing, s.volume(), s.index);
        let linked = matches!(cmd, Some(Command::Life(_) | Command::Configure(_)));
        match cmd {
            Some(Command::Configure(m)) => s.configure(m),
            Some(Command::Act(act)) => s.act(act),
            Some(Command::Life(l)) => s.life(l),
            None => {
                if let Some(why) = failure {
                    (self.on)(Report::Failed {
                        title: s.song().unwrap().title.clone(),
                        why,
                    });
                }
                s.end(failure.is_some());
            }
        }
        if rev != s.revision {
            self.track = None;
            self.bus.lock().unwrap().replace(Sound::default());
        }
        while s.playing && self.track.is_none() {
            let song = s.song().unwrap();
            match resolve(&song.path)
                .and_then(|p| catch_unwind(|| Track::open(&p, s.ms)).unwrap_or(Err(Why::Decode)))
            {
                Ok(t) => {
                    s.ms = t.start;
                    let mut sound = Sound::new(t.rate);
                    sound.paused = true;
                    self.bus.lock().unwrap().replace(sound);
                    self.track = Some(t);
                }
                Err(why) => {
                    (self.on)(Report::Failed {
                        title: song.title.clone(),
                        why,
                    });
                    s.end(true);
                }
            }
        }
        let notify = rev != s.revision || playing != s.playing || index != s.index;
        let mut bus = self.bus.lock().unwrap();
        if notify || volume != s.volume() {
            let ms = s.fade_ms(linked, playing, volume);
            bus.sound.ramp(s.playing, s.volume(), ms);
            if s.playing && bus.sound.ready {
                self.wake_needed = true;
            }
        }
        if notify {
            bus.now = s.song().map(|song| NowPlaying {
                title: song.title.clone(),
                artist: song.artist.clone(),
                index: s.index.unwrap() as u32,
                playing: s.playing,
                at_ms: s.ms,
                total_ms: self
                    .track
                    .as_ref()
                    .map(|t| t.total)
                    .filter(|&n| n > 0)
                    .unwrap_or_else(|| song.seconds.saturating_mul(1000)),
            });
            let now = bus.snapshot();
            drop(bus);
            self.pending_save = !s.playing;
            (self.on)(Report::Now(now));
        }
    }
    // 一次只交接一包，长文件预读期间也能响应切歌。
    fn pump(&mut self) -> Result<bool, Option<Why>> {
        let Some(t) = self.track.as_mut() else {
            return Ok(false);
        };
        let mut bus = self.bus.lock().unwrap();
        let s = &mut bus.sound;
        if s.stopped() {
            return Ok(false);
        }
        if s.eof {
            if s.pcm.is_empty() {
                if !self.state.playing {
                    s.gain = 0.;
                    return Ok(self.pending_save);
                }
                return Err(None);
            }
            return Ok(false);
        }
        if s.pcm.len() >= s.rate as usize * 2 / 5 {
            return Ok(false);
        }
        if t.frames.is_empty() {
            drop(bus);
            if !catch_unwind(AssertUnwindSafe(|| t.read()))
                .unwrap_or(Err(Why::Decode))
                .map_err(Some)?
            {
                let mut bus = self.bus.lock().unwrap();
                bus.sound.eof = true;
                if !bus.sound.ready {
                    bus.sound.ready = true;
                    self.wake_needed = true;
                }
            }
            return Ok(true);
        }
        let count = t.frames.len().min(s.pcm.capacity() - s.pcm.len());
        s.pcm.extend(t.frames.drain(..count));
        if !s.ready && s.pcm.len() >= s.rate as usize / 4 {
            s.ready = true;
            self.wake_needed = true;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
