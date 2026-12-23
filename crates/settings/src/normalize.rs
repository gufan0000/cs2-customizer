use model::{
    settings::*,
    weapon::{Weapon, WeaponClass},
};

fn key(input: &str) -> Option<String> {
    let lower = input.trim().to_ascii_lowercase();
    let mut parts = vec![];
    for p in lower.split('+').map(str::trim) {
        let p = match p {
            "左键" | "鼠标左键" => "mouse1",
            "右键" | "鼠标右键" => "mouse2",
            "中键" | "鼠标中键" => "mouse3",
            "侧键1" => "mouse4",
            "侧键2" => "mouse5",
            "control" => "ctrl",
            "caps lock" => "capslock",
            "scroll lock" => "scrolllock",
            "spacebar" => "space",
            "mouse1" | "mouse2" | "mouse3" | "mouse4" | "mouse5" | "capslock" | "scrolllock"
            | "numlock" | "ctrl" | "alt" | "shift" | "win" | "tab" | "enter" | "space"
            | "backspace" | "esc" | "escape" | "delete" | "insert" | "home" | "end" | "pageup"
            | "pagedown" | "up" | "down" | "left" | "right" | "pause" => p,
            _ if p.len() == 1
                && (p.as_bytes()[0].is_ascii_alphanumeric() || "=-,./[]'\x60".contains(p)) =>
            {
                p
            }
            _ if p
                .strip_prefix('f')
                .and_then(|s| s.parse::<u8>().ok())
                .is_some_and(|v| (1..=24).contains(&v)) =>
            {
                p
            }
            _ if p
                .strip_prefix("num")
                .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit()) =>
            {
                p
            }
            _ => return None,
        };
        if parts.contains(&p)
            || parts
                .last()
                .is_some_and(|p| !matches!(*p, "ctrl" | "alt" | "shift" | "win"))
        {
            return None;
        }
        parts.push(p)
    }
    Some(parts.join("+"))
}
pub(crate) fn color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
fn style(s: &str) -> bool {
    !s.trim().is_empty()
        && !matches!(s, "." | ".." | "0")
        && !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
}
fn known(k: &str) -> bool {
    Weapon::by_id(k).is_some()
}

