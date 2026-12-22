mod device;
mod mix;
mod state;

use audio::{Clip, Clips};
use mix::{gain, Bus, Voice};
use model::{BoardStatus, Soundboard};
use state::State;
use std::{
    io,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Disabled,
    NoCable,
    Slot,
    Decode,
    Output,
    Microphone,
    Monitor,
    PttDown,
    PttUp,
}
#[derive(Debug)]
pub enum Report {
    Status(BoardStatus),
    Failed { slot: Option<usize>, why: Why },
}

const BUFFER_MS: u32 = 10;
trait Backend: Send + 'static {
    fn probe(&mut self, want: Option<&str>, bus: &Bus) -> Result<Option<Option<String>>, Why>;
    fn ready(&self) -> bool;
    fn wake(&self);
    fn monitor(&mut self, local: &Bus, voice: Voice) -> bool;
    fn close(&mut self, bus: &Bus);
}
type Ack = SyncSender<()>;
enum Command {
    Configure(Box<Soundboard>, Ack),
    Play(usize),
    Loaded(u64, usize, io::Result<Arc<Clip>>),
    Forward(Arc<Clip>, f32),
    Stop(Ack),
    Quit,
}
pub struct Board {
    tx: SyncSender<Command>,
    status: Arc<Mutex<BoardStatus>>,
    worker: Option<JoinHandle<()>>,
}
impl Board {
    pub fn start(
        ptt: impl Fn(bool) -> io::Result<()> + Send + 'static,
        on: impl Fn(Report) + Send + 'static,
    ) -> io::Result<Self> {
        Self::spawn(device::Devices::default(), ptt, on)
    }
    fn spawn(
        dev: impl Backend,
        ptt: impl Fn(bool) -> io::Result<()> + Send + 'static,
        on: impl Fn(Report) + Send + 'static,
    ) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(32);
        let status = Arc::new(Mutex::new(BoardStatus::default()));
        let shared = status.clone();
        let decoder = Decoder::start(tx.clone())?;
        let worker = thread::Builder::new().spawn(move || {
            let mut run = Worker {
                key: Key {
                    ptt: Box::new(ptt),
                    state: State::default(),
                },
                dev,
                on: Box::new(on),
                status: shared,
                decoder,
                bus: Bus::default(),
                local: Bus::default(),
                s: Soundboard::default(),
                current: BoardStatus::default(),
                probe_at: 0,
                blocks: 0,
            };
            run.run(rx);
        })?;
        Ok(Self {
            tx,
            status,
            worker: Some(worker),
        })
    }
    fn sync(&self, f: impl FnOnce(Ack) -> Command) {
        let (ack, done) = mpsc::sync_channel(1);
        if self.tx.send(f(ack)).is_ok() {
            let _ = done.recv();
        }
    }
    /// 上层在返回后才能换掉按键回调所用的键名。
    pub fn configure(&self, s: &Soundboard) {
        self.sync(|ack| Command::Configure(Box::new(s.clone()), ack))
    }
    pub fn play(&self, slot: usize) {
        let _ = self.tx.try_send(Command::Play(slot));
    }
    pub fn forward(&self, clip: Arc<Clip>, gain: f32) {
        let _ = self.tx.try_send(Command::Forward(clip, gain));
    }
    pub fn stop(&self) {
        self.sync(Command::Stop)
    }
    pub fn status(&self) -> BoardStatus {
        self.status.lock().unwrap().clone()
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Quit);
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

