//! 放歌、开麦放声音、阵亡刷视频：用到才起线程。
use crate::{Bus, Msg};
use model::{Afterlife as Clips, GameState, Life, Music, MusicAct, Settings, Soundboard};
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
};

pub enum Report {
    Music(player::Report),
    Board(board::Report),
    Video(afterlife::Report),
}

pub struct Extras {
    /// 测试时没有：不出声、不开浏览器、不发按键
    bus: Option<Bus>,
    dir: PathBuf,
    player: Option<player::Player>,
    board: Option<board::Board>,
    video: Option<afterlife::Afterlife>,
    /// 开麦键，和现在正按着的那个：没松开以前换了键，也要松对
    ptt: Arc<Mutex<(String, Option<String>)>>,
    sent: (Music, Soundboard, Clips),
    seen: (Life, Option<String>),
}
fn let_go(held: &mut Option<String>) -> io::Result<()> {
    if let Some(key) = held {
        input::press(key, false)?;
        *held = None
    }
    Ok(())
}

impl Extras {
    pub fn new(dir: PathBuf, bus: Option<Bus>) -> Self {
        Self {
            bus,
            dir,
            player: None,
            board: None,
            video: None,
            ptt: Default::default(),
            sent: Default::default(),
            seen: (Life::Away, None),
        }
    }
    fn say<T: 'static>(&self, wrap: fn(T) -> Report) -> Option<impl Fn(T) + Send + 'static> {
        let bus = self.bus.clone()?;
        // 收拾线程时主循环正等着它，不能反过来等主循环
        Some(move |r| {
            let _ = bus.try_send(Msg::Extra(wrap(r)));
        })
    }
    fn player(&mut self) -> Option<&player::Player> {
        if self.player.is_none() {
            let p = player::Player::start(&self.dir, self.say(Report::Music)?).ok()?;
            p.configure(&self.sent.0);
            p.life(self.seen.0);
            self.player = Some(p);
        }
        self.player.as_ref()
    }
    fn video(&mut self) -> Option<&afterlife::Afterlife> {
        if self.video.is_none() {
            let v = afterlife::Afterlife::start(&self.dir, self.say(Report::Video)?).ok()?;
            v.configure(&self.sent.2);
            v.life(self.seen.0, self.seen.1.as_deref());
            self.video = Some(v);
        }
        self.video.as_ref()
    }
    /// 跟上设置。开不出来返回 false
    pub fn follow(&mut self, s: &Settings) -> bool {
        if self.bus.is_none() {
            return true;
        }
        let mut ok = true;
        if self.sent.0 != s.music {
            self.sent.0.clone_from(&s.music);
            if let Some(p) = &self.player {
                p.configure(&s.music)
            }
        }
        if s.music.on {
            ok &= self.player().is_some()
        }
        if self.sent.2 != s.afterlife {
            self.sent.2.clone_from(&s.afterlife);
            if let Some(v) = &self.video {
                v.configure(&s.afterlife)
            }
        }
        if s.afterlife.on {
            ok &= self.video().is_some()
        }
        if !s.soundboard.on {
            self.stop_board();
        } else if self.board.is_none() || self.sent.1 != s.soundboard {
            if self.board.is_none() {
                let ptt = self.ptt.clone();
                let press = move |down: bool| {
                    let mut ptt = ptt.lock().unwrap();
                    // 还有没松开的旧键时，也要先松掉再按新的
                    let_go(&mut ptt.1)?;
                    if !down {
                        return Ok(());
                    }
                    // 松开随时都行，按下只在游戏里
                    if !overlay::in_game() {
                        return Err(io::ErrorKind::NotConnected.into());
                    }
                    // 先记再按：按到一半出错，也知道要松哪个
                    let key = ptt.0.clone();
                    ptt.1 = Some(key.clone());
                    input::press(&key, true)
                };
                self.board = self
                    .say(Report::Board)
                    .and_then(|say| board::Board::start(press, say).ok());
            }
            if let Some(b) = &self.board {
                b.configure(&s.soundboard);
                self.ptt.lock().unwrap().0.clone_from(&s.soundboard.ptt_key);
            }
            ok &= self.board.is_some()
        }
        self.sent.1.clone_from(&s.soundboard);
        ok
    }
    pub fn state(&mut self, st: &GameState) {
        let life = match self.seen.0 {
            _ if !st.connected || st.map.is_none() => Life::Away,
            _ if st.alive => Life::Alive,
            // 还没出生过，或者只是来看比赛的，不算阵亡
            Life::Away => Life::Away,
            _ => Life::Dead,
        };
        if self.seen.0 == life && self.seen.1 == st.mode {
            return;
        }
        if let Some(p) = self.player.as_ref().filter(|_| self.seen.0 != life) {
            p.life(life)
        }
        self.seen = (life, st.mode.clone());
        if let Some(v) = &self.video {
            v.life(life, st.mode.as_deref())
        }
    }
    pub fn new_match(&self) {
        if let Some(v) = &self.video {
            v.new_match();
            // 换局时人可能一直活着，要重新告诉它
            v.life(self.seen.0, self.seen.1.as_deref())
        }
    }
    pub fn act(&mut self, act: MusicAct) -> bool {
        self.bus.is_none() || self.player().map(|p| p.act(act)).is_some()
    }
    pub fn now(&self) -> Option<model::NowPlaying> {
        self.player.as_ref().and_then(player::Player::now)
    }
    pub fn try_video(&mut self, on: bool) -> bool {
        self.bus.is_none() || self.video().map(|v| v.try_it(on)).is_some()
    }
    /// 关掉音板并松开开麦键。没松开的留着，下次检查设置时再松；退出时最先做，别等放歌和浏览器收尾
    pub fn stop_board(&mut self) {
        self.board = None;
        let _ = let_go(&mut self.ptt.lock().unwrap().1);
    }
    pub fn board(&self) -> Option<&board::Board> {
        self.board.as_ref()
    }
}
