use super::*;

#[test]
fn ui_keys() {
    let keys = r#"mouse1 mouse2 mouse3 mouse4 mouse5 capslock space enter tab backspace delete insert home end pageup pagedown up down left right scrolllock pause - = [ ] ; ' , . / \ ` num+ num- num* num/ num. numenter numlock ctrl+f8 ctrl+alt+shift+num+ shift+1 alt+z"#;
    for k in keys.split_whitespace() {
        assert!(Key::parse(k).is_some(), "{k}")
    }
    for c in 'a'..='z' {
        assert!(Key::parse(&c.to_string()).is_some())
    }
    for i in 0..10 {
        assert_ne!(
            Key::parse(&i.to_string()).unwrap(),
            Key::parse(&format!("num{i}")).unwrap()
        )
    }
    for i in 1..=24 {
        assert!(Key::parse(&format!("f{i}")).is_some())
    }
    for k in ["", "foo", "ctrl+", "mouse6", "f25"] {
        assert!(Key::parse(k).is_none())
    }
}
fn listen(names: &[&str]) -> State {
    State {
        watch: names
            .iter()
            .map(|k| (Key::parse(k).unwrap(), k.to_string()))
            .collect(),
        ..Default::default()
    }
}
#[test]
fn repeats_and_modifiers() {
    let mut s = listen(&["f8", "ctrl+f8"]);
    assert_eq!(s.devices(), [true, false]);
    let mut out = vec![];
    for (vk, d) in [
        (162, true),
        (163, true),
        (119, true),
        (119, true),
        (162, false),
        (163, false),
        (119, true),
        (119, false),
        (119, true),
        (119, false),
    ] {
        s.event(vk, d, &mut out);
    }
    assert_eq!(
        out.iter()
            .map(|p| (p.key.as_str(), p.down))
            .collect::<Vec<_>>(),
        [
            ("ctrl+f8", true),
            ("ctrl+f8", false),
            ("f8", true),
            ("f8", false)
        ]
    );
}
#[test]
fn flags_and_double_click() {
    let mut s = listen(&["mouse2", "mouse5"]);
    assert_eq!(s.devices(), [false, true]);
    assert_eq!(State::default().devices(), [false, false]);
    let mut out = vec![];
    for flags in [0, 0x105, 0x20a, 4, 8] {
        s.mouse(flags, &mut out)
    }
    assert_eq!(
        out.iter()
            .map(|p| (p.key.as_str(), p.down))
            .collect::<Vec<_>>(),
        [
            ("mouse2", true),
            ("mouse5", true),
            ("mouse2", false),
            ("mouse5", false),
            ("mouse2", true),
            ("mouse2", false)
        ]
    );
}
#[test]
fn scan() {
    let raw = |vk, scan, flags| {
        keyboard(RAWKEYBOARD {
            VKey: vk,
            MakeCode: scan,
            Flags: flags,
            ..Default::default()
        })
    };
    for (vk, scan) in [(13, 28), (17, 29), (18, 56), (36, 71)] {
        assert_ne!(raw(vk, scan, 0), raw(vk, scan, 2))
    }
    assert_ne!(raw(16, 42, 0), raw(16, 54, 0));
    assert_eq!(raw(36, 71, 0), Key::parse("num7").unwrap().vk);
}

#[test]
fn windows_modifier() {
    for win in [91, 92] {
        let mut s = listen(&["win+ctrl+f8", "f8"]);
        let mut out = vec![];
        for (k, d) in [
            (win, true),
            (162, true),
            (119, true),
            (win, false),
            (119, false),
        ] {
            s.event(k, d, &mut out)
        }
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].key, "win+ctrl+f8");
        assert!(out[0].down && !out[1].down);
    }
}
