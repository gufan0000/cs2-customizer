//! 自带的击杀图标「帆刃」：没装任何素材时也有得用。不是图片，每一帧现画，所以怎么放大都清楚，
//! 颜色跟着选的屏幕特效走。画法和设置界面的预览（apps/ui/src/fx.ts 的 emblem）一致，改一边要改另一边。
use std::f32::consts::TAU;
use windows::{
    core::{w, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

/// 1080 高的屏幕上，放大 1 倍时画布多大
pub const SIDE: f32 = 680.0;
/// 亮多久才开始退
const HOLD: f32 = 1.5;
const FADE: f32 = 0.35;
pub const LAST: f32 = HOLD + FADE;

type Rgb = [f32; 3];
const WHITE: Rgb = [1.0; 3];

pub struct Shot {
    pub streak: u32,
    pub headshot: bool,
    /// 放出来多久了，秒
    pub t: f32,
    pub alpha: f32,
    /// 要不要慢慢退
    pub fade: bool,
    pub a: Rgb,
    pub b: Rgb,
}

struct Pen<'a> {
    d: &'a ID2D1DeviceContext,
    f: ID2D1Factory,
    alpha: f32,
}
const fn at(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn round(r: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: at(0.0, 0.0),
        radiusX: r,
        radiusY: r,
    }
}
/// 先冲后稳
fn ease(v: f32) -> f32 {
    1.0 - (1.0 - v.clamp(0.0, 1.0)).powi(4)
}

impl Pen<'_> {
    fn color(&self, c: Rgb, a: f32) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: c[0],
            g: c[1],
            b: c[2],
            a: (a * self.alpha).clamp(0.0, 1.0),
        }
    }
    fn solid(&self, c: Rgb, a: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.d.CreateSolidColorBrush(&self.color(c, a), None) }
    }
    fn stops(&self, s: &[(f32, Rgb, f32)]) -> Result<ID2D1GradientStopCollection> {
        let v: Vec<_> = s
            .iter()
            .map(|&(position, c, a)| D2D1_GRADIENT_STOP {
                position,
                color: self.color(c, a),
            })
            .collect();
        // 用老接口：新的那个还要填颜色空间
        let old: &ID2D1RenderTarget = self.d;
        unsafe { old.CreateGradientStopCollection(&v, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }
    fn line(
        &self,
        from: Vector2,
        to: Vector2,
        s: &[(f32, Rgb, f32)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: from,
            endPoint: to,
        };
        unsafe { self.d.CreateLinearGradientBrush(&p, None, &self.stops(s)?) }
    }
    /// 一团从中间往外淡的光
    fn glow(&self, r: f32, s: &[(f32, Rgb, f32)]) -> Result<()> {
        let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            radiusX: r,
            radiusY: r,
            ..Default::default()
        };
        unsafe {
            let b = self
                .d
                .CreateRadialGradientBrush(&p, None, &self.stops(s)?)?;
            self.d.FillEllipse(&round(r), &b);
        }
        Ok(())
    }
    /// 从 `from` 起，一段段接下去：两个点是曲线（拐点、终点），一个点是直线
    fn shape(
        &self,
        from: Vector2,
        parts: &[&[Vector2]],
        closed: bool,
    ) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.f.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(from, D2D1_FIGURE_BEGIN_FILLED);
            for p in parts {
                match *p {
                    [to] => s.AddLine(*to),
                    [mid, to] => s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: *mid,
                        point2: *to,
                    }),
                    _ => (),
                }
            }
            s.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            s.Close()?;
            Ok(g)
        }
    }
}

impl Shot {
    pub fn over(&self) -> bool {
        self.t >= if self.fade { LAST } else { HOLD }
    }

