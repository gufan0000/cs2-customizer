//! 窗口里的几块画面。每块一条交换链，没东西画时从窗口上摘下来，桌面合成器就不用管它。
use crate::{
    cross::{Cross, SIDE},
    fx::{Fx, Rng},
    gpu::{Gpu, Tex, FORMAT},
    icon::{self, Icon, Pixels},
    Look, Show,
};
use model::Rotation;
use std::{path::PathBuf, sync::mpsc::Sender};
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::ID2D1Bitmap1,
            Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D},
            DirectComposition::*,
            Dxgi::{Common::*, *},
        },
    },
};
use windows_numerics::Matrix3x2;

/// 别的线程解码好的图
pub enum Ready {
    Icons(icon::Loaded),
    Photo(PathBuf, Option<Pixels>),
}

/// 一块画面
struct Pane {
    visual: IDCompositionVisual2,
    swap: Option<IDXGISwapChain1>,
    size: [u32; 2],
    shown: bool,
}
impl Pane {
    fn new(dc: &IDCompositionDesktopDevice, root: &IDCompositionVisual2) -> Result<Self> {
        unsafe {
            let visual = dc.CreateVisual()?;
            // 后加的盖在上面
            root.AddVisual(&visual, false, None)?;
            Ok(Self {
                visual,
                swap: None,
                size: [0; 2],
                shown: false,
            })
        }
    }
    /// 准备好这么大的一张画布，返回要往上画的那张图
    fn open(&mut self, gpu: &Gpu, w: u32, h: u32) -> Result<ID3D11Texture2D> {
        let size = [w.clamp(1, 8192), h.clamp(1, 8192)];
        unsafe {
            if self.swap.is_none() || self.size != size {
                self.hide()?;
                self.swap = None;
                let f: IDXGIFactory2 = gpu.dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
                self.swap = Some(f.CreateSwapChainForComposition(
                    &gpu.dev,
                    &DXGI_SWAP_CHAIN_DESC1 {
                        Width: size[0],
                        Height: size[1],
                        Format: FORMAT,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                        BufferCount: 2,
                        Scaling: DXGI_SCALING_STRETCH,
                        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                        ..Default::default()
                    },
                    None,
                )?);
                self.size = size;
            }
            self.swap.as_ref().unwrap().GetBuffer(0)
        }
    }
    /// 画完亮出来。返回这块是不是刚挂上去（要提交一次合成）
    fn present(&mut self) -> Result<bool> {
        let swap = self.swap.as_ref().unwrap();
        unsafe { swap.Present(0, DXGI_PRESENT(0)).ok()? };
        let new = !self.shown;
        if new {
            unsafe { self.visual.SetContent(swap)? };
            self.shown = true;
        }
        Ok(new)
    }
    fn hide(&mut self) -> Result<bool> {
        let was = self.shown;
        if was {
            unsafe { self.visual.SetContent(None)? };
            self.shown = false;
        }
        Ok(was)
    }
    fn place(&self, x: f32, y: f32) -> Result<()> {
        unsafe {
            self.visual.SetOffsetX2(x)?;
            self.visual.SetOffsetY2(y)
        }
    }
}

struct Photo {
    path: PathBuf,
    tex: Tex,
    size: [u32; 2],
}

/// 显卡相关的一整套。设备丢了就整个扔掉重建
pub struct Stage {
    gpu: Gpu,
    dc: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    _root: IDCompositionVisual2,
    wide: Pane,
    photo: Pane,
    icon: Pane,
    cross: Pane,
    canvas: Option<ID2D1Bitmap1>,
    size: [u32; 2],
}

impl Stage {
    pub fn new(hwnd: HWND, size: [u32; 2]) -> Result<Self> {
        unsafe {
            let gpu = Gpu::new()?;
            let dc: IDCompositionDesktopDevice =
                DCompositionCreateDevice2(&gpu.dev.cast::<IDXGIDevice>()?)?;
            let target = dc.CreateTargetForHwnd(hwnd, true)?;
            let root = dc.CreateVisual()?;
            target.SetRoot(&root)?;
            let wide = Pane::new(&dc, &root)?;
            wide.visual
                .SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            Ok(Self {
                photo: Pane::new(&dc, &root)?,
                icon: Pane::new(&dc, &root)?,
                cross: Pane::new(&dc, &root)?,
                wide,
                gpu,
                dc,
                _target: target,
                _root: root,
                canvas: None,
                size,
            })
        }
    }
    pub fn resize(&mut self, size: [u32; 2]) -> bool {
        std::mem::replace(&mut self.size, size) != size
    }
}

/// 要画什么。不依赖显卡，设备重建也不丢
pub struct Scene {
    pub look: Look,
    fx: Fx,
    icon: Icon,
    cross: Cross,
    photo: Option<Photo>,
    photo_at: usize,
    rng: Rng,
    /// 解码线程的回信地址
    ready: Sender<Ready>,
    wake: crate::window::Wake,
    cross_dirty: bool,
    cross_visible: bool,
    /// 试一下被闪，还剩多久
    try_flash: f32,
    blind: bool,
    /// 有显卡资源，图可以解码了
    live: bool,
}

