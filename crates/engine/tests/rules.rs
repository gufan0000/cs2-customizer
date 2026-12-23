use engine::{Engine, EngineConfig};
use model::{Cue, GameEvent as E, GameMode, Team};
use serde_json::{json, Value};

fn frame() -> Value {
    json!({"provider":{"steamid":"me"},"map":{"name":"test","phase":"live","round":1},
        "round":{"phase":"live"},"player":{"steamid":"me","team":"T","activity":"playing",
        "state":{"health":100,"armor":50,"round_kills":0,"round_killhs":0},
        "match_stats":{"mvps":2,"assists":3}}})
}
fn gun(p: &mut Value, name: &str, clip: u32) {
    p["player"]["weapons"] =
        json!({"a":{"name":format!("weapon_{name}"),"ammo_clip":clip,"state":"active"}});
}
fn kills(p: &mut Value, n: u32, hs: u32) {
    p["player"]["state"]["round_kills"] = json!(n);
    p["player"]["state"]["round_killhs"] = json!(hs);
}
fn hp(p: &mut Value, n: u32) {
    p["player"]["state"]["health"] = json!(n);
}
fn send(e: &mut Engine, t: u64, p: &Value) -> Vec<E> {
    let mut out = vec![];
    e.packet(t, t, p, &mut out);
    out
}
fn tick(e: &mut Engine, t: u64) -> Vec<E> {
    let mut out = vec![];
    e.tick(t, &mut out);
    out
}
fn cue(cue: Cue) -> E {
    E::Cue { cue }
}
fn kill(streak: u32, headshot: bool, w: &str) -> E {
    E::Kill {
        streak,
        headshot,
        weapon: (!w.is_empty()).then(|| w.into()),
    }
}
fn shot(count: u32, burst: bool) -> E {
    E::Shot {
        weapon: "ak47".into(),
        count,
        burst,
    }
}
fn start() -> (Engine, Value) {
    let mut p = frame();
    gun(&mut p, "ak47", 30);
    let mut e = Engine::default();
    send(&mut e, 0, &p);
    (e, p)
}

#[test]
fn r01_r02_r06_identity() {
    let mut e = Engine::new(EngineConfig {
        steam_id: Some("other".into()),
        ..Default::default()
    });
    let mut p = frame();
    p["player"]["steamid"] = json!("other");
    assert!(send(&mut e, 0, &p).contains(&E::Spectating { on: true }));
    assert_eq!(e.self_id(), Some("me"));
    assert_eq!(e.state().team, None);
    p["player"]["steamid"] = json!("me");
    gun(&mut p, "ak47", 30);
    send(&mut e, 1, &p);
    p["player"]["steamid"] = json!("other");
    gun(&mut p, "awp", 2);
    hp(&mut p, 0);
    kills(&mut p, 2, 1);
    assert_eq!(send(&mut e, 2, &p), [E::Spectating { on: true }]);
    assert_eq!(e.state().health, 100);
    assert_eq!(e.state().weapon.as_deref(), Some("ak47"));
    p["player"]["steamid"] = json!("third");
    assert!(send(&mut e, 3, &p).is_empty());
    let mut p = frame();
    p["provider"] = Value::Null;
    let mut e = Engine::new(EngineConfig {
        steam_id: Some("me".into()),
        ..Default::default()
    });
    send(&mut e, 0, &p);
    assert!(e.state().alive);
    assert_eq!(e.self_id(), None);
}

