//! 三种带字的卡片：角落小提示、道具瞄点菜单、瞄点图。配色和设置界面一致。
//! 平时一动不动，只在淡入淡出时重画。尺寸都按 1080 高的屏幕写，别的分辨率按比例放大。
use crate::{gpu::Gpu, icon::Pixels, Guide, Menu};
use model::Corner;
use std::time::{Duration, Instant};
use windows::{
    core::{w, Interface, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
    },
};
use windows_numerics::Vector2;

const FADE: Duration = Duration::from_millis(140);
const INK: [f32; 3] = [0.96, 0.95, 0.93];
const DIM: [f32; 3] = [0.64, 0.62, 0.59];
const PANE: [f32; 3] = [0.055, 0.05, 0.067];
const ACCENT: [f32; 3] = [1.0, 0.29, 0.16];

pub enum What {
    Hint(String, Corner),
    Menu(Menu),
    Guide(Guide),
}
pub struct Card {
    pub what: What,
    from: Instant,
    until: Option<Instant>,
}
impl Card {
    pub fn new(what: What, now: Instant) -> Self {
        let until = match &what {
            What::Hint(..) => Some(now + Duration::from_millis(2200)),
            What::Menu(_) => None,
            What::Guide(g) => Some(now + Duration::from_millis(g.ms.clamp(500, 600_000).into())),
        };
        Self {
            what,
            from: now,
            until,
        }
    }
    /// 从已经在的位置接着：换菜单内容时不重新淡入
    pub fn swap(self, old: &Self) -> Self {
        Self {
            from: old.from,
            ..self
        }
    }
    pub fn close(&mut self, now: Instant) {
        let end = now + FADE;
        self.until = Some(self.until.map_or(end, |u| u.min(end)));
    }
    pub fn over(&self, now: Instant) -> bool {
        self.until.is_some_and(|u| now >= u)
    }
    pub fn fading(&self, now: Instant) -> bool {
        now < self.from + FADE || self.until.is_some_and(|u| now + FADE >= u)
    }
    /// 过多久要醒来开始淡出
    pub fn sleep(&self, now: Instant) -> Option<Duration> {
        Some((self.until? - FADE).saturating_duration_since(now))
    }
    fn alpha(&self, now: Instant) -> f32 {
        let part = |d: Duration| (d.as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        let out = self
            .until
            .map_or(1.0, |u| part(u.saturating_duration_since(now)));
        part(now.saturating_duration_since(self.from)).min(out)
    }
}

pub type Pictures = [Option<ID2D1Bitmap1>; 2];

/// 画字用的，和显卡设备无关
pub struct Pen(pub IDWriteFactory);
impl Pen {
    pub fn new() -> Result<Self> {
        unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.map(Self)
    }
    fn text(&self, s: &str, size: f32, bold: bool, wide: f32) -> Result<IDWriteTextLayout> {
        unsafe {
            let weight = if bold {
                DWRITE_FONT_WEIGHT_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let f = self.0.CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-cn"),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            // 名字太长就用省略号收尾
            let dots = self.0.CreateEllipsisTrimmingSign(&f)?;
            let trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            f.SetTrimming(&trim, &dots)?;
            let s: Vec<u16> = s.encode_utf16().collect();
            self.0.CreateTextLayout(&s, &f, wide, size * 2.0)
        }
    }
}
fn width(l: &IDWriteTextLayout) -> f32 {
    let mut m = DWRITE_TEXT_METRICS::default();
    let _ = unsafe { l.GetMetrics(&mut m) };
    m.width
}

/// 瞄点图送进显卡
pub fn bitmap(gpu: &Gpu, p: &Pixels) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_R8G8B8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    let size = D2D_SIZE_U {
        width: p.w,
        height: p.h,
    };
    unsafe {
        gpu.d2d
            .CreateBitmap(size, Some(p.rgba.as_ptr().cast()), p.w * 4, &props)
    }
}

fn color(c: [f32; 3], a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c[0],
        g: c[1],
        b: c[2],
        a,
    }
}
fn rect([left, top, w, h]: [f32; 4]) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

