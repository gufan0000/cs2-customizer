mod game;
mod hud;
mod install;
pub mod sharecode;
pub use game::*;
pub use hud::HudRuntime;
pub use install::*;
use model::{Magnifier, Settings};
use std::collections::HashSet;

const MAIN: &str = "fanpai.cfg";
const AUTO: &str = "autoexec.cfg";
const GSI: &str = "gamestate_integration_fanpai.cfg";
const HUD: &str = "fanpai_hud_runtime.cfg";
const MAG: &str = "fanpai_magnifier_runtime.cfg";

#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub files: Vec<CfgFile>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct CfgFile {
    pub name: &'static str,
    pub text: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub field: String,
    pub message: String,
}

fn valid_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    if k.len() == 1 {
        return k.as_bytes()[0].is_ascii_alphanumeric() || "[],.-=".contains(&k);
    }
    matches!(
        k.as_str(),
        "mouse1"
            | "mouse2"
            | "mouse3"
            | "mouse4"
            | "mouse5"
            | "mwheelup"
            | "mwheeldown"
            | "scrolllock"
            | "capslock"
            | "numlock"
            | "space"
            | "shift"
            | "ctrl"
            | "alt"
            | "tab"
            | "enter"
            | "backspace"
            | "ins"
            | "del"
            | "home"
            | "end"
            | "pgup"
            | "pgdn"
            | "uparrow"
            | "downarrow"
            | "leftarrow"
            | "rightarrow"
            | "pause"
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
    ) || (1..=12).any(|n| k == format!("f{n}"))
}
fn validate(s: &Settings, port: u16, refresh: bool) -> Vec<Problem> {
    let mut errors = vec![];
    let mut check = |ok: bool, field: &str, message: &str| {
        if !ok {
            errors.push(Problem {
                field: field.into(),
                message: message.into(),
            })
        }
    };
    check(port != 0, "general.gsiPort", "端口不能为零");
    let h = &s.hud;
    let m = &s.magnifier;
    let v = &s.viewmodel;
    let c = &s.crosshair;
    let mut keys = vec![];
    if refresh || c.reset {
        keys.push(("crosshair.resetKey".into(), c.reset_key.as_str()));
    }
    if c.reset && c.reset_second {
        keys.push(("crosshair.resetSecondKey".into(), &c.reset_second_key));
    }
    check(h.base <= 10, "hud.base", "颜色超出范围");
    if h.on {
        check(
            matches!(h.refresh_key.as_str(), "w" | "a" | "s"),
            "hud.refreshKey",
            "刷新键只能用 w、a 或 s",
        );
        if refresh {
            keys.push(("hud.refreshKey".into(), &h.refresh_key));
        }
        check(
            h.low_health_below <= 100,
            "hud.lowHealthBelow",
            "血量超出范围",
        );
        for (i, r) in h.rules.iter().enumerate() {
            check(
                r.color <= 10 && r.alt.is_none_or(|a| a <= 10),
                &format!("hud.rules[{i}]"),
                "颜色超出范围",
            );
            check(
                !matches!(r.effect, model::HudEffect::Blink | model::HudEffect::Pulse)
                    || r.flash_ms >= 2,
                &format!("hud.rules[{i}].flashMs"),
                "闪烁时间过短",
            );
        }
        for (k, &color) in &h.keys {
            check(
                matches!(k.as_bytes(), [b'1'..=b'9']) && color <= 10,
                "hud.keys",
                "切换键或颜色超出范围",
            );
            keys.push(("hud.keys".into(), k));
        }
    }
    check(
        (0.01..=20.).contains(&m.base_sens),
        "magnifier.baseSens",
        "灵敏度超出范围",
    );
    if m.on && m.sens_sync {
        check(
            (0.05..=5.).contains(&m.sens_scale)
                && (!(0.01..=20.).contains(&m.base_sens) || m.base_sens * m.sens_scale >= 0.01),
            "magnifier.sensScale",
            "放大后的灵敏度超出范围",
        );
        keys.push(("magnifier.syncKey".into(), &m.sync_key));
    }
    if v.on && !v.presets.is_empty() {
        if let Some(key) = &v.cycle_key {
            keys.push(("viewmodel.cycleKey".into(), key));
        }
        for (i, p) in v.presets.iter().enumerate() {
            let f = format!("viewmodel.presets[{i}]");
            if let Some(k) = &p.key {
                keys.push((format!("{f}.key"), k));
            }
            check(
                p.name.len() <= 128
                    && !p
                        .name
                        .chars()
                        .any(|x| x.is_control() || "\"';/\\\u{2028}\u{2029}".contains(x)),
                &format!("{f}.name"),
                "预设名过长或含特殊字符",
            );
            for (n, x, lo, hi) in [
                ("fov", p.fov, 1., 179.),
                ("x", p.x, -10., 10.),
                ("y", p.y, -10., 10.),
                ("z", p.z, -10., 10.),
            ] {
                check((lo..=hi).contains(&x), &format!("{f}.{n}"), "数值超出范围");
            }
        }
    }
    let mut used = HashSet::new();
    for (field, key) in keys {
        check(valid_key(key), &field, "按键无效");
        check(used.insert(key.to_ascii_lowercase()), &field, "按键重复");
    }
    errors
}

