use super::{Life, Settings, Why};

pub(super) enum Event {
    Configure(Settings),
    Life(Life, String),
    Match,
    Preview(bool),
    Timer,
    ShowResult(Result<bool, Why>),
    Stop,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    None,
    Show,
    Opened,
    Hide(bool),
    Close,
    Fail(Why),
    Feed,
}

#[derive(Default)]
enum Phase {
    #[default]
    Off,
    Waiting(u64, Option<u64>),
    Starting {
        end: u64,
        poll: u64,
    },
    Visible(u64),
    Hidden(u64),
}

#[derive(Default)]
pub(super) struct State {
    pub s: Settings,
    pub preview: bool,
    phase: Phase,
    life: Option<Life>,
    mode: String,
    count: u32,
    cooldown: u64,
    failures: u8,
    feed: Option<u64>,
}

impl State {
    pub fn deadline(&self) -> Option<u64> {
        match self.phase {
            Phase::Off => None,
            Phase::Hidden(t) | Phase::Waiting(t, _) => Some(t),
            Phase::Starting { poll, .. } => Some(poll),
            Phase::Visible(t) => self.feed.into_iter().chain(self.stay(t)).min(),
        }
    }
    fn stay(&self, t: u64) -> Option<u64> {
        (!self.preview && self.s.max_stay_ms > 0).then_some(t + self.s.max_stay_ms as u64)
    }
    fn allowed(&self) -> bool {
        self.s.on
            && !self.mode.is_empty()
            && self
                .s
                .modes
                .iter()
                .any(|m| m.trim().eq_ignore_ascii_case(&self.mode))
    }
    fn retract(&mut self, now: u64, close: bool) -> Action {
        self.preview = false;
        self.feed = None;
        match self.phase {
            Phase::Visible(_) => {
                self.phase = if close {
                    Phase::Off
                } else {
                    Phase::Hidden(now + 180_000)
                };
                Action::Hide(close)
            }
            Phase::Hidden(_) if !close => Action::None,
            Phase::Waiting(_, idle) if !close => {
                self.phase = idle.map_or(Phase::Off, Phase::Hidden);
                Action::None
            }
            Phase::Off => Action::None,
            // 冷启动尚未认到窗口，不能让迟到的浏览器自行弹出。
            _ => {
                self.phase = Phase::Off;
                Action::Close
            }
        }
    }
    fn wait(&mut self, at: u64) {
        // 取消等待时仍需回收上次隐藏的进程。
        let idle = match self.phase {
            Phase::Hidden(t) => Some(t),
            Phase::Waiting(_, idle) => idle,
            _ => None,
        };
        self.phase = Phase::Waiting(at, idle);
    }
    fn fail(&mut self, why: Why) -> Action {
        self.failures = self.failures.saturating_add(1);
        self.phase = Phase::Off;
        self.preview = false;
        self.feed = None;
        Action::Fail(why)
    }
    pub fn step(&mut self, event: Event, now: u64) -> Action {
        match event {
            Event::Stop => return self.retract(now, true),
            Event::Configure(s) => {
                let restart = self.s.platform != s.platform
                    || self.s.mobile != s.mobile
                    || self.s.url != s.url
                    || self.s.browser != s.browser;
                let layout = self.s.side != s.side || self.s.height != s.height;
                let disabled = self.s.on && !s.on;
                self.s = s;
                if restart || disabled {
                    self.failures = 0;
                    return self.retract(now, true);
                }
                if !self.preview && !self.allowed() {
                    return self.retract(now, false);
                }
                if layout && matches!(self.phase, Phase::Visible(_)) {
                    return Action::Show;
                }
            }
            Event::Match => {
                self.count = 0;
                self.cooldown = 0;
                self.life = None;
                return self.retract(now, false);
            }
            Event::Life(life, mode) => {
                let prev = self.life.replace(life);
                self.mode = mode;
                if life != Life::Dead || (!self.preview && !self.allowed()) {
                    return self.retract(now, false);
                }
                // 首帧和开关关闭期间只更新基线，模式变化也不能补报死亡。
                if prev == Some(Life::Alive)
                    && !self.preview
                    && self.failures < 3
                    && now >= self.cooldown
                    && (self.s.max_per_match == 0 || self.count < self.s.max_per_match)
                {
                    self.wait(now + self.s.delay_ms as u64);
                }
            }
            Event::Preview(on) => {
                if !on {
                    return self.retract(now, !self.s.on);
                }
                self.preview = true;
                if !matches!(self.phase, Phase::Visible(_) | Phase::Starting { .. }) {
                    self.wait(now);
                }
            }
            Event::Timer => match self.phase {
                Phase::Waiting(t, _) if now >= t => {
                    self.phase = Phase::Starting {
                        end: now + 25_000,
                        poll: now,
                    };
                    return Action::Show;
                }
                Phase::Starting { end, poll } if now >= poll => {
                    return if now >= end {
                        self.fail(Why::Timeout)
                    } else {
                        Action::Show
                    };
                }
                Phase::Visible(t) if self.stay(t).is_some_and(|end| now >= end) => {
                    return self.retract(now, false)
                }
                Phase::Visible(t) if self.feed.is_some_and(|t| now >= t) => {
                    // 早一次把画面调好，晚一次等声音建好了再补静音
                    let late = t + 9000;
                    self.feed = (now < late).then_some(late);
                    return Action::Feed;
                }
                Phase::Hidden(t) if now >= t => return self.retract(now, true),
                _ => {}
            },
            Event::ShowResult(result) => match result {
                Err(e) => return self.fail(e),
                Ok(false) => {
                    if let Phase::Starting { end, .. } = self.phase {
                        self.phase = Phase::Starting {
                            end,
                            poll: end.min(now + 100),
                        };
                    } else {
                        return self.fail(Why::Window);
                    }
                }
                Ok(true) if matches!(self.phase, Phase::Starting { .. }) => {
                    self.failures = 0;
                    if !self.preview {
                        self.count = self.count.saturating_add(1);
                        self.cooldown = now + 5000;
                    }
                    self.phase = Phase::Visible(now);
                    self.feed = Some(now + 1500);
                    return Action::Opened;
                }
                _ => {}
            },
        }
        Action::None
    }
}