impl Scene {
    pub fn new(ready: Sender<Ready>, wake: crate::window::Wake) -> Self {
        Self {
            look: Look::default(),
            fx: Fx::new(Default::default(), Default::default()),
            icon: Icon::default(),
            cross: Cross::new(Default::default()),
            photo: None,
            photo_at: 0,
            rng: Rng::new(0x2545_f491),
            ready,
            wake,
            cross_dirty: true,
            cross_visible: false,
            try_flash: 0.0,
            blind: false,
            live: false,
        }
    }

    fn decode(&self, job: impl FnOnce(&dyn Fn(Ready)) + Send + 'static) {
        let (tx, wake) = (self.ready.clone(), self.wake.clone());
        // 开不出线程就算了，这次没有图而已
        let _ = std::thread::Builder::new()
            .name("overlay-decode".into())
            .spawn(move || {
                job(&|r| {
                    let _ = tx.send(r);
                    wake.set();
                })
            });
    }
    fn load_icons(&mut self) {
        if self.live {
            for job in self.icon.todo() {
                self.decode(move |send| send(Ready::Icons(icon::load(job))));
            }
        }
    }
    /// 挑好下一次被闪要用的图，先解码放着，被闪时马上能出
    fn next_photo(&mut self) {
        let l = &self.look;
        let n = l.flash_images.len();
        if !l.flash.on || n == 0 {
            self.photo = None;
            return;
        }
        self.photo_at = match l.flash.image_rotation {
            Rotation::Fixed => 0,
            Rotation::Sequence => (self.photo_at + 1) % n,
            // 不连着出同一张
            Rotation::Random if n > 1 => {
                (self.photo_at + 1 + (self.rng.f() * (n - 1) as f32) as usize % (n - 1)) % n
            }
            Rotation::Random => 0,
        };
        let path = l.flash_images[self.photo_at].clone();
        if self.photo.as_ref().is_none_or(|p| p.path != path) {
            self.decode(move |send| {
                let px = Pixels::photo(&path);
                send(Ready::Photo(path, px))
            });
        }
    }

    /// `aspect` 是屏幕宽高比
    pub fn apply(&mut self, what: Show, aspect: f32) {
        match what {
            Show::Look(l) => {
                let old = std::mem::replace(&mut self.look, *l);
                let l = &self.look;
                self.fx.look = l.effects.clone();
                self.fx.flash = l.flash.clone();
                if old.crosshair != l.crosshair {
                    self.cross.look = l.crosshair.clone();
                    self.cross_dirty = true;
                }
                let photos = old.flash_images != l.flash_images
                    || old.flash.on != l.flash.on
                    || old.flash.image_rotation != l.flash.image_rotation;
                self.icon.look = l.icon.clone();
                self.icon.aim(l.icon_dir.as_deref());
                if !l.flash.on {
                    self.fx.clear_flash();
                }
                if photos {
                    self.photo_at = 0;
                }
                if self.live && photos {
                    self.next_photo();
                }
                self.load_icons();
            }
            Show::Kill {
                streak, headshot, ..
            } => {
                if self.look.effects.on {
                    self.fx.kill(streak, headshot, aspect);
                }
                if self.look.icon.on {
                    self.icon.kill(streak, headshot);
                    self.load_icons();
                }
                if self.look.crosshair.on {
                    self.cross.kill();
                }
            }
            Show::Flash { on } => self.blind(on),
            Show::FlashPreview { ms } => {
                self.try_flash = ms.min(5000) as f32 / 1000.0;
                self.blind(true);
            }
            Show::Clear => {
                self.try_flash = 0.0;
                self.blind = false;
                self.fx.clear_flash();
                self.icon.expect(1);
                self.load_icons();
            }
        }
    }
    fn blind(&mut self, on: bool) {
        self.blind = on;
        self.fx.flashed(on);
    }
    pub fn ready(&mut self, stage: Option<&Stage>, r: Ready) -> Result<()> {
        let Some(s) = stage else { return Ok(()) };
        match r {
            Ready::Icons(l) => {
                self.icon.loaded(&s.gpu, l)?;
                self.load_icons();
            }
            Ready::Photo(path, px) => {
                if self.look.flash_images.get(self.photo_at) == Some(&path) {
                    self.photo = match px {
                        Some(p) => Some(Photo {
                            path,
                            size: [p.w, p.h],
                            tex: s.gpu.texture(p.w, p.h, &p.rgba)?,
                        }),
                        None => None,
                    };
                }
            }
        }
        Ok(())
    }
    /// 显卡设备没了，贴图跟着没了，重新解码
    pub fn lost(&mut self) {
        self.live = false;
        self.icon = Icon::new(self.look.icon.clone());
        self.icon.aim(self.look.icon_dir.as_deref());
        self.photo = None;
        self.cross_dirty = true;
        self.cross_visible = false;
    }
    /// 显卡资源备好了，去解码要用的图
    pub fn live(&mut self) {
        self.live = true;
        self.load_icons();
        self.next_photo();
    }
    /// 正在放的都不放了
    pub fn stop(&mut self) {
        self.try_flash = 0.0;
        self.blind = false;
        self.fx.stop();
        self.icon.stop();
        self.cross.stop();
    }
    pub fn dirty(&mut self) {
        self.cross_dirty = true;
    }

