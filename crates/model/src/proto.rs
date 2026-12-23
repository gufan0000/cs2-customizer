//! 核心和界面之间的约定。走命名管道，一行一个 JSON。
//! 每问一句开一条连接：界面写一行 `Call`，核心回一行 `{"ok":…}` 或 `{"err":"给人看的话"}` 就关掉。
//! 收推送另开一条：第一行写 `{"cmd":"listen"}`，之后核心每有事就写一行 `Push`；这条断开就是界面关了。
use crate::{event::*, settings::Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Folder {
    Library,
    Aim,
    Logs,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct AimMap {
    pub map: String,
    pub spots: u32,
}

/// 实际名字后面还要加登录会话号，见 `pipe_name`
pub const PIPE_NAME: &str = r"\\.\pipe\fanpai-core";
/// 核心启动界面时通过这个环境变量把管道全名交过去
pub const PIPE_ENV: &str = "FANPAI_PIPE";
/// 界面自己崩掉时的退出码，核心见了会重新开窗
pub const UI_BROKEN: i32 = 77;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Call {
    /// 回 `Hello`，之后开始收推送
    Hello,
    /// 这条连接改成只收推送，见文件开头
    Listen,
    /// 击杀图标素材里的一个文件（`1.png`、`3hs.json`）在哪。回 `String` 路径
    IconFile {
        style: String,
        name: String,
    },
    /// 整份替换。界面自己算好新的一份发过来；`base` 对不上核心现在的版本号就拒绝，界面重取再改
    SetSettings {
        base: u32,
        settings: Box<Settings>,
    },
    /// 试听或试看，不要求功能开着
    Preview {
        what: Preview,
    },
    StopPreview,
    /// 一个风格各档连杀的响度曲线，界面画波形用。回 `Vec<Vec<u8>>`，每档 90 个点，0～255
    Peaks {
        kind: SoundKind,
        style: String,
        weapon: Option<String>,
    },
    /// 回 `Library`
    Library,
    /// 拖进来的文件或文件夹。回 `ImportReport`
    Import {
        paths: Vec<String>,
    },
    /// 回 `Vec<Snapshot>`，新的在前
    Snapshots,
    TakeSnapshot {
        name: String,
    },
    /// 恢复前自动再存一份，所以恢复也能反悔
    RestoreSnapshot {
        id: String,
    },
    /// 自助排查。回 `Diagnosis`
    Diagnose,
    Elevate,
    OpenFolder {
        what: Folder,
    },
    AimPlaces,
    /// 重新写好游戏里的配置文件
    RepairGame,
    /// 最近发生的事和有没有出声。回 `Vec<LogLine>`
    Recent,
    /// 只看不改。回 `Crosshair`；`on` 和快速回正照现在的设置
    ReadCrosshair {
        code: String,
    },
    /// 把现在的准心变成 CS2 分享码。回 `String`
    ShareCrosshair,
    DeleteSnapshot {
        id: String,
    },
    /// 能用的麦克风名字。回 `Vec<String>`
    Microphones,
    /// 控制放歌。功能没打开时也能用
    Music {
        act: MusicAct,
    },
    /// 现在放到哪了。回 `Option<NowPlaying>`；之后变了会推 `Push::Music`
    NowPlaying,
    /// 要加进歌单的文件或文件夹。读出歌名、歌手、时长，回 `Vec<Song>`；放不了的不在里面
    ReadSongs {
        paths: Vec<String>,
    },
    /// 从网上下一首歌到本机。`text` 是用户粘贴的一整段，里面有链接就行。
    /// 下完才回 `Song`，路上推 `Push::Fetching`；同时只下一首
    FetchSong {
        text: String,
    },
    StopFetch,
    /// 放一下开麦音板的第几个声音，和按了它的键一样
    PlaySlot {
        index: u32,
    },
    /// 开麦要用的东西齐不齐。回 `BoardStatus`
    Board,
    /// 给一套素材改名，用着它的设置一起改
    RenameStyle {
        shelf: Shelf,
        from: String,
        to: String,
    },
    /// 删到回收站，用着它的设置改成不选
    RemoveStyle {
        shelf: Shelf,
        name: String,
    },
    /// 把存下来的一份设置导成文件，发给朋友用。不含游戏位置这类只对这台电脑有用的
    ExportKit {
        id: String,
        path: String,
    },
    /// 收别人的方案文件（旧版的预设也认）。只存进列表，不马上换。回 `Snapshot`
    ImportKit {
        path: String,
    },
    /// 准心文件 `.xchr`，自己画的准心也在里面
    ExportCrosshair {
        path: String,
    },
    /// 只看不改。回 `Crosshair`
    ImportCrosshair {
        path: String,
    },
    /// 回 `UpdateInfo`；这一版不带检查更新时回空
    UpdateInfo,
    Update {
        act: UpdateAct,
    },
    /// 打开或收起短视频窗口，看看放的位置合不合适
    TryAfterlife {
        on: bool,
    },
    /// 界面准备退出整个软件
    Quit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum MusicAct {
    /// 空 = 接着放；有值 = 放当前歌单里的第几首
    Play {
        index: Option<u32>,
    },
    Pause,
    Next,
    Prev,
    Seek {
        ms: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct NowPlaying {
    pub index: u32,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// 发出这条消息时放到哪了。界面自己往下数，不每秒推
    pub at_ms: u32,
    pub total_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct BoardStatus {
    /// 虚拟声卡（VB-Cable）装了没有，没有它队友听不到
    pub cable: bool,
    /// 正在用的麦克风
    pub microphone: Option<String>,
    /// 正在往队友那边送声音
    pub talking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum UpdateAct {
    Check,
    Get,
    /// 打开下好的安装包，然后软件自己退出
    Install,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum UpdateStep {
    Idle,
    Checking,
    Ready,
    Getting { percent: u8 },
    Got,
    Failed { why: String },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct UpdateInfo {
    /// 有新版才有
    pub version: Option<String>,
    pub notes: Vec<String>,
    /// 现在这一版不能再用了，或者这次必须更新
    pub must: bool,
    /// 能在软件里直接下；否则只能去 `page`
    pub can_get: bool,
    pub page: Option<String>,
    pub step: UpdateStep,
}

/// 素材库里的哪一类
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Shelf {
    Sound { kind: SoundKind },
    Icon,
    FlashImage,
}

/// 本人现在的死活，音乐和短视频跟着它走
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    Alive,
    Dead,
    /// 没在对局里：回了主菜单、关了游戏、很久没数据
    Away,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Preview {
    /// 按现在的设置演一次击杀：声音、语音照放
    Kill {
        streak: u32,
        headshot: bool,
        weapon: Option<String>,
    },
    /// 单放一个风格的一个声音
    Sound {
        kind: SoundKind,
        style: String,
        weapon: Option<String>,
        level: u32,
    },
    Cue {
        cue: Cue,
        style: String,
    },
    Test,
    /// 在桌面上真放一次五杀的画面，看画面层是不是好的
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum SoundKind {
    Kill,
    Voice,
    Gun,
    Switch,
    Reload,
    Death,
    Grenade,
    Cue,
    Flash,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Hello {
    /// 软件叫什么
    pub name: String,
    pub version: String,
    pub rev: u32,
    pub settings: Settings,
    pub status: Status,
    /// 第一次打开，且找到了旧版的设置并搬了过来
    pub imported: Option<LegacyReport>,
    /// 能直接贴链接的音乐平台。空 = 只认直接的音频链接
    pub song_sites: Vec<String>,
    /// 一首现成的歌的链接，歌单空着时给用户先用
    pub sample_song: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct LegacyReport {
    /// 搬过来几项设置
    pub settings: u32,
    /// 新版没有对应的旧设置，原样留底
    pub kept: Vec<String>,
    /// 值不对、改用默认的，一条一句给人看的话
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Trouble {
    GameFiles,
    Keys,
    Duck,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Status {
    /// 现在有哪些事没办成；好了就拿掉
    pub troubles: Vec<Trouble>,
    pub game: GameState,
    pub game_running: bool,
    /// 找到的 CS2 目录
    pub game_dir: Option<String>,
    /// 游戏里的配置文件装好了没有
    pub game_files_ok: bool,
    /// 文件写好了，但 CS2 是在那之前打开的，要重开才生效
    pub game_needs_restart: bool,
    pub output_device: Option<String>,
    pub gsi_port: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Push {
    /// 设置变了（可能是别处改的，比如按地图换方案）
    Settings {
        rev: u32,
        settings: Box<Settings>,
    },
    Status {
        status: Box<Status>,
    },
    Event {
        event: GameEvent,
    },
    LibraryChanged,
    Music {
        now: Option<NowPlaying>,
    },
    /// 界面上冒一句话
    Say {
        text: String,
    },
    Update {
        info: UpdateInfo,
    },
    /// 正在下的歌下到百分之几
    Fetching {
        percent: u8,
    },
}

/// 一个装好的风格
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Pack {
    pub kind: SoundKind,
    pub name: String,
    /// 只给某把枪用的风格；空 = 通用
    pub weapon: Option<String>,
    /// 有哪几档连杀（1～5），没有分档的为空
    pub levels: Vec<u32>,
    pub headshot: bool,
    pub files: u32,
    /// 能给哪些提示音用；只有 `Cue` 类有
    pub cues: Vec<Cue>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Library {
    pub sounds: Vec<Pack>,
    pub icons: Vec<String>,
    pub flash_images: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct ImportReport {
    /// 装好的，一条一句：「击杀音效：塑水」
    pub done: Vec<String>,
    /// 没装的和原因
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    /// Unix 秒
    pub at: u32,
    /// 软件自动存的
    pub auto: bool,
}

/// 一项检查。`ok` 之外的都要能让人照着做
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Check {
    pub id: String,
    pub ok: bool,
    /// 现在是什么情况
    pub now: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct Diagnosis {
    pub checks: Vec<Check>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct LogLine {
    /// Unix 毫秒
    pub at: f64,
    pub what: String,
    /// 结果：放了什么，或者为什么没放
    pub result: String,
    pub played: bool,
}
