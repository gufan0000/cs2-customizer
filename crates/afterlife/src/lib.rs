mod browser;
mod feed;
mod state;
mod window;

use model::{Afterlife as Settings, Life};
use state::{Action, Event, State};
use std::{
    io,
    path::Path,
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Browser,
    Url,
    Profile,
    Launch,
    Timeout,
    Window,
    Focus,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Opened,
    Hidden,
    Failed(Why),
}

pub struct Afterlife {
    tx: SyncSender<Event>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Afterlife {
    pub fn start(dir: &Path, on: impl Fn(Report) + Send + 'static) -> io::Result<Self> {
        let profile = std::path::absolute(dir)?.join("browser");
        let (tx, rx) = mpsc::sync_channel(32);
        let worker = thread::Builder::new()
            .name("afterlife".into())
            .spawn(move || run(rx, browser::Browser::new(profile), on))?;
        Ok(Self {
            tx,
            worker: Some(worker),
        })
    }
    pub fn configure(&self, s: &Settings) {
        let _ = self.tx.send(Event::Configure(s.clone()));
    }
    pub fn life(&self, life: Life, mode: Option<&str>) {
        let _ = self.tx.send(Event::Life(
            life,
            mode.unwrap_or_default().trim().to_owned(),
        ));
    }
    pub fn new_match(&self) {
        let _ = self.tx.send(Event::Match);
    }
    pub fn try_it(&self, on: bool) {
        let _ = self.tx.send(Event::Preview(on));
    }
}

impl Drop for Afterlife {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            // 回调释放最后一个引用时，不能在工作线程里等待自己。
            if worker.thread().id() == thread::current().id() {
                return;
            }
            let _ = self.tx.send(Event::Stop);
            let _ = worker.join();
        }
    }
}

trait Backend {
    fn show(&mut self, s: &Settings, preview: bool) -> Result<bool, Why>;
    fn hide(&mut self) -> Result<(), Why>;
    fn close(&mut self);
    fn feed(&mut self);
}

fn run(rx: Receiver<Event>, mut browser: impl Backend, on: impl Fn(Report)) {
    let start = Instant::now();
    let now = || start.elapsed().as_millis() as u64;
    let mut state = State::default();
    loop {
        // 即使定时已到，也先处理排队的复活，避免把过期的窗口弹出来。
        let event = match state.deadline() {
            None => rx.recv().unwrap_or(Event::Stop),
            Some(t) => match rx.recv_timeout(Duration::from_millis(t.saturating_sub(now()))) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Timeout) => Event::Timer,
                Err(_) => Event::Stop,
            },
        };
        let stop = matches!(event, Event::Stop);
        let mut action = state.step(event, now());
        loop {
            match action {
                Action::None => break,
                Action::Show => {
                    let result = browser.show(&state.s, state.preview);
                    action = state.step(Event::ShowResult(result), now());
                    continue;
                }
                Action::Opened => on(Report::Opened),
                Action::Hide(close) => {
                    let result = browser.hide();
                    if close || matches!(result, Err(Why::Window | Why::Audio)) {
                        browser.close();
                    }
                    on(result.map_or_else(Report::Failed, |_| Report::Hidden));
                }
                Action::Close => browser.close(),
                Action::Fail(why) => {
                    browser.close();
                    on(Report::Failed(why));
                }
                Action::Feed => browser.feed(),
            }
            break;
        }
        if stop {
            break;
        }
    }
}

#[cfg(test)]
mod tests;