pub fn normalize(s: &mut Settings) -> Vec<String> {
    let mut notes = Vec::new();
    macro_rules! check {
        ($field:expr,$ok:expr,$default:expr,$name:literal) => {
            if !($ok) {
                $field = $default;
                notes.push(concat!($name, "已恢复默认值").to_string());
            }
        };
    }
    macro_rules! range {
        ($field:expr,$lo:expr,$hi:expr,$default:expr,$name:literal) => {
            check!($field, ($lo..=$hi).contains(&$field), $default, $name)
        };
    }
    macro_rules! hotkey {
        ($field:expr,$default:expr) => {
            if let Some(k) = key(&$field) {
                $field = k
            } else {
                $field = $default.into();
                notes.push("快捷键已恢复默认值".into());
            }
        };
    }
    macro_rules! retain {
        ($map:expr,$predicate:expr,$name:literal) => {{
            let n = $map.len();
            $map.retain($predicate);
            if n != $map.len() {
                notes.push(concat!($name, "已移除无效项").into());
            }
        }};
    }
    check!(
        s.version,
        s.version >= SETTINGS_VERSION,
        SETTINGS_VERSION,
        "版本号"
    );
    check!(
        s.general.gsi_port,
        s.general.gsi_port >= 1024,
        3000,
        "游戏端口"
    );
    check!(
        s.general.steam_id,
        s.general
            .steam_id
            .as_ref()
            .is_none_or(|id| id.len() == 17 && id.bytes().all(|c| c.is_ascii_digit())),
        None,
        "玩家编号"
    );
    let v = &mut s.volume;
    for n in [
        &mut v.master,
        &mut v.kill_sound,
        &mut v.kill_voice,
        &mut v.gun_sound,
        &mut v.switch_sound,
        &mut v.reload_sound,
        &mut v.death,
        &mut v.cues,
    ] {
        range!(*n, 0., 1., 1., "音量");
    }
    for opt in [
        &mut s.kill_sound.style,
        &mut s.kill_voice.style,
        &mut s.gun_sound.style,
        &mut s.switch_sound.style,
        &mut s.reload_sound.style,
        &mut s.cues.death,
        &mut s.kill_icon.style,
        &mut s.flash.image,
        &mut s.flash.sound_style,
    ] {
        check!(*opt, opt.as_deref().is_none_or(style), None, "素材风格");
    }
    for map in [
        &mut s.kill_sound.per_weapon,
        &mut s.kill_voice.per_weapon,
        &mut s.switch_sound.per_weapon,
        &mut s.reload_sound.per_weapon,
        &mut s.gun_sound.per_weapon,
    ] {
        retain!(
            map,
            |k, v| known(k) && v.as_deref().is_none_or(style),
            "武器音效"
        );
    }
    let g = &mut s.gun_sound;
    range!(g.duck_to, 0., 1., 0.18, "压低原声比例");
    range!(g.duck_attack_ms, 0, 2000, 0, "压低时间");
    range!(g.duck_release_ms, 0, 2000, 120, "恢复时间");
    for tune in g.per_weapon_duck.values_mut() {
        check!(
            tune.to,
            tune.to.is_none_or(|n| (0.0..=1.).contains(&n)),
            None,
            "单枪压声比例"
        );
        check!(
            tune.hold_ms,
            tune.hold_ms.is_none_or(|n| n <= 5000),
            None,
            "单枪压声时间"
        );
    }
    retain!(
        g.per_weapon_duck,
        |k, v| Weapon::by_id(k).is_some_and(Weapon::is_gun)
            && (v.to.is_some() || v.hold_ms.is_some()),
        "单枪压声"
    );
    retain!(
        s.cues.grenades,
        |k, v| Weapon::by_id(k).is_some_and(|w| w.class == WeaponClass::Grenade) && style(v),
        "投掷物"
    );
    retain!(s.cues.styles, |_, v| style(v), "提示音");
    range!(s.cues.low_health_below, 1, 100, 20, "残血线");
    range!(s.cues.low_health_every_ms, 0, 3600000, 0, "提醒间隔");
    let e = &mut s.effects;
    range!(e.strength, 0., 4., 1., "特效强度");
    range!(e.width, 0.001, 1., 0.1, "特效宽度");
    range!(e.duration_ms, 80, 2500, 420, "特效时长");
    range!(e.headshot_boost, 1., 3., 1.25, "爆头强度");
    retain!(s.kill_icon.per_style, |k, _| style(k), "图标布局");
    retain!(s.kill_icon.hidden, |k| style(k), "隐藏图标");
    for l in std::iter::once(&mut s.kill_icon.look).chain(s.kill_icon.per_style.values_mut()) {
        range!(l.scale, 0.01, 16., 1., "图标大小");
        range!(l.x, -16384., 16384., 0., "图标横坐标");
        range!(l.y, -16384., 16384., 130., "图标纵坐标");
        range!(l.opacity, 0., 1., 1., "图标透明度");
        check!(
            l.fps,
            l.fps.is_none_or(|n| (1.0..=240.).contains(&n)),
            None,
            "图标帧率"
        );
    }
    let c = &mut s.crosshair;
    range!(c.size, 0., 500., 9., "准心大小");
    range!(c.thickness, 1., 100., 2., "准心粗细");
    range!(c.gap, 0., 500., 4., "准心间隙");
    range!(c.outline, 0., 100., 1., "准心描边");
    range!(c.opacity, 0., 1., 1., "准心透明度");
    check!(c.color, color(&c.color), "#5dff8f".into(), "准心颜色");
    c.color.make_ascii_lowercase();
    check!(
        c.custom,
        c.custom.len() <= 512
            && c.custom.iter().all(|r| !r.is_empty()
                && r.len() <= 512
                && r.len() == c.custom[0].len()
                && r.bytes().all(|b| matches!(b, b'0' | b'1'))),
        vec![],
        "自绘准心"
    );
    // 游戏自己的键名和全局快捷键不同，写入前由 cfg 再做白名单和冲突检查。
    for (attack, fallback) in [
        (&mut c.reset_key, "mouse1"),
        (&mut c.reset_second_key, "mouse2"),
    ] {
        let game_key = attack.trim().to_ascii_lowercase();
        if matches!(
            game_key.as_str(),
            "mwheelup"
                | "mwheeldown"
                | "ins"
                | "del"
                | "pgup"
                | "pgdn"
                | "uparrow"
                | "downarrow"
                | "leftarrow"
                | "rightarrow"
                | "rshift"
                | "rctrl"
                | "ralt"
                | "kp_ins"
                | "kp_end"
                | "kp_downarrow"
                | "kp_pgdn"
                | "kp_leftarrow"
                | "kp_5"
                | "kp_rightarrow"
                | "kp_home"
                | "kp_uparrow"
                | "kp_pgup"
                | "kp_del"
                | "kp_slash"
                | "kp_multiply"
                | "kp_minus"
                | "kp_plus"
                | "kp_enter"
        ) {
            *attack = game_key;
        } else {
            hotkey!(*attack, fallback);
        }
    }
    let f = &mut s.flash;
    check!(f.color, color(&f.color), "#43e8ff".into(), "闪光颜色");
    f.color.make_ascii_lowercase();
    range!(f.opacity, 0.01, 1., 0.6, "闪光透明度");
    range!(f.image_opacity, 0.01, 1., 0.4, "图片透明度");
    range!(f.sound_volume, 0., 1., 0.6, "闪光音量");
    range!(f.fade_ms, 0, 60000, 1400, "闪光时间");
    check!(
        f.image_rect,
        f.image_rect.iter().all(|x| (0.0..=1.).contains(x))
            && f.image_rect[2] > 0.
            && f.image_rect[3] > 0.,
        Flash::default().image_rect,
        "闪光图片位置"
    );

    let h = &mut s.hud;
    range!(h.base, 0, 10, 0, "界面颜色");
    range!(h.low_health_below, 1, 100, 20, "残血线");
    h.refresh_key.make_ascii_lowercase();
    check!(
        h.refresh_key,
        matches!(h.refresh_key.as_str(), "w" | "a" | "s"),
        "w".into(),
        "刷新键"
    );
    retain!(
        h.keys,
        |k, v| k.len() == 1 && matches!(k.as_bytes()[0], b'1'..=b'9') && *v <= 10,
        "数字键配色"
    );
    for r in &mut h.rules {
        range!(r.color, 0, 10, 8, "规则颜色");
        check!(r.alt, r.alt.is_none_or(|a| a <= 10), None, "交替颜色");
        range!(r.hold_ms, 0, 3600000, 3000, "颜色时长");
        range!(r.flash_ms, 0, 60000, 200, "闪烁时间");
    }
    let m = &mut s.magnifier;
    range!(m.zoom, 1., 32., 2., "放大倍率");
    range!(m.sens_scale, 0.05, 5., 0.82, "灵敏度倍率");
    range!(m.base_sens, 0.01, 20., 1., "基础灵敏度");
    for v in &mut m.offset {
        range!(*v, -1000., 1000., 0., "放大偏移");
    }
    range!(m.hold_delay_ms, 0, 500, 0, "放大延迟");
    hotkey!(m.key, "mouse2");
    hotkey!(m.sync_key, "scrolllock");
    retain!(m.weapons, |k| known(k), "放大武器");
    retain!(
        m.per_weapon_zoom,
        |k, v| known(k) && (1.0..=32.).contains(v),
        "武器倍率"
    );
    let vm = &mut s.viewmodel;
    range!(vm.auto_every_ms, 200, 3600000, 3000, "切换间隔");
    for p in &mut vm.presets {
        range!(p.fov, 54., 68., 68., "视野");
        range!(p.x, -2., 2.5, 2.5, "横向偏移");
        range!(p.y, -2., 2., 0., "前后偏移");
        range!(p.z, -2., 2., -1.5, "纵向偏移");
    }
    for opt in [
        &mut m.second_key,
        &mut vm.cycle_key,
        &mut vm.auto_key,
        &mut s.soundboard.stop_key,
    ]
    .into_iter()
    .chain(vm.presets.iter_mut().map(|p| &mut p.key))
    {
        if let Some(value) = opt {
            let k = key(value);
            if k.is_none() {
                notes.push("已取消无效快捷键".into());
            }
            *opt = k;
        }
    }
    let u = &mut s.utility;
    hotkey!(u.key, "=");
    range!(u.opacity, 0., 1., 0.9, "瞄点透明度");
    range!(u.menu_opacity, 0., 1., 0.8, "菜单透明度");
    range!(u.scale, 0.01, 10., 1., "瞄点大小");
    for p in [&mut u.x, &mut u.y] {
        range!(*p, -16384., 16384., 0., "瞄点位置");
    }
    range!(u.show_ms, 0, 3600000, 10000, "瞄点显示时间");
    let music = &mut s.music;
    range!(music.volume, 0., 1., 0.5, "音乐音量");
    range!(music.revive_volume, 0., 1., 0.2, "复活音量");
    check!(
        music.death_volume,
        music.death_volume.is_none_or(|v| (0.0..=1.).contains(&v)),
        None,
        "阵亡音量"
    );
    range!(music.fade_in_ms, 0, 60000, 500, "音乐渐变时间");
    range!(music.fade_out_ms, 0, 60000, 300, "音乐渐变时间");
    let b = &mut s.soundboard;
    hotkey!(b.ptt_key, "v");
    range!(b.volume, 0., 2., 1., "音板音量");
    range!(b.ptt_release_ms, 0, 60000, 500, "开麦延迟");
    for slot in &mut b.slots {
        if !slot.key.is_empty() {
            hotkey!(slot.key, "");
        }
        range!(slot.volume, 0., 2., 1., "音板单项音量");
    }
    let a = &mut s.afterlife;
    check!(
        a.platform,
        matches!(
            a.platform.as_str(),
            "douyin" | "bilibili" | "kuaishou" | "custom"
        ),
        "douyin".into(),
        "视频平台"
    );
    range!(a.height, 0.3, 1., 0.82, "视频高度");
    range!(a.delay_ms, 0, 10000, 800, "视频延迟");
    range!(a.max_per_match, 0, 999, 0, "播放次数");
    range!(a.max_stay_ms, 0, 3600000, 180000, "视频停留时间");
    notes
}