#[test]
fn r03_r04_r05_observer_and_own_stats() {
    let mut p = frame();
    p["allplayers"] = json!({"slot":{"steamid":"me","match_stats":{"mvps":5}}});
    let mut e = Engine::default();
    assert!(!send(&mut e, 0, &p)
        .iter()
        .any(|x| matches!(x, E::Cue { .. })));
    p["player"]["match_stats"] = json!({"mvps":7,"assists":4});
    assert_eq!(send(&mut e, 1, &p), [cue(Cue::Assist)]);
    hp(&mut p, 0);
    send(&mut e, 2, &p);
    p["player"]["steamid"] = json!("other");
    p["player"]["team"] = json!("CT");
    hp(&mut p, 100);
    let mut viewer = Engine::default();
    send(&mut viewer, 3, &p);
    p["allplayers"] = json!({"me":{"match_stats":{"mvps":6,"assists":5}}});
    p["round"] = json!({"phase":"over","win_team":"T","bomb":"defused"});
    let out = send(&mut e, 4, &p);
    for c in [Cue::RoundWin, Cue::Mvp, Cue::Assist, Cue::BombDefused] {
        assert!(out.contains(&cue(c)));
    }
    assert!(!e.state().alive && e.state().spectating);
    assert_eq!(e.state().team, Some(Team::T));
    assert_eq!(send(&mut viewer, 4, &p), [cue(Cue::BombDefused)]);
    assert!(viewer.state().spectating && viewer.state().team.is_none());
}

#[test]
fn r07_match_boundaries() {
    let (mut e, mut p) = start();
    p["map"]["name"] = json!("new");
    p["player"]["team"] = json!("CT");
    p["player"]["match_stats"]["mvps"] = json!(8);
    assert_eq!(
        send(&mut e, 10, &p),
        [
            E::MatchReset { map: "new".into() },
            E::TeamChanged {
                team: Some(Team::Ct)
            }
        ]
    );
    p["map"]["phase"] = json!("gameover");
    assert_eq!(send(&mut e, 20, &p), [cue(Cue::MatchEnd)]);
    p["map"]["phase"] = json!("live");
    assert!(send(&mut e, 30, &p)
        .iter()
        .any(|x| matches!(x, E::MatchReset { .. })));
    assert_eq!(tick(&mut e, 30030), [E::Connected { on: false }]);
    assert_eq!(e.next_tick(), None);
    assert!(send(&mut e, 30031, &p).contains(&E::Connected { on: true }));
    assert_eq!(
        send(&mut e, 30032, &json!({"provider":{"steamid":"me"}})),
        [E::MatchReset { map: String::new() }]
    );
}

#[test]
fn r08_warmup_restart_and_final_kill() {
    let mut e = Engine::default();
    let mut p = frame();
    p["map"]["phase"] = json!("warmup");
    kills(&mut p, 4, 0);
    send(&mut e, 0, &p);
    p["map"]["phase"] = json!("live");
    kills(&mut p, 0, 0);
    let out = send(&mut e, 1, &p);
    assert!(out.contains(&E::RoundReset) && out.contains(&cue(Cue::MatchStart)));
    kills(&mut p, 1, 0);
    assert_eq!(send(&mut e, 2, &p), [kill(1, false, "")]);
    kills(&mut p, 0, 0);
    assert_eq!(send(&mut e, 3, &p), [E::RoundReset]);
    kills(&mut p, 1, 0);
    send(&mut e, 4, &p);
    p["map"]["round"] = json!(2);
    p["round"]["phase"] = json!("over");
    kills(&mut p, 2, 0);
    assert_eq!(send(&mut e, 5, &p), [kill(2, false, "")]);
    p["round"]["phase"] = json!("freezetime");
    assert_eq!(send(&mut e, 6, &p), [E::RoundReset, cue(Cue::RoundStart)]);
}

#[test]
fn r09_missing_zero() {
    for (n, timeout) in [(4, false), (1, false), (4, true)] {
        let mut e = Engine::default();
        let mut p = frame();
        kills(&mut p, 3, 0);
        send(&mut e, 0, &p);
        p["map"]["round"] = json!(2);
        assert_eq!(send(&mut e, 1, &p), [E::RoundReset]);
        assert_eq!(e.next_tick(), Some(15001));
        if timeout {
            assert!(tick(&mut e, 15001).is_empty());
            assert_eq!(e.next_tick(), Some(30001));
        }
        kills(&mut p, n, 0);
        assert_eq!(
            send(&mut e, if timeout { 15002 } else { 2 }, &p),
            [kill(1, false, "")]
        );
    }
}

