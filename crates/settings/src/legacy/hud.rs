use super::*;
use HudEffect::*;
use HudWhen::*;

fn profile_rule(profile: &str, when: HudWhen) -> HudRule {
    let (color, effect, alt, hold_ms, flash_ms) = match when {
        Death => (5, Solid, None, 900, 0),
        MultiKill => (6, Pulse, Some(5), 1200, 180),
        HeadshotKill => (7, Flash, Some(1), 450, 150),
        Kill => (8, Flash, Some(7), 500, 120),
        BombPlanted => (6, Pulse, Some(5), 0, 220),
        LowHealth => (5, Blink, Some(6), 0, 250),
        RoundWin => (8, Solid, None, 2500, 0),
        RoundLose => (5, Solid, None, 2500, 0),
        Rifle => (8, Solid, None, 0, 0),
        Sniper => (3, Solid, None, 0, 0),
        Pistol => (9, Solid, None, 0, 0),
        Knife => (1, Solid, None, 0, 0),
        RoundLive => (0, Solid, None, 0, 0),
        RoundStart => (2, Solid, None, 0, 0),
    };
    let mut rule = HudRule {
        when,
        color,
        effect,
        alt,
        hold_ms,
        flash_ms,
        on: matches!(
            when,
            Death | MultiKill | HeadshotKill | Kill | BombPlanted | LowHealth
        ),
    };
    match profile {
        "competitive_simple" => {
            rule.effect = Solid;
            rule.alt = None;
            match when {
                Kill | HeadshotKill => rule.hold_ms = 350,
                MultiKill => rule.hold_ms = 600,
                _ => {}
            }
        }
        "flashy" => match when {
            Kill => {
                rule.flash_ms = 180;
                rule.hold_ms = 650;
            }
            HeadshotKill => {
                rule.effect = Blink;
                rule.flash_ms = 120;
                rule.hold_ms = 700;
            }
            MultiKill => {
                rule.flash_ms = 130;
                rule.hold_ms = 1500;
            }
            LowHealth => rule.flash_ms = 160,
            BombPlanted => rule.flash_ms = 140,
            RoundWin | RoundLose => rule.on = true,
            _ => {}
        },
        "kill_only" => match when {
            Kill => rule.hold_ms = 400,
            HeadshotKill => rule.hold_ms = 500,
            MultiKill => rule.hold_ms = 1000,
            _ => rule.on = false,
        },
        "tactical" => match when {
            Kill => {
                rule.effect = Solid;
                rule.alt = None;
                rule.hold_ms = 300;
            }
            HeadshotKill | MultiKill => rule.on = false,
            Death => rule.hold_ms = 1500,
            LowHealth => rule.flash_ms = 200,
            BombPlanted => rule.flash_ms = 180,
            RoundWin | RoundLose => {
                rule.on = true;
                rule.hold_ms = 2000;
            }
            _ => {}
        },
        _ => {}
    }
    rule
}

pub(super) fn convert(r: &mut Reader, h: &mut Hud) {
    let alias = r.get("hud_color_enabled", true);
    h.on = r.get("hud_rules_enabled", alias);
    h.rules_on = h.on;
    let profile = r.text("hud_rules_profile", "balanced_default");
    if !matches!(
        profile.as_str(),
        "balanced_default" | "competitive_simple" | "flashy" | "kill_only" | "tactical"
    ) {
        r.bad("配色方案");
    }
    let rules = r.obj("hud_rules");
    let modern = rules.is_object();
    let old = r.obj("hud_color_dynamic_map");
    let base = r.get("hud_color_static", 0);
    let key = r.text("hud_color_refresh_key", "w");
    let runtime = r.text("hud_runtime_refresh_key", "w");
    h.refresh_key = if modern { runtime } else { key };
    h.base = if modern {
        r.field(rules, "default_color", 0)
    } else {
        r.field(
            &old["default"],
            "color",
            old["default"]
                .as_u64()
                .and_then(|n| n.try_into().ok())
                .unwrap_or(base),
        )
    };
    let threshold = r.get("hud_color_low_health_threshold", 20);
    h.low_health_below = if modern {
        r.field(
            &rules["event_rules"]["low_health"],
            "threshold",
            if profile == "tactical" { 30 } else { 20 },
        )
    } else {
        threshold
    };
    if let Some(keys) = rules["key_rules"].as_object() {
        for (key, v) in keys {
            if r.field(v, "enabled", false) {
                let color = r.field(v, "color", -1i32);
                if let Ok(c) = u8::try_from(color) {
                    h.keys.insert(key.clone(), c);
                } else if color != -1 {
                    r.bad("数字键配色");
                }
            }
        }
    }
    h.rules.clear();
    for (name, when) in [
        ("death", Death),
        ("multi_kill", MultiKill),
        ("headshot_kill", HeadshotKill),
        ("kill", Kill),
        ("bomb_planted", BombPlanted),
        ("low_health", LowHealth),
        ("round_win", RoundWin),
        ("round_lose", RoundLose),
        ("weapon_rifle", Rifle),
        ("weapon_sniper", Sniper),
        ("weapon_pistol", Pistol),
        ("weapon_knife", Knife),
        ("round_live", RoundLive),
        ("round_start", RoundStart),
    ] {
        let mut rule = profile_rule(&profile, when);
        let duration = match when {
            Death => r.seconds("hud_color_death_duration", 5000),
            MultiKill => r.seconds("hud_color_multi_kill_duration", 4000),
            HeadshotKill => r.seconds("hud_color_headshot_duration", 3000),
            Kill => r.seconds("hud_color_kill_duration", 3000),
            _ => rule.hold_ms,
        };
        let group = if matches!(when, Death | MultiKill | HeadshotKill | Kill | LowHealth) {
            "event_rules"
        } else {
            "state_rules"
        };
        let v = if modern {
            &rules[group][name]
        } else {
            &old[name]
        };
        if modern {
            rule.on = r.field(v, "enabled", rule.on);
            match r.field(v, "main", i32::from(rule.color)) {
                -1 => rule.on = false,
                n @ 0..=10 => rule.color = n as u8,
                _ => r.bad("规则颜色"),
            }
            rule.hold_ms = r.field(v, "duration_ms", rule.hold_ms);
        } else {
            rule.hold_ms = duration;
            rule.on = matches!(
                when,
                Death | MultiKill | HeadshotKill | Kill | LowHealth | BombPlanted
            );
            (rule.color, rule.effect, rule.alt) = match when {
                MultiKill => (8, Blink, Some(1)),
                HeadshotKill => (7, Flash, Some(1)),
                LowHealth => (5, Blink, Some(6)),
                _ => (rule.color, Solid, None),
            };
            if let Some(c) = v.get("color").or_else(|| v.is_number().then_some(v)) {
                match c.as_i64() {
                    Some(-1) => rule.on = false,
                    Some(n @ 0..=10) => {
                        rule.on = true;
                        rule.color = n as u8;
                    }
                    _ => r.bad("规则颜色"),
                }
            }
        }
        rule.effect = r.field(v, "effect", rule.effect);
        let alt = r.field(
            v,
            if modern { "alt" } else { "alt_color" },
            rule.alt.map_or(-1, i32::from),
        );
        rule.alt = match alt {
            -1 => None,
            0..=10 => Some(alt as u8),
            _ => {
                r.bad("交替颜色");
                None
            }
        };
        rule.flash_ms = r.field(
            v,
            if matches!(rule.effect, Blink | Pulse) {
                "interval_ms"
            } else {
                "flash_ms"
            },
            rule.flash_ms,
        );
        h.rules.push(rule);
    }
}
