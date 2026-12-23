use super::*;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

fn fixture() -> Brain {
    static N: AtomicUsize = AtomicUsize::new(0);
    let base = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let dir = base.join(format!(
        "brain-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    for name in [
        "kill_sounds/default/3-headshot",
        "kill_sounds/default/3",
        "kill_sounds/default/1-headshot",
        "kill_sounds/default/1",
        "kill_sounds/A/1",
        "kill_sounds/A/1-2",
        "kill_sounds/A/1-headshot",
        "kill_sounds/A/3",
        "kill_sounds/B/1",
        "kill_voices/V/1",
        "kill_voices/Q/1",
        "gun_sounds/ak47/G/a",
        "reload_sounds/weapon_ak47/R/a",
        "switch_weapons/weapon_ak47/S/a",
        "death/D",
        "grenade_sounds/smoke/X/a",
        "health_warning/L/a",
        "round_sounds/win/W/win",
        "round_sounds/mvp/M/mvp",
        "c4_sounds/C/planted",
        "round_sounds/assist/H/assist",
    ] {
        let path = dir.join(format!("audio/{name}.wav"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, []).unwrap();
    }
    let lib = library::Library::scan(std::slice::from_ref(&dir));
    assert_eq!(dir.parent(), Some(base.as_path()));
    fs::remove_dir_all(dir).unwrap();
    let mut s = Settings::default();
    s.kill_sound.on = true;
    s.kill_sound.style = Some("A".into());
    s.kill_voice.on = true;
    s.kill_voice.style = Some("V".into());
    s.gun_sound.on = true;
    s.gun_sound.style = Some("G".into());
    s.switch_sound.on = true;
    s.switch_sound.style = Some("S".into());
    s.reload_sound.on = true;
    s.reload_sound.style = Some("R".into());
    s.cues.on = true;
    s.cues.death = Some("D".into());
    s.cues.grenades.insert("smokegrenade".into(), "X".into());
    for (cue, style) in [
        (Cue::LowHealth, "L"),
        (Cue::RoundWin, "W"),
        (Cue::Mvp, "M"),
        (Cue::BombPlanted, "C"),
        (Cue::Assist, "H"),
    ] {
        s.cues.styles.insert(cue, style.into());
    }
    Brain::new(s, lib, 1)
}
fn plays(a: &[Action]) -> Vec<&Sound> {
    a.iter()
        .filter_map(|a| {
            if let Action::Play(p) = a {
                Some(p)
            } else {
                None
            }
        })
        .collect()
}
fn kill() -> E {
    E::Kill {
        weapon: Some("ak47".into()),
        headshot: true,
        streak: 1,
    }
}
fn fire() -> E {
    E::Shot {
        weapon: "ak47".into(),
        count: 3,
        burst: true,
    }
}
fn event(b: &mut Brain, e: E) -> Vec<Action> {
    b.event(&e, &GameState::default(), 0)
}

#[test]
fn overrides_and_null_are_independent() {
    let mut b = fixture();
    b.s.kill_sound
        .per_weapon
        .insert("ak47".into(), Some("B".into()));
    b.s.kill_voice
        .per_weapon
        .insert("ak47".into(), Some("Q".into()));
    let a = event(&mut b, kill());
    let p = plays(&a);
    assert_eq!(p.len(), 2);
    assert!(p[0].path.as_ref().unwrap().ends_with("B/1.wav"));
    assert!(p[1].path.as_ref().unwrap().ends_with("Q/1.wav"));
    b.s.kill_sound.per_weapon.insert("ak47".into(), None);
    let a = event(&mut b, kill());
    assert_eq!(plays(&a)[0].kind, K::Voice);
    assert!(matches!(a[1], Action::Skip(K::Kill, "unselected")));
}
#[test]
fn headshot_streak_and_rotation() {
    let mut b = fixture();
    assert!(plays(&event(&mut b, kill()))[0]
        .path
        .as_ref()
        .unwrap()
        .ends_with("1-headshot.wav"));
    b.s.kill_sound.headshot = false;
    let mut last = None;
    for _ in 0..12 {
        let a = event(&mut b, kill());
        let p = plays(&a)[0];
        assert_ne!(p.path, last);
        assert!(!p.path.as_ref().unwrap().ends_with("1-headshot.wav"));
        last = p.path.clone();
    }
    for mode in [GameMode::Match, GameMode::Deathmatch] {
        b.s.general.mode = mode;
        assert!(plays(&b.kill(7, false, None, false))[0]
            .path
            .as_ref()
            .unwrap()
            .ends_with("3.wav"));
    }
}
#[test]
fn shot_spacing_and_duck() {
    let mut b = fixture();
    b.s.gun_sound.per_weapon_duck.insert(
        "ak47".into(),
        DuckTune {
            hold_ms: Some(330),
            to: Some(0.1),
        },
    );
    let expected = audio::duck_for("ak47", &b.s.gun_sound, true);
    let a = event(&mut b, fire());
    let p = plays(&a)[0];
    assert_eq!(p.repeat.count, 3);
    assert_eq!(
        p.repeat.every_ms,
        Weapon::by_id("ak47").unwrap().period_ms as u32
    );
    let d = p.duck.as_ref().unwrap();
    assert_eq!(d.to, expected.to);
    assert_eq!(d.hold_ms, expected.hold_ms + 2 * p.repeat.every_ms);
    b.s.gun_sound.duck = false;
    assert!(plays(&event(&mut b, fire()))[0].duck.is_none());
    b.s.gun_sound.duck = true;
    b.s.gun_sound.per_weapon.insert("ak47".into(), None);
    assert!(plays(&event(&mut b, fire())).is_empty());
}
#[test]
fn weapon_and_cue_routes_are_preloaded() {
    let mut b = fixture();
    assert!(b.held_paths("ak47")[0].ends_with("gun_sounds/ak47/G/a.wav"));
    let paths = b.paths();
    for (e, k) in [
        (
            E::WeaponSwitched {
                weapon: "ak47".into(),
                class: WeaponClass::Rifle,
            },
            K::Switch,
        ),
        (
            E::ReloadStarted {
                weapon: "ak47".into(),
            },
            K::Reload,
        ),
        (
            E::GrenadeThrown {
                weapon: "smokegrenade".into(),
            },
            K::Grenade,
        ),
        (E::Death, K::Death),
        (E::Cue { cue: Cue::Assist }, K::Cue),
        (fire(), K::Gun),
        (kill(), K::Kill),
    ] {
        let a = event(&mut b, e.clone());
        assert_eq!(plays(&a)[0].kind, k);
        for p in plays(&a) {
            assert!(paths.contains(p.path.as_ref().unwrap()))
        }
        let before = b.s.clone();
        b.s = Settings::default();
        assert!(plays(&event(&mut b, e)).is_empty());
        b.s = before;
    }
    for finished in [false, true] {
        assert!(event(&mut b, E::ReloadEnded { finished })
            .iter()
            .any(|a| matches!(a, Action::Stop(Group::Reload))));
    }
}
#[test]
fn health_timer_resets_and_cancels() {
    let mut b = fixture();
    b.s.cues.low_health_every_ms = 5000;
    let mut st = GameState {
        health: 19,
        alive: true,
        connected: true,
        ..Default::default()
    };
    assert!(matches!(b.low(&st, 1), Some(Action::Play(_))));
    assert!(b.low(&st, 5000).is_none());
    assert!(b.low(&st, 5001).is_some());
    st.health = 21;
    assert!(b.low(&st, 5002).is_none());
    st.health = 1;
    assert!(b.low(&st, 5003).is_some());
    st.alive = false;
    assert!(b.low(&st, 5004).is_none());
    assert_eq!(b.low_at, None);
}
#[test]
fn spectator_personal_and_match_events() {
    let mut b = fixture();
    let mut st = GameState {
        spectating: true,
        ..Default::default()
    };
    for cue in [Cue::Assist, Cue::Mvp, Cue::BombPlanted] {
        let e = E::Cue { cue };
        st.team = None;
        if cue != Cue::Assist {
            assert!(plays(&b.event(&e, &st, 0)).is_empty());
        }
        st.team = Some(Team::Ct);
        assert_eq!(plays(&b.event(&e, &st, 0)).len(), 1);
    }
    for e in [kill(), fire()] {
        assert!(plays(&b.event(&e, &st, 0)).is_empty())
    }
    b.s.general.mute_spectating = false;
    assert_eq!(plays(&b.event(&kill(), &st, 0)).len(), 2);
}
#[test]
fn gain_skip_reasons_and_preview() {
    let mut b = fixture();
    b.s.volume.master = 0.5;
    b.s.volume.kill_sound = 0.25;
    assert_eq!(plays(&event(&mut b, kill()))[0].gain, 0.125f32.powf(1.6));
    b.s.kill_sound.on = false;
    b.s.kill_voice.on = false;
    assert_eq!(
        plays(&b.preview(Preview::Kill {
            streak: 1,
            headshot: false,
            weapon: None
        }))
        .len(),
        2
    );
    assert!(plays(&b.preview(Preview::Test))[0].path.is_none());
    b.s.cues.on = false;
    assert_eq!(
        plays(&b.preview(Preview::Cue {
            cue: Cue::Mvp,
            style: "M".into()
        }))
        .len(),
        1
    );
    b.s.volume.kill_voice = 0.;
    b.s.kill_voice.on = true;
    let a = event(&mut b, kill());
    assert!(matches!(a[1], Action::Skip(_, "disabled")));
    assert!(matches!(a[2], Action::Skip(_, "zero_volume")));
    b.s.kill_sound.on = true;
    b.s.kill_sound.style = Some("missing".into());
    assert!(matches!(
        event(&mut b, kill())[1],
        Action::Skip(_, "missing_level")
    ));
}
#[test]
fn map_only_once_and_preserve_general() {
    let mut b = fixture();
    b.s.general.keep_running = false;
    b.s.map_kits.on = true;
    b.s.map_kits.maps.insert("de_a".into(), "id".into());
    for (map, want) in [
        ("de_a", true),
        ("de_a", false),
        ("de_b", false),
        ("de_a", true),
    ] {
        let a = event(&mut b, E::MatchReset { map: map.into() });
        assert_eq!(
            a.iter().any(|a| matches!(a,Action::Kit(id) if id=="id")),
            want
        );
        assert!(a.iter().any(|a| matches!(a, Action::Preload)));
    }
    let kit = b.kit(Settings::default());
    assert_eq!(kit.general, b.s.general);
    assert_eq!(kit.map_kits, b.s.map_kits);
    assert!(!kit.kill_sound.on);
}

#[test]
fn zero_cooldown_and_disabled_cues_never_schedule_busy_ticks() {
    let mut b = fixture();
    let st = GameState {
        alive: true,
        connected: true,
        health: 10,
        ..Default::default()
    };
    b.s.cues.low_health_every_ms = 0;
    assert!(matches!(b.low(&st, 0), Some(Action::Play(_))));
    assert_eq!(b.low_at, None);
    b.s.cues.on = false;
    b.s.cues.low_health_every_ms = 200;
    assert!(matches!(b.low(&st, 1), Some(Action::Skip(_, "disabled"))));
    assert_eq!(b.low_at, None);
}

#[test]
fn death_duck_is_independent_of_playback() {
    let mut b = fixture();
    b.s.cues.death_duck = true;
    assert!(matches!(
        event(&mut b, E::Death).as_slice(),
        [Action::Dispatch(_), Action::Duck(_), Action::Play(_)]
    ));
    assert!(matches!(
        b.receive(&E::Death, &GameState::default(), 0, true)
            .as_slice(),
        [Action::Dispatch(_)]
    ));
    b.s.cues.death = None;
    assert!(
        matches!(event(&mut b,E::Death).as_slice(),[Action::Dispatch(_),Action::Duck(d)] if d.to == 0.)
    );
    b.s.general.mute_spectating = false;
    let st = GameState {
        spectating: true,
        ..Default::default()
    };
    assert!(b.event(&E::Death, &st, 0).is_empty());
    b.s.cues.on = false;
    assert!(matches!(
        event(&mut b, E::Death).as_slice(),
        [Action::Dispatch(_), Action::Skip(K::Death, "disabled")]
    ));
}

#[test]
fn silent_switch_interrupts_all_weapon_groups() {
    let mut b = fixture();
    let switch = E::WeaponSwitched {
        weapon: "ak47".into(),
        class: WeaponClass::Rifle,
    };
    assert!(matches!(
        event(&mut b, switch.clone()).as_slice(),
        [Action::Dispatch(_), Action::Play(_)]
    ));
    for style in [None, Some("gone".into())] {
        b.s.switch_sound.style = style;
        assert!(matches!(
            event(&mut b, switch.clone()).as_slice(),
            [
                Action::Dispatch(_),
                Action::Stop(Group::Switch),
                Action::Stop(Group::Reload),
                Action::Stop(Group::Gun),
                Action::Skip(..)
            ]
        ));
    }
}

#[test]
fn missing_is_per_enabled_feature() {
    let mut b = fixture();
    let mut checks = vec![];
    b.missing(&mut checks);
    assert!(checks.is_empty(), "{checks:?}");
    b.s.gun_sound
        .per_weapon
        .insert("awp".into(), Some("G".into()));
    b.s.gun_sound
        .per_weapon
        .insert("glock".into(), Some("gone".into()));
    b.s.cues.death = Some("lost".into());
    b.s.kill_icon.on = true;
    b.s.kill_icon.style = Some("missing".into());
    b.s.kill_sound.on = false;
    b.s.kill_sound.style = Some("off".into());
    b.missing(&mut checks);
    assert_eq!(checks.len(), 3);
    assert!(checks
        .iter()
        .all(|c| !c.ok && c.id == "missing" && !c.now.contains("off")));
}

#[test]
fn victory_waits_once_in_either_order() {
    let win = E::Cue { cue: Cue::RoundWin };
    let mvp = E::Cue { cue: Cue::Mvp };
    let mut b = fixture();
    assert!(plays(&event(&mut b, win.clone())).is_empty());
    assert!(b.victory(1199).is_none());
    assert!(matches!(b.victory(1200), Some(Action::Play(_))));
    assert!(plays(&event(&mut b, mvp.clone())).is_empty());
    for early in [true, false] {
        let mut b = fixture();
        if !early {
            assert!(plays(&event(&mut b, win.clone())).is_empty());
        }
        assert_eq!(plays(&event(&mut b, mvp.clone())).len(), 1);
        assert!(plays(&event(&mut b, win.clone())).is_empty());
        assert!(b.victory(1300).is_none());
    }
    let mut b = fixture();
    b.s.cues.styles.remove(&Cue::Mvp);
    assert_eq!(plays(&event(&mut b, win)).len(), 1);
}
#[test]
fn threshold_once_and_stale() {
    let mut b = fixture();
    b.s.cues.low_health_every_ms = 0;
    let mut st = GameState {
        alive: true,
        connected: true,
        health: 20,
        ..Default::default()
    };
    assert!(b.low(&st, 0).is_some());
    st.health = 10;
    assert!(b.low(&st, 10000).is_none());
    st.health = 21;
    assert!(b.low(&st, 10001).is_none());
    st.health = 20;
    assert!(b.low(&st, 10002).is_some());
    let mut b = fixture();
    assert!(plays(&b.receive(
        &E::HealthChanged {
            health: 20,
            armor: 0
        },
        &st,
        0,
        true
    ))
    .is_empty());
    assert!(b.low(&st, 1).is_none());
}
#[test]
fn group_off_skips_play_duck_and_preload() {
    let mut b = fixture();
    b.s.cues.death_duck = true;
    use CueGroup as G;
    b.s.cues.off = vec![
        G::Death,
        G::Round,
        G::LowHealth,
        G::Bomb,
        G::Grenade,
        G::Match,
    ];
    for e in [
        E::Death,
        E::GrenadeThrown {
            weapon: "smokegrenade".into(),
        },
        E::Cue { cue: Cue::MatchEnd },
        E::Cue {
            cue: Cue::LowHealth,
        },
        E::Cue { cue: Cue::RoundWin },
        E::Cue {
            cue: Cue::BombPlanted,
        },
        E::Cue { cue: Cue::Assist },
    ] {
        let a = event(&mut b, e);
        assert!(matches!(
            &a[..],
            [Action::Dispatch(_), Action::Skip(_, "disabled")]
        ));
    }
    assert!(b.win_at.is_none());
    let a = b.preview(Preview::Cue {
        cue: Cue::Mvp,
        style: "M".into(),
    });
    assert!(!b.paths().contains(plays(&a)[0].path.as_ref().unwrap()));
}
#[test]
fn followed_only_draws_kills() {
    let mut b = fixture();
    b.s.general.mute_spectating = false;
    let st = GameState {
        spectating: true,
        ..Default::default()
    };
    for e in [kill(), E::Death, fire()] {
        let a = b.event(&e, &st, 0);
        assert_eq!(
            a.iter().any(|x| matches!(x, Action::FollowedKill(..))),
            matches!(e, E::Kill { .. })
        );
        assert!(!plays(&a).is_empty() && !a.iter().any(|a| matches!(a, Action::Dispatch(_))));
    }
}

#[test]
fn muted_spectator_never_draws_kills() {
    let mut b = fixture();
    b.s.general.mute_spectating = true;
    let a = b.event(
        &kill(),
        &GameState {
            spectating: true,
            ..Default::default()
        },
        0,
    );
    assert!(!a
        .iter()
        .any(|x| matches!(x, Action::FollowedKill(..) | Action::Dispatch(_))));
}
#[test]
fn retry_generic_same_level_then_first() {
    let mut b = fixture();
    let a = b.kill(3, true, None, false);
    let p = plays(&a)[0];
    let names: Vec<_> = p
        .fallback
        .iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["3-headshot.wav", "3.wav", "1-headshot.wav", "1.wav"]
    );
}

#[test]
fn taser_override_and_previous_gun_voice_are_independent() {
    let mut b = fixture();
    b.s.kill_voice
        .per_weapon
        .insert("ak47".into(), Some("Q".into()));
    b.s.kill_sound
        .per_weapon
        .insert("taser".into(), Some("B".into()));
    b.event(
        &fire(),
        &GameState {
            weapon: Some("ak47".into()),
            ..Default::default()
        },
        0,
    );
    let a = b.kill(1, false, Some("taser"), false);
    assert_eq!(plays(&a)[0].style, "B");
    assert_eq!(plays(&a)[1].style, "Q");
}

#[test]
fn first_low_packet_obeys_freshness() {
    let st = GameState {
        alive: true,
        connected: true,
        health: 20,
        ..Default::default()
    };
    for stale in [true, false] {
        let mut b = fixture();
        let a = b.receive(&E::MatchReset { map: "test".into() }, &st, 0, stale);
        assert_eq!(plays(&a).is_empty(), stale);
        assert!(b.low(&st, 10).is_none());
    }
}

#[test]
fn late_mvp_cannot_replace_due_win() {
    let mut b = fixture();
    event(&mut b, E::Cue { cue: Cue::RoundWin });
    let a = b.event(&E::Cue { cue: Cue::Mvp }, &GameState::default(), 1201);
    assert_eq!(plays(&a).len(), 1);
    assert_eq!(plays(&a)[0].cue, Some(Cue::RoundWin));
    assert!(b.win_due(1300).is_none());
}