#[test]
fn r10_respawn_and_configure() {
    let (mut e, mut p) = start();
    kills(&mut p, 2, 0);
    send(&mut e, 1, &p);
    e.configure(EngineConfig {
        mode: GameMode::Deathmatch,
        ..Default::default()
    });
    hp(&mut p, 0);
    send(&mut e, 2, &p);
    hp(&mut p, 100);
    assert!(send(&mut e, 3, &p).contains(&E::Respawn));
    assert_eq!(e.state().streak, 0);
    kills(&mut p, 3, 0);
    assert_eq!(send(&mut e, 4, &p), [kill(1, false, "ak47")]);
    e.configure(EngineConfig::default());
    assert_eq!(e.state().streak, 3);
}

#[test]
fn r13_r19_merged_multi_kills() {
    let mut e = Engine::default();
    let mut p = frame();
    send(&mut e, 0, &p);
    kills(&mut p, 2, 1);
    assert_eq!(send(&mut e, 1, &p), [kill(2, true, "")]);
    kills(&mut p, 4, 3);
    assert_eq!(send(&mut e, 2, &p), [kill(4, true, "")]);
    kills(&mut p, 5, 4);
    assert_eq!(send(&mut e, 3, &p), [kill(5, true, "")]);
}

#[test]
fn r14_r18_fire_then_knife() {
    let mut e = Engine::default();
    let mut p = frame();
    gun(&mut p, "awp", 5);
    send(&mut e, 0, &p);
    gun(&mut p, "knife_karambit", 0);
    p["player"]["weapons"]["b"] = json!({"state":"holstered","name":"weapon_awp","ammo_clip":4});
    kills(&mut p, 1, 0);
    assert_eq!(send(&mut e, 100, &p), [kill(1, false, "awp")]);
    tick(&mut e, 150);
    kills(&mut p, 2, 0);
    assert_eq!(send(&mut e, 200, &p), [kill(2, false, "awp")]);
    kills(&mut p, 3, 0);
    assert_eq!(send(&mut e, 500, &p), [kill(3, false, "knife")]);
}

#[test]
fn r15_r16_bomb_window() {
    for mode in [GameMode::Match, GameMode::Deathmatch] {
        let (mut e, mut p) = start();
        e.configure(EngineConfig {
            mode,
            ..Default::default()
        });
        p["round"]["bomb"] = json!("planted");
        kills(&mut p, 1, 0);
        assert_eq!(send(&mut e, 1, &p), [cue(Cue::BombPlanted)]);
        p["round"]["bomb"] = json!("exploded");
        kills(&mut p, 2, 0);
        assert_eq!(send(&mut e, 50, &p), [cue(Cue::BombExploded)]);
        kills(&mut p, 3, 0);
        gun(&mut p, "ak47", 29);
        assert_eq!(
            send(&mut e, 100, &p),
            [shot(1, false), kill(1, false, "ak47")]
        );
        kills(&mut p, 4, 0);
        assert!(send(&mut e, 1050, &p).is_empty());
        kills(&mut p, 5, 0);
        assert_eq!(send(&mut e, 1051, &p), [kill(2, false, "ak47")]);
    }
}
#[test]
fn r16_deferred_credit() {
    let (mut e, mut p) = start();
    p["bomb"] = json!({"state":"planted"});
    kills(&mut p, 1, 0);
    send(&mut e, 1, &p);
    assert_eq!(e.next_tick(), Some(101));
    assert_eq!(tick(&mut e, 101), [kill(1, false, "ak47")]);
}