// 只留最后一次点播，慢文件不能阻塞紧急松键。
struct Decoder {
    generation: u64,
    pending: Arc<Mutex<Option<(u64, usize, String)>>>,
    wake: SyncSender<()>,
}
impl Decoder {
    fn start(tx: SyncSender<Command>) -> io::Result<Self> {
        let (wake, rx) = mpsc::sync_channel(1);
        let d = Self {
            generation: 0,
            pending: Arc::default(),
            wake,
        };
        let pending = d.pending.clone();
        thread::Builder::new().spawn(move || {
            let clips = Clips::default();
            while rx.recv().is_ok() {
                let job = pending.lock().unwrap().take();
                if let Some((id, i, path)) = job {
                    let clip = catch_unwind(AssertUnwindSafe(|| clips.get(path.as_ref())))
                        .unwrap_or_else(|_| Err(io::ErrorKind::InvalidData.into()));
                    if tx.send(Command::Loaded(id, i, clip)).is_err() {
                        break;
                    }
                }
            }
        })?;
        Ok(d)
    }
    fn cancel(&mut self) {
        self.generation += 1;
        *self.pending.lock().unwrap() = None;
    }
    fn load(&mut self, i: usize, path: String) {
        self.generation += 1;
        *self.pending.lock().unwrap() = Some((self.generation, i, path));
        let _ = self.wake.try_send(());
    }
}

struct Key {
    ptt: Box<dyn Fn(bool) -> io::Result<()> + Send>,
    state: State,
}
impl Key {
    fn down(&mut self) -> bool {
        // 回调可能在已经注入按键之后 panic，展开时仍要补松。
        self.state.held = true;
        self.state.held = (self.ptt)(true).is_ok();
        self.state.held
    }
    fn up(&mut self) -> bool {
        if self.state.held {
            for _ in 0..3 {
                if matches!(
                    catch_unwind(AssertUnwindSafe(|| (self.ptt)(false))),
                    Ok(Ok(()))
                ) {
                    self.state.held = false;
                    break;
                }
            }
        }
        !self.state.held
    }
}
impl Drop for Key {
    fn drop(&mut self) {
        self.up();
    }
}

