//! 游戏画面上的那一层：击杀图标、屏幕特效、准心、闪光遮罩，还有小提示和道具瞄点。
//!
//! 一个盖住游戏的透明窗口，鼠标点得穿，不抢焦点。里面几块画面各画各的：
//! 特效用一半分辨率画再放大，图标和准心只占自己那一小块。没有东西在动就一帧都不提交；
//! 功能全关着时窗口藏起来，显卡资源也放掉。
mod blade;
mod card;
mod cross;
mod fx;
mod gpu;
mod icon;
#[doc(hidden)]
pub mod shot;
mod stage;
#[cfg(test)]
mod tests;
mod window;

use model::{Crosshair, Effects, Flash, KillIcon, Settings};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, Sender},
    thread::JoinHandle,
};

/// 画面要用到的设置。风格名已经换成了具体文件
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub icon: KillIcon,
    /// 图标那一套的目录；空 = 没选或找不到
    pub icon_dir: Option<PathBuf>,
    pub effects: Effects,
    pub crosshair: Crosshair,
    pub flash: Flash,
    pub flash_images: Vec<PathBuf>,
}
impl Look {
    pub fn new(s: &Settings, icon_dir: Option<PathBuf>, flash_images: Vec<PathBuf>) -> Self {
        Self {
            icon: s.kill_icon.clone(),
            icon_dir,
            effects: s.effects.clone(),
            crosshair: s.crosshair.clone(),
            flash: s.flash.clone(),
            flash_images,
        }
    }
    fn on(&self) -> bool {
        self.icon.on || self.effects.on || self.crosshair.on || self.flash.on
    }
}

/// 道具瞄点的菜单，按数字选。最多 9 项
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    pub title: String,
    pub items: Vec<String>,
    /// 最下面那行小字
    pub foot: String,
    pub opacity: f32,
}
/// 一个瞄点：站位图和瞄准图
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guide {
    pub title: String,
    pub images: [PathBuf; 2],
    pub opacity: f32,
    pub scale: f32,
    pub x: f32,
    pub y: f32,
    pub ms: u32,
}

#[derive(Clone, Debug)]
pub enum Show {
    Look(Box<Look>),
    /// `preview` 是在设置界面里点的「试一下」：游戏不在前台也放
    Kill {
        streak: u32,
        headshot: bool,
        preview: bool,
    },
    Flash {
        on: bool,
    },
    /// 试一下被闪：白这么多毫秒
    FlashPreview {
        ms: u32,
    },
    /// 角落里说一句，两秒后自己没
    Hint {
        text: String,
        corner: model::Corner,
    },
    /// 空 = 收起来
    Menu(Option<Menu>),
    Guide(Option<Guide>),
    /// 阵亡、换回合、断线：闪光立刻收掉，连杀从头数
    Clear,
}

/// 主屏幕有多高，像素
pub fn screen_height() -> u32 {
    let r = window::primary();
    (r.bottom - r.top).max(0) as u32
}

/// CS2 是不是正在前台
pub fn in_game() -> bool {
    window::is_game(unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() })
}

pub struct Overlay {
    tx: Option<Sender<Show>>,
    wake: window::Wake,
    thread: Option<JoinHandle<()>>,
}

impl Overlay {
    pub fn start() -> std::io::Result<Self> {
        Self::start_in(None)
    }
    /// 测试用：当成游戏一直在这块位置（左上右下）的前台，不去找真的游戏
    #[doc(hidden)]
    pub fn start_in(fixed: Option<[i32; 4]>) -> std::io::Result<Self> {
        let (tx, rx): (_, Receiver<Show>) = channel();
        let wake = window::Wake::new()?;
        let w = wake.clone();
        let thread = std::thread::Builder::new()
            .name("overlay".into())
            .spawn(move || window::run(rx, w, fixed))?;
        Ok(Self {
            tx: Some(tx),
            wake,
            thread: Some(thread),
        })
    }
    /// 任何线程都能叫，不等画完
    pub fn show(&self, what: Show) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(what);
            self.wake.set();
        }
    }
}
impl Drop for Overlay {
    fn drop(&mut self) {
        self.tx = None;
        self.wake.set();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