#[test]
fn r17_r24_throw_windows_and_death() {
    for (w, window) in [
        ("hegrenade", 5000),
        ("molotov", 10000),
        ("incgrenade", 10000),
    ] {
        let mut e = Engine::default();
        let mut p = frame();
        gun(&mut p, w, 0);
        send(&mut e, 0, &p);
        gun(&mut p, "ak47", 30);
        assert_eq!(send(&mut e, 1, &p), [E::GrenadeThrown { weapon: w.into() }]);
        tick(&mut e, 51);
        kills(&mut p, 1, 0);
        assert_eq!(send(&mut e, window + 1, &p), [kill(1, false, w)]);
        kills(&mut p, 2, 0);
        assert_eq!(send(&mut e, window + 2, &p), [kill(2, false, "ak47")]);
    }
    let mut e = Engine::default();
    let mut p = frame();
    gun(&mut p, "flashbang", 0);
    p["player"]["weapons"]["a"]["ammo_reserve"] = json!(2);
    send(&mut e, 0, &p);
    p["player"]["weapons"]["a"]["ammo_reserve"] = json!(1);
    assert_eq!(
        send(&mut e, 1, &p),
        [E::GrenadeThrown {
            weapon: "flashbang".into()
        }]
    );
    hp(&mut p, 0);
    gun(&mut p, "ak47", 30);
    assert!(!send(&mut e, 2, &p)
        .iter()
        .any(|x| matches!(x, E::GrenadeThrown { .. })));
}
#[test]
fn r21_health_before_cooldown() {
    let (mut e, mut p) = start();
    hp(&mut p, 5);
    assert_eq!(
        send(&mut e, 1, &p),
        [E::HealthChanged {
            health: 5,
            armor: 50
        }]
    );
    hp(&mut p, 0);
    assert!(send(&mut e, 2, &p).contains(&E::Death));
    hp(&mut p, 100);
    send(&mut e, 3, &p);
    hp(&mut p, 0);
    assert_eq!(
        send(&mut e, 4, &p),
        [E::HealthChanged {
            health: 0,
            armor: 50
        }]
    );
    assert!(send(&mut e, 6000, &p).is_empty());
    p["player"]["state"]["armor"] = json!(0);
    assert_eq!(
        send(&mut e, 6001, &p),
        [E::HealthChanged {
            health: 0,
            armor: 0
        }]
    );
}

#[test]
fn r22_r23_phase_reload_and_fast_switch() {
    let (mut e, mut p) = start();
    gun(&mut p, "awp", 2);
    p["round"]["phase"] = json!("over");
    assert!(send(&mut e, 1, &p).is_empty());
    assert!(tick(&mut e, 100).is_empty());
    p["player"]["weapons"]["a"]["state"] = json!("reloading");
    assert_eq!(
        send(&mut e, 101, &p),
        [E::ReloadStarted {
            weapon: "awp".into()
        }]
    );
    gun(&mut p, "awp", 5);
    assert_eq!(send(&mut e, 102, &p), [E::ReloadEnded { finished: true }]);
    p["player"]["weapons"]["a"]["state"] = json!("reloading");
    send(&mut e, 103, &p);
    gun(&mut p, "ak47", 30);
    assert_eq!(send(&mut e, 110, &p), [E::ReloadEnded { finished: false }]);
    gun(&mut p, "usp_silencer", 12);
    send(&mut e, 130, &p);
    assert!(tick(&mut e, 160).is_empty());
    assert_eq!(
        tick(&mut e, 180),
        [E::WeaponSwitched {
            weapon: "usp".into(),
            class: model::WeaponClass::Pistol
        }]
    );
}

#[test]
fn r25_r27_ammo_baselines() {
    let (mut e, mut p) = start();
    for clip in [Value::Null, json!(26), json!(30), json!(26)] {
        p["player"]["weapons"]["a"]["ammo_clip"] = clip;
        assert!(send(&mut e, 1, &p).is_empty());
    }
    gun(&mut p, "ak47", 23);
    assert_eq!(send(&mut e, 2, &p), [shot(3, false)]);
    gun(&mut p, "glock", 5);
    assert!(send(&mut e, 3, &p).is_empty());
}