    /// 还有没有东西在动，要不要继续画。准心只在 `game` 时算数
    pub fn busy(&self, game: bool) -> bool {
        self.fx.wide()
            || self.icon.playing()
            || (game && self.look.crosshair.on && self.cross.busy())
    }
    /// 除准心外有没有东西亮着
    pub fn playing(&self) -> bool {
        self.fx.wide() || self.icon.playing()
    }

    pub fn step(&mut self, dt: f32, aspect: f32) {
        if self.try_flash > 0.0 {
            self.try_flash -= dt;
            if self.try_flash <= 0.0 {
                self.blind(false);
            }
        }
        let was = self.fx.veiled();
        self.fx.step(dt, aspect);
        if was && !self.fx.veiled() && !self.blind {
            self.next_photo();
        }
        self.icon.step(dt);
        self.cross.step(dt);
    }

    /// `game`：游戏在前台，准心该亮着
    pub fn draw(&mut self, s: &mut Stage, game: bool) -> Result<()> {
        let [w, h] = s.size;
        let mut commit = false;

        if self.fx.wide() {
            let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
            let fresh = s.wide.size != [hw, hh];
            let t = s.wide.open(&s.gpu, hw, hh)?;
            if fresh {
                let m = Matrix3x2 {
                    M11: w as f32 / hw as f32,
                    M22: h as f32 / hh as f32,
                    ..Default::default()
                };
                unsafe { s.wide.visual.SetTransform2(&m)? };
                commit = true;
            }
            draw_wide(&s.gpu, &s.gpu.target(&t)?, hw, hh, &self.fx)?;
            commit |= s.wide.present()?;
        } else {
            commit |= s.wide.hide()?;
        }

        let a = self.fx.picture();
        match &self.photo {
            Some(p) if a > 0.002 => {
                let r = self.look.flash.image_rect;
                let boxed = [r[2] * w as f32, r[3] * h as f32];
                // 整张图放进框里，不拉变形
                let k = (boxed[0] / p.size[0] as f32).min(boxed[1] / p.size[1] as f32);
                let [pw, ph] = p.size.map(|v| (v as f32 * k).round().max(1.0));
                let t = s.photo.open(&s.gpu, pw as u32, ph as u32)?;
                s.gpu.begin(&s.gpu.target(&t)?, pw as u32, ph as u32);
                let all = [0.0, 0.0, 1.0, 1.0];
                s.gpu.pic(&p.tex, all, all, a.min(1.0), 0.0)?;
                s.gpu.end();
                s.photo.place(
                    (r[0] * w as f32 + (boxed[0] - pw) / 2.0).round(),
                    (r[1] * h as f32 + (boxed[1] - ph) / 2.0).round(),
                )?;
                commit |= s.photo.present()?;
            }
            _ => commit |= s.photo.hide()?,
        }

        if let Some([x, y, iw, ih]) = self.icon.rect(w, h) {
            let t = s.icon.open(&s.gpu, iw as u32, ih as u32)?;
            s.gpu.begin(&s.gpu.target(&t)?, iw as u32, ih as u32);
            self.icon.draw(&s.gpu)?;
            s.gpu.end();
            s.icon.place(x, y)?;
            commit |= s.icon.present()?;
        } else {
            commit |= s.icon.hide()?;
        }

        let want = game && self.look.crosshair.on;
        if want && (self.cross_dirty || !self.cross_visible || self.cross.busy()) {
            // 动画停下来那一帧也要画，不然会停在半路
            self.cross_dirty = self.cross.busy();
            let t = s.cross.open(&s.gpu, SIDE, SIDE)?;
            s.canvas = Some(s.gpu.canvas(&t.cast()?)?);
            self.cross.draw(&s.gpu.d2d, s.canvas.as_ref().unwrap())?;
            s.canvas = None;
            s.cross.place(
                (w / 2) as f32 - SIDE as f32 / 2.0,
                (h / 2) as f32 - SIDE as f32 / 2.0,
            )?;
            commit |= s.cross.present()?;
            self.cross_visible = true;
        } else if !want {
            commit |= s.cross.hide()?;
            self.cross_visible = false;
        }

        if commit {
            unsafe { s.dc.Commit()? };
        }
        Ok(())
    }
}

/// 特效、火花、闪光遮罩一起画进一张图
pub fn draw_wide(gpu: &Gpu, to: &ID3D11RenderTargetView, w: u32, h: u32, fx: &Fx) -> Result<()> {
    gpu.begin(to, w, h);
    gpu.full(&fx.uniforms(w, h))?;
    gpu.dots([w as f32, h as f32], &fx.dots(h))?;
    gpu.end();
    Ok(())
}
