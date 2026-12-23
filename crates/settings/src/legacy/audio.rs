use super::*;
use model::{event::Cue, weapon::WeaponClass};
use std::collections::BTreeMap;

pub(super) fn style(r: &mut Reader, v: &Value) -> Option<String> {
    let v = if v.is_object() {
        if !r.field(v, "enabled", true) {
            return None;
        }
        &v["style"]
    } else {
        v
    };
    if v.is_null() || v == 0 {
        return None;
    }
    let Some(name) = v.as_str().map(str::trim) else {
        r.bad("音效风格");
        return None;
    };
    (!matches!(
        name.to_ascii_lowercase().as_str(),
        "" | "0" | "none" | "off" | "disabled" | "不启用" | "未启用"
    ))
    .then(|| name.to_owned())
}

fn collapse(mut map: PerWeapon) -> (Option<String>, PerWeapon) {
    let mut counts = BTreeMap::new();
    for name in map.values().flatten() {
        *counts.entry(name.clone()).or_insert(0) += 1;
    }
    let default = counts.into_iter().max_by_key(|(_, n)| *n).map(|(k, _)| k);
    map.retain(|_, v| *v != default);
    (default, map)
}
fn weapons(r: &mut Reader, k: &str) -> (Option<String>, PerWeapon) {
    let v = r.obj(k);
    let mut map = PerWeapon::new();
    for w in WEAPONS {
        map.insert(w.id.into(), style(r, &v[w.gsi]));
    }
    // 旧版里刀和电击枪没设击杀声音时沿用枪的，不是不出声
    if k.starts_with("weapon_kill") {
        map.retain(|id, v| v.is_some() || !matches!(id.as_str(), "knife" | "taser"));
    }
    collapse(map)
}

// core/gun_sound_profiles.py 中覆盖族默认值以后的实际时长。
fn hold(id: &str) -> u32 {
    match id {
        "cz75a" | "elite" => 180,
        "deagle" | "revolver" | "ssg08" | "scar20" | "g3sg1" => 400,
        "p90" | "bizon" | "m249" | "negev" => 220,
        "ak47" | "m4a1" | "m4a1_silencer" | "famas" | "galilar" | "aug" | "sg556" | "xm1014" => 240,
        "awp" => 500,
        "nova" | "mag7" | "sawedoff" => 300,
        "taser" => 350,
        _ => 200,
    }
}
fn guns(r: &mut Reader, g: &mut GunSound) {
    g.duck = r.get("gun_sound_ducking_enabled", true);
    g.duck_to = r.bounded("gun_sound_duck_ratio", 0., 1., 0.18);
    g.duck_attack_ms = r.get("gun_sound_duck_attack_ms", 0);
    g.duck_release_ms = r.get("gun_sound_duck_release_ms", 120);
    let mut map = PerWeapon::new();
    let mut any = false;
    for w in WEAPONS.iter().filter(|w| w.is_gun()) {
        let id = w.id;
        any |= r.get(&format!("{id}_enabled"), false);
        let raw = r.value(&format!("{id}_style"));
        map.insert(id.into(), style(r, raw));
        let default = hold(id);
        let ms = (r.bounded(
            &format!("{id}_mute_duration"),
            0.,
            5.,
            default as f32 / 1000.,
        ) * 1000.)
            .round() as u32;
        let ratio = r.bounded(&format!("{id}_duck_ratio"), 0., 1., g.duck_to);
        if ms != default || ratio != g.duck_to {
            g.per_weapon_duck.insert(
                id.into(),
                DuckTune {
                    hold_ms: (ms != default).then_some(ms),
                    to: (ratio != g.duck_to).then_some(ratio),
                },
            );
        }
    }
    // Config._normalize_gun_sound_config 在存在总开关时会覆盖所有旧开关。
    g.on = r.get("gun_sound_enabled", any);
    (g.style, g.per_weapon) = collapse(map);
}

