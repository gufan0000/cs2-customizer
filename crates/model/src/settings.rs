//! 新版设置。按功能分组，一组对应界面左边功能表里的一项。
//! 约定：
//! - 每组都有 `on`；关掉只停功能，别的值原样留着。
//! - 声音风格用风格文件夹名，`None` 是没选。按武器单独设的只记和默认不同的：
//!   没有这把枪的键 = 跟着默认走；值是 `null` = 这把枪不出声；值是名字 = 用这个风格。
//! - 比例一律 0～1，时间一律毫秒，颜色一律 `#rrggbb`。
//! - 每个字段都有默认值，旧文件缺字段不算坏。
use crate::event::Cue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// 界面上「给某把枪单独换」。键是武器 id
pub type PerWeapon = BTreeMap<String, Option<String>>;

macro_rules! group {
    ($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
        #[serde(rename_all = "camelCase", default)]
        #[ts(export, export_to = "../../../apps/ui/src/gen/")]
        pub struct $name { $($(#[$fm])* pub $f: $t),* }
        impl Default for $name { fn default() -> Self { Self { $($f: $d),* } } }
    };
}
macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $first:ident $(, $v:ident)* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
        #[serde(rename_all = "camelCase")]
        #[ts(export, export_to = "../../../apps/ui/src/gen/")]
        pub enum $name { #[default] $first $(, $v)* }
    };
}

pub const SETTINGS_VERSION: u32 = 1;

group!(Settings {
    version: u32 = SETTINGS_VERSION,
    general: General = Default::default(),
    volume: Volumes = Default::default(),
    kill_sound: KillSound = Default::default(),
    kill_voice: StylePick = Default::default(),
    gun_sound: GunSound = Default::default(),
    switch_sound: WeaponSound = Default::default(),
    reload_sound: WeaponSound = Default::default(),
    cues: Cues = Default::default(),
    effects: Effects = Default::default(),
    kill_icon: KillIcon = Default::default(),
    crosshair: Crosshair = Default::default(),
    flash: Flash = Default::default(),
    hud: Hud = Default::default(),
    magnifier: Magnifier = Default::default(),
    viewmodel: Viewmodel = Default::default(),
    utility: Utility = Default::default(),
    music: Music = Default::default(),
    soundboard: Soundboard = Default::default(),
    afterlife: Afterlife = Default::default(),
    map_kits: MapKits = Default::default(),
});

choice!(GameMode { Match, Deathmatch });
choice!(Corner {
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft
});
group!(General {
    /// CS2 安装目录（含 `game/csgo` 的那一层）。空 = 自动找
    game_dir: Option<String> = None,
    gsi_port: u16 = 3000,
    /// 只在 GSI 没给 `provider.steamid` 时兜底
    steam_id: Option<String> = None,
    /// 连杀怎么数。旧版的「死斗模式」
    mode: GameMode = GameMode::Match,
    /// 看别人打的时候不出声、不出图标
    mute_spectating: bool = true,
    autostart: bool = false,
    /// 关掉窗口后继续工作
    keep_running: bool = true,
    /// 游戏里角落的小提示
    osd: bool = true,
    osd_corner: Corner = Corner::BottomRight,
    /// 界面文字大一点
    big_text: bool = false,
    /// 界面少一点动画
    calm_ui: bool = false,
    onboarded: bool = false,
    debug_log: bool = false,
});

group!(Volumes {
    master: f32 = 1.0,
    kill_sound: f32 = 1.0,
    kill_voice: f32 = 1.0,
    gun_sound: f32 = 1.0,
    switch_sound: f32 = 1.0,
    reload_sound: f32 = 1.0,
    death: f32 = 1.0,
    cues: f32 = 1.0,
    /// 不同素材调到差不多响
    normalize: bool = true,
});

group!(KillSound {
    on: bool = false,
    style: Option<String> = None,
    per_weapon: PerWeapon = Default::default(),
    /// 爆头有专属声音时用它
    headshot: bool = true,
});
group!(StylePick {
    on: bool = false,
    style: Option<String> = None,
    per_weapon: PerWeapon = Default::default(),
});
group!(WeaponSound {
    on: bool = false,
    style: Option<String> = None,
    per_weapon: PerWeapon = Default::default(),
});

group!(GunSound {
    on: bool = false,
    style: Option<String> = None,
    per_weapon: PerWeapon = Default::default(),
    /// 开枪时压低游戏原声
    duck: bool = true,
    /// 压到原来的几成
    duck_to: f32 = 0.18,
    duck_attack_ms: u32 = 0,
    duck_release_ms: u32 = 120,
    /// 某把枪单独的压声设置
    per_weapon_duck: BTreeMap<String, DuckTune> = Default::default(),
});
group!(DuckTune { hold_ms: Option<u32> = None, to: Option<f32> = None });

choice!(
    /// 提示音的几组，各有各的开关
    CueGroup { Death, LowHealth, Round, Bomb, Match, Grenade }
);
// 死亡、回合、C4、残血、投掷物这一页
group!(Cues {
    on: bool = false,
    /// 单独关掉的几组。选好的声音留着
    off: Vec<CueGroup> = Default::default(),
    /// 被击杀
    death: Option<String> = None,
    death_duck: bool = false,
    /// 键是 `Cue`；没有这一项 = 不出声
    styles: BTreeMap<Cue, String> = Default::default(),
    /// 键是投掷物的武器 id
    grenades: BTreeMap<String, String> = Default::default(),
    low_health_below: u32 = 20,
    /// 一直残血时隔多久再响；0 = 只响一次
    low_health_every_ms: u32 = 0,
});

choice!(EffectPreset {
    ImpactSparks,
    FrenzyKill,
    BlueStorm,
    NeonPulse,
    ToxicSurge,
    AmberOverdrive,
    FrostShock,
    LiteCompetitive
});
choice!(EffectPlay {
    Streak,
    Steady,
    Chaos
});
group!(Effects {
    on: bool = false,
    preset: EffectPreset = EffectPreset::ImpactSparks,
    play: EffectPlay = EffectPlay::Streak,
    /// 1 是标准
    strength: f32 = 1.0,
    /// 边缘宽度占屏幕短边的比例
    width: f32 = 0.10,
    duration_ms: u32 = 420,
    headshot_boost: f32 = 1.25,
});

group!(KillIcon {
    on: bool = false,
    style: Option<String> = None,
    headshot: bool = true,
    fade: bool = true,
    look: IconLook = Default::default(),
    /// 按风格各记各的大小和位置；没记的用 `look`
    per_style: BTreeMap<String, IconLook> = Default::default(),
    hidden: Vec<String> = Default::default(),
});
group!(IconLook {
    scale: f32 = 1.0,
    /// 离屏幕中心的像素数，按 1080 高算。右、下为正
    x: f32 = 0.0,
    y: f32 = 130.0,
    opacity: f32 = 1.0,
    /// 空 = 用素材自己的帧率
    fps: Option<f32> = None,
});

choice!(CrosshairShape {
    Cross,
    T,
    Circle,
    Dot,
    Custom
});
choice!(CrosshairMotion {
    None,
    Breathing,
    Pulse,
    Color,
    Rotate,
    Wave,
    Bounce,
    Blink,
    Shake
});
choice!(CrosshairKill {
    None,
    Pulse,
    Explosion,
    Rotate,
    Shake,
    XFlash,
    RainbowWave,
    Shatter,
    MultiPulse,
    NeonWave,
    XOverlay
});
group!(Crosshair {
    on: bool = false,
    shape: CrosshairShape = CrosshairShape::Cross,
    /// 线长、粗细、中间空隙、描边，单位像素
    size: f32 = 9.0,
    thickness: f32 = 2.0,
    gap: f32 = 4.0,
    outline: f32 = 1.0,
    dot: bool = false,
    color: String = "#5dff8f".into(),
    opacity: f32 = 1.0,
    /// 自己画的准心：每行一串 0/1
    custom: Vec<String> = Default::default(),
    motion: CrosshairMotion = CrosshairMotion::None,
    on_kill: CrosshairKill = CrosshairKill::XOverlay,
    /// 准心快速回正
    reset: bool = false,
    reset_key: String = "mouse1".into(),
    reset_second: bool = false,
    reset_second_key: String = "mouse2".into(),
});

choice!(FlashStyle {
    Standard,
    Blur,
    Rainbow,
    Wave,
    Flicker,
    Spiral,
    Particles,
    Pulse,
    Halo
});
choice!(Rotation {
    Random,
    Sequence,
    Fixed
});
group!(Flash {
    on: bool = false,
    color: String = "#43e8ff".into(),
    opacity: f32 = 0.6,
    style: FlashStyle = FlashStyle::Standard,
    fade_in: bool = false,
    fade_out: bool = true,
    /// 正对着一颗闪光时多久退干净；只擦到一下的按比例更快
    fade_ms: u32 = 1400,
    /// 图片风格；空 = 不放图
    image: Option<String> = None,
    image_opacity: f32 = 0.4,
    /// 左上角位置和宽高，占屏幕的比例
    image_rect: [f32; 4] = [0.2, 0.2, 0.45, 0.45],
    image_rotation: Rotation = Rotation::Random,
    sound: bool = false,
    sound_style: Option<String> = None,
    sound_volume: f32 = 0.6,
    sound_rotation: Rotation = Rotation::Sequence,
    /// 闪光结束就停声
    sound_stop: bool = false,
});

choice!(HudEffect {
    Solid,
    Flash,
    Blink,
    Pulse
});
choice!(
    /// 顺序就是优先级，从高到低
    HudWhen { Death, MultiKill, HeadshotKill, Kill, BombPlanted, LowHealth, RoundWin, RoundLose, Rifle, Sniper, Pistol, Knife, RoundLive, RoundStart }
);
group!(Hud {
    on: bool = false,
    /// 平时的颜色。0～10，游戏只有这 11 种
    base: u8 = 0,
    /// 关掉就只用平时的颜色
    rules_on: bool = true,
    rules: Vec<HudRule> = vec![
        HudRule { when: HudWhen::Kill, color: 8, ..Default::default() },
        HudRule { when: HudWhen::HeadshotKill, color: 7, ..Default::default() },
        HudRule { when: HudWhen::MultiKill, color: 8, hold_ms: 4000, ..Default::default() },
        HudRule { when: HudWhen::Death, color: 5, hold_ms: 5000, ..Default::default() },
        HudRule { when: HudWhen::LowHealth, color: 5, effect: HudEffect::Blink, alt: Some(1), ..Default::default() },
    ],
    low_health_below: u32 = 20,
    /// 按数字键切枪时换色。键 "1"～"9"
    keys: BTreeMap<String, u8> = Default::default(),
    /// 借哪个移动键刷新颜色（w/a/s；d 不许用，见 40 条规则第 35 条）
    refresh_key: String = "w".into(),
});
group!(HudRule {
    on: bool = true,
    when: HudWhen = HudWhen::Death,
    color: u8 = 8,
    effect: HudEffect = HudEffect::Solid,
    /// 闪烁时的另一种颜色
    alt: Option<u8> = None,
    /// 事件类的持续时间；状态类不看它
    hold_ms: u32 = 3000,
    flash_ms: u32 = 200,
});

choice!(HoldOrToggle { Hold, Toggle });
group!(Magnifier {
    on: bool = false,
    zoom: f32 = 2.0,
    key: String = "mouse2".into(),
    second_key: Option<String> = None,
    trigger: HoldOrToggle = HoldOrToggle::Hold,
    /// 按住多久才放大，免得点一下也放大。只有按住的方式看它
    hold_delay_ms: u32 = 0,
    /// 哪些武器生效（武器 id）
    weapons: Vec<String> = Default::default(),
    per_weapon_zoom: BTreeMap<String, f32> = Default::default(),
    /// 画面中心微调，像素
    offset: [f32; 2] = [0.0, 0.0],
    sens_sync: bool = false,
    base_sens: f32 = 1.0,
    sens_scale: f32 = 0.82,
    sync_key: String = "SCROLLLOCK".into(),
});

group!(Viewmodel {
    on: bool = false,
    presets: Vec<ViewPreset> = Default::default(),
    cycle_key: Option<String> = None,
    /// 过一会儿自动换下一个
    auto: bool = false,
    auto_key: Option<String> = None,
    auto_every_ms: u32 = 3000,
});
group!(ViewPreset {
    name: String = String::new(),
    key: Option<String> = None,
    fov: f32 = 68.0,
    x: f32 = 2.5,
    y: f32 = 0.0,
    z: f32 = -1.5,
});

choice!(UtilitySort {
    Frequency,
    Recent,
    Manual
});
group!(Utility {
    on: bool = false,
    key: String = "=".into(),
    trigger: HoldOrToggle = HoldOrToggle::Toggle,
    opacity: f32 = 0.9,
    menu_opacity: f32 = 0.8,
    scale: f32 = 1.0,
    x: f32 = 0.0,
    y: f32 = 0.0,
    show_ms: u32 = 10000,
    sort: UtilitySort = UtilitySort::Frequency,
});

choice!(PlayOrder {
    Sequence,
    Shuffle,
    RepeatOne,
    RepeatAll
});
choice!(OnDeath {
    Play,
    Lower,
    Pause,
    Nothing
});
choice!(OnRevive { Lower, Pause, Keep });
group!(Song {
    title: String = String::new(),
    artist: String = String::new(),
    /// 本机路径或网址
    path: String = String::new(),
    seconds: u32 = 0,
});
group!(Playlist { name: String = String::new(), songs: Vec<Song> = Default::default() });
group!(Music {
    on: bool = false,
    volume: f32 = 0.5,
    order: PlayOrder = PlayOrder::Sequence,
    on_death: OnDeath = OnDeath::Play,
    /// 阵亡时换个音量；空 = 不换
    death_volume: Option<f32> = None,
    on_revive: OnRevive = OnRevive::Lower,
    revive_volume: f32 = 0.2,
    fade: bool = true,
    fade_in_ms: u32 = 500,
    fade_out_ms: u32 = 300,
    playlists: Vec<Playlist> = Default::default(),
    current: Option<String> = None,
    /// 换歌时在游戏角落里说一声
    show_bar: bool = true,
});

choice!(BoardMode { Replace, Mix, Auto });
// 哪些声音也让队友听到
group!(Forward {
    on: bool = false,
    kill_sound: bool = true,
    kill_voice: bool = true,
    gun_sound: bool = false,
    switch_sound: bool = false,
    reload_sound: bool = false,
    death: bool = false,
    cues: bool = false,
});
group!(BoardSlot {
    name: String = String::new(),
    key: String = String::new(),
    path: String = String::new(),
    /// 0～2，1 是原来的大小
    volume: f32 = 1.0,
});
group!(Soundboard {
    on: bool = false,
    /// 0～2，1 是原来的大小
    volume: f32 = 1.0,
    mode: BoardMode = BoardMode::Replace,
    /// 自己也听到
    hear_self: bool = true,
    slots: Vec<BoardSlot> = Default::default(),
    stop_key: Option<String> = Some("F8".into()),
    /// 放声音时帮忙按住开麦键
    ptt: bool = true,
    ptt_key: String = "v".into(),
    ptt_release_ms: u32 = 500,
    /// 空 = 系统默认麦克风
    microphone: Option<String> = None,
    forward: Forward = Default::default(),
});

choice!(Side { Right, Left });
group!(Afterlife {
    on: bool = false,
    /// GSI 的模式名
    modes: Vec<String> = vec!["deathmatch".into(), "casual".into()],
    platform: String = "douyin".into(),
    url: Option<String> = None,
    mobile: bool = true,
    side: Side = Side::Right,
    height: f32 = 0.82,
    delay_ms: u32 = 800,
    /// 0 = 不限
    max_per_match: u32 = 0,
    max_stay_ms: u32 = 180_000,
    browser: Option<String> = None,
});

// 按地图自动换方案。键是地图名，值是方案 id
group!(MapKits { on: bool = false, maps: BTreeMap<String, String> = Default::default() });
