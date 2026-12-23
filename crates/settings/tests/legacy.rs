use model::{event::Cue, settings::*, weapon::WEAPONS};
use serde_json::{json, Value};
use settings::{import_legacy, normalize};
use std::collections::{BTreeMap, BTreeSet};

#[test]
#[ignore = "只在显式指定旧配置文件时做一次只读检查"]
fn real_config_counts() {
    let path = std::env::var_os("FANPAI_TEST_LEGACY_FILE").expect("未指定文件");
    let bytes = std::fs::read(path).expect("读取失败");
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    let (_, report) = import_legacy(&v);
    println!(
        "keys={} migrated={} kept={} notes={}",
        v.as_object().unwrap().len(),
        report.settings,
        report.kept.len(),
        report.notes.len()
    );
    // 只输出静态清单中预先知道的字段名，不打印原始值。
    for key in include_str!("legacy_keys.txt").lines() {
        if report.notes.iter().any(|note| note.starts_with(key)) {
            println!("invalid {key}");
        }
    }
}
#[test]
fn complete_classification() {
    let known: BTreeSet<_> = include_str!("legacy_keys.txt").lines().collect();
    assert_eq!(known.len(), 361);
    let mut table = BTreeMap::new();
    for row in include_str!("../docs/旧设置对照.md")
        .lines()
        .filter(|line| line.starts_with("|`"))
    {
        let mut cols = row.split('|').skip(1);
        let names = cols.next().unwrap();
        let class = cols.next().unwrap();
        assert!(matches!(class, "搬入" | "留底" | "跳过"));
        for k in names.split('、').map(|k| k.trim_matches('`')) {
            if k.contains("{枪}") {
                for w in WEAPONS.iter().filter(|w| w.is_gun()) {
                    assert!(table.insert(k.replace("{枪}", w.id), class).is_none());
                }
            } else {
                assert!(table.insert(k.to_owned(), class).is_none(), "{k}");
            }
        }
    }
    assert_eq!(known, table.keys().map(String::as_str).collect());
    let mut totals = [0; 3];
    for (k, class) in table {
        let (_, r) = import_legacy(&json!({(k.clone()):false}));
        let (observed, index) = match (r.settings, r.kept.as_slice()) {
            (1, []) => ("搬入", 0),
            (0, []) => ("跳过", 1),
            (0, [name]) if name == &k => ("留底", 2),
            _ => panic!("{k}"),
        };
        assert_eq!(observed, class, "{k}");
        totals[index] += 1;
    }
    assert_eq!(totals, [311, 37, 13]);
}

#[test]
fn disabled_hud_colors() {
    let (s, r) =
        import_legacy(&json!({"hud_rules":{"event_rules":{"kill":{"main":-1,"enabled":true}}}}));
    assert!(
        !s.hud
            .rules
            .iter()
            .find(|x| x.when == HudWhen::Kill)
            .unwrap()
            .on
    );
    assert!(r.notes.is_empty());
}