struct Worker<D> {
    key: Key,
    dev: D,
    on: Box<dyn Fn(Report) + Send>,
    status: Arc<Mutex<BoardStatus>>,
    decoder: Decoder,
    bus: Bus,
    local: Bus,
    s: Soundboard,
    current: BoardStatus,
    probe_at: u64,
    blocks: u64,
}
impl<D: Backend> Worker<D> {
    fn publish(&mut self) {
        self.current.talking = self.key.state.talking;
        let mut status = self.status.lock().unwrap();
        if *status != self.current {
            *status = self.current.clone();
            drop(status);
            (self.on)(Report::Status(self.current.clone()));
        }
    }
    fn fail(&self, slot: Option<usize>, why: Why) {
        (self.on)(Report::Failed { slot, why })
    }
    fn release(&mut self) {
        self.key.state.stop();
        let ok = self.key.up();
        self.bus.lock().unwrap().held = !ok;
        if !ok {
            self.fail(None, Why::PttUp)
        }
    }
    fn stop(&mut self) {
        self.decoder.cancel();
        self.bus.lock().unwrap().clear();
        self.local.lock().unwrap().clear();
        self.release();
    }
    fn error(&mut self, slot: Option<usize>, why: Why) {
        self.stop();
        self.fail(slot, why);
    }
    fn probe(&mut self, now: u64) {
        self.probe_at = now + 2500;
        match self.dev.probe(self.s.microphone.as_deref(), &self.bus) {
            Ok(Some(mic)) => {
                self.current.cable = true;
                self.current.microphone = mic;
            }
            Ok(None) => {
                if self.current.cable {
                    self.error(None, Why::NoCable);
                    self.dev.close(&self.bus);
                }
                self.current = BoardStatus::default();
            }
            Err(why) => {
                self.current.cable = true;
                self.current.microphone = None;
                if why == Why::Microphone && !self.key.state.held {
                    self.fail(None, why);
                } else {
                    self.error(None, why);
                }
            }
        }
    }
    fn configure(&mut self, s: Soundboard, now: u64) {
        if State::reset_for(&self.s, &s) {
            self.stop()
        }
        if self.s.slots != s.slots {
            self.decoder.cancel()
        }
        if !s.hear_self {
            self.local.lock().unwrap().clear()
        }
        self.bus.lock().unwrap().mode = s.mode;
        let probe = !self.s.on || self.s.microphone != s.microphone;
        self.s = s;
        if !self.s.on {
            self.dev.close(&self.bus);
            self.current = BoardStatus::default();
        } else if probe {
            self.probe(now)
        }
    }
    fn allowed(&self) -> Result<(), Why> {
        if !self.s.on {
            Err(Why::Disabled)
        } else if !self.current.cable {
            Err(Why::NoCable)
        } else {
            Ok(())
        }
    }
    fn play(&mut self, slot: Option<usize>, clip: Arc<Clip>, volume: f32, now: u64) {
        if let Err(why) = self.allowed() {
            self.error(slot, why);
            return;
        }
        if self.key.state.begin(now, self.s.ptt) && !self.key.down() {
            self.fail(slot, Why::PttDown)
        }
        let mut bus = self.bus.lock().unwrap();
        bus.held = self.key.state.held;
        bus.play(Voice::new(
            clip.clone(),
            gain(volume) * gain(self.s.volume),
            slot.is_none(),
        ));
        drop(bus);
        self.dev.wake();
        // 转发来的自己已经听到了，不用再放一遍
        if self.s.hear_self
            && slot.is_some()
            && !self
                .dev
                .monitor(&self.local, Voice::new(clip, volume, false))
        {
            self.local.lock().unwrap().clear();
            self.fail(slot, Why::Monitor);
        }
    }
    fn tick(&mut self, now: u64) {
        if self.key.state.talking {
            let mut mix = self.bus.lock().unwrap();
            let active = mix.active();
            if !active {
                mix.clear()
            }
            let advanced = mix.blocks != self.blocks;
            self.blocks = mix.blocks;
            drop(mix);
            if !active {
                // fill 返回时最后一块还排在输出缓冲里。
                self.key
                    .state
                    .finished(now + u64::from(BUFFER_MS), self.s.ptt_release_ms);
            } else if advanced && self.dev.ready() {
                self.key.state.progress(now);
            } else if self.key.state.stalled(now) {
                self.error(None, Why::Output);
                self.probe_at = now;
            } else if self.key.state.sleeping(now) {
                // 排空旧缓冲时可能已经消费了新一轮唤醒。
                self.dev.wake();
            }
        }
        let k = &self.key.state;
        // 上次没松开的，每次检查设备时再松一次
        let stuck = k.held && !k.talking && k.deadline().is_none() && now >= self.probe_at;
        if stuck || k.due(now) {
            self.release()
        }
        if self.s.on && now >= self.probe_at {
            let mut local = self.local.lock().unwrap();
            if !local.active() {
                local.clear()
            }
            drop(local);
            self.probe(now)
        }
    }
    fn run(&mut self, rx: Receiver<Command>) {
        let start = Instant::now();
        let ms = || start.elapsed().as_millis() as u64;
        loop {
            self.tick(ms());
            self.publish();
            let cmd = if !self.s.on {
                rx.recv().ok()
            } else {
                let mut due = self.probe_at;
                if self.key.state.talking {
                    due = due.min(ms() + 10)
                }
                if let Some(t) = self.key.state.deadline() {
                    due = due.min(t)
                }
                match rx.recv_timeout(Duration::from_millis(due.saturating_sub(ms()))) {
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    r => r.ok(),
                }
            };
            match cmd {
                None | Some(Command::Quit) => {
                    self.stop();
                    break;
                }
                Some(Command::Configure(s, ack)) => {
                    self.configure(*s, ms());
                    self.publish();
                    let _ = ack.send(());
                }
                Some(Command::Stop(ack)) => {
                    self.stop();
                    self.publish();
                    let _ = ack.send(());
                }
                Some(Command::Forward(clip, v)) => self.play(None, clip, v, ms()),
                Some(Command::Play(i)) => {
                    if let Err(why) = self.allowed() {
                        self.error(Some(i), why)
                    } else if let Some(slot) = self.s.slots.get(i).filter(|s| !s.path.is_empty()) {
                        self.decoder.load(i, slot.path.clone());
                    } else {
                        self.error(Some(i), Why::Slot)
                    }
                }
                Some(Command::Loaded(id, i, result)) => {
                    if id == self.decoder.generation {
                        match result {
                            Ok(clip) => self.play(Some(i), clip, self.s.slots[i].volume, ms()),
                            Err(_) => self.error(Some(i), Why::Decode),
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
