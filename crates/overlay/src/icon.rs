//! 击杀图标：一张图集按帧放，放完停一会儿再淡掉。素材格式见 crates/library/docs/素材目录.md
use crate::{
    blade::{self, Shot},
    card,
    gpu::{Gpu, Tex},
};
use model::{IconLook, KillIcon};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct3D11::{ID3D11Texture2D, D3D11_TEXTURE2D_DESC},
};

const FADE: f32 = 0.35;
/// 亮起来多快
const RISE: f32 = 0.1;
/// 1080 高的屏幕上，放大 1 倍时图标多宽。素材做得多大都按这个来，换一套不会忽大忽小
const WIDE: f32 = 350.0;

#[derive(Clone, Deserialize)]
pub struct Meta {
    frame_width: u32,
    frame_height: u32,
    frames: u32,
    cols: u32,
    #[serde(default = "thirty")]
    fps: f32,
    #[serde(default = "half")]
    hold_seconds: f32,
}
fn thirty() -> f32 {
    30.0
}
fn half() -> f32 {
    0.5
}

/// 解码好、还没送进显卡的图
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}
impl Pixels {
    pub fn open(path: &Path) -> Option<Self> {
        let r = image::ImageReader::open(path).ok()?;
        Self::from(r.with_guessed_format().ok()?.decode().ok()?)
    }
    /// 比 4K 屏还大的照片先缩小，不占那么多显存
    pub fn photo(path: &Path) -> Option<Self> {
        let r = image::ImageReader::open(path).ok()?;
        let im = r.with_guessed_format().ok()?.decode().ok()?;
        Self::from(if im.width().max(im.height()) > 3840 {
            im.thumbnail(3840, 3840)
        } else {
            im
        })
    }
    fn from(im: image::DynamicImage) -> Option<Self> {
        let mut im = im.into_rgba8();
        for p in im.pixels_mut() {
            let a = u16::from(p.0[3]);
            for c in &mut p.0[..3] {
                *c = ((u16::from(*c) * a + 127) / 255) as u8;
            }
        }
        let (w, h) = im.dimensions();
        (w > 0 && h > 0 && w <= 16384 && h <= 16384).then(|| Self {
            w,
            h,
            rgba: im.into_raw(),
        })
    }
}

/// 一档图标：图集说明和像素
pub struct Loaded {
    dir: PathBuf,
    name: String,
    /// 空 = 文件坏了
    sheet: Option<(Meta, Pixels)>,
}
/// 解码一档，十几毫秒，放在别的线程做
pub fn load((dir, name): (PathBuf, String)) -> Loaded {
    let sheet = (|| {
        let json = fs::read(dir.join(format!("{name}.json"))).ok()?;
        let m: Meta = serde_json::from_slice(&json).ok()?;
        let px = Pixels::open(&dir.join(format!("{name}.png")))?;
        let mul = |a: u32, b: u32| u64::from(a) * u64::from(b);
        let fits = m.frames > 0
            && m.cols > 0
            && m.frame_width > 0
            && m.frame_height > 0
            && mul(m.cols, m.frame_width) <= u64::from(px.w)
            && mul(m.frames.div_ceil(m.cols), m.frame_height) <= u64::from(px.h);
        fits.then_some((m, px))
    })();
    Loaded { dir, name, sheet }
}

struct Sheet {
    meta: Meta,
    size: [f32; 2],
    tex: Tex,
}
enum Playing {
    Sheet { name: String, t: f32 },
    Blade(Shot),
}
impl Playing {
    fn name(&self) -> Option<&String> {
        match self {
            Self::Sheet { name, .. } => Some(name),
            Self::Blade(_) => None,
        }
    }
}