    /// 画满一张边长 `side` 的方画布
    pub fn draw(
        &self,
        d: &ID2D1DeviceContext,
        words: &IDWriteFactory,
        to: &ID2D1Bitmap1,
        side: f32,
    ) -> Result<()> {
        unsafe {
            d.SetTarget(to);
            d.BeginDraw();
            d.Clear(None);
            d.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let done = self.paint(d, words, side);
            let end = d.EndDraw(None, None);
            d.SetTransform(&Matrix3x2::identity());
            d.SetTarget(None);
            done.and(end)
        }
    }
    unsafe fn paint(
        &self,
        d: &ID2D1DeviceContext,
        words: &IDWriteFactory,
        side: f32,
    ) -> Result<()> {
        let (t, a, b) = (self.t, self.a, self.b);
        let n = self.streak.clamp(1, 5);
        let five = n == 5;
        let out = if self.fade {
            ((t - HOLD) / FADE).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let x = Pen {
            d,
            f: d.GetFactory()?,
            alpha: self.alpha * (1.0 - out),
        };
        let faint = Pen {
            d,
            f: x.f.clone(),
            alpha: x.alpha,
        };
        let spin = if five {
            (1.0 - ease(t / 0.9)) * -2.6
        } else {
            (1.0 - ease(t / 0.5)) * -0.5
        };
        let k =
            side / SIDE * (1.0 + out * 0.25) * (1.0 + 0.16 * (-t * 9.0).exp() * (t * 30.0).cos());
        let base = Matrix3x2::scale(k, k) * Matrix3x2::translation(side / 2.0, side / 2.0);
        let turn = |r: f32| Matrix3x2::rotation(r.to_degrees()) * base;
        d.SetTransform(&base);

        // 垫一层暗底，亮画面上也看得清
        let dark = [0.031, 0.024, 0.039];
        x.glow(
            190.0,
            &[(0.2, dark, 0.72), (0.6, dark, 0.5), (1.0, dark, 0.0)],
        )?;
        let hit = (-t * 3.4).exp();
        x.glow(
            if five { 270.0 } else { 190.0 },
            &[
                (0.03, a, 0.3 * hit + 0.26),
                (0.5, a, 0.16 * hit + 0.07),
                (1.0, a, 0.0),
            ],
        )?;
        let rays = if five { 14 } else { 5 + n };
        for i in 0..rays {
            let f = i as f32;
            let dir = f / rays as f32 * TAU + t * 0.12 + f * f;
            let len = (130.0 + (i * 53 % 90) as f32)
                * (0.6 + ease(t / 0.3) * 0.5)
                * if five { 1.35 } else { 1.0 };
            let w = 0.012 + (i % 3) as f32 * 0.008;
            let p = |r: f32| at(r.cos() * len, r.sin() * len);
            let lit = 0.55 * hit + if five { 0.1 } else { 0.03 };
            let brush = x.line(at(0.0, 0.0), p(dir), &[(0.25, b, lit), (1.0, a, 0.0)])?;
            let ray = x.shape(at(0.0, 0.0), &[&[p(dir - w)], &[p(dir + w)]], true)?;
            d.FillGeometry(&ray, &brush, None);
        }
        // 扩散圈
        for (late, much) in [(0.0, 1.0), (0.09, 0.7)] {
            let v = (t - late) / 0.55;
            if v > 0.0 && v < 1.0 {
                let left = 1.0 - v;
                let brush = x.solid(b, left * left * much)?;
                d.DrawEllipse(
                    &round(40.0 + ease(v) * 185.0),
                    &brush,
                    9.0 * left + 0.5,
                    None,
                );
            }
        }
        // 底环与刻度
        d.SetTransform(&turn(-spin * 0.6 + t * 0.05));
        d.DrawEllipse(&round(160.0), &x.solid(WHITE, 0.22)?, 1.2, None);
        let (small, big) = (x.solid(WHITE, 0.2)?, x.solid(a, 0.95)?);
        for i in 0..60 {
            let (s, c) = (i as f32 / 60.0 * TAU).sin_cos();
            let (r, brush, wide) = if i % 12 == 0 {
                (174.0, &big, 3.0)
            } else {
                (165.0, &small, 1.0)
            };
            d.DrawLine(
                at(c * 160.0, s * 160.0),
                at(c * r, s * r),
                brush,
                wide,
                None,
            );
        }

        // 五片帆，几杀亮几片
        let foot = at(-2.0, -37.0);
        let tip = at(-17.0, -150.0);
        let sail = x.shape(
            foot,
            &[
                &[tip],
                &[at(44.0, -118.0), at(66.0, -58.0)],
                &[at(45.0, -68.0), at(29.0, -57.0)],
                &[at(12.0, -44.0), foot],
            ],
            true,
        )?;
        let fold = x.shape(
            foot,
            &[
                &[tip],
                &[at(16.0, -104.0), at(14.0, -62.0)],
                &[at(9.0, -46.0), foot],
            ],
            true,
        )?;
        let edge = x.shape(foot, &[&[tip], &[at(44.0, -118.0), at(66.0, -58.0)]], false)?;
        let crease = x.shape(tip, &[&[at(16.0, -104.0), at(14.0, -62.0)]], false)?;
        for i in 0..5 {
            let on = i < n;
            let fresh = five || i == n - 1;
            let fly = if fresh { 1.0 - ease(t / 0.2) } else { 0.0 };
            d.SetTransform(
                &(Matrix3x2::translation(0.0, -fly * 190.0)
                    * Matrix3x2::rotation(i as f32 * 72.0)
                    * turn(spin)),
            );
            if !on {
                d.FillGeometry(&sail, &x.solid([0.039, 0.031, 0.047], 0.5)?, None);
                d.DrawGeometry(&sail, &x.solid(WHITE, 0.26)?, 1.2, None);
                continue;
            }
            let x = Pen {
                alpha: faint.alpha * (1.0 - fly * 0.4),
                f: faint.f.clone(),
                d,
            };
            // 外面一圈光晕，几道越来越窄的描边叠出来
            for (wide, much) in [(34.0, 0.06), (22.0, 0.09), (11.0, 0.16)] {
                d.DrawGeometry(&sail, &x.solid(a, much)?, wide, None);
            }
            let lit = x.line(
                at(-14.0, -146.0),
                at(50.0, -46.0),
                &[
                    (0.0, WHITE, 1.0),
                    (0.3, b, 1.0),
                    (0.62, a, 1.0),
                    (1.0, a.map(|v| v * 0.55), 1.0),
                ],
            )?;
            d.FillGeometry(&sail, &lit, None);
            let shade = x.line(
                at(-16.0, -146.0),
                at(14.0, -40.0),
                &[
                    (0.0, [0.427, 0.396, 0.447], 1.0),
                    (0.35, [0.169, 0.149, 0.184], 1.0),
                    (1.0, [0.059, 0.047, 0.071], 1.0),
                ],
            )?;
            d.FillGeometry(&fold, &shade, None);
            d.DrawGeometry(&edge, &x.solid(WHITE, 1.0)?, 2.2, None);
            d.DrawGeometry(&crease, &x.solid(b, 0.8)?, 1.0, None);
            if fresh && t < 0.5 {
                d.FillGeometry(&sail, &x.solid(WHITE, (-t * 9.0).exp())?, None);
            }
        }

        // 中心：几杀写几，爆头换成准星
        d.SetTransform(&base);
        d.FillEllipse(&round(31.0), &x.solid([0.047, 0.039, 0.055], 1.0)?);
        let rim = if self.headshot { WHITE } else { a };
        d.DrawEllipse(&round(31.0), &x.solid(rim, 1.0)?, 2.5, None);
        if self.headshot {
            let brush = x.solid(b, 1.0)?;
            d.DrawEllipse(&round(12.0), &brush, 3.0, None);
            for (u, v) in [(0.0, -1.0), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0)] {
                d.DrawLine(
                    at(u * 7.0, v * 7.0),
                    at(u * 20.0, v * 20.0),
                    &brush,
                    3.0,
                    None,
                );
            }
        } else {
            let f = words.CreateTextFormat(
                w!("Bahnschrift"),
                None,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_CONDENSED,
                40.0,
                w!("en-us"),
            )?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let digit = [b'0' as u16 + n as u16];
            let l = words.CreateTextLayout(&digit, &f, 60.0, 60.0)?;
            d.DrawTextLayout(
                at(-30.0, -30.0),
                &l,
                &x.solid(WHITE, 1.0)?,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }
}
