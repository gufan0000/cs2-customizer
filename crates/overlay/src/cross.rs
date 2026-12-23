//! 准心。尺寸含义和设置界面里的预览（apps/ui/src/cross.ts）一致：1 就是 1 个屏幕像素。
use crate::fx::{rgb, Rng};
use model::{Crosshair, CrosshairKill as K, CrosshairMotion as M, CrosshairShape as S};
use std::f32::consts::{PI, TAU};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};

/// 画布边长。留足放大几倍的动画
pub const SIDE: u32 = 512;
const C: f32 = SIDE as f32 / 2.0;
/// 一次击杀动画多长
const KILL: f32 = 0.8;

pub struct Cross {
    pub look: Crosshair,
    t: f32,
    kill: Option<f32>,
    rng: Rng,
    bits: Vec<[f32; 3]>,
}
impl Cross {
    pub fn new(look: Crosshair) -> Self {
        Self {
            look,
            t: 0.0,
            kill: None,
            rng: Rng::new(0x51f1_5eed),
            bits: vec![],
        }
    }
}

struct Pen<'a> {
    d: &'a ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
}
impl Pen<'_> {
    fn color(&self, c: [f32; 3], a: f32) {
        let c = D2D1_COLOR_F {
            r: c[0],
            g: c[1],
            b: c[2],
            a,
        };
        unsafe { self.brush.SetColor(&c) }
    }
    /// 边都落在整像素上，不发虚
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, grow: f32) {
        let r = D2D_RECT_F {
            left: x.round() - grow,
            top: y.round() - grow,
            right: (x + w).round() + grow,
            bottom: (y + h).round() + grow,
        };
        unsafe { self.d.FillRectangle(&r, &self.brush) }
    }
    fn ring(&self, r: f32, width: f32) {
        unsafe { self.d.DrawEllipse(&circle(r), &self.brush, width, None) }
    }
    fn disc(&self, r: f32) {
        unsafe { self.d.FillEllipse(&circle(r), &self.brush) }
    }
    fn line(&self, a: [f32; 2], b: [f32; 2], width: f32) {
        let v = |p: [f32; 2]| Vector2 {
            X: C + p[0],
            Y: C + p[1],
        };
        unsafe { self.d.DrawLine(v(a), v(b), &self.brush, width, None) }
    }
}
fn circle(r: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: Vector2 { X: C, Y: C },
        radiusX: r,
        radiusY: r,
    }
}
fn brighter(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| (v * k).min(1.0))
}
fn hue(h: f32) -> [f32; 3] {
    [0.0, 2.0 / 3.0, 1.0 / 3.0]
        .map(|o| ((((h + o).fract() * 6.0 - 3.0).abs()) - 1.0).clamp(0.0, 1.0))
}

impl Cross {
    pub fn kill(&mut self) {
        if self.look.on_kill == K::None {
            return;
        }
        self.kill = Some(0.0);
        self.bits = (0..8)
            .map(|i| {
                let a = TAU * i as f32 / 8.0;
                let r = 0.4 + self.rng.f() * 0.9;
                [a.cos() * r, a.sin() * r, self.rng.f() * PI]
            })
            .collect();
    }
    pub fn stop(&mut self) {
        self.kill = None;
    }
    pub fn busy(&self) -> bool {
        self.kill.is_some() || self.look.motion != M::None
    }
    pub fn step(&mut self, dt: f32) {
        self.t = (self.t + dt) % (TAU * 100.0);
        self.kill = self.kill.map(|t| t + dt).filter(|t| *t < KILL);
    }