/// 一整套十档全放显存要一两百兆，所以只备着下一次击杀可能用到的那两档
#[derive(Default)]
pub struct Icon {
    pub look: KillIcon,
    dir: Option<PathBuf>,
    /// 这一套里有哪几档
    has: Vec<String>,
    sheets: HashMap<String, Sheet>,
    /// 该备着的
    need: Vec<String>,
    loading: Vec<String>,
    /// 图还没解码完时来的击杀，解完补上
    late: Option<(u32, bool)>,
    now: Option<Playing>,
    /// 自带图标的两种颜色，跟着屏幕特效
    pub ink: [[f32; 3]; 2],
}

impl Icon {
    pub fn new(look: KillIcon) -> Self {
        Self {
            look,
            ..Default::default()
        }
    }
    /// 换一套
    pub fn aim(&mut self, dir: Option<&Path>) {
        let dir = dir.filter(|_| self.look.on).map(Path::to_owned);
        if self.dir == dir {
            return;
        }
        *self = Self {
            ink: self.ink,
            ..Self::new(std::mem::take(&mut self.look))
        };
        if let Some(d) = &dir {
            self.has = (1..=5)
                .flat_map(|n| [format!("{n}"), format!("{n}hs")])
                .filter(|n| {
                    ["png", "json"]
                        .iter()
                        .all(|e| d.join(format!("{n}.{e}")).is_file())
                })
                .collect();
        }
        self.dir = dir;
        self.expect(1);
    }
    /// 没有这一档就往下找它有的最高一档；那一档有爆头图就用爆头的
    fn pick(&self, streak: u32, headshot: bool) -> Option<String> {
        let hs = headshot && self.look.headshot;
        (1..=streak.clamp(1, 5))
            .rev()
            .flat_map(|n| [hs.then(|| format!("{n}hs")), Some(format!("{n}"))])
            .flatten()
            .find(|k| self.has.contains(k))
    }
    /// 接下来该是第几杀
    pub fn expect(&mut self, streak: u32) {
        self.need = [false, true]
            .iter()
            .filter_map(|hs| self.pick(streak, *hs))
            .collect();
        self.need.dedup();
    }
    /// 现在要去解码哪几档。用不上的顺便放掉
    pub fn todo(&mut self) -> Vec<(PathBuf, String)> {
        let Some(dir) = &self.dir else { return vec![] };
        let late = self.late.and_then(|(n, hs)| self.pick(n, hs));
        let now = self.now.as_ref().and_then(|p| p.name().cloned());
        let keep: Vec<_> = self.need.iter().cloned().chain(late).chain(now).collect();
        self.sheets.retain(|k, _| keep.contains(k));
        let mut out = vec![];
        for k in keep {
            if !self.sheets.contains_key(&k) && !self.loading.contains(&k) {
                self.loading.push(k.clone());
                out.push((dir.clone(), k));
            }
        }
        out
    }
    pub fn loaded(&mut self, gpu: &Gpu, l: Loaded) -> Result<()> {
        if self.dir.as_ref() != Some(&l.dir) {
            return Ok(());
        }
        self.loading.retain(|k| *k != l.name);
        if let Some((meta, px)) = l.sheet {
            let sheet = Sheet {
                meta,
                size: [px.w as f32, px.h as f32],
                tex: gpu.texture(px.w, px.h, &px.rgba)?,
            };
            self.sheets.insert(l.name, sheet);
        } else {
            self.has.retain(|k| *k != l.name);
        }
        if let Some((n, hs)) = self.late.take() {
            self.kill(n, hs);
        }
        Ok(())
    }
    fn place(&self) -> &IconLook {
        let l = &self.look;
        l.style
            .as_ref()
            .and_then(|s| l.per_style.get(s))
            .unwrap_or(&l.look)
    }

