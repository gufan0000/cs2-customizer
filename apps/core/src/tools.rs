//! 按键监听和开镜放大：用得着才开，关掉就放。
use crate::{aim, game, Bus, Msg};
use model::{GameState, Magnifier as Config, Settings};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// 自动换持枪位置的开始停止键
pub fn swing_key(s: &Settings) -> Option<&str> {
    let v = &s.viewmodel;
    v.auto_key.as_deref().filter(|_| v.on && v.auto)
}

type Sync = Arc<Mutex<Option<(PathBuf, Config)>>>;
pub struct Tools {
    /// 测试时没有，什么都不开
    bus: Option<Bus>,
    keys: Option<input::Listener>,
    zoom: Option<magnifier::Magnifier>,
    /// 放大线程写灵敏度文件要用的：游戏目录和现在的设置
    sync: Sync,
    sent: Option<Config>,
    seen: (Option<String>, bool),
    watching: Vec<String>,
}
impl Tools {
    pub fn new(bus: Option<Bus>) -> Self {
        Self {
            bus,
            keys: None,
            zoom: None,
            sync: Default::default(),
            sent: None,
            seen: Default::default(),
            watching: vec![],
        }
    }
    /// 开不出来返回 false
    pub fn follow(&mut self, s: &Settings, game: Option<&Path>, picking: bool) -> bool {
        if self.bus.is_none() {
            return true;
        }
        let m = &s.magnifier;
        *self.sync.lock().unwrap() = game.map(|g| (g.to_owned(), m.clone()));
        let mut ok = true;
        if !m.on {
            self.zoom = None;
            self.sent = None;
        } else if self.zoom.is_none() {
            let sync = self.sync.clone();
            self.zoom = magnifier::Magnifier::start(move |on| {
                let sync = sync.lock().unwrap();
                let (dir, m) = sync.as_ref().ok_or(io::ErrorKind::NotFound)?;
                let text = cfg::magnifier_runtime(m, on);
                let name = "fanpai_magnifier_runtime.cfg";
                let files = vec![cfg::CfgFile { name, text }];
                game::apply(dir, &cfg::Output { files })
            })
            .ok();
            self.seen = Default::default();
            ok = self.zoom.is_some();
        }
        if let Some(z) = self.zoom.as_ref().filter(|_| self.sent.as_ref() != Some(m)) {
            z.configure(m);
            self.sent = Some(m.clone());
        }
        ok & self.watch(s, picking)
    }
    pub fn watch(&mut self, s: &Settings, picking: bool) -> bool {
        let Some(bus) = &self.bus else { return true };
        let mut want: Vec<String> = vec![];
        if s.magnifier.on {
            want.push(s.magnifier.key.clone());
            want.extend(s.magnifier.second_key.clone());
        }
        if s.utility.on {
            want.push(s.utility.key.clone());
            if picking {
                want.extend(aim::DIGITS.map(String::from));
            }
        }
        want.extend(swing_key(s).map(String::from));
        let b = &s.soundboard;
        if b.on {
            let keys = b.slots.iter().map(|x| &x.key).chain(&b.stop_key);
            want.extend(keys.filter(|k| !k.is_empty()).cloned());
        }
        if want == self.watching && (want.is_empty() || self.keys.is_some()) {
            return true;
        }
        if want.is_empty() {
            self.keys = None;
        } else {
            if self.keys.is_none() {
                let bus = bus.clone();
                self.keys = input::Listener::start(move |p| {
                    let _ = bus.try_send(Msg::Key(p));
                })
                .ok();
            }
            let Some(k) = &self.keys else { return false };
            if k.watch(&want).len() == want.len() {
                self.watching.clear();
                return false;
            }
        }
        self.watching = want;
        true
    }
    pub fn press(&self, p: input::Press) {
        if let Some(z) = &self.zoom {
            z.press(p)
        }
    }
    pub fn state(&mut self, st: &GameState) {
        let Some(z) = &self.zoom else { return };
        let alive = st.alive && st.connected && !st.spectating && !st.in_menu;
        if self.seen.0 != st.weapon {
            z.weapon(st.weapon.as_deref());
            self.seen.0.clone_from(&st.weapon);
        }
        if self.seen.1 != alive {
            z.alive(alive);
            self.seen.1 = alive;
        }
    }
}
