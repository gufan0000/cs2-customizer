use super::{Arc, Clip};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Group {
    Kill,
    Voice,
    Gun,
    Switch,
    Reload,
    Death,
    Cue,
    Flash,
    Preview,
}
use Group::*;
pub(crate) const N: usize = 9;
// 表中额外打断的组；所有组内都是最新请求胜出，普通击杀与爆头均走 Kill。
pub(crate) const INTERRUPTS: [&[Group]; N] = [
    &[],
    &[],
    &[Reload, Switch],
    &[Reload, Gun],
    &[Switch, Gun],
    &[Switch, Reload, Gun],
    &[],
    &[],
    &[],
];

#[derive(Clone, Copy, Debug)]
pub struct Repeat {
    pub count: u32,
    pub every_ms: u32,
}
impl Default for Repeat {
    fn default() -> Self {
        Self {
            count: 1,
            every_ms: 0,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Play {
    pub clip: Arc<Clip>,
    pub group: Group,
    pub gain: f32,
    pub delay_ms: u32,
    pub repeat: Repeat,
    pub fade_in_ms: u32,
}

fn frames(ms: u32, rate: u32) -> u64 {
    (ms as u64 * rate as u64 + 500) / 1000
}
struct Voice {
    play: Play,
    // 以输出帧为单位，负值表示尚在等待首发。
    pos: i64,
    interval: u64,
    fraction: u64,
    previous: Option<u64>,
    fade_in: u64,
    stop: Option<(u64, u64)>,
}
impl Voice {
    fn sample(&mut self, rate: u32) -> Option<[f32; 2]> {
        if self.pos < 0 {
            self.pos += 1;
            return Some([0.; 2]);
        }
        let mut t = self.pos as u64;
        if self.play.repeat.count > 1 && t >= (self.interval + self.fraction) / 1000 {
            self.fraction = (self.interval + self.fraction) % 1000;
            self.play.repeat.count -= 1;
            self.previous = Some(t);
            t = 0;
            self.pos = 0;
        }
        self.pos += 1;
        let c = &self.play.clip;
        let at = |t: u64| -> Option<[f32; 2]> {
            let src = t.saturating_mul(c.rate as u64);
            let i = (src / rate as u64) as usize;
            let a = c.frames.get(i)?;
            let b = c.frames.get(i + 1).unwrap_or(a);
            let f = (src % rate as u64) as f32 / rate as f32;
            Some(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f))
        };
        let Some(mut sample) = at(t) else {
            return (self.play.repeat.count > 1).then_some([0.; 2]);
        };
        if let Some(start) = self.previous {
            let len = frames(8, rate).min(
                (c.frames.len() as u64 * rate as u64)
                    .div_ceil(c.rate as u64)
                    .saturating_sub(start),
            );
            if t < len {
                if let Some(old) = at(start + t) {
                    let fraction = t as f32 / len as f32;
                    sample = std::array::from_fn(|k| old[k] + (sample[k] - old[k]) * fraction);
                }
            } else {
                self.previous = None
            }
        }
        let mut gain = self.play.gain;
        if t < self.fade_in {
            gain *= t as f32 / self.fade_in as f32
        }
        if let Some((left, len)) = &mut self.stop {
            if *left == 0 {
                return None;
            }
            gain *= *left as f32 / *len as f32;
            *left -= 1;
        }
        Some(sample.map(|x| x * gain))
    }
}

struct Lane {
    voice: Option<Voice>,
    // 预留一小段尾音，连续多次抢占也不增加声部数。
    tail: Box<[[f32; 2]]>,
    cursor: usize,
}
impl Lane {
    fn next(&mut self, rate: u32) -> [f32; 2] {
        let mut out = [0.; 2];
        if let Some(v) = &mut self.voice {
            if let Some(s) = v.sample(rate) {
                out = s
            } else {
                self.voice = None
            }
        }
        if let Some(t) = self.tail.get(self.cursor) {
            self.cursor += 1;
            out[0] += t[0];
            out[1] += t[1];
        }
        out
    }
    fn fade(&mut self, rate: u32) {
        if let Some(v) = &mut self.voice {
            v.play.repeat.count = 1
        } else {
            return;
        }
        let len = self.tail.len();
        // 原尾音的读指针始终在写指针前面。
        for i in 0..len {
            let scale = (len - i) as f32 / len as f32;
            self.tail[i] = self.next(rate).map(|x| x * scale);
        }
        self.cursor = 0;
        self.voice = None;
    }
}

pub struct Mixer {
    pub(crate) rate: u32,
    lanes: [Lane; N],
    pub normalize: bool,
}
impl Mixer {
    pub fn new(rate: u32) -> Self {
        assert!((1000..=768000).contains(&rate));
        let len = frames(8, rate) as usize;
        Self {
            rate,
            normalize: true,
            lanes: std::array::from_fn(|_| Lane {
                voice: None,
                tail: vec![[0.; 2]; len].into_boxed_slice(),
                cursor: len,
            }),
        }
    }
    pub fn play(&mut self, p: Play) {
        for &g in INTERRUPTS[p.group as usize] {
            self.stop(g, 8)
        }
        self.replace(p)
    }
    pub(crate) fn replace(&mut self, mut p: Play) {
        let l = &mut self.lanes[p.group as usize];
        // 尚未出声的请求（包括在等下一发的空隙）不能贡献尾音。
        if l.voice.as_ref().is_some_and(|v| {
            v.pos <= 0
                || (v.pos as u64).saturating_mul(v.play.clip.rate as u64)
                    >= v.play.clip.frames.len() as u64 * self.rate as u64
        }) {
            l.voice = None;
        }
        let overlap = l.voice.is_some() || l.cursor < l.tail.len();
        l.fade(self.rate);
        if !p.gain.is_finite() || p.gain <= 0. || p.repeat.count == 0 {
            return;
        }
        p.gain = p.gain.min(16.) * if self.normalize { p.clip.gain } else { 1. };
        if p.repeat.every_ms == 0 {
            p.repeat.count = 1
        }
        l.voice = Some(Voice {
            pos: -(frames(p.delay_ms, self.rate) as i64),
            interval: p.repeat.every_ms as u64 * self.rate as u64,
            fraction: 500,
            previous: None,
            fade_in: frames(p.fade_in_ms.max(if overlap { 8 } else { 0 }), self.rate),
            stop: None,
            play: p,
        });
    }
    pub fn stop(&mut self, g: Group, fade_ms: u32) {
        let l = &mut self.lanes[g as usize];
        if fade_ms == 0 {
            l.voice = None;
            l.cursor = l.tail.len();
            return;
        }
        if let Some(v) = &mut l.voice {
            v.play.repeat.count = 1;
            let n = frames(fade_ms, self.rate);
            if v.pos <= 0 {
                l.voice = None
            } else if v.stop.is_none() {
                v.stop = Some((n, n))
            }
        }
    }
    pub fn stop_all(&mut self) {
        for l in &mut self.lanes {
            l.voice = None;
            l.cursor = l.tail.len()
        }
    }
    pub(crate) fn has_voice(&self, i: usize) -> bool {
        self.lanes[i].voice.is_some()
    }
    pub fn active(&self) -> bool {
        self.lanes
            .iter()
            .any(|l| l.voice.is_some() || l.cursor < l.tail.len())
    }
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        out.fill(0.);
        for l in &mut self.lanes {
            for frame in out.chunks_exact_mut(channels) {
                if l.voice.is_none() && l.cursor == l.tail.len() {
                    break;
                }
                let [a, b] = l.next(self.rate);
                if channels == 1 {
                    frame[0] += (a + b) * 0.5
                } else {
                    frame[0] += a;
                    frame[1] += b
                }
            }
        }
        for x in out {
            let over = x.abs() - 0.8;
            if over > 0. {
                *x = (0.8 + 0.2 * over / (0.2 + over)).copysign(*x)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn play(group: Group, x: f32, n: usize) -> Play {
        Play {
            clip: Arc::new(Clip {
                frames: vec![[x; 2]; n].into_boxed_slice(),
                rate: 48000,
                gain: 1.,
            }),
            group,
            gain: 1.,
            delay_ms: 0,
            repeat: Repeat::default(),
            fade_in_ms: 0,
        }
    }
    fn render(m: &mut Mixer, n: usize) -> Vec<f32> {
        let mut x = vec![0.; n];
        m.render(&mut x, 1);
        x
    }
    #[test]
    fn ordinary_kill_replaces_headshot_smoothly() {
        let mut m = Mixer::new(48000);
        m.play(play(Kill, 0.5, 48000));
        m.play(play(Voice, 0.1, 48000));
        let mut x = render(&mut m, 100);
        m.play(play(Kill, -0.5, 48000));
        x.extend(render(&mut m, 500));
        assert!(x.windows(2).all(|p| (p[1] - p[0]).abs() < 0.003));
        assert!((x[599] + 0.4).abs() < 1e-5);
    }
    #[test]
    fn delayed_preemption_never_starts_cancelled_clip() {
        let mut m = Mixer::new(48000);
        let mut p = play(Switch, 0.6, 480);
        p.delay_ms = 2;
        m.play(p);
        m.play(play(Switch, -0.2, 480));
        assert!(render(&mut m, 480).iter().all(|x| *x == -0.2));
    }
    #[test]
    fn latest_switch_interrupts_reload() {
        let mut m = Mixer::new(48000);
        m.play(play(Reload, 0.3, 48000));
        render(&mut m, 100);
        m.play(play(Switch, 0.2, 48000));
        m.play(play(Switch, 0.1, 48000));
        assert_eq!(render(&mut m, 500)[499], 0.1);
        m.stop(Switch, 8);
        assert_eq!(render(&mut m, 500)[499], 0.);
    }
    #[test]
    fn repeat_is_sample_accurate() {
        let mut m = Mixer::new(44100);
        let mut p = play(Gun, 0.4, 1);
        p.delay_ms = 10;
        p.repeat = Repeat {
            count: 5,
            every_ms: 75,
        };
        m.play(p);
        let mut x = render(&mut m, 3791);
        x.extend(render(&mut m, 11000));
        let starts: Vec<_> = x
            .iter()
            .enumerate()
            .filter_map(|(i, x)| (*x != 0.).then_some(i))
            .collect();
        assert_eq!(starts, [441, 3749, 7056, 10364, 13671])
    }
    #[test]
    fn new_packet_and_stop_cancel_repeats() {
        let mut m = Mixer::new(48000);
        let mut p = play(Gun, 0.4, 480);
        p.repeat = Repeat {
            count: 4,
            every_ms: 100,
        };
        m.play(p.clone());
        render(&mut m, 4500);
        m.play(play(Gun, 0.2, 1000));
        let x = render(&mut m, 20000);
        assert!(x[500] > 0. && x[1000..].iter().all(|v| *v == 0.));
        m.play(p);
        render(&mut m, 4000);
        m.stop(Gun, 8);
        assert!(render(&mut m, 20000).iter().all(|v| *v == 0.));
    }
    #[test]
    fn overlapping_repeat_blends_tail() {
        let mut m = Mixer::new(48000);
        let mut p = play(Gun, 0.5, 9600);
        Arc::get_mut(&mut p.clip).unwrap().frames[4000..].fill([-0.5; 2]);
        p.repeat = Repeat {
            count: 2,
            every_ms: 100,
        };
        m.play(p);
        let x = render(&mut m, 5200);
        assert!(x[4799..].windows(2).all(|w| (w[1] - w[0]).abs() < 0.003));
        assert_eq!(x[5199], 0.5)
    }
    #[test]
    fn limiter_and_resample_length() {
        for rate in [44100, 96000] {
            let mut m = Mixer::new(rate);
            for g in [Kill, Voice, Cue, Preview] {
                m.play(play(g, -1., 4800))
            }
            let n = rate as usize / 10;
            let x = render(&mut m, n + 1);
            assert!(x[..n].iter().all(|v| (-1.0..-0.8).contains(v)));
            assert_eq!(x[n], 0.);
        }
    }
}
