//! 屏幕特效和闪光遮罩的状态：什么时候多亮、火花飞到哪。不碰显卡。
//! 数值和设置界面的预览（apps/ui/src/fx.ts）一致，改一边要改另一边。
use crate::gpu::{Dot, Uniforms, DOTS};
use model::{EffectPlay, EffectPreset, Effects, Flash, FlashStyle};

struct Kind {
    a: [f32; 3],
    b: [f32; 3],
    n: f32,
}
/// 顺序就是 fx.hlsl 里的 mode
const PRESETS: [EffectPreset; 8] = [
    EffectPreset::ImpactSparks,
    EffectPreset::FrenzyKill,
    EffectPreset::BlueStorm,
    EffectPreset::NeonPulse,
    EffectPreset::ToxicSurge,
    EffectPreset::AmberOverdrive,
    EffectPreset::FrostShock,
    EffectPreset::LiteCompetitive,
];
const fn k(a: [f32; 3], b: [f32; 3], n: f32) -> Kind {
    Kind { a, b, n }
}
const KINDS: [Kind; 8] = [
    k([1.0, 0.29, 0.16], [1.0, 0.86, 0.66], 150.0),
    k([1.0, 0.16, 0.05], [1.0, 0.72, 0.2], 190.0),
    k([0.16, 0.5, 1.0], [0.78, 0.95, 1.0], 110.0),
    k([1.0, 0.12, 0.62], [0.3, 0.9, 1.0], 90.0),
    k([0.38, 0.95, 0.1], [0.9, 1.0, 0.5], 100.0),
    k([1.0, 0.5, 0.04], [1.0, 0.9, 0.5], 130.0),
    k([0.42, 0.8, 1.0], [0.94, 0.99, 1.0], 120.0),
    k([1.0, 0.42, 0.32], [1.0, 0.92, 0.84], 60.0),
];
const FIRE: usize = 1;
const BOLT: usize = 2;
const NEON: usize = 3;
const TOXIC: usize = 4;
const FROST: usize = 6;

/// 一套特效的主色和亮色
pub fn ink(p: EffectPreset) -> [[f32; 3]; 2] {
    let k = &KINDS[PRESETS.iter().position(|v| *v == p).unwrap_or(0)];
    [k.a, k.b]
}

/// 小而快的随机数，够撒火花用
pub struct Rng(u32);
impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

struct Spark {
    p: [f32; 2],
    v: [f32; 2],
    age: f32,
    life: f32,
    r: f32,
    hot: bool,
    mode: usize,
}
struct Shock {
    age: f32,
    power: f32,
}

pub struct Fx {
    pub look: Effects,
    pub flash: Flash,
    t: f32,
    mode: usize,
    peak: f32,
    age: f32,
    edge: f32,
    /// 五杀时隔一小会儿再炸一次
    again: Option<f32>,
    sparks: Vec<Spark>,
    shocks: Vec<Shock>,
    rng: Rng,
    /// 游戏说现在正被闪。它只报「有」和「没有」，报不出有多白
    blind: bool,
    veil: f32,
    /// 已经白了多久，决定退得多慢
    held: f32,
}

impl Fx {
    pub fn new(look: Effects, flash: Flash) -> Self {
        Self {
            look,
            flash,
            t: 0.0,
            mode: 0,
            peak: 0.0,
            age: 0.0,
            edge: 0.0,
            again: None,
            sparks: vec![],
            shocks: vec![],
            rng: Rng::new(0x9e37_79b9),
            blind: false,
            veil: 0.0,
            held: 0.0,
        }
    }
}

/// `#rrggbb` 变成 0～1 的三个数
pub fn rgb(hex: &str) -> [f32; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xff_ffff);
    [16, 8, 0].map(|s| ((n >> s) & 255) as f32 / 255.0)
}

