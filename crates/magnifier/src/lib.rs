mod state;
mod windows;
use state::*;
use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, RecvTimeoutError, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

type Transform = (f32, i32, i32);
const RESET: Transform = (1., 0, 0);
/// 看不出来的一点点放大
const WARM: Transform = (1.0001, 0, 0);

fn transform(v: View, r: [i32; 4]) -> Transform {
    // API 原点在主屏左上角。目标屏两端映回原图后也必须留在该屏内。
    let scale = 1. - 1. / v.zoom;
    let axis = |i: usize| {
        let a = r[i] as f32 * scale;
        let b = r[i + 2] as f32 * scale;
        ((a + b) * 0.5 + v.offset[i])
            .round()
            .max(a.ceil())
            .min(b.floor()) as i32
    };
    (v.zoom, axis(0), axis(1))
}

trait Backend {
    fn current(&self) -> io::Result<Transform>;
    fn set(&self, v: Transform) -> io::Result<()>;
    fn screen(&mut self) -> Option<[i32; 4]>;
    fn frame(&self) -> Duration;
    fn held(&self, key: &str) -> bool;
    fn write(&self, on: bool) -> io::Result<()>;
    fn tap(&self, key: &str) -> io::Result<()>;
}

struct Runtime<B: Backend> {
    backend: B,
    state: State,
    last: Transform,
    zoomed: Arc<AtomicBool>,
    applied: Option<String>,
    requested: Option<String>,
    prepared: bool,
    warm: bool,
}

impl<B: Backend> Runtime<B> {
    fn new(backend: B, zoomed: Arc<AtomicBool>, now: Instant) -> io::Result<Self> {
        let last = backend.current()?;
        let mut rt = Self {
            backend,
            state: State::new(now),
            last,
            zoomed,
            applied: None,
            requested: None,
            prepared: false,
            warm: false,
        };
        rt.apply(RESET)?;
        Ok(rt)
    }
    fn apply(&mut self, t: Transform) -> io::Result<()> {
        if self.last != t {
            self.backend.set(t)?;
            self.last = t;
            self.zoomed.store(t != RESET, Relaxed);
        }
        Ok(())
    }
    fn restore(&mut self, foreground: bool) {
        if let Some(key) = &self.applied {
            // 切出后先恢复文件，等游戏重新拿到焦点再补键，避免打到其他窗口。
            if !self.prepared {
                self.prepared = self.backend.write(false).is_ok()
            }
            if self.prepared && foreground && self.backend.tap(key).is_ok() {
                self.applied = None;
                self.prepared = false;
            }
        }
    }
    fn run(&mut self, event: Event, now: Instant) -> Option<Duration> {
        // 系统第一次放大要准备 0.2 秒，开着功能就先准备好，别让第一次开镜等
        if !self.warm && self.last == RESET && matches!(&event, Event::Configure(m) if m.on) {
            self.warm = self.apply(WARM).is_ok();
            let _ = self.apply(RESET);
        }
        let screen = if self.state.listening()
            || self.applied.is_some()
            || matches!(&event, Event::Press(p) if p.down && self.state.accepts(&p.key))
        {
            self.backend.screen()
        } else {
            None
        };
        let plan = self
            .state
            .step(event, now, screen.is_some(), |k| self.backend.held(k));
        let animating = plan.animating;
        let changed = plan.sync != self.requested.as_deref();
        if changed {
            self.requested = plan.sync.map(str::to_owned);
        }
        let t = screen.map_or(RESET, |r| transform(plan.view, r));
        if self.apply(t).is_err() {
            self.state.step(Event::Stop, now, false, |_| false);
            let _ = self.apply(RESET);
            self.requested = None;
            self.restore(screen.is_some());
        } else if changed
            || self.applied.is_some() && (self.applied != self.requested || self.prepared)
        {
            self.restore(screen.is_some());
            if let Some(key) = &self.requested {
                if self.applied.is_none() && self.backend.write(true).is_ok() {
                    if self.backend.tap(key).is_ok() {
                        self.applied = Some(key.clone());
                    } else {
                        // 没发出开镜键时只回滚文件，不能凭空多发一次键。
                        let _ = self.backend.write(false);
                    }
                }
            }
        }
        if let Some(wait) = self.state.waiting(now).filter(|_| !animating) {
            Some(wait.min(Duration::from_millis(16)))
        } else if animating {
            Some(self.backend.frame())
        } else if self.state.listening() || self.last != RESET {
            Some(Duration::from_millis(16))
        } else if self.applied.is_some() {
            Some(Duration::from_millis(200))
        } else {
            None
        }
    }
}
impl<B: Backend> Drop for Runtime<B> {
    fn drop(&mut self) {
        for _ in 0..3 {
            if self.apply(RESET).is_ok() {
                break;
            }
        }
        if self.applied.is_some() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let foreground = self.backend.screen().is_some();
                self.restore(foreground);
            }));
        }
    }
}

pub struct Magnifier {
    tx: SyncSender<Event>,
    worker: Option<thread::JoinHandle<()>>,
    zoomed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Magnifier {
    pub fn start(
        write_runtime: impl Fn(bool) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(128);
        let (ready, result) = mpsc::sync_channel(1);
        let zoomed = Arc::new(AtomicBool::new(false));
        let flag = zoomed.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let worker = thread::Builder::new().spawn(move || {
            let mut rt = match windows::Desktop::open(write_runtime)
                .and_then(|b| Runtime::new(b, flag, Instant::now()))
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return;
                }
            };
            let _ = ready.send(Ok(()));
            let mut deadline = None;
            while !stopping.load(Relaxed) {
                let event = match deadline {
                    None => rx.recv().ok(),
                    Some(at) if Instant::now() >= at => Some(Event::Tick),
                    Some(at) => match rx.recv_timeout(at - Instant::now()) {
                        Ok(e) => Some(e),
                        Err(RecvTimeoutError::Timeout) => Some(Event::Tick),
                        Err(_) => None,
                    },
                };
                let Some(event) = event else { break };
                if matches!(event, Event::Stop) || stopping.load(Relaxed) {
                    break;
                }
                let now = Instant::now();
                let tick = matches!(event, Event::Tick);
                let next = rt.run(event, now).map(|delay| now + delay);
                deadline = match (deadline, next) {
                    (Some(a), Some(b)) if !tick => Some(a.min(b)),
                    _ => next,
                };
            }
        })?;
        result.recv().map_err(io::Error::other)??;
        Ok(Self {
            tx,
            worker: Some(worker),
            zoomed,
            stop,
        })
    }
    pub fn configure(&self, m: &model::Magnifier) {
        let _ = self.tx.send(Event::Configure(Box::new(m.clone())));
    }
    pub fn weapon(&self, id: Option<&str>) {
        let _ = self.tx.send(Event::Weapon(id.map(str::to_owned)));
    }
    pub fn alive(&self, on: bool) {
        let _ = self.tx.send(Event::Alive(on));
    }
    pub fn press(&self, p: input::Press) {
        let _ = self.tx.send(Event::Press(p));
    }
    pub fn zoomed(&self) -> bool {
        self.zoomed.load(Relaxed)
    }
}
impl Drop for Magnifier {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        let _ = self.tx.try_send(Event::Stop);
        if let Some(t) = self.worker.take() {
            if t.thread().id() != thread::current().id() {
                let _ = t.join();
            }
        }
    }
}
#[cfg(test)]
mod tests;
