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
        "pending" => "声音还没准备好，下一次就有了",
        "no_device" => "没找到耳机或音箱",
        _ => "没放出来",
    }
}
pub fn style(e: &library::StyleError) -> String {
    use library::StyleError as X;
    match e {
        X::BuiltIn => "这一套是软件自带的，不能改也不能删。起个新名字另做一套就行".into(),
        X::Empty => "一个声音都没加，先加一个".into(),
        X::BadWeapon => "这一类要选好给哪把枪用".into(),
        X::BadSlot => "有几个文件放在了同一个位置，或者没选位置。改一下再试".into(),
        X::BadAudio(p) => format!(
            "「{}」放不了，可能坏了，或者不是 mp3、wav、ogg",
            p.file_name().unwrap_or_default().to_string_lossy()
        ),
        X::BadIcon => {
            "这个文件做不成图标。换一个图片、动图或短视频；拼好的大图要选对横竖几格".into()
        }
        X::TooLarge => "文件太大了，单个不能超过 100 MB".into(),
        X::Missing => "找不到这一套，可能已经删掉了".into(),
        X::Exists => "已经有一套叫这个名字了，换一个".into(),
        X::BadName => "这个名字用不了。别用 \\ / : * ? \" < > | 这些符号".into(),
        X::Io(e) => file_io(e),
    }
}
pub fn file(e: &settings::FileError) -> String {
    use settings::FileError as X;
    match e {
        X::NotOurs => "认不出这个文件，它不是从这个软件里存出来的".into(),
        X::TooNew => "这个文件是新版软件存的，更新软件后再打开".into(),
        X::Broken => "这个文件坏了，或者没传完整。让朋友重新发一次".into(),
        X::Io(e) => file_io(e),
    }
}
pub fn file_io(e: &io::Error) -> String {
    use io::ErrorKind as I;
    match e.kind() {
        I::NotFound => "找不到这个文件".into(),
        I::PermissionDenied => "文件正被别的软件占用，或者没有权限动它".into(),
        _ => io(e),
    }
}
pub fn update(i: update::Info) -> model::UpdateInfo {
    use model::UpdateStep as M;
    use update::Step as S;
    model::UpdateInfo {
        version: i.version,
        notes: i.notes,
        must: i.must,
        can_get: i.can_get,
        page: i.page,
        step: match i.step {
            S::Idle => M::Idle,
            S::Checking => M::Checking,
            S::Ready => M::Ready,
            S::Getting { percent } => M::Getting { percent },
            S::Got => M::Got,
            S::Failed(why) => M::Failed {
                why: not_updated(why).into(),
            },
        },
    }
}
pub fn not_updated(why: update::Why) -> &'static str {
    use update::Why as W;
    match why {
        W::Network => "连不上官网，看看网络再试",
        W::Server => "官网现在有点问题，过一会儿再试",
        W::Disk => "安装包没存下来，看看硬盘是不是满了",
        W::Checksum => "下到的安装包不完整，再下一次",
        W::Launch => "安装包没打开",
    }
}
pub fn song(why: player::Why) -> &'static str {
    use player::Why as W;
    match why {
        W::Url => "这首还在网上，去「阵亡后放歌」点它旁边的「下载」",
        W::Open => "找不到这个文件，可能挪走或者删掉了",
        W::Format => "认不出这种格式",
        W::Decode => "文件坏了，放不出来",
    }
}
pub fn fetch(why: songs::Why) -> String {
    use songs::Why as W;
    match why {
        W::NotLink => "没认出歌的链接。在音乐软件里点「分享 › 复制链接」，再粘贴过来",
        W::Unsupported(site) => {
            return format!("{site}不让别的软件放它的歌。用它自己下载下来，再点「添加自己的歌」")
        }
        W::Paid => "这首要会员才能听，换一首",
        W::Gone => "这首歌已经下架了，换一首",
        W::Network => "没连上，看看网络，或者过一会儿再试",
        W::Refused => "这个平台不让下这首。换一首，或者用它自己下载下来，再点「添加自己的歌」",
        W::TooBig => "这个文件太大了，最多 100 MB",
        W::NotAudio => "这个链接里不是能放的歌",
        W::Disk => "存不下来，看看硬盘还有没有空间",
        W::Stopped => "已经停下了",
    }
    .into()
}
pub fn board(why: board::Why) -> &'static str {
    use board::Why as W;
    match why {
        W::Disabled => "「按键放声音」没打开",
        W::NoCable => "没找到虚拟声卡 VB-Cable，队友听不到",
        W::Slot => "这个键还没选声音",
        W::Decode => "声音文件打不开，可能坏了或者挪走了",
        W::Output => "虚拟声卡放不出声音，重启电脑再试",
        W::Microphone => "麦克风打不开，看看是不是被别的软件独占了",
        W::Monitor => "自己听到的那一份没放出来，队友那边不受影响",
        W::PttDown => "开麦键没按下去。换成键盘上的键再试，鼠标键不行",
        W::PttUp => "开麦键没松开，自己按一下它",
    }
}
pub fn video(why: afterlife::Why) -> &'static str {
    use afterlife::Why as W;
    match why {
        W::Browser => "没找到 Edge 或者 Chrome 浏览器",
        W::Url => "网址不对，要以 https:// 开头",
        W::Profile => "上次开的那个视频窗口还没关掉，等几秒再试",
        W::Launch => "浏览器没打开",
        W::Timeout => "浏览器太久没反应",
        W::Window => "视频窗口不见了，可能被关掉了",
        W::Focus => "没能自动切回游戏，点一下游戏画面",
        W::Audio => "视频的声音没停住",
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
pub const NO_SCREEN: &str = "画面这一块没能启动。把软件退出再打开；还不行就更新一下显卡驱动";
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
