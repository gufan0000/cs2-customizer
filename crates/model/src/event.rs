//! 引擎判好的事件。一件事只在引擎里判一次，声音、图标、特效、音乐都只订阅，不许自己再看 GSI。
use crate::weapon::WeaponClass;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 单调时钟的毫秒数。引擎不自己取时间，方便拿录像回放
pub type Millis = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Team {
    T,
    Ct,
}

/// 回合、比赛、C4 这类「提示音」事件。旧素材目录和旧配置的对应关系见 settings::Cue
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Cue {
    RoundStart,
    RoundAction,
    RoundWin,
    RoundLose,
    Mvp,
    Assist,
    MatchStart,
    Halftime,
    MatchEnd,
    BombPlanted,
    BombDefused,
    BombExploded,
    LowHealth,
}

/// 除 `Bomb*`、回合和比赛事件外，说的都是**本人**
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum GameEvent {
    /// `streak`：本回合第几杀（死斗按重生算），从 1 起，可以大于 5
    /// `weapon`：武器 id；认不出就是空
    Kill {
        streak: u32,
        headshot: bool,
        weapon: Option<String>,
    },
    Death,
    Respawn,
    /// 掉了几发就几发；`burst` 表示和上一发同属一次扫射
    Shot {
        weapon: String,
        count: u32,
        burst: bool,
    },
    WeaponSwitched {
        weapon: String,
        class: WeaponClass,
    },
    ReloadStarted {
        weapon: String,
    },
    /// 换弹做完，或被切枪、阵亡打断
    ReloadEnded {
        finished: bool,
    },
    GrenadeThrown {
        weapon: String,
    },
    /// 0～255，沿用 GSI 的数；CS2 实际只给 0 或 1（旧版实测），用的人不要当比例算
    Flashed {
        amount: u32,
    },
    HealthChanged {
        health: u32,
        armor: u32,
    },
    Cue {
        cue: Cue,
    },
    /// 回合重置：连杀清零，各种临时状态都要收回
    RoundReset,
    /// 换图或重连：比赛级的状态全部重来
    MatchReset {
        map: String,
    },
    TeamChanged {
        team: Option<Team>,
    },
    /// 开始或结束看别人
    Spectating {
        on: bool,
    },
    Connected {
        on: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub enum Phase {
    #[default]
    None,
    Warmup,
    Freeze,
    Live,
    Over,
    GameOver,
}

/// 当前局面。界面拿来显示，规则类功能（HUD 颜色、放大、瞄点）拿来判断条件
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "../../../apps/ui/src/gen/")]
pub struct GameState {
    pub connected: bool,
    pub map: Option<String>,
    pub mode: Option<String>,
    pub phase: Phase,
    pub round: u32,
    pub team: Option<Team>,
    /// 本人活着。观战别人时仍然是本人的状态
    pub alive: bool,
    pub spectating: bool,
    pub health: u32,
    pub weapon: Option<String>,
    pub weapon_class: Option<WeaponClass>,
    pub streak: u32,
    pub bomb_planted: bool,
    /// 在菜单、控制台里，不在操作角色
    pub in_menu: bool,
}
