//! 常驻的核心：收游戏数据，出声、画面、按键都在这里。设置界面是另一个进程。
mod aim;
mod assets;
mod brain;
mod extras;
mod game;
mod pipe;
mod sound;
mod storage;
mod tools;
mod video_mode;
mod win;
mod words;

use brain::{Action, Brain, Target};
use engine::{
    server::{GsiServer, Packet},
    Engine, EngineConfig,
};
use model::*;
use overlay::{Look, Overlay, Show};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    env, fs,
    io::Write,
    net::{Ipv4Addr, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use storage::{log, Data};

type Bus = SyncSender<Msg>;
// Slow work runs on the already bounded request threads, never on the event loop.
type Reply = Box<dyn FnOnce() -> Value + Send>;
static IMPORT: Mutex<()> = Mutex::new(());
enum Msg {
    Request(Call, SyncSender<Reply>),
    Packet(u16, Packet),
    Listen(pipe::Subscriber),
    Closed(u64),
    LibraryChanged(Box<assets::Scan>),
    /// 一套素材改了名；`to` 空 = 删了
    Restyled(Shelf, String, Option<String>, Box<assets::Scan>),
    Probe(Option<cfg::RunningGame>, Option<PathBuf>, bool),
    Key(input::Press),
    Extra(extras::Report),
    Update(update::Info),
    Fetching(u8),
    Show,
    AudioChanged,
    Exclusive(bool),
    PreviewFile(
        u64,
        Option<Arc<audio::Clip>>,
        SyncSender<Result<(), &'static str>>,
    ),
    Loaded(sound::Request, std::sync::Weak<audio::Clip>),
    /// 哪个界面进程，是不是自己崩掉的
    UiExit(u32, bool),
    Quit,
    Shutdown(SyncSender<()>),
}

fn unix_ms() -> f64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.
}
struct Receiver {
    port: u16,
    live: Arc<()>,
}
impl Receiver {
    fn start(server: GsiServer, bus: Bus) -> Self {
        let port = server.port();
        let live = Arc::new(());
        let weak = Arc::downgrade(&live);
        thread::spawn(move || {
            while weak.strong_count() > 0 {
                if let Some(p) = server.recv_timeout(Duration::from_secs(86400)) {
                    if weak.strong_count() == 0 || bus.send(Msg::Packet(port, p)).is_err() {
                        break;
                    }
                }
            }
        });
        Self { port, live }
    }
    fn retire(self) {
        drop(self.live);
        // Wake the blocking server receiver so it can release the old port.
        thread::spawn(move || {
            if let Ok(mut socket) = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)) {
                let _ = socket.write_all(
                    b"POST / HTTP/1.1\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                );
            }
        });
    }
}
struct Core {
    data: Data,
    roots: Vec<PathBuf>,
    stamp: u64,
    links: BTreeMap<String, String>,
    desktop: Option<Overlay>,
    desktop_until: Option<u64>,
    test: bool,
    bus: Bus,
    pipe: String,
    ui: Option<win::Ui>,
    listeners: Vec<pipe::Subscriber>,
    diagnoses: Vec<SyncSender<Reply>>,
    engine: Engine,
    server: Receiver,
    brain: Brain,
    audio: sound::Output,
    /// 游戏里的画面；开不出来就没有画面，别的照常
    screen: Option<Overlay>,
    tools: tools::Tools,
    extras: extras::Extras,
    update: Option<Arc<update::Updater>>,
    aim: aim::Aim,
    /// 自动换持枪位置：下一次什么时候换。空 = 没在换
    swing: Option<u64>,
    /// 刚在游戏里说过的歌名
    song: Option<String>,
    brand: Brand,
    sites: Arc<[Box<dyn songs::Site>]>,
    sample: Option<&'static str>,
    /// 正在下的那首歌要不要停
    fetching: Arc<AtomicBool>,
    /// 界面崩掉后上一次重开是什么时候
    reopened: Option<u64>,
    game: game::Game,
    hud: cfg::HudRuntime,
    last_status: Status,
    status_after: u64,
    status_at: Option<u64>,
    last_packet: Option<u64>,
    recent: VecDeque<LogLine>,
    port_pending: bool,
    guarded: bool,
    hud_guard: Option<(PathBuf, u8)>,
    keys_at: Option<u64>,
}
fn config(s: &Settings) -> EngineConfig {
    EngineConfig {
        mode: s.general.mode,
        follow: !s.general.mute_spectating,
        steam_id: s.general.steam_id.clone(),
    }
}
/// 这种声音要不要也给队友听
fn heard(f: &Forward, k: SoundKind) -> bool {
    f.on && match k {
        SoundKind::Kill => f.kill_sound,
        SoundKind::Voice => f.kill_voice,
        SoundKind::Gun => f.gun_sound,
        SoundKind::Switch => f.switch_sound,
        SoundKind::Reload => f.reload_sound,
        SoundKind::Death => f.death,
        SoundKind::Cue | SoundKind::Grenade => f.cues,
        SoundKind::Flash => false,
    }
}
fn crosshair_notes(c: &cfg::sharecode::Crosshair) -> Vec<String> {
    let mut notes = vec![];
    if c.follow_recoil {
        notes.push("准心固定在屏幕中心，不跟随后坐力移动".into());
    }
    if matches!(c.style, 0 | 1 | 2 | 5 | 7) {
        notes.push("准心按静止时的样子画，不会随开枪扩散".into());
    }
    if matches!(c.style, 7 | 8) {
        notes.push("四角和方框按十字画".into());
    }
    if c.outline_mode == 2 {
        notes.push("半描边按全描边画".into());
    }
    if c.legacy
        .as_ref()
        .is_some_and(|l| l.deployed_weapon_gap_enabled)
    {
        notes.push("换武器时准心间隙不会变".into());
    }
    notes
}
fn stop_flash(old: &Flash, new: &Flash) -> bool {
    old.on && old.sound && !(new.on && new.sound)
}
fn resets_video(event: &GameEvent) -> bool {
    matches!(
        event,
        GameEvent::MatchReset { .. }
            | GameEvent::Cue {
                cue: Cue::MatchStart
            }
    )
}
fn troubles(files: bool, keys: bool, duck: bool) -> Vec<Trouble> {
    [
        (files, Trouble::GameFiles),
        (keys, Trouble::Keys),
        (duck, Trouble::Duck),
    ]
    .into_iter()
    .filter_map(|(bad, t)| bad.then_some(t))
    .collect()
}
fn needs_guard(s: &Settings) -> bool {
    s.gun_sound.on && s.gun_sound.duck
        || s.cues.on && s.cues.death_duck
        || s.hud.on && s.hud.rules_on
}
fn due(at: Option<u64>, now: u64) -> bool {
    at.is_some_and(|t| t <= now)
}
impl Core {
    fn guard(&mut self) {
        let s = &self.brain.s;
        if !self.test && !self.guarded && needs_guard(s) {
            self.guarded = win::guard(&self.data.dir).is_ok();
            if !self.guarded {
                log(&self.data.dir, "guard_failed")
            }
        }
    }
    fn guard_hud(&mut self) {
        let h = &self.brain.s.hud;
        if self.test {
            return;
        }
        if self
            .hud_guard
            .as_ref()
            .is_some_and(|(dir, _)| Some(dir.as_path()) != self.game.dir())
        {
            game::recover_hud(&self.data.dir, std::process::id(), || false);
            self.hud_guard = None;
        }
        if self.hud_guard.is_none() && (!h.on || !h.rules_on) {
            return;
        }
        let Some(game) = self.game.dir() else { return };
        if self
            .hud_guard
            .as_ref()
            .is_some_and(|(dir, base)| dir == game && *base == h.base)
        {
            return;
        }
        if game::arm_hud(&self.data.dir, game, h.base).is_ok() {
            self.hud_guard = Some((game.to_owned(), h.base));
        } else {
            log(&self.data.dir, "hud_guard_failed")
        }
    }
    fn push(&mut self, p: impl serde::Serialize) {
        if self.listeners.is_empty() {
            return;
        }
        let line = Arc::new(serde_json::to_vec(&p).unwrap());
        self.listeners.retain(|s| s.push(&line));
    }
    fn status(&mut self, now: u64) {
        self.game.status.troubles = troubles(
            self.game.files_failed(),
            self.tools.keys_failed,
            self.audio.duck_failed(),
        );
        self.game.status.game.clone_from(self.engine.state());
        self.game.status.output_device = self.audio.name();
        self.status_at = None;
        if self.game.status == self.last_status {
            return;
        }
        if now < self.status_after {
            self.status_at = Some(self.status_after);
            return;
        }
        self.last_status.clone_from(&self.game.status);
        self.status_after = now + 250;
        self.push(Push::Status {
            status: Box::new(self.last_status.clone()),
        })
    }
    fn show(&mut self) {
        if let Some(ui) = &mut self.ui {
            ui.foreground();
            ui.pending_show = !ui.connected;
            if ui.closing.is_some() {
                ui.terminate();
                return;
            }
        } else if !self.test {
            let exe = env::current_exe().unwrap().with_file_name("fanpai-ui.exe");
            self.ui = win::Ui::launch(
                &exe,
                &self.pipe,
                self.brand.name,
                &self.data.dir,
                self.bus.clone(),
            )
            .ok();
            if self.ui.is_none() {
                log(&self.data.dir, "ui_failed")
            }
        }
        self.push(json!({"type":"show"}))
    }
    fn draw(&self, what: Show) {
        if let Some(s) = &self.screen {
            s.show(what)
        }
    }
    fn preview_screen(&mut self, show: Show, now: u64) -> Result<(), String> {
        let screen = self.screen.as_ref().ok_or(words::NO_SCREEN)?;
        let s = &self.brain.s;
        // 普通画面层在桌面会丢掉卡片，关闭的闪光也不会画。试看用独立设置，不改游戏里的开关。
        let (look, ms) = match &show {
            Show::FlashPreview { ms } => {
                let mut look = Look {
                    flash: s.flash.clone(),
                    ..Default::default()
                };
                look.flash.on = true;
                if let Some(style) = &s.flash.image {
                    look.flash_images = self.brain.lib.flash_images(style).to_vec();
                }
                (
                    look,
                    u64::from((*ms).min(5000)) + u64::from(s.flash.fade_ms) + 500,
                )
            }
            Show::Kill { .. } if !s.effects.on && !s.kill_icon.on && !s.crosshair.on => {
                let mut look = Look {
                    effects: s.effects.clone(),
                    ..Default::default()
                };
                look.effects.on = true;
                (look, u64::from(s.effects.duration_ms) + 500)
            }
            Show::Hint { .. } | Show::Guide(_) => (Look::default(), 4500),
            _ => {
                screen.show(show);
                return Ok(());
            }
        };
        if self.desktop.is_none() {
            use windows::Win32::UI::WindowsAndMessaging::{
                GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
            };
            let h = overlay::screen_height() as i32;
            let w =
                unsafe { GetSystemMetrics(SM_CXSCREEN) * h / GetSystemMetrics(SM_CYSCREEN).max(1) };
            self.desktop = Overlay::start_in(Some([0, 0, w, h])).ok();
        }
        let desktop = self.desktop.as_ref().ok_or(words::NO_SCREEN)?;
        desktop.show(Show::Clear);
        desktop.show(Show::Look(Box::new(look)));
        desktop.show(show);
        self.desktop_until = Some(now + ms);
        Ok(())
    }
    fn refresh_assets(&mut self) {
        // 图标目录相同时画面层沿用旧图集，先解除引用再重载。
        let empty = Look::new(&self.brain.s, None, vec![]);
        self.draw(Show::Look(Box::new(empty)));
        self.look();
        self.audio.refresh(&self.brain);
        self.push(Push::LibraryChanged)
    }
    fn look(&self) {
        let (s, lib) = (&self.brain.s, &self.brain.lib);
        let icon = s.kill_icon.style.as_ref().and_then(|v| lib.icon_dir(v));
        let photos = s.flash.image.as_ref().map(|v| lib.flash_images(v).to_vec());
        let look = Look::new(s, icon.map(Into::into), photos.unwrap_or_default());
        self.draw(Show::Look(Box::new(look)));
    }
    /// 按键监听和开镜放大跟上设置
    fn tools(&mut self) {
        let s = &self.brain.s;
        if !s.utility.on {
            for w in self.aim.close() {
                self.draw(w)
            }
        }
        let s = &self.brain.s;
        if !self.tools.follow(s, self.game.dir(), self.aim.picking()) {
            log(&self.data.dir, "tools_failed")
        }
        if !self.extras.follow(s) {
            log(&self.data.dir, "extras_failed")
        }
        self.guard_hud();
        self.states();
    }
    fn states(&mut self) {
        let st = self.engine.state();
        self.audio
            .follow(&self.brain, st, self.game.status.game_running);
        self.tools.state(st);
        self.extras.state(st);
    }
    fn extra(&mut self, r: extras::Report) {
        use extras::Report as R;
        let (what, title, why) = match r {
            R::Music(player::Report::Now(now)) => {
                let m = &self.brain.s.music;
                let text = now.as_ref().filter(|n| n.playing).map(|n| {
                    let by = if n.artist.is_empty() { "" } else { "・" };
                    format!("正在放：{}{by}{}", n.title, n.artist)
                });
                // 暂停再接着放不用又说一遍
                if text.is_some() && text != self.song {
                    self.song = text.clone();
                    if let Some(text) = text.filter(|_| m.show_bar) {
                        let corner = self.brain.s.general.osd_corner;
                        self.draw(Show::Hint { text, corner });
                    }
                }
                return self.push(Push::Music { now });
            }
            R::Music(player::Report::Failed { title, why }) => ("放歌", title, words::song(why)),
            R::Board(board::Report::Failed { slot, why }) => {
                // 在桌面上试放时本来就不按开麦键
                if why == board::Why::PttDown && !overlay::in_game() {
                    return;
                }
                let slots = &self.brain.s.soundboard.slots;
                let name = slot.and_then(|i| slots.get(i)).map(|s| s.name.clone());
                ("按键放声音", name.unwrap_or_default(), words::board(why))
            }
            R::Video(afterlife::Report::Failed(why)) => {
                ("阵亡后刷视频", String::new(), words::video(why))
            }
            _ => return,
        };
        let line = if title.is_empty() {
            why.to_owned()
        } else {
            format!("「{title}」{why}")
        };
        // 同一件事反复出错只冒一次
        let seen = |l: &LogLine| l.what == what && l.result == line;
        if !self.recent.back().is_some_and(seen) {
            self.push(Push::Say { text: line.clone() });
        }
        self.record(what.into(), line, false);
    }
    fn key(&mut self, p: input::Press, now: u64) {
        let s = &self.brain.s;
        if s.utility.on {
            let mine = p.key == s.utility.key.to_ascii_lowercase();
            let digit = p.down && self.aim.picking() && aim::DIGITS.contains(&p.key.as_str());
            // 松手随时算数，按下只认游戏在前台的
            if (mine || digit) && (!p.down || overlay::in_game()) {
                let show = if mine {
                    let st = self.engine.state();
                    self.aim.hotkey(p.down, &s.utility, st, &self.roots, now)
                } else {
                    Ok(self.aim.digit(&p.key, &s.utility, now))
                };
                match show {
                    Ok(v) => v.into_iter().for_each(|w| self.draw(w)),
                    Err(text) => self.draw(Show::Hint {
                        text,
                        corner: s.general.osd_corner,
                    }),
                }
                self.tools.watch(&self.brain.s, self.aim.picking());
            }
        }
        let v = &s.viewmodel;
        let swing = tools::swing_key(s).is_some_and(|k| k.eq_ignore_ascii_case(&p.key));
        if swing && p.down && overlay::in_game() {
            let text = if self.swing.take().is_some() {
                "不再自动换持枪位置"
            } else if v.cycle_key.is_none() {
                "先给「轮着换」设一个按键，才能自动换"
            } else {
                self.swing = Some(now);
                "开始自动换持枪位置"
            };
            self.hint(text.into());
        }
        if let Some(b) = self.extras.board().filter(|_| p.down) {
            let b_s = &self.brain.s.soundboard;
            if b_s
                .stop_key
                .as_ref()
                .is_some_and(|k| k.eq_ignore_ascii_case(&p.key))
            {
                b.stop()
            } else if let Some(i) = b_s
                .slots
                .iter()
                .position(|x| x.key.eq_ignore_ascii_case(&p.key))
            {
                b.play(i)
            }
        }
        self.tools.press(p);
    }
    /// 替玩家按一下「轮着换」的键
    fn swing(&mut self, now: u64) {
        let s = &self.brain.s;
        let key = s.viewmodel.cycle_key.as_deref();
        let (Some(key), Some(_)) = (key, tools::swing_key(s)) else {
            self.swing = None;
            return;
        };
        let st = self.engine.state();
        // 切出游戏、打字、阵亡时先不按，回来接着换
        if st.alive && !st.in_menu && overlay::in_game() {
            let _ = input::tap(key);
        }
        self.swing = Some(now + u64::from(s.viewmodel.auto_every_ms.max(200)));
    }
    /// 游戏里角落说一句
    fn hint(&self, text: String) {
        if self.brain.s.general.osd {
            let corner = self.brain.s.general.osd_corner;
            self.draw(Show::Hint { text, corner })
        }
    }
    fn record(&mut self, what: String, result: String, played: bool) {
        if let Some(l) = self.recent.back_mut() {
            // 扫射时一梭子只记一条
            if l.what == what && l.result == result {
                l.at = unix_ms();
                return;
            }
        }
        if self.recent.len() == 200 {
            self.recent.pop_front();
        }
        let line = LogLine {
            at: unix_ms(),
            what,
            result,
            played,
        };
        if self.brain.s.general.debug_log {
            storage::detail(&self.data.dir, &line);
        }
        self.recent.push_back(line);
    }
    /// `what`：因为什么事。空 = 在设置界面里点了试听，放不出来时把原因带回去
    fn actions(&mut self, actions: Vec<Action>, what: &str, now: u64) -> Result<(), String> {
        let preview = what.is_empty();
        // 放了什么、没放什么、哪些只是没打开
        let (mut done, mut failed, mut off) = (vec![], vec![], vec![]);
        for action in actions {
            match action {
                Action::Dispatch(event) => {
                    match &event {
                        GameEvent::Kill {
                            streak, headshot, ..
                        } => self.draw(Show::Kill {
                            streak: *streak,
                            headshot: *headshot,
                            preview: false,
                        }),
                        GameEvent::Flashed { amount } => self.draw(Show::Flash { on: *amount > 0 }),
                        _ => (),
                    }
                    self.push(Push::Event { event })
                }
                Action::FollowedKill(streak, headshot) => self.draw(Show::Kill {
                    streak,
                    headshot,
                    preview: false,
                }),
                Action::Duck(d) => self.audio.duck(d),
                Action::Play(p) => {
                    let (k, style) = (words::kind(p.kind), p.style.clone());
                    let (kind, gain) = (p.kind, p.gain);
                    match self.audio.play(p, preview) {
                        Ok(clip) => {
                            let f = &self.brain.s.soundboard.forward;
                            if let Some(b) =
                                self.extras.board().filter(|_| !preview && heard(f, kind))
                            {
                                b.forward(clip, gain)
                            }
                            done.push(format!("{k}放了「{style}」"))
                        }
                        Err("pending") if preview => (),
                        Err(e) => failed.push(format!("{k}没放：{}", words::why(e))),
                    }
                }
                Action::Skip(k, why) => {
                    let line = format!("{}没放：{}", words::kind(k), words::why(why));
                    // 只是来看画面的，没选声音不算出错
                    if why == "disabled" || preview && why == "unselected" {
                        off.push(line)
                    } else {
                        failed.push(line)
                    }
                }
                Action::Stop(g) => self.audio.stop(g),
                Action::Kit(id) => {
                    let name = self.data.store.snapshots().into_iter().find(|s| s.id == id);
                    let result = self
                        .data
                        .store
                        .load_snapshot(&id)
                        .map_err(|e| words::io(&e))
                        .and_then(|s| {
                            self.set(self.data.store.get().0, self.brain.kit(s), now, None)
                        });
                    let name = name.map(|s| s.name).unwrap_or_default();
                    match result {
                        Ok(_) => {
                            self.hint(format!("这张图用「{name}」"));
                            self.record("换了地图".into(), format!("换成「{name}」这套"), true)
                        }
                        Err(e) => self.record("换了地图".into(), format!("没换成方案：{e}"), false),
                    }
                }
                Action::Preload => self.audio.preload(&self.brain),
            }
        }
        let played = !done.is_empty();
        if preview {
            return if played || failed.is_empty() {
                Ok(())
            } else {
                Err(failed.join("；"))
            };
        }
        // 杀了人却什么都没开，值得说一声；别的功能本来就没开，不记
        if !played && failed.is_empty() && what.contains('杀') {
            failed.append(&mut off)
        }
        done.append(&mut failed);
        if !done.is_empty() {
            self.record(what.into(), done.join("；"), played)
        }
        Ok(())
    }
    fn events(&mut self, events: Vec<GameEvent>, now: u64) {
        for e in events {
            if brain::followed(&e, self.engine.state()) {
                let actions = self
                    .brain
                    .receive(&e, self.engine.state(), now, self.engine.stale());
                let _ = self.actions(actions, &words::event(&e), now);
                continue;
            }
            if matches!(e, GameEvent::Connected { .. }) {
                self.game.probe(&self.bus, &self.brain.s)
            }
            if matches!(
                e,
                GameEvent::Connected { on: false }
                    | GameEvent::RoundReset
                    | GameEvent::MatchReset { .. }
            ) {
                self.audio.clear()
            }
            if matches!(
                e,
                GameEvent::Connected { on: false }
                    | GameEvent::RoundReset
                    | GameEvent::MatchReset { .. }
                    | GameEvent::Death
                    | GameEvent::Spectating { .. }
            ) {
                self.draw(Show::Clear)
            }
            if matches!(
                e,
                GameEvent::Connected { on: false }
                    | GameEvent::RoundReset
                    | GameEvent::MatchReset { .. }
                    | GameEvent::Death
                    | GameEvent::Spectating { on: true }
            ) {
                for w in self.aim.close() {
                    self.draw(w)
                }
                self.tools.watch(&self.brain.s, false);
            }
            if matches!(e, GameEvent::Connected { on: false }) {
                self.swing = None;
            }
            if resets_video(&e) {
                self.extras.new_match();
            }
            self.hud.event(now, &e, self.engine.state());
            let actions = self
                .brain
                .receive(&e, self.engine.state(), now, self.engine.stale());
            let _ = self.actions(actions, &words::event(&e), now);
        }
        self.states();
    }
    fn set(
        &mut self,
        base: u32,
        mut s: Settings,
        now: u64,
        snapshot: Option<&str>,
    ) -> Result<u32, String> {
        if base != self.data.store.get().0 {
            return Err("设置刚在别处改过，已经换成最新的了，再改一次".into());
        }
        game::compile(&s)?;
        ::settings::normalize(&mut s);
        let server = if !self.test && s.general.gsi_port != self.server.port {
            let failed = |_| "这个端口用不了，换一个数字再试".to_string();
            Some(GsiServer::start(s.general.gsi_port).map_err(failed)?)
        } else {
            None
        };
        let actual = server.as_ref().map_or(self.server.port, GsiServer::port);
        let retarget = actual != s.general.gsi_port;
        s.general.gsi_port = actual;
        game::compile(&s)?;
        // Store::restore preserves unknown fields. If the port is occupied, save
        // the adjusted version directly so we never persist an unusable port.
        if snapshot.is_some() && retarget {
            self.data
                .store
                .take_snapshot("恢复前", true)
                .map_err(|e| words::io(&e))?;
        }
        let old = &self.brain.s;
        let run_changed = old.general.autostart != s.general.autostart && !self.test;
        if run_changed {
            let failed = |_| "没改成开机启动，可能被安全软件拦了".to_string();
            win::autostart(self.brand.autostart, s.general.autostart).map_err(failed)?
        }
        let commit = match snapshot {
            Some(id) if !retarget => self.data.store.restore(id),
            _ => self.data.store.set(base, s),
        };
        let rev = match commit {
            Ok(r) => r,
            Err(e) => {
                if run_changed {
                    let _ = win::autostart(self.brand.autostart, old.general.autostart);
                }
                return Err(match e {
                    ::settings::SetError::Io(e) => words::io(&e),
                    e => e.to_string(),
                });
            }
        };
        if let Some(server) = server {
            std::mem::replace(&mut self.server, Receiver::start(server, self.bus.clone())).retire()
        }
        let s = self.data.store.get().1.clone();
        if s.general.onboarded {
            self.data.onboard()
        }
        self.game.changed(old, &s, now);
        if old.general.game_dir != s.general.game_dir {
            self.game.probe(&self.bus, &s)
        }
        if old.hud != s.hud {
            self.hud.configure(&s.hud, now)
        }
        if old.cues != s.cues {
            self.brain.low_at = self.engine.state().alive.then_some(now)
        }
        if old.general.mute_spectating != s.general.mute_spectating
            || old.general.mode != s.general.mode
            || old.general.steam_id != s.general.steam_id
        {
            self.engine.configure(config(&s))
        }
        if old.gun_sound != s.gun_sound
            || old.volume != s.volume
            || old.cues != s.cues
            || old.kill_sound != s.kill_sound
            || old.kill_voice != s.kill_voice
            || old.switch_sound != s.switch_sound
            || old.reload_sound != s.reload_sound
        {
            self.audio.clear()
        }
        if stop_flash(&old.flash, &s.flash) {
            self.audio.stop(audio::Group::Flash);
        }
        self.audio.normalize(s.volume.normalize);
        self.brain.s = s.clone();
        self.guard();
        self.audio.preload(&self.brain);
        self.look();
        self.tools();
        if tools::swing_key(&self.brain.s).is_none() {
            self.swing = None;
        }
        self.push(Push::Settings {
            rev,
            settings: Box::new(s),
        });
        Ok(rev)
    }
    fn request(&mut self, c: Call, now: u64) -> Reply {
        match c {
            Call::MakeStyle { .. }
            | Call::EditIcon { .. }
            | Call::IconInfo { .. }
            | Call::ExportStyle { .. }
            | Call::OpenStyle { .. }
            | Call::OpenAim { .. }
            | Call::Rescan => assets::request(c, self.roots.clone(), self.bus.clone(), self.test),
            Call::Preview {
                what: Preview::File { path },
            } => {
                let id = self.audio.begin_file();
                let bus = self.bus.clone();
                Box::new(move || {
                    let path = PathBuf::from(path);
                    let valid = path.extension().is_some_and(|x| {
                        ["mp3", "wav", "ogg", "flac", "m4a"]
                            .iter()
                            .any(|e| x.eq_ignore_ascii_case(e))
                    });
                    let clip = if valid && path.is_file() {
                        audio::Clips::new(0).get(&path).ok()
                    } else {
                        None
                    };
                    let (tx, rx) = mpsc::sync_channel(1);
                    let _ = bus.send(Msg::PreviewFile(id, clip, tx));
                    match rx.recv().unwrap_or(Err("no_device")) {
                        Ok(()) => json!({"ok":null}),
                        Err(e) => json!({"err":words::why(e)}),
                    }
                })
            }
            Call::Diagnose => {
                self.game.status.output_device = self.audio.name();
                let data = self
                    .last_packet
                    .is_some_and(|at| now.saturating_sub(at) < 30000);
                let mut diagnosis = self.game.diagnose(&self.brain.s, data);
                if !self.data.dir.join("copy-pending").exists() {
                    self.brain.missing(&mut diagnosis.checks);
                }
                let roots = self.roots.clone();
                Box::new(move || {
                    diagnosis.checks.push(assets::check(&roots));
                    json!({"ok":diagnosis})
                })
            }
            Call::Elevate => {
                let test = self.test;
                Box::new(move || {
                    if !test && win::elevate() {
                        json!({"ok":null})
                    } else {
                        json!({"err":"没有以管理员身份重开"})
                    }
                })
            }
            Call::AimPlaces => {
                let roots = self.roots.clone();
                Box::new(move || json!({"ok":aim::maps(&roots)}))
            }
            Call::OpenFolder { what } => {
                let (dir, test) = (self.data.dir.clone(), self.test);
                Box::new(move || match storage::folder(&dir, what) {
                    Ok(path) if test || win::open(&path) => json!({"ok":null}),
                    Ok(_) => json!({"err":"打不开文件夹"}),
                    Err(e) => json!({"err":words::io(&e)}),
                })
            }
            Call::Peaks {
                kind,
                style,
                weapon,
            } => {
                let levels = if matches!(kind, SoundKind::Kill | SoundKind::Voice) {
                    5
                } else {
                    1
                };
                let mut paths = vec![];
                for streak in 1..=levels {
                    let t = Target {
                        weapon: weapon.as_deref(),
                        streak,
                        ..Default::default()
                    };
                    paths.push(self.brain.resolve(kind, t, &style));
                }
                let clips = self.audio.clips();
                Box::new(move || json!({"ok":sound::waves(&clips,paths)}))
            }
            Call::Import { paths } => {
                let roots = self.roots.clone();
                let tx = self.bus.clone();
                Box::new(move || {
                    let _guard = IMPORT.lock().unwrap_or_else(|e| e.into_inner());
                    let paths = paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
                    let report = library::import(&roots[0], &paths);
                    let _ = tx.send(Msg::LibraryChanged(assets::Scan::new(&roots)));
                    json!({"ok":report})
                })
            }
            Call::Update { act } => {
                let (updater, tx) = (self.update.clone(), self.bus.clone());
                Box::new(move || {
                    let Some(u) = updater else {
                        return json!({"err":"这一版不带检查更新，去网站上看"});
                    };
                    match act {
                        UpdateAct::Check => u.check(),
                        UpdateAct::Get => u.download(),
                        // 打开前会再核对一遍，几百兆要一会儿，不能占着主循环
                        UpdateAct::Install => match u.package() {
                            Ok(file) if win::open(&file) => {
                                let _ = tx.send(Msg::Quit);
                            }
                            Ok(_) => return json!({"err":words::not_updated(update::Why::Launch)}),
                            Err(e) => return json!({"err":words::not_updated(e)}),
                        },
                    }
                    json!({"ok":null})
                })
            }
            Call::RenameStyle { shelf, from, to } => self.restyle(shelf, from, Some(to)),
            Call::RemoveStyle { shelf, name } => self.restyle(shelf, name, None),
            Call::ReadSongs { paths } => {
                let paths: Vec<PathBuf> = paths.into_iter().map(Into::into).collect();
                Box::new(move || json!({"ok":player::songs(&paths)}))
            }
            Call::FetchSong { text } => {
                let (sites, stop, tx) =
                    (self.sites.clone(), self.fetching.clone(), self.bus.clone());
                let dir = self.data.dir.join("songs");
                Box::new(move || {
                    static ONE: Mutex<()> = Mutex::new(());
                    let Ok(_one) = ONE.try_lock() else {
                        return json!({"err":"上一首还在下，等它下完"});
                    };
                    stop.store(false, Relaxed);
                    let on = |p| {
                        let _ = tx.try_send(Msg::Fetching(p));
                    };
                    match songs::fetch(&dir, &text, &sites, &stop, &on) {
                        Ok(got) => match player::songs(&[got.file]).pop() {
                            Some(mut song) => {
                                // 平台给的名字比文件里写的全
                                if !got.artist.is_empty() {
                                    (song.title, song.artist) = (got.title, got.artist)
                                }
                                // 分段的 m4a 里没写总长
                                if song.seconds == 0 {
                                    song.seconds = got.seconds
                                }
                                json!({"ok":song})
                            }
                            None => json!({"err":words::fetch(songs::Why::NotAudio)}),
                        },
                        Err(e) => json!({"err":words::fetch(e)}),
                    }
                })
            }
            _ => {
                let result = self.call(c, now);
                Box::new(move || match result {
                    Ok(v) => json!({"ok":v}),
                    Err(e) => json!({"err":e}),
                })
            }
        }
    }
    fn restyle(&self, shelf: Shelf, from: String, to: Option<String>) -> Reply {
        let (roots, tx) = (self.roots.clone(), self.bus.clone());
        Box::new(move || {
            let _guard = IMPORT.lock().unwrap_or_else(|e| e.into_inner());
            let done = match &to {
                Some(to) => library::rename(&roots, shelf, &from, to),
                None => library::remove(&roots, shelf, &from),
            };
            if let Err(e) = done {
                return json!({"err":words::style(&e)});
            }
            let lib = assets::Scan::new(&roots);
            let _ = tx.send(Msg::Restyled(shelf, from, to, lib));
            json!({"ok":null})
        })
    }
    fn call(&mut self, c: Call, now: u64) -> Result<Value, String> {
        match c {
            Call::Hello => {
                self.game.status.output_device = self.audio.name();
                Ok(json!(Hello {
                    name: self.brand.name.into(),
                    version: env!("CARGO_PKG_VERSION").into(),
                    rev: self.data.store.get().0,
                    settings: self.brain.s.clone(),
                    status: self.game.status.clone(),
                    imported: self.data.imported.clone(),
                    song_sites: self
                        .sites
                        .iter()
                        .filter_map(|s| s.name())
                        .map(Into::into)
                        .collect(),
                    sample_song: self.sample.map(Into::into),
                    links: self.links.clone(),
                }))
            }
            Call::SetSettings { base, settings } => {
                Ok(json!(self.set(base, *settings, now, None)?))
            }
            Call::Preview { what } => {
                self.audio.stop_preview();
                let show = match &what {
                    Preview::Screen { streak, headshot } => Some(Show::Kill {
                        streak: *streak,
                        headshot: *headshot,
                        preview: true,
                    }),
                    Preview::Flash { ms } => Some(Show::FlashPreview { ms: (*ms).max(1) }),
                    Preview::Hint => Some(Show::Hint {
                        text: self.brand.name.into(),
                        corner: self.brain.s.general.osd_corner,
                    }),
                    Preview::Aim => Some(
                        aim::preview(&self.roots, &self.brain.s.utility).ok_or("还没有瞄点图")?,
                    ),
                    _ => None,
                };
                if let Some(show) = show {
                    self.preview_screen(show, now)?;
                    return Ok(Value::Null);
                }
                let actions = self.brain.preview(what);
                self.actions(actions, "", now)?;
                Ok(Value::Null)
            }
            Call::StopPreview => {
                self.audio.stop_preview();
                if self.desktop.is_some() {
                    self.desktop_until = Some(now)
                }
                Ok(Value::Null)
            }
            Call::Library => Ok(json!(self.brain.lib.summary())),
            Call::Peaks { .. }
            | Call::Import { .. }
            | Call::RenameStyle { .. }
            | Call::RemoveStyle { .. }
            | Call::Update { .. }
            | Call::FetchSong { .. }
            | Call::Elevate
            | Call::AimPlaces
            | Call::OpenFolder { .. }
            | Call::ReadSongs { .. } => unreachable!(),
            Call::MakeStyle { .. }
            | Call::EditIcon { .. }
            | Call::IconInfo { .. }
            | Call::ExportStyle { .. }
            | Call::OpenStyle { .. }
            | Call::OpenAim { .. }
            | Call::Rescan
            | Call::Diagnose => unreachable!(),
            Call::FlashFile { name } => {
                if !assets::plain(&name) {
                    return Err(words::style(&library::StyleError::BadName));
                }
                let path = self
                    .brain
                    .lib
                    .flash_images(&name)
                    .first()
                    .filter(|p| p.is_file())
                    .ok_or_else(|| words::style(&library::StyleError::Missing))?;
                Ok(json!(path))
            }
            Call::RenameSnapshot { id, name } => {
                self.data
                    .store
                    .rename_snapshot(&id, &name)
                    .map_err(|e| words::io(&e))?;
                Ok(Value::Null)
            }
            Call::UpdateSnapshot { id } => {
                self.data
                    .store
                    .update_snapshot(&id)
                    .map_err(|e| words::io(&e))?;
                Ok(Value::Null)
            }
            Call::StopFetch => {
                self.fetching.store(true, Relaxed);
                Ok(Value::Null)
            }
            Call::UpdateInfo => {
                let info = self.update.as_ref().map(|u| words::update(u.info()));
                Ok(json!(info))
            }
            Call::Recent => Ok(json!(self.recent)),
            Call::Snapshots => Ok(json!(self.data.store.snapshots())),
            Call::TakeSnapshot { name } => Ok(json!(self
                .data
                .store
                .take_snapshot(&name, false)
                .map_err(|e| words::io(&e))?)),
            Call::RestoreSnapshot { id } => {
                let s = self
                    .data
                    .store
                    .load_snapshot(&id)
                    .map_err(|e| words::io(&e))?;
                Ok(json!(self.set(
                    self.data.store.get().0,
                    s,
                    now,
                    Some(&id)
                )?))
            }
            Call::DeleteSnapshot { id } => {
                self.data
                    .store
                    .delete_snapshot(&id)
                    .map_err(|e| words::io(&e))?;
                Ok(Value::Null)
            }
            Call::RepairGame => {
                self.game.repair(&self.brain.s, now)?;
                self.guard_hud();
                Ok(Value::Null)
            }
            Call::Microphones => Ok(json!(if self.test {
                vec![]
            } else {
                win::microphones().map_err(|_| "读不到麦克风列表，检查一下 Windows 的录音设置")?
            })),
            Call::Quit => Ok(Value::Null),
            Call::ReadCrosshair { code } => {
                let decoded = cfg::sharecode::decode(code.trim()).map_err(words::sharecode)?;
                let notes = crosshair_notes(&decoded);
                let x = decoded
                    .to_model(overlay::screen_height() as u16)
                    .map_err(words::sharecode)?;
                // 码里没有的（开关、击杀动画）留着现在的
                Ok(json!(SharedCrosshair {
                    notes,
                    crosshair: Crosshair {
                        shape: x.shape,
                        size: x.size,
                        gap: x.gap,
                        thickness: x.thickness,
                        outline: x.outline,
                        color: x.color,
                        opacity: x.opacity,
                        dot: x.dot,
                        ..self.brain.s.crosshair.clone()
                    }
                }))
            }
            Call::ShareCrosshair => {
                use cfg::sharecode::{encode, Crosshair as X};
                let height = overlay::screen_height() as u16;
                let code = X::from_model(&self.brain.s.crosshair, height).and_then(|c| encode(&c));
                Ok(json!(code.map_err(words::sharecode)?))
            }
            Call::IconFile { style, name } => {
                let plain = !name.contains(['/', '\\', ':']) && !name.starts_with('.');
                let file = self
                    .brain
                    .lib
                    .icon_dir(&style)
                    .filter(|_| plain)
                    .map(|d| d.join(&name))
                    .filter(|p| p.is_file());
                Ok(json!(file.ok_or("没有这张图标")?))
            }
            Call::Music { act } => {
                self.song = None;
                let ok = self.extras.act(act);
                ok.then_some(Value::Null)
                    .ok_or("放不了，没找到耳机或音箱".into())
            }
            Call::NowPlaying => Ok(json!(self.extras.now())),
            Call::PlaySlot { index } => {
                let b = &self.brain.s.soundboard;
                let slot = b.slots.get(index as usize).ok_or("没有这个声音了")?;
                match self.extras.board() {
                    Some(b) if b.status().cable => b.play(index as usize),
                    // 还没装好虚拟声卡也能先听听
                    _ => {
                        let failed = self.audio.file(slot.path.as_ref(), b.volume * slot.volume);
                        failed.map_err(words::why)?
                    }
                }
                Ok(Value::Null)
            }
            Call::Board => {
                let status = match self.extras.board() {
                    Some(b) => b.status(),
                    // 没打开时也要能看出装没装
                    None => BoardStatus {
                        cable: !self.test
                            && audio::outputs()
                                .is_ok_and(|v| v.iter().any(|n| n.contains("CABLE Input"))),
                        ..Default::default()
                    },
                };
                Ok(json!(status))
            }
            Call::TryAfterlife { on } => {
                let ok = self.extras.try_video(on);
                ok.then_some(Value::Null)
                    .ok_or("没打开，重启软件再试".into())
            }
            Call::ExportKit { id, path } => {
                let store = &self.data.store;
                let name = store.snapshots().into_iter().find(|x| x.id == id);
                let name = name.ok_or("找不到这套方案，可能已经删掉了")?.name;
                let s = store.load_snapshot(&id).map_err(|e| words::io(&e))?;
                let file = ::settings::export_kit(&name, &s);
                ::settings::write_file(path.as_ref(), &file).map_err(|e| words::file_io(&e))?;
                Ok(Value::Null)
            }
            Call::ImportKit { path } => {
                let (name, s) = ::settings::import_kit(path.as_ref(), &self.brain.s)
                    .map_err(|e| words::file(&e))?;
                let saved = self.data.store.add_snapshot(&name, &s);
                Ok(json!(saved.map_err(|e| words::io(&e))?))
            }
            Call::ExportCrosshair { path } => {
                let file = ::settings::export_xchr(&self.brain.s.crosshair);
                ::settings::write_file(path.as_ref(), &file).map_err(|e| words::file_io(&e))?;
                Ok(Value::Null)
            }
            Call::ImportCrosshair { path } => {
                let big = fs::metadata(&path).map_err(|e| words::file_io(&e))?.len() > 16 << 20;
                let bytes = if big {
                    vec![]
                } else {
                    fs::read(&path).map_err(|e| words::file_io(&e))?
                };
                let c = ::settings::import_xchr(&bytes, &self.brain.s.crosshair);
                Ok(json!(c.map_err(|e| words::file(&e))?))
            }
            Call::Listen => unreachable!(),
        }
    }