#[test]
fn r26_period_and_cap() {
    for (w, gate) in [("ak47", 50), ("awp", 60), ("negev", 38)] {
        let mut e = Engine::default();
        let mut p = frame();
        gun(&mut p, w, 5);
        send(&mut e, 0, &p);
        gun(&mut p, w, 4);
        assert_eq!(
            send(&mut e, 1, &p),
            [E::Shot {
                weapon: w.into(),
                count: 1,
                burst: false
            }]
        );
        gun(&mut p, w, 3);
        assert!(send(&mut e, gate, &p).is_empty());
        gun(&mut p, w, 2);
        assert_eq!(
            send(&mut e, gate + 1, &p),
            [E::Shot {
                weapon: w.into(),
                count: 1,
                burst: true
            }]
        );
    }
}

#[test]
fn r28_stale_updates_ledger() {
    let (mut e, mut p) = start();
    gun(&mut p, "ak47", 27);
    let mut out = vec![];
    e.packet(1, 502, &p, &mut out);
    assert!(out.is_empty());
    gun(&mut p, "ak47", 26);
    e.packet(502, 1002, &p, &mut out);
    assert_eq!(out, [shot(1, false)]);
    assert!(tick(&mut e, 1100).is_empty());
}

#[test]
fn r38_flash_edges() {
    let (mut e, mut p) = start();
    for (i, n) in [1, 0, 255].into_iter().enumerate() {
        p["player"]["state"]["flashed"] = json!(n);
        assert_eq!(send(&mut e, i as u64, &p), [E::Flashed { amount: n }]);
        assert!(send(&mut e, i as u64, &p).is_empty());
    }
    hp(&mut p, 0);
    assert!(send(&mut e, 3, &p).contains(&E::Flashed { amount: 0 }));
    hp(&mut p, 100);
    send(&mut e, 4, &p);
    p["map"]["round"] = json!(2);
    assert_eq!(
        send(&mut e, 5, &p),
        [E::Flashed { amount: 0 }, E::RoundReset]
    );
}

#[test]
fn r09_r10_same_count_after_missed_zero() {
    let mut e = Engine::new(EngineConfig {
        mode: GameMode::Deathmatch,
        ..Default::default()
    });
    let mut p = frame();
    kills(&mut p, 1, 0);
    p["player"]["match_stats"]["kills"] = json!(8);
    send(&mut e, 0, &p);
    hp(&mut p, 0);
    send(&mut e, 1, &p);
    hp(&mut p, 100);
    p["player"]["match_stats"]["kills"] = json!(9);
    assert!(send(&mut e, 2, &p).contains(&kill(1, false, "")));
    assert!(send(&mut e, 3, &p).is_empty());
}

#[test]
fn r03_r07_split_winner_and_team_change() {
    let (mut e, mut p) = start();
    p["player"]["team"] = json!("CT");
    assert_eq!(
        send(&mut e, 1, &p),
        [
            E::TeamChanged {
                team: Some(Team::Ct)
            },
            cue(Cue::Halftime)
        ]
    );
    p["round"]["win_team"] = json!("T");
    assert!(send(&mut e, 2, &p).is_empty());
    p["round"] = json!({"phase":"over"});
    assert_eq!(send(&mut e, 3, &p), [cue(Cue::RoundLose)]);
    assert!(send(&mut e, 4, &p).is_empty());
}

#[test]
fn r17_gun_overrides_grenade() {
    let mut e = Engine::default();
    let mut p = frame();
    gun(&mut p, "molotov", 0);
    send(&mut e, 0, &p);
    gun(&mut p, "ak47", 30);
    send(&mut e, 1, &p);
    tick(&mut e, 60);
    gun(&mut p, "ak47", 29);
    kills(&mut p, 1, 0);
    assert_eq!(
        send(&mut e, 100, &p),
        [shot(1, false), kill(1, false, "ak47")]
    );
}