fn attacks(lines: &mut Vec<String>, c: &model::Crosshair, refresh: bool) {
    if c.reset {
        lines.push("cl_crosshair_recoil 0".into())
    }
    for (alias, action, recoil, update, key) in [
        (
            "quickrepos_attack",
            "attack",
            c.reset,
            refresh,
            (c.reset || refresh).then_some(&c.reset_key),
        ),
        (
            "quickrepos_attack2",
            "attack2",
            c.reset && c.reset_second,
            refresh && c.reset && c.reset_second,
            (c.reset && c.reset_second).then_some(&c.reset_second_key),
        ),
        ("fp_hud_mouse1", "attack", false, refresh, None),
    ] {
        for (sign, value) in [('+', 1), ('-', 0)] {
            let r = if recoil {
                format!("; cl_crosshair_recoil {value}")
            } else {
                String::new()
            };
            let exec = if update {
                "; exec fanpai_hud_runtime.cfg"
            } else {
                ""
            };
            lines.push(format!("alias {sign}{alias} \"{sign}{action}{r}{exec}\""));
        }
        if let Some(key) = key {
            lines.push(format!("bind {key} +{alias}"))
        }
    }
}

pub fn compile(s: &Settings, gsi_port: u16) -> Result<Output, Vec<Problem>> {
    let h = &s.hud;
    let c = &s.crosshair;
    let m = &s.magnifier;
    let v = &s.viewmodel;
    let refresh = h.on && h.rules_on && h.rules.iter().any(|r| r.on);
    let errors = validate(s, gsi_port, refresh);
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut l = vec![
        "// 帆派助手CFG配置文件 (auto-generated)\n\n// -- Viewmodel Settings (FanPai) --".into(),
    ];
    if !refresh {
        l.push(
            if c.reset {
                "\n// == Crosshair Quick Reset =="
            } else {
                "\n// == Crosshair Quick Reset (off — restore) =="
            }
            .into(),
        );
        attacks(&mut l, c, false);
        if c.reset {
            l.push("echo \"Crosshair quick reset enabled\"".into())
        }
    }
    let count = v.presets.len();
    if v.on && count > 0 {
        l.push("\n// == Viewmodel Presets ==".into());
        for (i, p) in (1..).zip(&v.presets) {
            let name = if p.name.is_empty() {
                format!("preset{i}")
            } else {
                p.name.clone()
            };
            l.push(format!("alias viewmodel_{i} \"viewmodel_offset_x {}; viewmodel_offset_y {}; viewmodel_offset_z {}; viewmodel_fov {}; echo {name}\"",p.x,p.y,p.z,p.fov));
            if let Some(k) = &p.key {
                l.push(format!("bind {k} viewmodel_{i}"))
            }
        }
        l.push("\n// Cycle switch\nalias viewmodel_cycle viewmodel_cycle_1".into());
        for i in 1..=count {
            l.push(format!("alias viewmodel_cycle_{i} \"viewmodel_{i}; alias viewmodel_cycle viewmodel_cycle_{}\"",i%count+1))
        }
        if let Some(key) = &v.cycle_key {
            l.push(format!("bind {key} viewmodel_cycle"))
        }
    } else {
        l.push("alias viewmodel_cycle \"\"".into());
        for i in 1..=count {
            l.push(format!(
                "alias viewmodel_{i} \"\"\nalias viewmodel_cycle_{i} \"\""
            ))
        }
    }
    if m.on && m.sens_sync {
        l.push(format!("\n// -- Magnifier Sensitivity Sync (FanPai) --\nbind {} \"exec fanpai_magnifier_runtime.cfg\"\necho \"Magnifier sensitivity sync enabled\"",m.sync_key.to_ascii_uppercase()))
    }
    l.push("\n// -- HUD Rules Begin (FanPai) --".into());
    if h.on {
        l.push(format!("cl_hud_color {}", h.base))
    }
    for i in 1..=9 {
        let alias = format!("fp_hud_slot_{i}");
        if let Some(color) = h.keys.get(&i.to_string()).filter(|_| h.on) {
            l.push(format!(
                "alias {alias} \"slot{i}; cl_hud_color {color}\"\nbind {i} \"{alias}\""
            ));
        } else {
            l.push(format!("alias {alias} \"slot{i}\""))
        }
    }
    for (k, action) in [
        ("w", "forward"),
        ("s", "back"),
        ("a", "left"),
        ("d", "right"),
    ] {
        let active = refresh && h.refresh_key == k;
        let exec = if active {
            "; exec fanpai_hud_runtime.cfg"
        } else {
            ""
        };
        for sign in ['+', '-'] {
            l.push(format!("alias {sign}fp_hud_{k} \"{sign}{action}{exec}\""))
        }
        if active {
            l.push(format!("bind {k} +fp_hud_{k}"))
        }
    }
    if refresh {
        attacks(&mut l, c, true)
    }
    l.push("// -- HUD Rules End (FanPai) --\n\necho \"帆派助手CFG配置文件已加载\"\n".into());
    let file = |name, text| CfgFile { name, text };
    Ok(Output {
        files: vec![
            file(
                GSI,
                include_str!("gsi.txt")
                    .replace("{port}", &gsi_port.to_string())
                    .replace("\r\n", "\n"),
            ),
            file(HUD, format!("cl_hud_color {}\n", h.base)),
            file(MAG, magnifier_runtime(m, false)),
            file(MAIN, l.join("\n")),
            file(AUTO, "exec fanpai.cfg\n".into()),
        ],
    })
}

pub fn magnifier_runtime(m: &Magnifier, zoomed: bool) -> String {
    let active = zoomed && m.on && m.sens_sync;
    let value = if active {
        m.base_sens * m.sens_scale
    } else {
        m.base_sens
    };
    if !(0.01..=20.).contains(&m.base_sens)
        || active && (!(0.05..=5.).contains(&m.sens_scale) || value < 0.01)
    {
        return String::new();
    }
    let number = format!("{value:.6}");
    format!(
        "// magnifier runtime sensitivity (generated, do not edit)\nsensitivity {}\n",
        number.trim_end_matches('0').trim_end_matches('.')
    )
}