impl Fx {
    /// `aspect` 是屏幕宽高比。粒子在 1080 高的坐标里算，和实际分辨率无关
    pub fn kill(&mut self, streak: u32, headshot: bool, aspect: f32) {
        let mut n = streak.clamp(1, 5) as f32;
        self.mode = match self.look.play {
            // 不连着出同一套
            EffectPlay::Chaos => (self.mode + 1 + (self.rng.f() * 7.0) as usize % 7) % 8,
            _ => PRESETS
                .iter()
                .position(|p| *p == self.look.preset)
                .unwrap_or(0),
        };
        if self.look.play == EffectPlay::Steady {
            n = 2.0;
        }
        self.burst(n, headshot, aspect);
        self.shock(0.5 + n * 0.16);
        self.again = (n >= 5.0).then_some(0.26);
    }
    fn power(&self, headshot: bool) -> f32 {
        self.look.strength
            * if headshot {
                self.look.headshot_boost
            } else {
                1.0
            }
    }
    fn shock(&mut self, power: f32) {
        if self.shocks.len() == 4 {
            self.shocks.remove(0);
        }
        self.shocks.push(Shock { age: 0.0, power });
    }
    fn burst(&mut self, n: f32, headshot: bool, aspect: f32) {
        let power = self.power(headshot);
        self.peak = (0.78 + n * 0.15).min(1.5) * power;
        self.edge = self.peak;
        self.age = 0.0;
        let (w, h) = (1080.0 * aspect, 1080.0);
        let mode = self.mode;
        let slow = if matches!(mode, TOXIC | FROST) {
            0.5
        } else {
            1.0
        };
        for _ in 0..(KINDS[mode].n * (0.45 + n * 0.2) * power) as usize {
            let r = &mut self.rng;
            let (p, a, v) = if r.f() < 0.45 {
                let a = r.f() * std::f32::consts::TAU;
                let p = [w / 2.0 + a.cos() * 60.0, h / 2.0 + a.sin() * 60.0];
                (p, a, 340.0 + r.f() * 1180.0)
            } else {
                let s = r.f() * (w + h) * 2.0;
                let p = if s < w {
                    [s, h]
                } else if s < w * 2.0 {
                    [s - w, 0.0]
                } else if s < w * 2.0 + h {
                    [0.0, s - w * 2.0]
                } else {
                    [w, s - w * 2.0 - h]
                };
                let a = (h / 2.0 - p[1]).atan2(w / 2.0 - p[0]) + (r.f() - 0.5) * 1.5;
                (p, a, 315.0 + r.f() * 1000.0)
            };
            let life = (0.35 + r.f() * 0.75) * if mode == FIRE { 1.3 } else { 1.0 };
            self.sparks.push(Spark {
                p,
                v: [a.cos() * v * slow, a.sin() * v * slow],
                age: 0.0,
                life,
                r: 1.05 + r.f() * 2.9,
                hot: r.f() < 0.5,
                mode,
            });
        }
        if self.sparks.len() > DOTS {
            self.sparks.drain(..self.sparks.len() - DOTS);
        }
    }

    pub fn flashed(&mut self, on: bool) {
        if on && !self.blind {
            self.held = 0.0;
        }
        self.blind = on;
    }
    /// 不淡出，马上收掉
    pub fn clear_flash(&mut self) {
        self.blind = false;
        self.veil = 0.0;
    }
    pub fn stop(&mut self) {
        self.edge = 0.0;
        self.again = None;
        self.sparks.clear();
        self.shocks.clear();
        self.clear_flash();
    }
    pub fn veiled(&self) -> bool {
        self.veil > 0.002
    }