#[test]
fn all_weapon_outcomes() {
    let mut raw = json!({"gun_sound_enabled":true,"gun_sound_duck_ratio":0.3});
    let mut expected = BTreeMap::new();
    for (i, w) in WEAPONS.iter().enumerate() {
        let (v, want) = match i % 6 {
            0 => (json!("0"), None),
            1 => (json!({"enabled":false,"style":"x"}), None),
            2 => (json!({"enabled":true,"style":"y"}), Some("y")),
            3 => (json!("z"), Some("z")),
            _ => (json!("x"), Some("x")),
        };
        expected.insert(w.id, want);
        for key in [
            "weapon_kill_sounds",
            "weapon_kill_voices",
            "weapon_switch_sounds",
            "weapon_reload_sounds",
        ] {
            raw[key][w.gsi] = v.clone();
        }
        if w.is_gun() {
            raw[format!("{}_enabled", w.id)] = json!(true);
            raw[format!("{}_style", w.id)] = v;
            raw[format!("{}_duck_ratio", w.id)] = json!(0.3);
        }
    }
    raw["awp_mute_duration"] = json!(0.5);
    raw["xm1014_mute_duration"] = json!(0.24);
    raw["usp_mute_duration"] = json!(0.333);
    raw["ak47_duck_ratio"] = json!(0.18);
    let (s, r) = import_legacy(&raw);
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    for (default, map, gun) in [
        (&s.kill_sound.style, &s.kill_sound.per_weapon, false),
        (&s.kill_voice.style, &s.kill_voice.per_weapon, false),
        (&s.switch_sound.style, &s.switch_sound.per_weapon, false),
        (&s.reload_sound.style, &s.reload_sound.per_weapon, false),
        (&s.gun_sound.style, &s.gun_sound.per_weapon, true),
    ] {
        assert_eq!(default.as_deref(), Some("x"));
        for w in WEAPONS.iter().filter(|w| !gun || w.is_gun()) {
            assert_eq!(
                map.get(w.id).unwrap_or(default).as_deref(),
                expected[w.id],
                "{}",
                w.id
            );
            assert_eq!(map.contains_key(w.id), expected[w.id] != Some("x"));
        }
    }
    assert_eq!(s.gun_sound.per_weapon_duck.len(), 2);
    assert_eq!(s.gun_sound.per_weapon_duck["usp"].hold_ms, Some(333));
    assert_eq!(s.gun_sound.per_weapon_duck["ak47"].to, Some(0.18));
}
#[test]
fn schema_switches_and_invalid_inputs() {
    for version in 0..=3 {
        let (s, r) = import_legacy(
            &json!({"config_schema_version":version,"music_game_link_enabled":false,"music_enabled":true,"nav_frequent_enabled":true,"unknown":42,"awp_enabled":true,"ak47_style":"a","window_width":600}),
        );
        assert_eq!(s.music.on, version >= 2);
        assert!(s.gun_sound.on);
        assert_eq!(s.gun_sound.style.as_deref(), Some("a"));
        assert_eq!(s.gun_sound.per_weapon["awp"], None);
        assert_eq!(r.kept, ["unknown"]);
    }
    let (s, r) = import_legacy(
        &json!({"volume":99,"crosshair_alpha":-1,"gsi_port":1,"mode":"wrong","hud_runtime_refresh_key":"d","hud_rules":{},"utility_guide_hotkey":"v;quit","gun_sound_enabled":false,"usp_enabled":true}),
    );
    assert!(!s.gun_sound.on);
    assert_eq!(s.volume.master, 1.);
    assert_eq!(s.crosshair.opacity, 1.);
    assert_eq!(s.general.gsi_port, 3000);
    assert_eq!(s.hud.refresh_key, "w");
    assert_eq!(s.utility.key, "=");
    assert!(
        r.notes.iter().any(|n| n.contains("项旧设置的值不对")),
        "{:?}",
        r.notes
    );
    assert!(!r
        .notes
        .iter()
        .any(|n| n.starts_with(|c: char| c.is_ascii())));
    let mut s = Settings::default();
    s.volume.master = f32::NAN;
    s.flash.image_rect[2] = f32::INFINITY;
    s.kill_voice
        .per_weapon
        .insert("invalid".into(), Some("../style".into()));
    assert!(!normalize(&mut s).is_empty());
    assert!(normalize(&mut s).is_empty());
}
#[test]
fn geometry_and_keys() {
    let (s, r) = import_legacy(&json!({
    "kill_icon_base_width":700,"kill_icon_offset_y":-70,"kill_icon_scale":0.5,"kill_icon_style_layouts":{"a":{"x":10,"y":20,"scale":1.25}},
    "crosshair_color_custom":"#AB33FF","crosshair_style":"t_shape","crosshair_alpha":128,"crosshair_gap":3,"crosshair_size":21,
    "crosshair_custom_data":[[2,4]],"crosshair_kill_effect":"x_flash",
    "flash_image_position":[0.8,0.2],"flash_image_size":[0.2,0.2],"flash_bg_color":"orange",
    "magnifier":{"primary_hotkey":"Mouse3","secondary_hotkey":"Mouse4","zoom_settings":{"2.0":{"x_offset":2,"y_offset":-3}},"weapon_settings":{"weapon_ak47":false}},
    "voice_output_slots":{"1":{"key":"Ctrl+1","audio":"a"}},"crosshair_reset_secondary_key":"右键"
    }));
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    assert_eq!(s.kill_icon.look.scale, 1.);
    assert_eq!(s.kill_icon.look.y, 250.);
    assert_eq!(s.kill_icon.per_style["a"].y, 340.);
    assert_eq!(s.kill_icon.per_style["a"].scale, 2.5);
    assert_eq!(s.crosshair.color, "#ab33ff");
    assert_eq!(s.crosshair.size, 7.);
    assert_eq!(s.crosshair.opacity, 128. / 255.);
    assert_eq!(s.crosshair.custom[4].as_bytes()[2], b'1');
    assert_eq!(s.crosshair.on_kill, CrosshairKill::XFlash);
    assert_eq!(s.flash.color, "#ffa500");
    assert!((s.flash.image_rect[0] - 0.61).abs() < 0.00001);
    assert!((s.flash.image_rect[1] - 0.19).abs() < 0.00001);
    assert_eq!(s.magnifier.key, "mouse4");
    assert_eq!(s.magnifier.second_key.as_deref(), Some("mouse5"));
    assert_eq!(s.magnifier.offset, [2., -3.]);
    assert!(!s.magnifier.weapons.iter().any(|w| w == "ak47"));
    assert_eq!(s.soundboard.slots[0].key, "ctrl+1");
    assert_eq!(s.crosshair.reset_second_key, "mouse2");
}
#[test]
fn presets() {
    use EffectPreset::*;
    for (k, p, d) in [
        ("impact_sparks", ImpactSparks, 420),
        ("frenzy_kill", FrenzyKill, 540),
        ("blue_storm", BlueStorm, 590),
        ("neon_pulse", NeonPulse, 640),
        ("toxic_surge", ToxicSurge, 610),
        ("amber_overdrive", AmberOverdrive, 690),
        ("frost_shock", FrostShock, 670),
        ("lite_competitive", LiteCompetitive, 300),
    ] {
        let (s, r) = import_legacy(&json!({"screen_effects_preset":k}));
        assert!(r.notes.is_empty());
        assert_eq!((s.effects.preset, s.effects.duration_ms), (p, d));
    }
}
#[test]
fn events_hud_and_playlists() {
    let (s, r) = import_legacy(&json!({
    "round_sound_enabled":true,"round_match_end_style":"a","round_mvp_style":"b","c4_sound_style":"c",
    "grenade_sound_enabled":true,"grenade_sound_styles":{"smoke":"s"},"health_warning_cooldown":1.75,
    "hud_rules":{"event_rules":{"multi_kill":{"main":2,"effect":"blink","interval_ms":180}},"key_rules":{"1":{"enabled":true,"color":5}}},
    "music_playlists":{"a":[{"title":"a","path":"a.mp3","duration":123.4}]},"music_death_action":"keep","music_play_mode":"repeat_one","music_fade_out_duration":0.25
    }));
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    assert_eq!(s.cues.styles[&Cue::MatchEnd], "a");
    assert_eq!(s.cues.styles.len(), 3);
    assert_eq!(s.cues.grenades["smokegrenade"], "s");
    assert_eq!(s.cues.low_health_every_ms, 0);
    assert_eq!(s.hud.keys["1"], 5);
    assert_eq!(s.hud.rules[1].color, 2);
    assert_eq!(s.hud.rules[1].flash_ms, 180);
    assert_eq!(s.music.playlists[0].songs[0].seconds, 123);
    assert_eq!(s.music.on_death, OnDeath::Nothing);
    assert_eq!(s.music.fade_out_ms, 250);
    assert_eq!(s.music.order, PlayOrder::RepeatOne);
}