#[test]
fn phase_and_match_evidence() {
    for (phase, before, after, allow) in [
        ("over", None, None, true),
        ("over", Some(2), None, false),
        ("gameover", Some(2), Some(2), false),
        ("over", Some(2), Some(3), true),
        ("freezetime", Some(2), Some(3), false),
        ("live", None, None, true),
        ("warmup", None, None, false),
    ] {
        let mut e = Engine::default();
        let mut p = frame();
        if matches!(phase, "live" | "warmup") {
            p["map"]["phase"] = json!("warmup");
        }
        p["player"]["match_stats"]["kills"] = json!(before);
        send(&mut e, 0, &p);
        p["round"]["phase"] = json!(phase);
        p["player"]["match_stats"]["kills"] = json!(after);
        kills(&mut p, 1, 0);
        assert_eq!(
            send(&mut e, 1, &p).contains(&kill(1, false, "")),
            allow,
            "{phase}"
        );
        assert!(send(&mut e, 2, &p).is_empty());
    }
}
#[test]
fn positive_drop_only_awards_in_dm() {
    for mode in [GameMode::Match, GameMode::Deathmatch] {
        let mut e = Engine::new(EngineConfig {
            mode,
            ..Default::default()
        });
        let mut p = frame();
        kills(&mut p, 4, 2);
        send(&mut e, 1, &p);
        kills(&mut p, 1, 1);
        assert_eq!(
            send(&mut e, 2, &p).contains(&kill(1, true, "")),
            mode == GameMode::Deathmatch
        );
        kills(&mut p, 2, 1);
        assert_eq!(send(&mut e, 3, &p), [kill(2, false, "")]);
    }
}
#[test]
fn stale_kills_and_cues_only_advance_state() {
    let (mut e, mut p) = start();
    p["round"] = json!({"phase":"over","win_team":"T","bomb":"defused"});
    hp(&mut p, 0);
    kills(&mut p, 2, 1);
    let mut out = vec![];
    e.packet(1, 502, &p, &mut out);
    assert!(e.stale() && out.contains(&E::Death));
    assert!(!out
        .iter()
        .any(|x| matches!(x, E::Kill { .. } | E::Cue { .. })));
    assert_eq!(e.state().streak, 2);
    assert!(send(&mut e, 503, &p).is_empty());
}
#[test]
fn follow_isolated_and_reseeded() {
    let (mut e, mut p) = start();
    e.configure(EngineConfig {
        follow: true,
        ..Default::default()
    });
    p["player"]["steamid"] = json!("other");
    kills(&mut p, 3, 0);
    assert_eq!(send(&mut e, 1, &p), [E::Spectating { on: true }]);
    gun(&mut p, "ak47", 29);
    kills(&mut p, 4, 0);
    assert_eq!(
        send(&mut e, 100, &p),
        [shot(1, false), kill(4, false, "ak47")]
    );
    p["player"]["weapons"]["a"]["state"] = json!("reloading");
    assert!(matches!(
        send(&mut e, 110, &p)[..],
        [E::ReloadStarted { .. }]
    ));
    gun(&mut p, "awp", 5);
    send(&mut e, 120, &p);
    assert!(matches!(tick(&mut e, 170)[..], [E::WeaponSwitched { .. }]));
    hp(&mut p, 0);
    assert_eq!(send(&mut e, 200, &p), [E::Death]);
    assert!(e.state().alive && e.state().streak == 0);
    p["player"]["steamid"] = json!("third");
    hp(&mut p, 100);
    kills(&mut p, 7, 1);
    assert!(send(&mut e, 210, &p).is_empty());
    assert_eq!(send(&mut e, 220, &frame()), [E::Spectating { on: false }]);
}
#[test]
fn missing_ids_flash_and_map_bomb() {
    for key in ["provider", "player"] {
        let mut p = frame();
        p[key]["steamid"] = Value::Null;
        let mut e = Engine::default();
        p["player"]["state"]["flashed"] = json!(1);
        assert!(send(&mut e, 0, &p).contains(&E::Flashed { amount: 1 }));
        p["player"]["state"]
            .as_object_mut()
            .unwrap()
            .remove("flashed");
        p["map"]["phase"] = json!("planted");
        assert_eq!(
            send(&mut e, 1, &p),
            [cue(Cue::BombPlanted), E::Flashed { amount: 0 }]
        );
        assert!(e.state().alive && e.state().bomb_planted);
    }
}
#[test]
fn typing_reseeds_and_taser_beats_recent_fire() {
    let (mut e, mut p) = start();
    p["player"]["activity"] = json!("textinput");
    gun(&mut p, "ak47", 29);
    assert!(send(&mut e, 1, &p).is_empty());
    p["player"]["activity"] = json!("playing");
    gun(&mut p, "ak47", 28);
    assert!(send(&mut e, 2, &p).is_empty());
    gun(&mut p, "ak47", 27);
    assert_eq!(send(&mut e, 100, &p), [shot(1, false)]);
    gun(&mut p, "taser", 1);
    kills(&mut p, 1, 0);
    assert_eq!(send(&mut e, 101, &p), [kill(1, false, "taser")]);
}
#[test]
fn inactive_ammo_changes_attribute_without_shots() {
    let (mut e, mut p) = start();
    p["player"]["weapons"]["b"] = json!({"name":"weapon_glock","ammo_clip":10,"state":"holstered"});
    send(&mut e, 1, &p);
    p["player"]["weapons"]["b"]["ammo_clip"] = json!(5);
    kills(&mut p, 1, 0);
    assert_eq!(send(&mut e, 2, &p), [kill(1, false, "glock")]);
}