struct Paint<'a> {
    d: &'a ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
}
impl Paint<'_> {
    fn round(&self, at: [f32; 4], r: f32, c: [f32; 3], a: f32) {
        let r = D2D1_ROUNDED_RECT {
            rect: rect(at),
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.brush.SetColor(&color(c, a));
            self.d.FillRoundedRectangle(&r, &self.brush);
        }
    }
    fn text(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: [f32; 3]) {
        unsafe {
            self.brush.SetColor(&color(c, 1.0));
            let at = Vector2 { X: x, Y: y };
            self.d
                .DrawTextLayout(at, l, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
}

/// 排好版：放在屏幕哪里、多大，以及怎么画
pub struct Plan {
    pub at: [f32; 2],
    pub size: [u32; 2],
    k: f32,
    text: Vec<(IDWriteTextLayout, [f32; 2], [f32; 3])>,
    /// 圆角方块：位置、圆角、颜色、浓淡
    box_: Vec<([f32; 4], f32, [f32; 3], f32)>,
    pics: Vec<(usize, [f32; 4])>,
    opacity: f32,
}

impl Plan {
    pub fn new(pen: &Pen, what: &What, pics: &Pictures, [w, h]: [u32; 2]) -> Result<Self> {
        let (sw, sh) = (w as f32, h as f32);
        let k = sh / 1080.0;
        let mut p = Self {
            at: [0.0; 2],
            size: [1, 1],
            k,
            text: vec![],
            box_: vec![],
            pics: vec![],
            opacity: 1.0,
        };
        let gap = 40.0 * k;
        match what {
            What::Hint(s, corner) => {
                let t = pen.text(s, 18.0 * k, true, 640.0 * k)?;
                let (w, h) = (width(&t).min(640.0 * k).ceil() + 38.0 * k, 46.0 * k);
                p.box_.push(([0.0, 0.0, w, h], 8.0 * k, PANE, 0.9));
                p.box_
                    .push(([0.0, 11.0 * k, 4.0 * k, h - 22.0 * k], 2.0 * k, ACCENT, 1.0));
                p.text.push((t, [19.0 * k, 10.5 * k], INK));
                p.size([w, h]);
                let (right, bottom) = match corner {
                    Corner::TopLeft => (false, false),
                    Corner::TopRight => (true, false),
                    Corner::BottomLeft => (false, true),
                    Corner::BottomRight => (true, true),
                };
                // 躲开游戏自己的血量和子弹
                let low = 120.0 * k;
                p.at = [
                    if right { sw - w - gap } else { gap },
                    if bottom { sh - h - low } else { low },
                ];
            }
            What::Menu(m) => {
                let (w, row) = (340.0 * k, 44.0 * k);
                let mut y = 58.0 * k;
                let title = pen.text(&m.title, 17.0 * k, true, w - 40.0 * k)?;
                p.text.push((title, [20.0 * k, 18.0 * k], DIM));
                for (n, item) in m.items.iter().take(9).enumerate() {
                    let key = pen.text(&(n + 1).to_string(), 17.0 * k, true, 30.0 * k)?;
                    let side = 30.0 * k;
                    p.box_.push(([20.0 * k, y, side, side], 6.0 * k, INK, 0.13));
                    let x = 20.0 * k + (side - width(&key)) / 2.0;
                    p.text.push((key, [x, y + 3.0 * k], INK));
                    let t = pen.text(item, 19.0 * k, true, w - 84.0 * k)?;
                    p.text.push((t, [64.0 * k, y + 1.5 * k], INK));
                    y += row;
                }
                let foot = pen.text(&m.foot, 14.0 * k, false, w - 40.0 * k)?;
                p.text.push((foot, [20.0 * k, y + 4.0 * k], DIM));
                let h = y + 38.0 * k;
                p.box_.insert(0, ([0.0, 0.0, w, h], 10.0 * k, PANE, 0.95));
                p.size([w, h]);
                p.opacity = m.opacity;
                // 靠左放，正中间留给准心
                p.at = [gap, (sh - h) / 2.0];
            }
            What::Guide(g) => {
                let pic = 350.0 * k * g.scale.clamp(0.1, 4.0);
                let (pad, top) = (12.0 * k, 46.0 * k);
                let mut high: f32 = 0.0;
                for (i, (b, name)) in pics.iter().zip(["站这里", "瞄这里"]).enumerate() {
                    let x = pad + i as f32 * (pic + pad);
                    let size = b.as_ref().map(|b| unsafe { b.GetSize() });
                    let ph = size.map_or(pic * 0.5625, |s| pic * s.height / s.width.max(1.0));
                    p.pics.push((i, [x, top, pic, ph]));
                    high = high.max(ph);
                    let t = pen.text(name, 17.0 * k, true, pic)?;
                    p.text.push((t, [x + 2.0 * k, 12.0 * k], INK));
                }
                let (w, h) = (pic * 2.0 + pad * 3.0, top + high + pad);
                let title = pen.text(&g.title, 15.0 * k, false, (pic - 80.0 * k).max(1.0))?;
                let x = w - pad - width(&title).min(pic - 80.0 * k);
                p.text.push((title, [x, 14.0 * k], DIM));
                p.box_.push(([0.0, 0.0, w, h], 10.0 * k, PANE, 0.94));
                p.size([w, h]);
                p.opacity = g.opacity;
                // 默认右下角，怎么拖也不出屏幕
                p.at = [
                    (sw - w - 100.0 * k + g.x * k).clamp(0.0, (sw - w).max(0.0)),
                    (sh - h - 100.0 * k + g.y * k).clamp(0.0, (sh - h).max(0.0)),
                ];
            }
        }
        p.at = p.at.map(f32::round);
        Ok(p)
    }
    fn size(&mut self, s: [f32; 2]) {
        self.size = s.map(|v| v.ceil() as u32);
    }

    pub fn draw(
        &self,
        d: &ID2D1DeviceContext,
        to: &ID2D1Bitmap1,
        pics: &Pictures,
        card: &Card,
        now: Instant,
    ) -> Result<()> {
        unsafe {
            d.SetTarget(to);
            d.BeginDraw();
            d.Clear(None);
            d.SetTransform(&windows_numerics::Matrix3x2::identity());
            d.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            // 透明底上不能用彩边的字
            d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let all = [0.0, 0.0, self.size[0] as f32, self.size[1] as f32];
            d.PushLayer(
                &D2D1_LAYER_PARAMETERS1 {
                    contentBounds: rect(all),
                    maskTransform: windows_numerics::Matrix3x2::identity(),
                    opacity: card.alpha(now) * self.opacity,
                    ..Default::default()
                },
                None,
            );
            let p = Paint {
                d,
                brush: d.CreateSolidColorBrush(&Default::default(), None)?,
            };
            for &(at, r, c, a) in &self.box_ {
                p.round(at, r, c, a);
            }
            for &(i, at) in &self.pics {
                match &pics[i] {
                    Some(b) => d.DrawBitmap(
                        &b.cast::<ID2D1Bitmap>()?,
                        Some(&rect(at)),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    ),
                    None => p.round(at, 4.0 * self.k, INK, 0.06),
                }
            }
            for (l, [x, y], c) in &self.text {
                p.text(l, *x, *y, *c);
            }
            d.PopLayer();
            let r = d.EndDraw(None, None);
            d.SetTarget(None);
            r
        }
    }
}
