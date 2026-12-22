//! 给玩家看的话都在这里。别处只传代号。
use model::{Check, Cue, GameEvent as E, SoundKind as K, Status, Weapon, WEAPONS};
use std::io;

fn gun(id: &str) -> &str {
    WEAPONS
        .iter()
        .find(|w: &&Weapon| w.id == id)
        .map_or("没见过的武器", |w| w.name)
}
pub fn event(e: &E) -> String {
    match e {
        E::Kill {
            streak,
            headshot,
            weapon,
        } => {
            let n = match streak {
                1 => "一杀".into(),
                2 => "双杀".into(),
                3 => "三杀".into(),
                4 => "四杀".into(),
                5 => "五杀".into(),
                n => format!("{n} 连杀"),
            };
            let hs = if *headshot { "，爆头" } else { "" };
            format!(
                "{n}（{}{hs}）",
                weapon.as_deref().map_or("不知道什么武器", gun)
            )
        }
        E::Shot { weapon, .. } => format!("开枪（{}）", gun(weapon)),
        E::WeaponSwitched { weapon, .. } => format!("切到 {}", gun(weapon)),
        E::ReloadStarted { weapon } => format!("换弹（{}）", gun(weapon)),
        E::GrenadeThrown { weapon } => format!("扔出{}", gun(weapon)),
        E::Death => "阵亡".into(),
        E::Flashed { .. } => "被闪".into(),
        E::Cue { cue } => self::cue(*cue).into(),
        E::HealthChanged { .. } => self::cue(Cue::LowHealth).into(),
        _ => String::new(),
    }
}
fn cue(c: Cue) -> &'static str {
    match c {
        Cue::RoundStart => "回合开始",
        Cue::RoundAction => "可以行动了",
        Cue::RoundWin => "这回合赢了",
        Cue::RoundLose => "这回合输了",
        Cue::Mvp => "拿到 MVP",
        Cue::Assist => "助攻",
        Cue::MatchStart => "比赛开始",
        Cue::Halftime => "半场换边",
        Cue::MatchEnd => "比赛结束",
        Cue::BombPlanted => "C4 安放",
        Cue::BombDefused => "C4 拆除",
        Cue::BombExploded => "C4 爆炸",
        Cue::LowHealth => "残血",
    }
}
pub fn kind(k: K) -> &'static str {
    match k {
        K::Kill => "击杀音效",
        K::Voice => "击杀语音",
        K::Gun => "枪声",
        K::Switch => "切枪声",
        K::Reload => "换弹声",
        K::Death => "阵亡提示",
        K::Grenade => "投掷物声音",
        K::Cue => "提示音",
        K::Flash => "闪光声音",
    }
}
pub fn map(id: &str) -> &str {
    match id {
        "de_dust2" => "炙热沙城",
        "de_mirage" => "荒漠迷城",
        "de_inferno" => "炼狱小镇",
        "de_nuke" => "核子危机",
        "de_overpass" => "死亡游乐园",
        "de_vertigo" => "殒命大厦",
        "de_ancient" => "远古遗迹",
        "de_anubis" => "阿努比斯",
        "de_train" => "列车停放站",
        "de_cache" => "死城之谜",
        "cs_office" => "办公室",
        "cs_italy" => "意大利",
        _ => id,
    }
}
pub fn sharecode(e: cfg::sharecode::Error) -> &'static str {
    use cfg::sharecode::Error as X;
    match e {
        X::Format | X::Checksum => {
            "这不是准心分享码，或者抄漏了几位。它长这样：CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx"
        }
        X::Version => "这个分享码比软件还新，等软件更新后再试",
        X::Legacy => "这是 CS2 九月更新之前的旧码，游戏也不认了。在游戏里重新复制一次",
        X::Range => "这个准心太大了，变不成分享码。把大小和空隙调小一点",
        X::Custom => "自己画的准心没法变成分享码，游戏只认十字、圆和点",
    }
}
/// 为什么没放出来
pub fn why(code: &str) -> &'static str {
    match code {
        "disabled" => "没打开",
        "unselected" => "没选用哪一套",
        "zero_volume" => "音量是 0",
        "missing_target" => "不知道是什么武器",
        "missing_level" => "这一套里没有对应的声音文件",
        "spectating" => "正在看别人打",
        "decode_failed" => "声音文件打不开，可能坏了",
        "not_loaded" => "声音还没准备好，下一次就有了",
        "no_device" => "没找到耳机或音箱",
        _ => "没放出来",
    }
}
pub fn io(e: &io::Error) -> String {
    use io::ErrorKind as I;
    match e.kind() {
        I::PermissionDenied => "没有权限写这个文件夹。看看是不是被杀毒软件拦了".into(),
        I::StorageFull => "硬盘满了，腾点地方再试".into(),
        I::NotFound | I::InvalidInput => "找不到这套方案，可能已经删掉了".into(),
        I::InvalidData => "这套方案的文件坏了，用不了".into(),
        _ => format!("文件读写出错了（{e}）"),
    }
}
pub const NO_GAME: &str = "还没找到 CS2 装在哪。去「设置」里选一下游戏的文件夹";

pub fn checks(st: &Status, data: bool, volume: f32) -> Vec<Check> {
    let mut out = vec![];
    let mut add = |id: &str, ok: bool, now: String| {
        out.push(Check {
            id: id.into(),
            ok,
            now,
        })
    };
    match &st.game_dir {
        Some(d) => add("game_dir", true, d.clone()),
        None => add("game_dir", false, NO_GAME.into()),
    }
    // 目录都没有，文件就不用再说一遍
    if st.game_dir.is_some() {
        let now = if st.game_files_ok {
            "放在游戏里的文件是好的"
        } else {
            "放在游戏里的文件不见了或者旧了，所以收不到游戏数据"
        };
        add("files", st.game_files_ok, now.into());
    }
    // 有数据进来就是开着，不用等下一次查进程
    let on = st.game_running || data;
    add(
        "running",
        on,
        if on { "CS2 开着" } else { "CS2 没开" }.into(),
    );
    if on {
        let now = if st.game_needs_restart {
            "CS2 是在装好文件之前开的，关掉重开一次才认得"
        } else {
            "CS2 不用重开"
        };
        add("restart", !st.game_needs_restart, now.into());
        let now = if data {
            "正在收到游戏数据"
        } else {
            "最近半分钟没收到游戏数据。进一局再看；一直没有就把 CS2 关掉重开"
        };
        add("data", data, now.into());
    }
    match &st.output_device {
        Some(d) => add("device", true, format!("声音从「{d}」出来")),
        None => add("device", false, why("no_device").into()),
    }
    let now = if volume > 0.0 {
        format!("总音量 {:.0}%", volume * 100.0)
    } else {
        "总音量是 0，什么都听不到".into()
    };
    add("volume", volume > 0.0, now);
    out
}