    pub fn draw(&mut self, d: &ID2D1DeviceContext, to: &ID2D1Bitmap1) -> Result<()> {
        let x = &self.look;
        let base = rgb(&x.color);
        let (mut c, mut k, mut rot, mut at) = (base, 1.0, 0.0, [0.0f32; 2]);
        let (mut thick, mut alpha) = (x.thickness.max(1.0), x.opacity);
        // 和旧版同样的快慢：每秒 1.2 弧度
        let ph = self.t * 1.2;
        let mut jitter = |n: f32| {
            [
                (self.rng.f() * 2.0 - 1.0) * n,
                (self.rng.f() * 2.0 - 1.0) * n,
            ]
        };
        match x.motion {
            M::None => (),
            M::Breathing => k = 1.0 + 0.2 * ph.sin().abs(),
            M::Pulse => k = 1.0 + 0.3 * (-(self.t % 2.4) * 9.0).exp(),
            M::Color => c = [0.0, 2.0, 4.0].map(|o| (ph + o).sin() * 0.5 + 0.5),
            M::Rotate => rot = ph,
            M::Wave => {
                k = 1.0 + 0.15 * (ph * 2.0).sin();
                thick *= 1.0 + 0.2 * (ph * 3.0).sin();
            }
            M::Bounce => at[1] = (ph * 2.0).sin() * 5.0,
            M::Blink => c = brighter(base, if (ph * 3.0).sin() > 0.0 { 1.5 } else { 0.7 }),
            M::Shake => at = jitter(2.0),
        }
        let p = self.kill.map(|t| t / KILL);
        let mut shape = Some(x.shape);
        let mut bits = 0.0;
        if let Some(p) = p {
            match x.on_kill {
                K::Pulse => k *= 1.0 + (p * PI).sin(),
                K::Explosion => {
                    k *= if p < 0.5 {
                        1.0 + p * 4.0
                    } else {
                        3.0 - (p - 0.5) * 4.0
                    };
                    alpha *= 1.0 - 0.5 * (p * PI).sin();
                }
                K::Rotate => rot += (1.0 - (1.0 - p).powi(3)) * TAU,
                K::Shake => {
                    let j = jitter(10.0 * (1.0 - p));
                    at = [at[0] + j[0], at[1] + j[1]];
                }
                K::XFlash => {
                    if p < 0.4 {
                        shape = None;
                        c = [1.0, 0.0, 0.0];
                    } else {
                        c = brighter(base, 1.5);
                    }
                }
                K::Shatter => {
                    shape = None;
                    bits = if p < 0.3 {
                        p / 0.3
                    } else if p < 0.7 {
                        1.0
                    } else {
                        1.0 - (p - 0.7) / 0.3
                    };
                }
                K::MultiPulse => {
                    let w = (p * PI * 6.0).sin().abs() * (1.0 - p);
                    k *= 1.0 + 0.8 * w;
                    c = brighter(base, 1.0 + 0.5 * w);
                }
                K::NeonWave => c = hue(p),
                K::None | K::RainbowWave | K::XOverlay => (),
            }
        }

        unsafe {
            d.SetTarget(to);
            d.BeginDraw();
            d.Clear(None);
            let pen = Pen {
                d,
                brush: d.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?,
            };
            let move_to = Matrix3x2 {
                M31: at[0].round(),
                M32: at[1].round(),
                ..Matrix3x2::identity()
            };
            let turn = Matrix3x2::rotation_around(rot.to_degrees(), Vector2 { X: C, Y: C });
            d.SetTransform(&(turn * move_to));
            let straight = rot == 0.0;
            d.SetAntialiasMode(if straight {
                D2D1_ANTIALIAS_MODE_ALIASED
            } else {
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE
            });
            // 伸长时从中间空隙的外沿往外长，空隙不变
            let (g, l) = (x.gap, (x.size + x.gap) * k - x.gap);
            if let Some(shape) = shape {
                // 先画实的，再整个变淡：描边不会从颜色底下透出来，线叠着线也不会变深
                if alpha < 0.999 {
                    d.PushLayer(
                        &D2D1_LAYER_PARAMETERS1 {
                            contentBounds: D2D_RECT_F {
                                right: SIDE as f32,
                                bottom: SIDE as f32,
                                ..Default::default()
                            },
                            maskTransform: Matrix3x2::identity(),
                            opacity: alpha,
                            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                            ..Default::default()
                        },
                        None,
                    );
                }
                let both = [(x.outline, [0.0; 3]), (0.0, c)];
                for &(grow, color) in &both[usize::from(x.outline <= 0.0)..] {
                    pen.color(color, 1.0);
                    let t = thick.round().max(1.0);
                    match shape {
                        S::Cross | S::T => {
                            pen.rect(C - t / 2.0, C + g, t, l, grow);
                            pen.rect(C - g - l, C - t / 2.0, l, t, grow);
                            pen.rect(C + g, C - t / 2.0, l, t, grow);
                            if shape == S::Cross {
                                pen.rect(C - t / 2.0, C - g - l, t, l, grow);
                            }
                        }
                        S::Circle => {
                            d.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            pen.ring(x.size * k, t + grow * 2.0);
                        }
                        S::Dot => {
                            d.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            pen.disc(thick * k / 2.0 + grow);
                        }
                        S::Custom => {
                            let cell = x.thickness * k;
                            let n = x.custom.len() as f32;
                            for (j, row) in x.custom.iter().enumerate() {
                                let half = row.len() as f32 / 2.0;
                                for (i, _) in row.bytes().enumerate().filter(|v| v.1 == b'1') {
                                    pen.rect(
                                        C + (i as f32 - half) * cell,
                                        C + (j as f32 - n / 2.0) * cell,
                                        cell,
                                        cell,
                                        grow,
                                    );
                                }
                            }
                        }
                    }
                    if x.dot && shape != S::Dot {
                        pen.rect(C - t / 2.0, C - t / 2.0, t, t, grow);
                    }
                }
                if alpha < 0.999 {
                    d.PopLayer();
                }
            }
            d.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            if let Some(p) = p {
                // 点和自绘准心没有线长，按看上去的大小来
                let size = match x.shape {
                    S::Dot => 10.0,
                    S::Custom => x.thickness * x.custom.len() as f32 / 2.0,
                    _ => x.size + x.gap,
                }
                .max(8.0);
                match x.on_kill {
                    K::XFlash if p < 0.4 => {
                        pen.color(c, alpha);
                        let s = size * 0.75;
                        pen.line([-s, -s], [s, s], thick);
                        pen.line([-s, s], [s, -s], thick);
                    }
                    K::XOverlay => {
                        // 四道斜线从里往外甩出去，边走边淡
                        let e = 1.0 - (1.0 - p).powi(3);
                        pen.color(base, alpha * (1.0 - p).powf(0.7));
                        let (a, b) = (size * (0.35 + 0.65 * e), size * (0.7 + 0.9 * e));
                        for [sx, sy] in [[1.0, 1.0], [-1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]] {
                            let q = std::f32::consts::FRAC_1_SQRT_2;
                            pen.line([a * q * sx, a * q * sy], [b * q * sx, b * q * sy], thick);
                        }
                    }
                    K::RainbowWave => {
                        pen.color(hue(p), alpha * (1.0 - p));
                        pen.ring(4.0 + p * 40.0, 2.0);
                    }
                    K::NeonWave => {
                        for i in 0..3 {
                            let q = p * 1.4 - i as f32 * 0.2;
                            if (0.0..1.0).contains(&q) {
                                pen.color(hue(p), alpha * (1.0 - q));
                                pen.ring(4.0 + q * 40.0, (thick * (1.0 - q)).max(1.0));
                            }
                        }
                    }
                    K::Shatter => {
                        pen.color(base, alpha);
                        let half = (size / 5.0).max(2.0);
                        for &[bx, by, a] in &self.bits {
                            let a = a + bits * PI;
                            let m = [bx * size * bits, by * size * bits];
                            let v = [a.cos() * half, a.sin() * half];
                            pen.line(
                                [m[0] - v[0], m[1] - v[1]],
                                [m[0] + v[0], m[1] + v[1]],
                                (thick - 1.0).max(1.0),
                            );
                        }
                    }
                    _ => (),
                }
            }
            let r = d.EndDraw(None, None);
            d.SetTarget(None);
            r
        }
    }
}