#[test]
fn switching_observers_cancels_due_switch_and_pending_kill() {
    let mut e = Engine::new(EngineConfig {
        follow: true,
        ..Default::default()
    });
    let mut p = frame();
    p["player"]["steamid"] = json!("other");
    gun(&mut p, "ak47", 30);
    send(&mut e, 0, &p);
    p["round"]["bomb"] = json!("planted");
    gun(&mut p, "awp", 5);
    kills(&mut p, 1, 0);
    send(&mut e, 10, &p);
    p["player"]["steamid"] = json!("third");
    assert!(send(&mut e, 120, &p).is_empty());
    assert!(tick(&mut e, 500).is_empty());
}

#[test]
fn menu_and_resume_skip_reload_and_pending_switch() {
    let (mut e, mut p) = start();
    gun(&mut p, "awp", 5);
    send(&mut e, 10, &p);
    p["player"]["activity"] = json!("menu");
    p["player"]["weapons"]["a"]["state"] = json!("reloading");
    assert!(send(&mut e, 70, &p).is_empty());
    p["player"]["activity"] = json!("playing");
    gun(&mut p, "ak47", 29);
    assert!(send(&mut e, 90, &p).is_empty());
    assert!(tick(&mut e, 150).is_empty());
}

#[test]
fn missing_activity_is_inactive() {
    let (mut e, mut p) = start();
    p["player"].as_object_mut().unwrap().remove("activity");
    gun(&mut p, "ak47", 29);
    assert!(send(&mut e, 10, &p).is_empty());
    p["player"]["activity"] = json!("playing");
    gun(&mut p, "ak47", 28);
    assert!(send(&mut e, 110, &p).is_empty());
    gun(&mut p, "ak47", 27);
    assert_eq!(send(&mut e, 210, &p), [shot(1, false)]);
}

#[test]
fn packet_without_provider_keeps_known_owner() {
    let (mut e, mut p) = start();
    p["provider"] = json!({"steamid": "me"});
    send(&mut e, 1, &p);
    p.as_object_mut().unwrap().remove("provider");
    p["player"]["steamid"] = json!("mate");
    for k in 1..4 {
        kills(&mut p, k, 0);
        let out = send(&mut e, 10 + k as u64, &p);
        assert!(!out.iter().any(|x| matches!(x, E::Kill { .. })), "{out:?}");
    }
}
