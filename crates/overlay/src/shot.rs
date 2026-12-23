//! 不开窗口，把某一刻的画面画进一张图。给测试和对照用。
use crate::{
    card::{self, Card, Plan, What},
    cross::{Cross, SIDE},
    fx::Fx,
    gpu::{Gpu, FORMAT},
    icon::{self, Icon, Pixels},
    stage::draw_wide,
    Look, Show,
};
use std::time::{Duration, Instant};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::{Direct3D11::*, Dxgi::Common::DXGI_SAMPLE_DESC},
};

pub struct Shots {
    gpu: Gpu,
}
/// 预乘透明度的 BGRA
pub struct Shot {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl Shots {
    pub fn new() -> Result<Self> {
        Ok(Self { gpu: Gpu::new()? })
    }
    fn sheet(&self, w: u32, h: u32) -> Result<ID3D11Texture2D> {
        let mut t = None;
        unsafe {
            self.gpu.dev.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: FORMAT,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut t),
            )?;
        }
        Ok(t.unwrap())
    }
    fn done(&self, t: &ID3D11Texture2D, w: u32, h: u32) -> Result<Shot> {
        let bgra = self.gpu.read(t)?;
        Ok(Shot { w, h, bgra })
    }

    /// 击杀后 `at` 秒那一刻。`flash` 为真时同时一直被闪着
    pub fn fx(
        &self,
        look: &Look,
        [w, h]: [u32; 2],
        streak: Option<u32>,
        flash: bool,
        at: f32,
    ) -> Result<Shot> {
        let aspect = w as f32 / h as f32;
        let mut fx = Fx::new(look.effects.clone(), look.flash.clone());
        if let Some(n) = streak {
            fx.kill(n, false, aspect);
        }
        fx.flashed(flash);
        for _ in 0..(at * 60.0) as u32 {
            fx.step(1.0 / 60.0, aspect);
        }
        let t = self.sheet(w, h)?;
        draw_wide(&self.gpu, &self.gpu.target(&t)?, w, h, &fx)?;
        self.done(&t, w, h)
    }
    /// 准心正中间那一块，边长 512
    pub fn cross(&self, look: &Look, killed: Option<f32>) -> Result<Shot> {
        let mut c = Cross::new(look.crosshair.clone());
        if let Some(t) = killed {
            c.kill();
            c.step(t);
        }
        let t = self.sheet(SIDE, SIDE)?;
        c.draw(&self.gpu.d2d, &self.gpu.canvas(&t.cast()?)?)?;
        self.done(&t, SIDE, SIDE)
    }
    /// 一张卡片，淡入完的样子。只认 Hint、Menu、Guide
    pub fn card(&self, show: Show, screen: [u32; 2]) -> Result<Shot> {
        let what = match show {
            Show::Hint { text, corner } => What::Hint(text, corner),
            Show::Menu(Some(m)) => What::Menu(m),
            Show::Guide(Some(g)) => What::Guide(g),
            _ => panic!("不是卡片"),
        };
        let mut pics = [None, None];
        if let What::Guide(g) = &what {
            for (p, path) in pics.iter_mut().zip(&g.images) {
                *p = Pixels::photo(path)
                    .map(|p| card::bitmap(&self.gpu, &p))
                    .transpose()?;
            }
        }
        let now = Instant::now();
        let c = Card::new(what, now);
        let p = Plan::new(&card::Pen::new()?, &c.what, &pics, screen)?;
        let [w, h] = p.size;
        let t = self.sheet(w, h)?;
        let to = self.gpu.canvas(&t.cast()?)?;
        p.draw(
            &self.gpu.d2d,
            &to,
            &pics,
            &c,
            now + Duration::from_millis(300),
        )?;
        self.done(&t, w, h)
    }
    /// 图标在 `h` 高的屏幕上那一刻的样子；没在放就是空
    pub fn icon(
        &self,
        look: &Look,
        h: u32,
        streak: u32,
        hs: bool,
        at: f32,
    ) -> Result<Option<Shot>> {
        let mut i = Icon::new(look.icon.clone());
        i.ink = crate::fx::ink(look.effects.preset);
        i.aim(look.icon_dir.as_deref());
        i.kill(streak, hs);
        for job in i.todo() {
            i.loaded(&self.gpu, icon::load(job))?;
        }
        i.step(at);
        let Some([_, _, w, h]) = i.rect(h * 16 / 9, h) else {
            return Ok(None);
        };
        let (w, h) = (w as u32, h as u32);
        let t = self.sheet(w, h)?;
        i.draw(&self.gpu, &card::Pen::new()?, &t)?;
        self.done(&t, w, h).map(Some)
    }
}