pub(super) fn convert(r: &mut Reader, s: &mut Settings) {
    s.kill_sound.on = r.get("kill_sound_enabled", true);
    s.kill_voice.on = r.get("kill_voice_enabled", false);
    s.switch_sound.on = r.get("switch_weapon_sound_enabled", false);
    s.reload_sound.on = r.get("reload_sound_enabled", false);
    (s.kill_sound.style, s.kill_sound.per_weapon) = weapons(r, "weapon_kill_sounds");
    (s.kill_voice.style, s.kill_voice.per_weapon) = weapons(r, "weapon_kill_voices");
    (s.switch_sound.style, s.switch_sound.per_weapon) = weapons(r, "weapon_switch_sounds");
    (s.reload_sound.style, s.reload_sound.per_weapon) = weapons(r, "weapon_reload_sounds");
    guns(r, &mut s.gun_sound);
    let c = &mut s.cues;
    let death = r.get("death_sound_enabled", false);
    let grenade = r.get("grenade_sound_enabled", false);
    let round = r.get("round_sound_enabled", false);
    let bomb = r.get("c4_sound_enabled", false);
    let health = r.get("health_warning_enabled", false);
    c.death_duck = death;
    c.on = death || grenade || round || bomb || health;
    c.low_health_below = r.get("health_warning_threshold", 20);
    // 旧冷却只限制再次越线，不会在低血量期间循环。
    let _ = r.value("health_warning_cooldown");
    c.low_health_every_ms = 0;
    use model::CueGroup as G;
    c.off = [
        (G::Death, death),
        (G::LowHealth, health),
        (G::Round, round),
        (G::Bomb, bomb),
        (G::Match, round),
        (G::Grenade, grenade),
    ]
    .into_iter()
    .filter_map(|(group, on)| (c.on && !on).then_some(group))
    .collect();
    let name = r.value("death_sound_style");
    c.death = style(r, name);
    let grenades = r.obj("grenade_sound_styles");

    for w in WEAPONS.iter().filter(|w| w.class == WeaponClass::Grenade) {
        let v = if w.id == "smokegrenade" && grenades.get("smoke").is_some() {
            &grenades["smoke"]
        } else {
            &grenades[w.id]
        };
        if let Some(name) = style(r, v) {
            c.grenades.insert(w.id.into(), name);
        }
    }
    use Cue::*;
    for (key, cue) in [
        ("round_start_style", RoundStart),
        ("round_action_style", RoundAction),
        ("round_win_style", RoundWin),
        ("round_lose_style", RoundLose),
        ("round_mvp_style", Mvp),
        ("round_match_start_style", MatchStart),
        ("round_match_end_style", MatchEnd),
        ("round_halftime_style", Halftime),
        ("round_assist_style", Assist),
        ("c4_sound_style", BombPlanted),
        ("c4_defused_style", BombDefused),
        ("c4_exploded_style", BombExploded),
        ("health_warning_style", LowHealth),
    ] {
        let v = r.value(key);
        if let Some(name) = style(r, v) {
            c.styles.insert(cue, name);
        }
    }
    let v = &mut s.volume;
    let slider = |v: f32| v.powf(1. / 1.6);
    v.master = slider(r.get("volume", 1.));
    v.normalize = r.get("audio_loudness_normalize_enabled", false);
    let cat = r.obj("category_volumes");
    v.kill_sound = slider(r.field(cat, "kill_sound", 1.));
    v.kill_voice = slider(r.field(cat, "kill_voice", 1.));
    v.switch_sound = slider(r.field(cat, "switch_weapon", 1.));
    v.reload_sound = slider(r.field(cat, "reload_sound", 1.));
    v.death = slider(r.field(cat, "death_sound", 1.));
    v.gun_sound = slider(r.field(cat, "gun_sound", 1.));
    v.cues = slider(r.field(cat, "special_sound", 1.));
    // 仅回合启用时可折算独立音量。混用时不能压低其他事件。
    if round && !(bomb || health || grenade) && v.master > 0. {
        v.cues = (slider(r.bounded("round_sound_volume", 0., 1., 1.)) / v.master).min(1.);
        r.used.remove("round_sound_volume");
    }
}