    pub fn step(&mut self, dt: f32, aspect: f32) {
        self.t = (self.t + dt) % 3600.0;
        if let Some(t) = &mut self.again {
            *t -= dt;
            if *t <= 0.0 {
                self.again = None;
                self.burst(4.0, false, aspect);
                self.shock(1.1);
            }
        }
        if self.edge > 0.0 {
            self.age += dt;
            let hold = self.look.duration_ms as f32 / 1000.0 * 0.9;
            self.edge = self.peak * (-(self.age - hold).max(0.0) * 3.0).exp();
            if self.edge < 0.01 {
                self.edge = 0.0;
            }
        }
        for s in &mut self.shocks {
            s.age += dt;
        }
        self.shocks.retain(|s| s.age < 1.5);
        let drag = (-dt * 2.6).exp();
        for s in &mut self.sparks {
            s.age += dt;
            let g = match s.mode {
                FIRE => -350.0,
                TOXIC => 240.0,
                FROST => 80.0,
                _ => 460.0,
            };
            s.v = [s.v[0] * drag, s.v[1] * drag + g * dt];
            if s.mode == BOLT {
                s.v[0] += (self.rng.f() - 0.5) * 350.0;
                s.v[1] += (self.rng.f() - 0.5) * 350.0;
            }
            s.p = [s.p[0] + s.v[0] * dt, s.p[1] + s.v[1] * dt];
        }
        self.sparks.retain(|s| s.age < s.life);

        let want = if self.flash.on && self.blind {
            self.flash.opacity
        } else {
            0.0
        };
        let max = self.flash.opacity.max(0.01);
        if self.blind {
            self.held += dt;
        }
        self.veil = if want > self.veil {
            if self.flash.fade_in {
                (self.veil + max * dt / 0.3).min(want)
            } else {
                want
            }
        } else if self.flash.fade_out {
            // 正对着一颗白一秒出头，侧对着只白一两帧：白得短就退得快，不然擦到一下也糊半天
            let full = self.flash.fade_ms.max(50) as f32 / 1000.0;
            let secs = full * (0.2 + self.held * 0.75).min(1.0);
            (self.veil - max * dt / secs).max(want)
        } else {
            want
        };
    }

    /// 有没有东西要画满整屏
    pub fn wide(&self) -> bool {
        self.edge > 0.0
            || self.again.is_some()
            || self.veiled()
            || (self.blind && self.flash.on)
            || !self.sparks.is_empty()
            || !self.shocks.is_empty()
    }
    /// 闪光图片现在该多实，0～1
    pub fn picture(&self) -> f32 {
        self.veil / self.flash.opacity.max(0.01) * self.flash.image_opacity
    }

    pub fn uniforms(&self, w: u32, h: u32) -> Uniforms {
        let k = &KINDS[self.mode];
        let mut shock = [[0.0; 4]; 4];
        for (s, o) in self.shocks.iter().zip(&mut shock) {
            *o = [0.0, 0.0, s.age, s.power];
        }
        Uniforms {
            res: [w as f32, h as f32],
            t: self.t,
            edge: self.edge,
            a: k.a,
            b: k.b,
            width: self.look.width.max(0.02),
            flash: self.veil,
            flash_color: rgb(&self.flash.color),
            flash_style: match self.flash.style {
                FlashStyle::Standard => 0.0,
                FlashStyle::Blur => 1.0,
                FlashStyle::Rainbow => 2.0,
                FlashStyle::Wave => 3.0,
                FlashStyle::Flicker => 4.0,
                FlashStyle::Spiral => 5.0,
                FlashStyle::Particles => 6.0,
                FlashStyle::Pulse => 7.0,
                FlashStyle::Halo => 8.0,
            },
            mode: self.mode as i32,
            shock,
            ..Default::default()
        }
    }

    pub fn dots(&self, h: u32) -> Vec<Dot> {
        let k = h as f32 / 1080.0;
        self.sparks
            .iter()
            .map(|s| {
                let left = 1.0 - s.age / s.life;
                let kind = &KINDS[s.mode];
                let c = if s.hot { kind.b } else { kind.a };
                let head = [s.p[0] * k, s.p[1] * k];
                let (tail, radius, alpha, shape) = match s.mode {
                    TOXIC | NEON => {
                        let r = s.r * if s.mode == TOXIC { 1.9 } else { 1.1 } * (0.4 + left);
                        (head, r, left * 0.75, 0.0)
                    }
                    FROST => {
                        let len = s.v[0].hypot(s.v[1]).max(1.0);
                        let l = s.r * 7.0 * k / len;
                        let t = [head[0] - s.v[0] * l, head[1] - s.v[1] * l];
                        (t, s.r * 1.6, left * 0.85, 1.0)
                    }
                    _ => {
                        let t = 0.028 * k;
                        let p = [head[0] - s.v[0] * t, head[1] - s.v[1] * t];
                        (p, (s.r * left + 0.3) / 2.0, left, 0.0)
                    }
                };
                Dot {
                    head,
                    tail,
                    color: [c[0], c[1], c[2], alpha],
                    radius: radius * k,
                    kind: shape,
                }
            })
            .collect()
    }
}
