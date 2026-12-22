use model::NowPlaying;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    thread::Thread,
};

pub(super) type Shared = Arc<Mutex<Bus>>;
pub(super) struct Source(pub Shared, pub Thread);

#[derive(Default)]
pub(super) struct Sound {
    pub pcm: VecDeque<[f32; 2]>,
    pub rate: u32,
    pub eof: bool,
    pub ready: bool,
    position: f64,
    fraction: f64,
    pub gain: f32,
    target: f32,
    remaining: f64,
    pub paused: bool,
}

impl Sound {
    pub fn new(rate: u32) -> Self {
        Self {
            pcm: VecDeque::with_capacity(rate as usize / 2),
            rate,
            ..Default::default()
        }
    }
    pub fn ramp(&mut self, playing: bool, volume: f32, ms: u32) {
        let target = if playing { volume } else { 0. };
        if target != self.target || playing == self.paused {
            self.target = target;
            self.paused = !playing;
            self.remaining = ms.max(10) as f64 / 1000.;
        }
    }
    pub fn stopped(&self) -> bool {
        self.paused && self.gain == 0.
    }
    fn sample(&mut self, rate: u32) -> Option<[f32; 2]> {
        if !self.ready || self.stopped() {
            return None;
        }
        let a = *self.pcm.front()?;
        let b = self.pcm.get(1).copied().unwrap_or(a);
        let f = self.fraction as f32;
        if self.remaining > 0. {
            let step = 1. / rate as f64;
            self.gain += (self.target - self.gain) * (step / self.remaining).min(1.) as f32;
            self.remaining = (self.remaining - step).max(0.);
            if self.remaining == 0. {
                self.gain = self.target;
            }
        }
        let mut gain = self.gain;
        if self.eof {
            gain *= ((self.pcm.len() - 1) as f32 * 100. / self.rate as f32).min(1.);
        }
        let step = self.rate as f64 / rate as f64;
        self.position += step;
        self.fraction += step;
        let used = (self.fraction as usize).min(self.pcm.len());
        self.pcm.drain(..used);
        self.fraction = self.fraction.fract();
        Some(std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * f) * gain))
    }
}

#[derive(Default)]
pub(super) struct Bus {
    pub sound: Sound,
    tail: Sound,
    pub now: Option<NowPlaying>,
}
impl Bus {
    pub fn snapshot(&self) -> Option<NowPlaying> {
        let mut now = self.now.clone()?;
        if self.sound.rate != 0 {
            now.at_ms = now
                .at_ms
                .saturating_add((1000. * self.sound.position / self.sound.rate as f64) as u32);
        }
        Some(now)
    }
    pub fn replace(&mut self, sound: Sound) {
        let mut old = std::mem::replace(&mut self.sound, sound);
        if old.ready && old.gain > 0. && !old.pcm.is_empty() {
            old.ramp(false, 0., 10);
            old.remaining = 0.01;
            self.tail = old;
        }
    }
}
impl audio::Source for Source {
    fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) -> bool {
        out.fill(0.);
        // 写端只在交接已解码的帧时持锁；错过一块也不能卡住设备。
        let Ok(mut bus) = self.0.try_lock() else {
            return true;
        };
        for dst in out.chunks_exact_mut(channels) {
            let frame = bus.tail.sample(rate).or_else(|| bus.sound.sample(rate));
            let Some([l, r]) = frame else {
                break;
            };
            if channels == 1 {
                dst[0] = (l + r) * 0.5;
            } else {
                dst[0] = l;
                dst[1] = r;
            }
        }
        let s = &mut bus.sound;
        if s.pcm.is_empty() && !s.eof {
            s.ready = false;
        }
        let more = s.ready && !s.stopped() && !s.pcm.is_empty();
        if !more || (!s.eof && s.pcm.len() < s.rate as usize / 4) {
            self.1.unpark();
        }
        more || (!bus.tail.stopped() && !bus.tail.pcm.is_empty())
    }
}