    fn handle(&mut self, msg: Msg, start: Instant, now: u64) -> bool {
        match msg {
            Msg::Packet(port, p) if port == self.server.port => {
                let received = p.received.saturating_duration_since(start).as_millis() as u64;
                self.last_packet = Some(received);
                if now.saturating_sub(received) > 500 {
                    self.record(
                        "收到游戏数据".into(),
                        "来晚了半秒以上，电脑可能太忙".into(),
                        false,
                    )
                }
                let mut events = vec![];
                self.engine.packet(received, now, &p.json, &mut events);
                self.events(events, now);
            }
            Msg::Request(Call::Diagnose, reply) if !self.test => {
                self.diagnoses.push(reply);
                self.game.probe(&self.bus, &self.brain.s);
            }
            Msg::Request(c, reply) => {
                let _ = reply.try_send(self.request(c, now));
            }
            Msg::Listen(s) => {
                if let Some(ui) = &mut self.ui {
                    if ui.pid == s.pid {
                        ui.connected = true;
                        ui.closing = None;
                        if std::mem::take(&mut ui.pending_show) {
                            s.push(&Arc::new(br#"{"type":"show"}"#.to_vec()));
                        }
                    }
                }
                self.listeners.push(s);
            }
            Msg::Closed(id) => {
                self.listeners.retain(|s| s.id != id);
                if let Some(ui) = &mut self.ui {
                    if ui.connected && !self.listeners.iter().any(|s| s.pid == ui.pid) {
                        ui.connected = false;
                        ui.closing = Some(now + 10000);
                    }
                }
            }
            Msg::Key(p) => self.key(p, now),
            Msg::Extra(r) => self.extra(r),
            Msg::Update(i) => self.push(Push::Update {
                info: words::update(i),
            }),
            Msg::Fetching(percent) => self.push(Push::Fetching { percent }),
            Msg::Loaded(r, clip) => {
                let (kind, gain) = (r.sound.kind, r.sound.gain);
                if let Some(clip) = self.audio.loaded(r, clip, Instant::now()) {
                    if let Some(b) = self
                        .extras
                        .board()
                        .filter(|_| heard(&self.brain.s.soundboard.forward, kind))
                    {
                        b.forward(clip, gain)
                    }
                }
            }
            Msg::Show => self.show(),
            Msg::UiExit(pid, broken) if self.ui.as_ref().is_some_and(|u| u.pid == pid) => {
                let ui = self.ui.take().unwrap();
                self.listeners.retain(|s| s.pid != pid);
                let again = broken && self.reopened.is_none_or(|t| now.saturating_sub(t) > 60_000);
                if ui.pending_show || again {
                    if broken {
                        log(&self.data.dir, "ui_reopened");
                        self.reopened = Some(now);
                    }
                    self.show()
                } else if broken {
                    // 接连崩就不再开了，游戏里的功能照常，用户可以再点图标
                    log(&self.data.dir, "ui_broken")
                } else if !self.brain.s.general.keep_running {
                    return false;
                }
            }
            Msg::Exclusive(value) => self.game.status.exclusive_fullscreen = value,
            Msg::PreviewFile(id, clip, reply) => {
                let _ = reply.try_send(self.audio.finish_file(id, clip));
            }
            Msg::LibraryChanged(scan) => {
                if self.stamp != scan.stamp {
                    self.stamp = scan.stamp;
                    self.brain.lib = scan.lib;
                    self.refresh_assets();
                }
            }
            Msg::Restyled(shelf, from, to, lib) => {
                self.stamp = lib.stamp;
                self.brain.lib = lib.lib;
                let mut s = self.brain.s.clone();
                if ::settings::replace_style(&mut s, shelf, &from, to.as_deref()) > 0
                    && self.set(self.data.store.get().0, s, now, None).is_err()
                {
                    log(&self.data.dir, "restyle_failed");
                    let text = format!("「{from}」改好了，但设置没存上，去它的页面重新选一次");
                    self.push(Push::Say { text })
                }
                self.refresh_assets();
            }
            Msg::Probe(running, dir, admin) => {
                self.game.probed(running, dir, admin, &self.brain.s);
                self.tools();
                if std::mem::take(&mut self.port_pending)
                    && self.game.port_changed(&self.brain.s, now).is_err()
                {
                    log(&self.data.dir, "port_failed")
                }
                for reply in std::mem::take(&mut self.diagnoses) {
                    let _ = reply.try_send(self.request(Call::Diagnose, now));
                }
            }
            Msg::Quit => return false,
            _ => {}
        }
        true
    }
    fn tick(&mut self, now: u64) {
        if due(self.engine.next_tick(), now) {
            let mut events = vec![];
            self.engine.tick(now, &mut events);
            self.events(events, now);
        }
        if let Some((a, label)) = self.brain.win_due(now) {
            let _ = self.actions(vec![a], &label, now);
        }
        if due(self.brain.low_at, now) {
            if let Some(a) = self.brain.low(self.engine.state(), now) {
                let _ = self.actions(vec![a], "残血", now);
            }
        }
        if due(self.desktop_until, now) {
            self.desktop_until = None;
            if let Some(desktop) = self.desktop.take() {
                thread::spawn(move || drop(desktop));
            }
        }
        if let Some(show) = self.aim.renew(now) {
            self.draw(show)
        }
        if due(self.swing, now) {
            self.swing(now)
        }
        if due(self.hud.next_tick(), now) {
            self.hud.tick(now)
        }
        if let Some(text) = self.hud.take_change() {
            self.game.color(text, now)
        }
        if due(self.game.hud_at, now) {
            self.guard_hud();
            self.game.write_color(now)
        }
        if due(self.game.repair_at, now) && self.game.repair(&self.brain.s, now).is_err() {
            log(&self.data.dir, "repair_failed")
        }
        if let Some(ui) = &mut self.ui {
            if due(ui.closing, now) {
                ui.closing = None;
                ui.terminate()
            }
        }
        let h = &self.brain.s.hud;
        if self.hud_guard.is_some() && (!h.on || !h.rules_on) && self.game.hud_at.is_none() {
            game::disarm_hud(&self.data.dir, std::process::id());
            self.hud_guard = None;
        }
        if due(self.keys_at, now) {
            self.tools.watch(&self.brain.s, self.aim.picking());
            self.keys_at = None;
        }
        if self.tools.keys_failed {
            self.keys_at.get_or_insert(now + 5000);
        } else {
            self.keys_at = None;
        }
        self.status(now);
    }
    fn deadline(&self) -> Option<u64> {
        [
            self.engine.next_tick(),
            self.brain.low_at,
            self.desktop_until,
            self.aim.renewal(),
            self.brain.win_at,
            self.swing,
            self.hud.next_tick(),
            self.game.hud_at,
            self.game.repair_at,
            self.status_at,
            self.keys_at,
            self.ui.as_ref().and_then(|u| u.closing),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn run(mut self, rx: mpsc::Receiver<Msg>, start: Instant) {
        let now = || start.elapsed().as_millis() as u64;
        let mut ack = None;
        loop {
            self.tick(now());
            let message = match self.deadline() {
                Some(at) => rx.recv_timeout(Duration::from_millis(at.saturating_sub(now()))),
                None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            match message {
                Ok(Msg::Shutdown(tx)) => {
                    ack = Some(tx);
                    break;
                }
                Ok(msg) => {
                    if !self.handle(msg, start, now()) {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
        }
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(1850));
            std::process::exit(1)
        });
        // 留在玩家电脑上的东西先还原，慢的放最后
        self.extras.stop_board();
        self.audio.clear();
        self.game
            .color(format!("cl_hud_color {}\n", self.brain.s.hud.base), now());
        self.game.write_color(now());
        if self.hud_guard.is_some() && self.game.hud_at.is_none() {
            game::disarm_hud(&self.data.dir, std::process::id())
        }
        drop(self.tools);
        drop(self.screen);
        drop(self.audio);
        drop(self.extras);
        drop(self.update);
        drop(self.ui);
        log(&self.data.dir, "exit");
        if let Some(tx) = ack {
            let _ = tx.send(());
        }
    }
}

fn start(parts: Parts) -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let test_id = env::var("FANPAI_CORE_TEST").ok();
    let test = test_id.is_some();
    if test_id
        .as_ref()
        .is_some_and(|id| id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("test_id".into());
    }
    let dir = if test {
        PathBuf::from(env::var_os("FANPAI_DATA_DIR").ok_or("test_dir")?)
    } else {
        ::settings::data_dir(parts.brand.home)
    };
    let fixed = test.then(|| dir.join("game-root"));
    if test && (!dir.is_absolute() || !dir.is_dir()) {
        return Err("test_dir".into());
    }
    storage::panic_log(dir.clone());
    let show = !env::args_os().any(|a| a == "--background");
    let (bus, rx) = mpsc::sync_channel(128);
    let Some((_instance, pipe)) =
        pipe::start(bus.clone(), parts.brand.home, test_id.as_deref(), show)?
    else {
        return Ok(());
    };
    let old = if test {
        Some(dir.join("legacy"))
    } else {
        ::settings::legacy_dir(parts.brand.legacy)
    };
    let mut data = Data::open(dir, old)?;
    log(&data.dir, "start");
    let audio = sound::Output::start(&data.dir, test, bus.clone());
    let mut s = data.store.get().1.clone();
    if s.general.autostart && !test {
        // 软件换过位置、或者是从旧版升上来的，自启那一条还指着老地方
        let _ = win::autostart(parts.brand.autostart, true);
    }
    let listener = GsiServer::start(if test { 0 } else { s.general.gsi_port })?;
    let port_pending = listener.port() != s.general.gsi_port;
    if port_pending {
        s.general.gsi_port = listener.port();
        data.store.set(data.store.get().0, s.clone())?;
    }
    let mut game = game::Game::new(fixed, &s);
    video_mode::start(&mut game.status, &bus, test);
    game.probe(&bus, &s);
    if test && port_pending {
        game.port_changed(&s, 0)?
    }
    let server = Receiver::start(listener, bus.clone());
    let mut roots = vec![data.dir.join("library")];
    if !test {
        roots.push(env::current_exe()?.with_file_name("library"))
    }
    fs::create_dir_all(&roots[0])?;
    let assets::Scan { lib, stamp } = *assets::Scan::new(&roots);
    if let Some(old) = data.legacy.take() {
        let (tx, roots, dir) = (bus.clone(), roots.clone(), data.dir.clone());
        thread::spawn(move || {
            let _guard = IMPORT.lock().unwrap_or_else(|e| e.into_inner());
            let src = old.join("resources");
            let mut last = Instant::now();
            if library::copy_legacy(
                if src.is_dir() { &src } else { &old },
                &roots[0],
                &mut |_, _| {
                    // 搬好一批就先给出来，不用干等全部
                    if last.elapsed() > Duration::from_secs(2) {
                        let _ = tx.send(Msg::LibraryChanged(assets::Scan::new(&roots)));
                        last = Instant::now();
                    }
                    true
                },
            )
            .is_ok()
            {
                let _ = fs::remove_file(dir.join("copy-pending"));
            }
            let _ = tx.send(Msg::LibraryChanged(assets::Scan::new(&roots)));
        });
    }
    let _tray = if test {
        None
    } else {
        win::Tray::start(bus.clone())
    };
    let engine = Engine::new(config(&s));
    let hud = cfg::HudRuntime::new(&s.hud);
    audio.normalize(s.volume.normalize);
    let brain = Brain::new(s, lib, SystemTime::UNIX_EPOCH.elapsed()?.as_nanos() as u64);
    audio.preload(&brain);
    let tools = tools::Tools::new((!test).then(|| bus.clone()));
    let aim = aim::Aim::new(&data.dir);
    let extras = extras::Extras::new(data.dir.clone(), (!test).then(|| bus.clone()));
    let update = parts.update.filter(|_| !test).and_then(|urls| {
        let bus = bus.clone();
        let on = move |i| {
            let _ = bus.try_send(Msg::Update(i));
        };
        let urls = urls.map(Into::into);
        update::Updater::start(urls, env!("CARGO_PKG_VERSION"), &data.dir, on).ok()
    });
    let mut core = Core {
        data,
        roots,
        test,
        bus,
        pipe,
        ui: None,
        listeners: vec![],
        diagnoses: vec![],
        engine,
        server,
        brain,
        audio,
        tools,
        extras,
        update: update.map(Arc::new),
        brand: parts.brand,
        links: parts.links,
        stamp,
        desktop: None,
        desktop_until: None,
        sites: parts.sites.into(),
        sample: parts.sample,
        fetching: Default::default(),
        aim,
        song: None,
        reopened: None,
        swing: None,
        screen: if test { None } else { Overlay::start().ok() },
        game,
        hud,
        last_status: Status::default(),
        status_after: 0,
        status_at: None,
        last_packet: None,
        recent: VecDeque::new(),
        port_pending,
        guarded: false,
        hud_guard: None,
        keys_at: None,
    };
    core.guard();
    core.look();
    core.tools();
    if show {
        core.show()
    }
    core.run(rx, start);
    Ok(())
}
/// 软件叫什么、东西放哪。两版装在同一台电脑上要互不干扰
#[derive(Clone, Copy)]
pub struct Brand {
    pub name: &'static str,
    /// `%LOCALAPPDATA%` 下的数据文件夹
    pub home: &'static str,
    /// 旧版的数据文件夹，第一次打开时从那里搬设置
    pub legacy: &'static str,
    /// 开机自启在注册表里的名字，和旧版一样才能接着管
    pub autostart: &'static str,
}
impl Default for Brand {
    fn default() -> Self {
        Self {
            name: "CS2 Customizer",
            home: "CS2Customizer\\data",
            legacy: "CS2Customizer",
            autostart: "CS2Customizer",
        }
    }
}
/// 开源版和正式版不一样的地方
#[derive(Default)]
pub struct Parts {
    pub brand: Brand,
    pub links: BTreeMap<String, String>,
    /// 能直接贴链接的音乐平台
    pub sites: Vec<Box<dyn songs::Site>>,
    /// 一首现成的歌，歌单空着时给用户先用
    pub sample: Option<&'static str>,
    /// 检查更新的主、备地址。没有就从不联网
    pub update: Option<[&'static str; 2]>,
}
pub fn run(parts: Parts) {
    if env::args_os().nth(1).is_some_and(|a| a == "--quit") {
        std::process::exit(!pipe::stop(parts.brand.home) as i32)
    }
    if !win::startup_args(parts.brand.home) {
        return;
    }
    if let Err(e) = start(parts) {
        eprintln!("{e}");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_trouble_clears_without_losing_other_failures() {
        assert_eq!(
            serde_json::to_string(&troubles(true, true, true)).unwrap(),
            r#"["gameFiles","keys","duck"]"#
        );
        assert_eq!(
            troubles(true, false, true),
            [Trouble::GameFiles, Trouble::Duck]
        );
    }
    #[test]
    fn sound_switches() {
        let mut s = Settings::default();
        s.gun_sound.on = false;
        assert!(!needs_guard(&s));
        s.hud.on = true;
        s.hud.rules_on = true;
        assert!(needs_guard(&s));
        s.hud.on = false;
        s.gun_sound.on = true;
        assert!(needs_guard(&s));
        s.gun_sound.duck = false;
        s.cues.death_duck = true;
        assert!(!needs_guard(&s));
        s.cues.on = true;
        assert!(needs_guard(&s));
        s.flash.on = true;
        s.flash.sound = true;
        let old = s.flash.clone();
        assert!(!stop_flash(&old, &old));
        s.flash.sound = false;
        assert!(stop_flash(&old, &s.flash));
        s.flash.sound = true;
        s.flash.on = false;
        assert!(stop_flash(&old, &s.flash));
    }
    #[test]
    fn warmup_video_budget_ends_at_match_start() {
        assert!(resets_video(&GameEvent::Cue {
            cue: Cue::MatchStart
        }));
        assert!(!resets_video(&GameEvent::Cue {
            cue: Cue::RoundStart
        }));
        assert!(!resets_video(&GameEvent::RoundReset));
    }
}