#[test]
fn old_presets_become_kits() {
    let dir = std::env::temp_dir().join(format!("fanpai-kits-{}", std::process::id()));
    let old = dir.join("old");
    std::fs::create_dir_all(old.join("presets")).unwrap();
    let bundle = |k: &str, v: Value| json!({"items": [{"type": "crosshair", "payload": {k: v, "csgo_dir": "Z:/别人的"}}]});
    std::fs::write(
        old.join("presets/a.json"),
        json!({"name": "上分用", "bundle": bundle("crosshair_thickness", json!(5))}).to_string(),
    )
    .unwrap();
    std::fs::write(old.join("presets/bad.json"), "{").unwrap();
    let raw = json!({
        "csgo_dir": "D:/CS2",
        "map_preset_enabled": true,
        "crosshair_enabled": true,
        "map_preset_rules": {
            "de_mirage": {"bundle": bundle("crosshair_thickness", json!(7))},
            "de_nuke": {"bundle": {"items": []}},
        },
    });
    let (mut store, _) = settings::Store::open(&dir.join("new")).unwrap();
    let (s, _) = import_legacy(&raw);
    assert!(!s.general.onboarded);
    store.set(0, s).unwrap();
    assert_eq!(settings::import_kits(&mut store, &raw, &old), 2);
    let kits = store.snapshots();
    let id = store.get().1.map_kits.maps["de_mirage"].clone();
    assert!(store.get().1.map_kits.on);
    assert_eq!(kits.len(), 2);
    assert!(kits.iter().any(|k| k.name == "上分用"));
    store.restore(&id).unwrap();
    let s = store.get().1;
    assert_eq!(s.crosshair.thickness, 7.);
    assert!(s.crosshair.on && s.general.onboarded);
    assert_eq!(s.general.game_dir.as_deref(), Some("D:/CS2"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unset_melee_follows_guns() {
    let (s, _) = import_legacy(&json!({
        "weapon_kill_sounds": {"weapon_ak47": "CF", "weapon_awp": "CF", "weapon_deagle": "0", "weapon_knife": "0"},
        "weapon_switch_sounds": {"weapon_ak47": "CF", "weapon_knife": "0"},
    }));
    assert!(!s.kill_sound.per_weapon.contains_key("knife"));
    assert_eq!(s.kill_sound.per_weapon["deagle"], None);
}

#[test]
fn death_duck_without_audio() {
    let (s, _) = import_legacy(&json!({"death_sound_enabled":true,"death_sound_style":"0"}));
    assert!(s.cues.on && s.cues.death_duck && s.cues.death.is_none());
    assert!(!Settings::default().cues.death_duck);
}

#[test]
fn disabled_groups_keep_selection_and_linear_gain() {
    use model::CueGroup as G;
    let (s, _) = import_legacy(
        &json!({"volume":0.6,"category_volumes":{"kill_sound":0.4,"special_sound":0.3},"c4_sound_enabled":true,"round_win_style":"W","death_sound_style":"D"}),
    );
    assert_eq!(
        s.cues.off,
        [G::Death, G::LowHealth, G::Round, G::Match, G::Grenade]
    );
    assert_eq!(s.cues.death.as_deref(), Some("D"));
    assert_eq!(s.cues.styles[&Cue::RoundWin], "W");
    assert!(((s.volume.master * s.volume.kill_sound).powf(1.6) - 0.24).abs() < 1e-6);
    assert!(((s.volume.master * s.volume.cues).powf(1.6) - 0.18).abs() < 1e-6);
    let (s, _) =
        import_legacy(&json!({"volume":0.5,"round_sound_enabled":true,"round_sound_volume":0.2}));
    assert!(((s.volume.master * s.volume.cues).powf(1.6) - 0.2).abs() < 1e-6);
    let (s, _) = import_legacy(&json!({"round_win_style":"W"}));
    assert!(!s.cues.on && s.cues.off.is_empty());
    assert_eq!(s.cues.styles[&Cue::RoundWin], "W");
}

#[test]
fn migrated_controls_and_gain() {
    for (style, want) in [("pulse", FlashStyle::Pulse), ("halo", FlashStyle::Halo)] {
        let (s, _) = import_legacy(
            &json!({"flash_style":style,"magnifier":{"debounce_time":243},"crosshair_reset_attack_key":"X","crosshair_reset_secondary_key":"7","voice_output_volume":2.0,"voice_output_slots":{"1":{"audio":"a","volume":1.75}}}),
        );
        assert_eq!(s.flash.style, want);
        assert_eq!(s.magnifier.hold_delay_ms, 243);
        assert_eq!(s.crosshair.reset_key, "x");
        assert_eq!(s.crosshair.reset_second_key, "7");
        assert_eq!(
            (s.soundboard.volume, s.soundboard.slots[0].volume),
            (2., 1.75)
        );
    }
    assert_eq!(import_legacy(&json!({})).0.magnifier.hold_delay_ms, 150);
    let (s, _) = import_legacy(
        &json!({"crosshair_reset_attack_key":"MWHEELUP","crosshair_reset_secondary_key":"KP_ENTER"}),
    );
    assert_eq!(s.crosshair.reset_key, "mwheelup");
    assert_eq!(s.crosshair.reset_second_key, "kp_enter");
}
#[test]
fn boundary_values_and_defaults() {
    let mut s = Settings::default();
    normalize(&mut s);
    s.magnifier.hold_delay_ms = 500;
    s.magnifier.base_sens = 20.;
    s.magnifier.sens_scale = 0.05;
    s.magnifier.offset = [-1000., 1000.];
    s.crosshair.opacity = 0.;
    s.flash.opacity = 0.01;
    s.flash.image_opacity = 0.01;
    s.viewmodel.auto_every_ms = 200;
    s.music.fade_out_ms = 0;
    s.music.revive_volume = 0.;
    s.cues.low_health_every_ms = 0;
    let before = s.clone();
    normalize(&mut s);
    assert_eq!(s, before);
    s.music.fade_out_ms = 60001;
    s.music.revive_volume = 2.;
    s.cues.low_health_every_ms = u32::MAX;
    s.flash.opacity = 0.;
    s.flash.image_opacity = 0.;
    s.magnifier.hold_delay_ms = 501;
    s.viewmodel.auto_every_ms = 199;
    s.magnifier.base_sens = 0.01;
    s.magnifier.sens_scale = 5.;
    normalize(&mut s);
    assert_eq!(s.music, Music::default());
    assert_eq!(s.flash, Flash::default());
    assert_eq!(s.cues.low_health_every_ms, 0);
    assert_eq!(s.magnifier.hold_delay_ms, 0);
    assert_eq!(s.viewmodel.auto_every_ms, 3000);
    assert_eq!((s.magnifier.base_sens, s.magnifier.sens_scale), (0.01, 5.));
}