    pub fn kill(&mut self, streak: u32, headshot: bool) {
        if self.look.style.is_none() {
            self.now = Some(Playing::Blade(Shot {
                streak,
                headshot: headshot && self.look.headshot,
                t: 0.0,
                alpha: self.place().opacity,
                fade: self.look.fade,
                a: self.ink[0],
                b: self.ink[1],
            }));
            return;
        }
        let Some(name) = self.pick(streak, headshot) else {
            return;
        };
        self.expect(streak + 1);
        if self.sheets.contains_key(&name) {
            self.now = Some(Playing::Sheet { name, t: 0.0 });
        } else {
            self.late = Some((streak, headshot));
        }
    }
    pub fn stop(&mut self) {
        self.now = None;
        self.late = None;
    }
    pub fn playing(&self) -> bool {
        self.now.is_some() || self.late.is_some()
    }
    fn fps(&self, m: &Meta) -> f32 {
        // 「播多久」是改帧率做到的：两帧放五秒只有 0.4，几百帧放半秒会上千
        self.place().fps.unwrap_or(m.fps).clamp(0.1, 5000.0)
    }
    pub fn step(&mut self, dt: f32) {
        let (t, s) = match &mut self.now {
            None => return,
            Some(Playing::Blade(b)) => {
                b.t += dt;
                if b.over() {
                    self.now = None;
                }
                return;
            }
            Some(Playing::Sheet { name, t }) => {
                *t += dt;
                (*t, self.sheets.get(name))
            }
        };
        let fade = if self.look.fade { FADE } else { 0.0 };
        if s.is_none_or(|s| {
            t >= s.meta.frames as f32 / self.fps(&s.meta) + s.meta.hold_seconds + fade
        }) {
            self.now = None;
        }
    }
    /// 现在占哪一块：左、上、宽、高，屏幕像素
    pub fn rect(&self, w: u32, h: u32) -> Option<[f32; 4]> {
        let (l, k) = (self.place(), h as f32 / 1080.0);
        let size = match self.now.as_ref()? {
            Playing::Blade(_) => [blade::SIDE; 2],
            Playing::Sheet { name, .. } => {
                let m = &self.sheets.get(name)?.meta;
                let tall = m.frame_height as f32 / m.frame_width.max(1) as f32;
                [WIDE, WIDE * tall]
            }
        }
        .map(|v| (v * l.scale * k).round().clamp(1.0, 4096.0));
        Some([
            (w as f32 / 2.0 + l.x * k - size[0] / 2.0).round(),
            (h as f32 / 2.0 + l.y * k - size[1] / 2.0).round(),
            size[0],
            size[1],
        ])
    }
    /// 把当前这一帧铺满画布，画布就是 `rect` 那么大
    pub fn draw(&self, gpu: &Gpu, pen: &card::Pen, to: &ID3D11Texture2D) -> Result<()> {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        unsafe { to.GetDesc(&mut d) };
        let (t, s) = match &self.now {
            None => return Ok(()),
            Some(Playing::Blade(b)) => {
                return b.draw(&gpu.d2d, &pen.0, &gpu.canvas(&to.cast()?)?, d.Width as f32)
            }
            Some(Playing::Sheet { name, t }) => match self.sheets.get(name) {
                Some(s) => (*t, s),
                None => return Ok(()),
            },
        };
        let (m, fps) = (&s.meta, self.fps(&s.meta));
        let i = ((t * fps) as u32).min(m.frames - 1);
        let (x, y) = (i % m.cols * m.frame_width, i / m.cols * m.frame_height);
        // 往里缩半个像素，放大时不会渗进旁边一帧
        let src = [
            (x as f32 + 0.5) / s.size[0],
            (y as f32 + 0.5) / s.size[1],
            ((x + m.frame_width) as f32 - 0.5) / s.size[0],
            ((y + m.frame_height) as f32 - 0.5) / s.size[1],
        ];
        let over = t - (m.frames as f32 / fps + m.hold_seconds);
        let mut seen = (1.0 - over.max(0.0) / FADE).clamp(0.0, 1.0);
        if self.look.fade {
            seen = seen.min((t / RISE).min(1.0));
        }
        let all = [0.0, 0.0, 1.0, 1.0];
        gpu.begin(&gpu.target(to)?, d.Width, d.Height);
        let r = gpu.pic(&s.tex, all, src, seen * self.place().opacity, 0.0);
        gpu.end();
        r
    }
}
