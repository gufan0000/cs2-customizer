use audio::{Clip, Source};
use model::BoardMode;
use std::sync::{
    atomic::{AtomicU32, AtomicUsize, Ordering::*},
    Arc, Mutex,
};

// 采集和渲染各自跟设备的时钟走，只有写端发布完整采样后读端才能看见。
pub(crate) struct Ring {
    samples: Box<[AtomicU32]>,
    write: AtomicUsize,
    read: AtomicUsize,
    rate: usize,
}
impl Ring {
    pub fn new(rate: u32) -> Arc<Self> {
        Arc::new(Self {
            samples: (0..rate / 10 + 4).map(|_| AtomicU32::new(0)).collect(),
            write: 0.into(),
            read: 0.into(),
            rate: rate as usize,
        })
    }
    pub fn push(&self, frames: impl Iterator<Item = f32>) {
        let mut w = self.write.load(Relaxed);
        let end = self.read.load(Acquire) + self.samples.len();
        for x in frames.take(end - w) {
            self.samples[w % self.samples.len()].store(x.to_bits(), Relaxed);
            w += 1;
        }
        self.write.store(w, Release);
    }
}

#[derive(Default)]
struct Reader {
    phase: f64,
    running: bool,
    drift: f64,
}
impl Reader {
    fn render(&mut self, ring: &Ring, out: &mut [f32], channels: usize, rate: u32) {
        let mut r = ring.read.load(Relaxed);
        let w = ring.write.load(Acquire);
        let target = (ring.rate / 50).max(2);
        if !self.running && w - r < target {
            return;
        }
        self.running = true;
        // 设备重连后跳过陈旧语音。正常时只缓慢修正速率，免得跟着分包抖动变调。
        if w - r > target * 2 {
            r = w - target;
            self.phase = 0.;
        }
        let error = (w - r) as f64 / target as f64 - 1.;
        self.drift += 0.02 * (error * 0.015 - self.drift);
        let step = ring.rate as f64 / rate as f64 * (1. + self.drift);
        let sample = |i: usize| f32::from_bits(ring.samples[i % ring.samples.len()].load(Relaxed));
        for frame in out.chunks_exact_mut(channels) {
            if r + 1 >= w {
                self.running = false;
                self.phase = 0.;
                break;
            }
            let a = sample(r);
            frame[0] = a + (sample(r + 1) - a) * self.phase as f32;
            self.phase += step;
            r = (r + self.phase as usize).min(w);
            self.phase = self.phase.fract();
        }
        ring.read.store(r, Release);
    }
}

pub(crate) fn gain(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0., 2.)
    } else {
        0.
    }
}
fn limit(x: f32) -> f32 {
    let a = x.abs();
    if !x.is_finite() {
        0.
    } else if a <= 0.8 {
        x
    } else {
        x.signum() * (1. - 0.2 / (1. + 5. * (a - 0.8)))
    }
}

pub(crate) struct Voice {
    clip: Arc<Clip>,
    level: f32,
    at: f64,
    end: usize,
    forwarded: bool,
}
impl Voice {
    pub fn new(clip: Arc<Clip>, level: f32, forwarded: bool) -> Self {
        let end = clip.frames().min(clip.sample_rate() as usize * 60);
        Self {
            clip,
            level: if level.is_finite() {
                level.clamp(0., 4.)
            } else {
                0.
            },
            at: 0.,
            end,
            forwarded,
        }
    }
    fn active(&self) -> bool {
        (self.at as usize) < self.end
    }
    fn next(&mut self, rate: u32) -> [f32; 2] {
        let i = self.at as usize;
        let a = self.clip.pcm()[i];
        let b = self.clip.pcm()[(i + 1).min(self.end - 1)];
        let t = self.at.fract() as f32;
        let hz = self.clip.sample_rate() as f64;
        let fade = ((self.end as f64 - self.at).min(self.at + 1.) * 200. / hz).min(1.) as f32;
        self.at += hz / rate as f64;
        std::array::from_fn(|c| (a[c] + (b[c] - a[c]) * t) * self.level * fade)
    }
}

pub(crate) type Bus = Arc<Mutex<Mix>>;
#[derive(Default)]
pub(crate) struct Mix {
    voices: Vec<Voice>,
    mic: Option<Arc<Ring>>,
    pub blocks: u64,
    pub mode: BoardMode,
    pub held: bool,
    mic_gain: f32,
    reader: Reader,
}
impl Mix {
    pub fn play(&mut self, v: Voice) {
        self.voices
            .retain(|old| old.active() && (v.forwarded || old.forwarded));
        if self.voices.len() == 16 {
            self.voices
                .remove(self.voices.iter().position(|v| v.forwarded).unwrap());
        }
        self.voices.push(v);
    }
    pub fn clear(&mut self) {
        self.voices.clear()
    }
    pub fn active(&self) -> bool {
        self.voices.iter().any(Voice::active)
    }
    pub fn set_mic(&mut self, mic: Option<Arc<Ring>>) {
        self.reader = Reader::default();
        self.mic = mic;
        self.mic_gain = 0.;
    }
    pub(crate) fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) -> bool {
        self.blocks += 1;
        if let Some(ring) = &self.mic {
            self.reader.render(ring, out, channels, rate)
        }
        let delta = 200. / rate as f32;
        for frame in out.chunks_exact_mut(channels) {
            let mut lr = [0.; 2];
            let mut active = false;
            let mut mute = false;
            for v in &mut self.voices {
                if !v.active() {
                    continue;
                }
                active = true;
                mute |= v.forwarded || self.mode != BoardMode::Mix;
                let [l, r] = v.next(rate);
                lr[0] += l;
                lr[1] += r;
            }
            // 松键前的尾段也不能把房间里的声音送出去。
            let target = if mute || (!active && self.held) {
                0.
            } else {
                1.
            };
            self.mic_gain += (target - self.mic_gain).clamp(-delta, delta);
            let mic = frame[0] * self.mic_gain;
            if channels == 1 {
                frame[0] = limit(mic + 0.5 * (lr[0] + lr[1]))
            } else {
                frame[0] = limit(mic + lr[0]);
                frame[1] = limit(mic + lr[1]);
            }
        }
        self.mic.is_some() || self.active()
    }
}
pub(crate) struct Output(pub Bus);
impl Source for Output {
    fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) -> bool {
        out.fill(0.);
        // 控制线程只在块间换轨。竞争时宁可让出一块，也不能等锁。
        match self.0.try_lock() {
            Ok(mut mix) => mix.fill(out, channels, rate),
            Err(_) => true,
        }
    }
}
