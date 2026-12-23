use cfg::{compile, magnifier_runtime, sharecode, HudRuntime};
use model::*;
use std::collections::BTreeSet;

fn enabled() -> Settings {
    let mut s = Settings::default();
    s.crosshair.reset = true;
    s.crosshair.reset_second = true;
    s.hud.on = true;
    s.hud.keys.insert("4".into(), 2);
    s.magnifier.on = true;
    s.magnifier.sens_sync = true;
    s.viewmodel.on = true;
    s.viewmodel.presets = vec![ViewPreset::default(); 2];
    s.viewmodel.cycle_key = Some("CAPSLOCK".into());
    s
}
fn main_text(s: &Settings) -> String {
    compile(s, 3199)
        .unwrap()
        .files
        .into_iter()
        .find(|f| f.name == "fanpai.cfg")
        .unwrap()
        .text
}
fn names(text: &str) -> BTreeSet<&str> {
    text.lines()
        .filter_map(|l| l.strip_prefix("alias "))
        .map(|l| l.split_whitespace().next().unwrap())
        .collect()
}
#[test]
fn r12_port() {
    let out = compile(&Settings::default(), 3123).unwrap();
    assert_eq!(out.files.len(), 5);
    assert!(out
        .files
        .iter()
        .any(|f| f.name == "gamestate_integration_fanpai.cfg"
            && f.text.contains("http://127.0.0.1:3123/")));
    assert!(compile(&Settings::default(), 0).is_err())
}
#[test]
fn r30_r32_aliases() {
    let full = main_text(&enabled());
    let aliases = names(&full);
    assert_eq!(aliases.len(), 28);
    assert_eq!(
        full.lines().filter(|l| l.starts_with("alias ")).count(),
        aliases.len()
    );
    for i in 0..5 {
        let mut s = enabled();
        match i {
            0 => s.hud.on = false,
            1 => s.crosshair.reset = false,
            2 => s.crosshair.reset_second = false,
            3 => s.magnifier.on = false,
            _ => s.viewmodel.on = false,
        }
        assert_eq!(names(&main_text(&s)), aliases)
    }
    let off = main_text(&Settings::default());
    for line in [
        r#"alias +quickrepos_attack "+attack""#,
        r#"alias -quickrepos_attack2 "-attack2""#,
        r#"alias +fp_hud_mouse1 "+attack""#,
        r#"alias -fp_hud_a "-left""#,
        r#"alias fp_hud_slot_4 "slot4""#,
    ] {
        assert!(off.contains(line))
    }
    assert!(!off.contains("cl_crosshair_recoil") && !off.contains("bind "));
}
#[test]
fn r31_press_release() {
    for hud in [false, true] {
        let mut s = enabled();
        s.hud.on = hud;
        let text = main_text(&s);
        assert_eq!(
            text.lines()
                .filter(|l| l.starts_with("cl_crosshair_recoil"))
                .collect::<Vec<_>>(),
            ["cl_crosshair_recoil 0"]
        );
        for suffix in ["", "2"] {
            for (sign, n) in [('+', 1), ('-', 0)] {
                let exec = if hud {
                    "; exec fanpai_hud_runtime.cfg"
                } else {
                    ""
                };
                assert!(text.contains(&format!("alias {sign}quickrepos_attack{suffix} \"{sign}attack{suffix}; cl_crosshair_recoil {n}{exec}\"")));
            }
        }
    }
}
#[test]
fn r34_validation() {
    for bad in ["x\"", "a;b", "x\n", "//", "/*", "*/", "a\r", "a\0"] {
        let mut s = enabled();
        s.viewmodel.presets[0].name = bad.into();
        s.crosshair.reset_key = bad.into();
        s.magnifier.sync_key = bad.into();
        assert!(compile(&s, 3333).unwrap_err().len() >= 3);
    }
    let mut s = enabled();
    s.viewmodel.presets[1].x = f32::NAN;
    s.viewmodel.presets[1].z = -11.;
    s.viewmodel.presets[0].fov = f32::INFINITY;
    s.magnifier.base_sens = 0.;
    s.hud.keys.insert("0".into(), 11);
    s.crosshair.reset_second_key = "MOUSE1".into();
    assert_eq!(compile(&s, 3333).unwrap_err().len(), 6);
}
#[test]
fn r35_movement() {
    let mut s = enabled();
    for k in ["w", "a", "s"] {
        s.hud.refresh_key = k.into();
        let text = main_text(&s);
        assert_eq!(
            text.lines()
                .filter(|l| l.starts_with("bind ") && l.contains("+fp_hud_"))
                .collect::<Vec<_>>(),
            [format!("bind {k} +fp_hud_{k}")]
        );
        assert!(text.contains("alias +fp_hud_d \"+right\""))
    }
    s.hud.refresh_key = "d".into();
    assert!(compile(&s, 3333).is_err())
}
#[test]
fn r36_timers() {
    let mut h = enabled().hud;
    h.rules.reverse();
    h.rules
        .iter_mut()
        .find(|r| r.when == HudWhen::MultiKill)
        .unwrap()
        .color = 9;
    let mut rt = HudRuntime::new(&h);
    let st = GameState {
        alive: true,
        health: 18,
        connected: true,
        ..Default::default()
    };
    let kill = GameEvent::Kill {
        streak: 3,
        headshot: true,
        weapon: None,
    };
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 0\n");
    rt.event(10, &kill, &st);
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 9\n");
    assert_eq!(rt.next_tick(), Some(4010));
    rt.tick(4010);
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 5\n");
    assert_eq!(rt.next_tick(), Some(4210));
    rt.tick(4210);
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 1\n");
    rt.event(4300, &GameEvent::Death, &st);
    assert_eq!(rt.next_tick(), Some(9300));
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 5\n");
    rt.tick(9300);
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 0\n");
    assert_eq!(rt.next_tick(), None);
    rt.event(9400, &kill, &st);
    rt.take_change();
    rt.event(9500, &GameEvent::Spectating { on: true }, &st);
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 0\n");
    rt.event(9600, &kill, &st);
    rt.take_change();
    h.on = false;
    rt.configure(&h, 9650);
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 0\n");
    assert_eq!(rt.next_tick(), None);
    assert_eq!(rt.take_change(), None);
}
#[test]
fn r37_versions() {
    use sharecode::*;
    let old = decode("CSGO-Cn37R-YE7vo-pLCAL-aURmZ-z6zkG").unwrap();
    assert_eq!((old.version, old.gap, old.length), (1, -1.3, 4.6));
    assert_eq!(encode(&old), Err(Error::Legacy));
    for (version, code) in [
        (3, "CSGO-hLbCn-69VT6-Bok83-9MOqW-SWzwQ"),
        (4, "CSGO-sP6xU-TSyN9-sZcO5-2D48M-UppkP"),
    ] {
        let x = decode(code).unwrap();
        assert_eq!(x.version, version);
        assert_eq!(encode(&x).unwrap(), code);
        assert!(decode(&code[..33]).is_err());
    }
    assert_eq!(
        decode("CSGO-hLbCn-69VT6-Bom83-9MOqW-SWzwQ"),
        Err(Error::Checksum)
    );
    for code in [
        "乱码",
        "CSGO-11111-22222-33333-44444-55555",
        "CSGO-99999-99999-99999-99999-99999",
    ] {
        assert!(decode(code).is_err())
    }
    let overlay = decode("CSGO-hLbCn-69VT6-Bok83-9MOqW-SWzwQ")
        .unwrap()
        .to_model(1080)
        .unwrap();
    assert_eq!((overlay.size, overlay.gap, overlay.thickness), (8., 4., 2.));
    let restored =
        decode(&encode(&sharecode::Crosshair::from_model(&overlay, 1080).unwrap()).unwrap())
            .unwrap();
    assert_eq!(restored.version, 4);
    assert_eq!(restored.to_model(1080).unwrap(), overlay);
}
#[test]
fn scrolllock() {
    let s = enabled();
    assert!(main_text(&s).contains("bind SCROLLLOCK \"exec fanpai_magnifier_runtime.cfg\""));
    let mut m = s.magnifier;
    m.base_sens = 1.75;
    assert!(magnifier_runtime(&m, true).ends_with("sensitivity 1.435\n"));
    assert!(magnifier_runtime(&m, false).ends_with("sensitivity 1.75\n"));
    m.on = false;
    assert_eq!(magnifier_runtime(&m, false), magnifier_runtime(&m, true))
}

#[test]
fn mixed_double_kill_uses_headshot_color() {
    let mut h = enabled().hud;
    h.rules.retain(|r| r.when == HudWhen::HeadshotKill);
    h.rules[0].color = 9;
    let mut rt = HudRuntime::new(&h);
    rt.event(
        1,
        &GameEvent::Kill {
            streak: 2,
            headshot: true,
            weapon: None,
        },
        &GameState {
            connected: true,
            alive: true,
            health: 100,
            ..Default::default()
        },
    );
    assert_eq!(rt.take_change().unwrap(), "cl_hud_color 9\n");
}

#[test]
fn reset_bindings_validate_both_keys() {
    let mut s = enabled();
    for (first, second) in [
        ("x", "7"),
        ("mouse5", "k"),
        ("8", "mouse3"),
        ("mwheelup", "kp_enter"),
    ] {
        s.crosshair.reset_key = first.into();
        s.crosshair.reset_second_key = second.into();
        let text = main_text(&s);
        assert!(text.contains(&format!("bind {first} +quickrepos_attack")));
        assert!(text.contains(&format!("bind {second} +quickrepos_attack2")));
    }
    s.crosshair.reset_second_key = "x;quit".into();
    assert!(compile(&s, 12345).is_err());
}
