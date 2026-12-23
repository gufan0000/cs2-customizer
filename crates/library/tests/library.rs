use library::{check, edit_icon, export, folder, icon_info, make, StyleError};
use model::{IconAct, IconCut, IconSlot, NewFile, NewStyle, Shelf, SoundKind};

use image::{codecs::gif::GifEncoder, Delay, Frame, Rgba, RgbaImage};
use library::{copy_legacy, import, style_for, Library, Want::*};
use model::{Cue as Event, PerWeapon};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Tree(PathBuf);
impl Tree {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "library-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
    fn path(&self, s: &str) -> PathBuf {
        self.0.join(s)
    }
    fn file(&self, s: &str) -> PathBuf {
        let p = self.path(s);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"x").unwrap();
        p
    }
    fn scan(&self) -> Library {
        Library::scan(std::slice::from_ref(&self.0))
    }
    fn png(&self, s: &str, w: u32, h: u32, value: u8) -> PathBuf {
        let p = self.file(s);
        RgbaImage::from_pixel(w, h, Rgba([value, 0, 0, 255]))
            .save(&p)
            .unwrap();
        p
    }
    fn gif(&self, s: &str) {
        let mut encoder = GifEncoder::new(fs::File::create(self.file(s)).unwrap());
        for ms in [50, 150] {
            let pixels = RgbaImage::from_pixel(3, 2, Rgba([ms, 0, 0, 255]));
            encoder
                .encode_frame(Frame::from_parts(
                    pixels,
                    0,
                    0,
                    Delay::from_numer_denom_ms(ms.into(), 1),
                ))
                .unwrap();
        }
    }
    fn metadata(&self, s: &str) -> serde_json::Value {
        serde_json::from_slice(&fs::read(self.path(s)).unwrap()).unwrap()
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
#[test]
fn settings_and_natural_order() {
    let mut per = PerWeapon::new();
    per.insert("usp".into(), None);
    per.insert("awp".into(), Some("2".into()));
    let default = Some("中文".into());
    assert_eq!(style_for(&default, &per, None), Some("中文"));
    assert_eq!(style_for(&default, &per, Some("ak47")), Some("中文"));
    assert_eq!(style_for(&default, &per, Some("weapon_usp_silencer")), None);
    assert_eq!(style_for(&default, &per, Some("awp")), Some("2"));
    assert_eq!(style_for(&Some("0".into()), &per, None), None);
    let t = Tree::new();
    for s in ["10", "2", "0", "中文10", "中文2"] {
        t.file(&format!("audio/kill_sounds/{s}/1.wav"));
    }
    assert_eq!(
        t.scan()
            .summary()
            .sounds
            .into_iter()
            .map(|p| p.name)
            .collect::<Vec<_>>(),
        ["2", "10", "中文2", "中文10"]
    );
}
#[test]
fn levels_and_headshots() {
    let t = Tree::new();
    for cat in ["kill_sounds", "kill_voices"] {
        for s in [
            "2.mp3",
            "2.wav",
            "4.wav",
            "2-headshot.ogg",
            "3-headshot.mp3",
            "5-headshot.wav",
            "2-10.wav",
            "2-2.wav",
            "2-3.wav",
            "2-4.wav",
            "2-5.wav",
        ] {
            t.file(&format!("audio/{cat}/a/{s}"));
        }
        for s in ["1.mp3", "1-headshot.mp3", "1-headshot-2.wav"] {
            t.file(&format!("audio/{cat}/b/{s}"));
        }
    }
    let lib = t.scan();
    for voice in [false, true] {
        for (style, streak, headshot, pick, want) in [
            ("a", 1, true, 0, "2.mp3"),
            ("a", 3, false, 0, "2.mp3"),
            ("a", 3, true, 0, "3-headshot.mp3"),
            ("a", 9, true, 0, "5-headshot.wav"),
            ("a", 9, false, 0, "4.wav"),
            ("a", 4, true, 0, "4.wav"),
            ("a", 2, false, 1, "2-2.wav"),
            ("a", 2, false, 4, "2-5.wav"),
            ("a", 2, false, 5, "2.mp3"),
            ("b", 4, true, 1, "1-headshot-2.wav"),
            ("b", 3, false, 0, "1.mp3"),
        ] {
            let q = if voice {
                Voice {
                    style,
                    weapon: None,
                    streak,
                    headshot,
                }
            } else {
                Kill {
                    style,
                    weapon: None,
                    streak,
                    headshot,
                }
            };
            assert!(lib.resolve(&q, pick).unwrap().ends_with(want), "{q:?}");
        }
    }
    assert!(lib
        .resolve(
            &Kill {
                style: "a",
                weapon: None,
                streak: 0,
                headshot: false
            },
            0
        )
        .is_none());
    let a = &lib.summary().sounds[0];
    assert!(a.headshot);
    assert_eq!(a.levels, [2, 4]);
}
#[test]
fn weapon_then_generic_and_roots() {
    let t = Tree::new();
    let lower = Tree::new();
    let a = t.file("audio/weapon_kill_sounds/weapon_ak47/s/1.ogg");
    let b = t.file("audio/kill_sounds/s/3.mp3");
    lower.file("audio/kill_sounds/s/3.wav");
    let v = t.file("audio/weapon_kill_voices/weapon_ak47/s/2.mp3");
    t.file("audio/weapon_kill_voices/weapon_ak47/s/2-1.mp3");
    let lib = Library::scan(&[t.0.clone(), lower.0.clone()]);
    drop(t);
    for (weapon, p) in [("ak47", a), ("awp", b)] {
        assert_eq!(
            lib.resolve(
                &Kill {
                    style: "s",
                    weapon: Some(weapon),
                    streak: 3,
                    headshot: false
                },
                0
            ),
            Some(p.as_path())
        );
    }
    assert_eq!(
        lib.resolve(
            &Voice {
                style: "s",
                weapon: Some("ak47"),
                streak: 2,
                headshot: false
            },
            1
        ),
        Some(v.as_path())
    );
}
#[test]
fn simple_sounds_and_events() {
    let t = Tree::new();
    for sub in [
        "audio/gun_sounds/usp",
        "audio/switch_weapons/weapon_usp_silencer",
        "audio/reload_sounds/weapon_usp_silencer",
        "audio/grenade_sounds/smoke",
        "audio/health_warning",
        "flash_audio",
        "audio/round_sounds/win",
    ] {
        for n in ["a", "b", "c", "d", "e", "f"] {
            t.file(&format!("{sub}/s/{n}.wav"));
        }
    }
    for f in [
        "death/s.wav",
        "death/s.mp3",
        "round_sounds/win/s/win.ogg",
        "c4_sounds/s/a.wav",
        "c4_sounds/s/下包.wav",
        "c4_sounds/s/拆包.wav",
        "c4_sounds/s/boom.wav",
        "c4_sounds/z/a.mp3",
    ] {
        t.file(&format!("audio/{f}"));
    }
    let lib = t.scan();
    let style = "s";
    let weapon = "usp";
    for (q, pick, want) in [
        (Gun { style, weapon }, 5, "a.wav"),
        (Gun { style, weapon }, 4, "e.wav"),
        (Reload { style, weapon }, 1, "a.wav"),
        (Switch { style, weapon }, 1, "a.wav"),
        (Death { style }, 2, "s.mp3"),
        (
            Grenade {
                style,
                weapon: "smokegrenade",
            },
            1,
            "a.wav",
        ),
        (Flash { style }, 5, "f.wav"),
        (
            Cue {
                style,
                cue: Event::RoundWin,
            },
            1,
            "win.ogg",
        ),
        (
            Cue {
                style,
                cue: Event::LowHealth,
            },
            2,
            "a.wav",
        ),
        (
            Cue {
                style,
                cue: Event::BombPlanted,
            },
            0,
            "下包.wav",
        ),
        (
            Cue {
                style,
                cue: Event::BombDefused,
            },
            0,
            "拆包.wav",
        ),
        (
            Cue {
                style,
                cue: Event::BombExploded,
            },
            0,
            "boom.wav",
        ),
        (
            Cue {
                style: "z",
                cue: Event::BombPlanted,
            },
            0,
            "a.mp3",
        ),
    ] {
        assert!(lib.resolve(&q, pick).unwrap().ends_with(want), "{q:?}")
    }
    for cue in [Event::BombDefused, Event::BombExploded] {
        assert!(lib.resolve(&Cue { style: "z", cue }, 0).is_none())
    }
}
#[test]
fn images() {
    let t = Tree::new();
    t.file("kill1-1/frame.png");
    t.file("kill_icons/新/1hs.png");
    t.file("kill_icons/新/1hs.json");
    t.file("kill_icons/旧/1/x.webp");
    t.file("kill_icons/残/1.png");
    t.file("kill_icons/.trash/1/a.png");
    let p = t.file("flash_images/图/b.gif");
    let a = t.file("flash_images/图/a.jpg");
    let lib = t.scan();
    assert_eq!(lib.icon_dir("默认"), Some(t.0.as_path()));
    assert_eq!(lib.icon_dir("旧"), Some(t.path("kill_icons/旧").as_path()));
    assert!(lib.icon_dir("新").is_some());
    assert!(lib.icon_dir("残").is_none());
    assert!(lib.icon_dir(".trash").is_none());
    assert_eq!(lib.flash_images("图"), [a, p]);
    assert!(lib.flash_images("不存在").is_empty());
}
#[test]
fn folder_and_single_imports() {
    let src = Tree::new();
    let root = Tree::new();
    for p in [
        "击杀语音/经典/双杀爆头.ogg",
        "击杀语音/经典/first.mp3",
        "击杀语音/另一套/3.wav",
        "枪声/M4A1-S/科幻/x.wav",
        "切枪/沙鹰/我的/1.mp3",
        "换弹/USP-S/甲/1.wav",
        "被击杀音效/a.ogg",
        "未知/1.mp3",
        "未知/2.ogg",
        "a.exe",
    ] {
        src.file(&format!("包/{p}"));
    }
    src.png("包/旧/1/f.png", 1, 1, 1);
    let r = import(
        &root.0,
        &[
            src.path("包"),
            src.file("枪声-大狙.wav"),
            src.file("击杀音效-叮.mp3"),
        ],
    );
    assert_eq!(r.done.len(), 9, "{r:?}");
    assert_eq!(r.skipped.len(), 1);
    assert_eq!(r.loose.len(), 2);
    assert!(r
        .loose
        .iter()
        .any(|p| Path::new(p) == src.path("包/未知/1.mp3")));
    for p in [
        "audio/kill_voices/经典/2-headshot.ogg",
        "audio/kill_voices/经典/1.mp3",
        "audio/kill_voices/另一套/3.wav",
        "audio/gun_sounds/m4a1_silencer/科幻/x.wav",
        "audio/switch_weapons/weapon_deagle/我的/1.mp3",
        "audio/reload_sounds/weapon_usp_silencer/甲/1.wav",
        "audio/death/a.ogg",
        "kill_icons/旧/1.png",
        "audio/gun_sounds/awp/枪声-大狙/枪声-大狙.wav",
        "audio/kill_sounds/击杀音效-叮/1.mp3",
    ] {
        assert!(root.path(p).exists(), "{p} {r:?}")
    }
    let again = import(&root.0, &[src.path("包/击杀语音")]);
    assert_eq!(again.done.len(), 2);
    assert!(root.path("audio/kill_voices/经典 2/1.mp3").exists());
}
#[test]
fn legacy_resumes_and_preserves() {
    let src = Tree::new();
    let dst = Tree::new();
    for p in [
        "audio/kill_sounds/s/1.mp3",
        "gun audio/old.wav",
        "other.mp3",
        "bad.exe",
    ] {
        src.file(p);
    }
    fs::write(dst.file("other.mp3"), b"existing").unwrap();
    assert_eq!(
        copy_legacy(&src.0, &dst.0, &mut |n, _| n < 1).unwrap(),
        (1, 1)
    );
    assert_eq!(
        copy_legacy(&src.0, &dst.0, &mut |_, _| true).unwrap(),
        (1, 1)
    );
    assert_eq!(
        copy_legacy(&src.0, &dst.0, &mut |_, _| true).unwrap(),
        (0, 0)
    );
    assert_eq!(fs::read(dst.path("other.mp3")).unwrap(), b"existing");
    assert!(!dst.path("bad.exe").exists());
    assert_eq!(dst.scan().summary().sounds.len(), 1);
}

#[test]
fn icon_manifest() {
    let src = Tree::new();
    let dst = Tree::new();
    let meta = src.file("pack/style.json");
    src.png("pack/1.png", 4, 2, 10);
    fs::write(src.file("pack/1.json"),r#"{"frame_width":2,"frame_height":2,"cols":2,"rows":1,"frames":2,"fps":24,"hold_seconds":0.7}"#).unwrap();
    src.gif("pack/3hs.gif");
    for s in [r#"{"name":"../escape"}"#, r#"{"pack_version":2}"#] {
        fs::write(&meta, s).unwrap();
        assert!(import(&dst.0, &[src.path("pack")]).done.is_empty())
    }
    fs::write(&meta, r#"{"pack_version":1,"name":"图集"}"#).unwrap();
    let r = import(&dst.0, &[src.path("pack")]);
    assert_eq!(r.done.len(), 1, "{r:?}");
    let m = dst.metadata("kill_icons/图集/1.json");
    assert_eq!(m["fps"], 24);
    assert_eq!(m["hold_seconds"], 0.7);
    assert!(!dst.path("kill_icons/图集/3hs.gif").exists());
    let m = dst.metadata("kill_icons/图集/3hs.json");
    assert_eq!(m["frames"], 2);
    assert_eq!(m["fps"], 10);
    assert_eq!(m["hold_seconds"], 0.0);
    let sheet = image::open(dst.path("kill_icons/图集/3hs.png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(sheet.get_pixel(0, 0)[0], 50);
    assert_eq!(sheet.pixels().next_back().unwrap()[0], 150);
}

// Minimal ZIP with one raw DEFLATE block per member, each inflating to "x".
fn zip(path: &Path, items: &[(&str, u32, u32)]) {
    raw_zip(
        path,
        &items
            .iter()
            .map(|&(s, a, n)| (s.as_bytes(), a, n))
            .collect::<Vec<_>>(),
        0x800,
        false,
    );
}
fn raw_zip(path: &Path, items: &[(&[u8], u32, u32)], flags: u16, zip64: bool) {
    let mut data = Vec::new();
    let mut central = Vec::new();
    for &(path, attr, size) in items {
        let mut h = [0u8; 46];
        h[..4].copy_from_slice(b"PK\x01\x02");
        h[4] = 20;
        h[5] = 3;
        h[6] = 20;
        h[8..10].copy_from_slice(&flags.to_le_bytes());
        h[10] = 8;
        h[16..20].copy_from_slice(&0x8cdc1683u32.to_le_bytes());
        h[20] = 3;
        h[24..28].copy_from_slice(&size.to_le_bytes());
        h[28..30].copy_from_slice(&(path.len() as u16).to_le_bytes());
        h[38..42].copy_from_slice(&attr.to_le_bytes());
        h[42..].copy_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&h);
        central.extend_from_slice(path);
        data.extend_from_slice(b"PK\x03\x04");
        data.extend_from_slice(&h[6..32]);
        data.extend_from_slice(path);
        data.extend_from_slice(&[0xab, 0, 0]);
    }
    let mut end = [0u8; 22];
    end[..4].copy_from_slice(b"PK\x05\x06");
    for i in [8, 10] {
        end[i..i + 2].copy_from_slice(&(items.len() as u16).to_le_bytes());
    }
    end[12..16].copy_from_slice(&(central.len() as u32).to_le_bytes());
    end[16..20].copy_from_slice(&(data.len() as u32).to_le_bytes());
    data.extend(central);
    if zip64 {
        let offset = data.len() as u64;
        data.extend_from_slice(b"PK\x06\x06");
        data.extend_from_slice(&44u64.to_le_bytes());
        data.extend_from_slice(&[45, 3, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for _ in 0..2 {
            data.extend_from_slice(&(items.len() as u64).to_le_bytes());
        }
        for i in [12, 16] {
            data.extend_from_slice(&end[i..i + 4]);
            data.extend_from_slice(&[0; 4]);
        }
        data.extend_from_slice(b"PK\x06\x07");
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&offset.to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes());
        end[8..20].fill(255);
    }
    data.extend(end);
    fs::write(path, data).unwrap()
}
#[test]
fn unsafe_zip_rejected_before_install() {
    let src = Tree::new();
    let dst = Tree::new();
    let z = src.path("pack.zip");
    for entry in [
        ("../evil.wav", 0, 1),
        ("a\\..\\b.wav", 0, 1),
        ("/abs", 0, 1),
        ("C:foo.wav", 0, 1),
        ("a/NUL.wav", 0, 1),
        ("COM1.wav", 0, 1),
        ("a:stream", 0, 1),
        ("link", 0xa0000000, 1),
        ("huge.wav", 0, 105000000),
        ("bomb.wav", 0, 1501),
    ] {
        zip(&z, &[("kill_sounds/s/1.mp3", 0, 1), entry]);
        let r = import(&dst.0, std::slice::from_ref(&z));
        assert!(r.done.is_empty() && !r.skipped.is_empty(), "{entry:?}");
        assert_eq!(fs::read_dir(&dst.0).unwrap().count(), 0)
    }
    zip(&z, &vec![("a", 0, 1); 5001]);
    assert!(import(&dst.0, &[z]).done.is_empty());
}
#[test]
fn deflate_zip() {
    let src = Tree::new();
    let dst = Tree::new();
    let z = src.path("图标.zip");
    zip(&z, &[("kill_sounds/风格/1.mp3", 0, 1), ("bad.exe", 0, 1)]);
    let r = import(&dst.0, &[z]);
    assert_eq!(r.done.len(), 1, "{r:?}");
    assert_eq!(r.skipped.len(), 1);
    assert_eq!(
        fs::read(dst.path("audio/kill_sounds/风格/1.mp3")).unwrap(),
        b"x"
    );
    assert!(!dst.path("audio/kill_sounds/风格/bad.exe").exists());
}

#[test]
fn default_and_unusable_weapon_style() {
    let t = Tree::new();
    let a = t.file("audio/kill_sounds/1.mp3");
    let b = t.file("audio/kill_sounds/default/2.mp3");
    let c = t.file("audio/kill_sounds/another/3.mp3");
    t.file("audio/weapon_kill_sounds/weapon_ak47/broken/3-2.mp3");
    t.file("audio/kill_sounds/2.ogg");
    let lib = t.scan();
    for (streak, want) in [(1, &a), (2, &b), (3, &c), (4, &a)] {
        assert_eq!(
            lib.resolve(
                &Kill {
                    style: "broken",
                    weapon: Some("ak47"),
                    streak,
                    headshot: false
                },
                0
            ),
            Some(want.as_path())
        );
    }
    assert!(lib
        .resolve(
            &Kill {
                style: "0",
                weapon: None,
                streak: 1,
                headshot: false
            },
            0
        )
        .is_none());
}
#[test]
fn contextual_drop_and_ambiguous_names() {
    let src = Tree::new();
    let dst = Tree::new();
    src.file("audio/weapon_kill_sounds/weapon_usp_silencer/经典/1.wav");
    let r = import(
        &dst.0,
        &[
            src.path("audio/weapon_kill_sounds/weapon_usp_silencer/经典"),
            src.file("枪声-M4A1-S-红色.wav"),
            src.file("枪声-换弹-AK47.mp3"),
            src.file("枪声-break.wav"),
            src.file("1.ogg"),
        ],
    );
    assert_eq!(r.done.len(), 2, "{r:?}");
    assert_eq!(r.loose.len(), 3);
    assert!(r.skipped.is_empty());
    assert!(dst
        .path("audio/weapon_kill_sounds/weapon_usp_silencer/经典/1.wav")
        .is_file());
    assert!(dst.path("audio/gun_sounds/m4a1_silencer").exists());
}
#[test]
fn no_partial_pack() {
    let src = Tree::new();
    let dst = Tree::new();
    src.file("包/kill_sounds/s/1.mp3");
    src.file("包/kill_icons/bad/1.png");
    let r = import(&dst.0, &[src.path("包")]);
    assert!(r.done.is_empty());
    assert_eq!(fs::read_dir(&dst.0).unwrap().count(), 0);
}
#[test]
fn thousand_files() {
    let t = Tree::new();
    for i in 1..=200 {
        for n in 1..=5 {
            t.file(&format!("audio/kill_sounds/风格{i}/{n}.mp3"));
        }
    }
    let start = std::time::Instant::now();
    let lib = t.scan();
    println!("1000 files: {:?}", start.elapsed());
    assert_eq!(lib.summary().sounds.len(), 200);
}

#[test]
fn old_layout_beats_filename() {
    let src = Tree::new();
    let dst = Tree::new();
    for p in [
        "round_sounds/win/s/start.wav",
        "gun_sounds/ak47/s/awp.wav",
        "kill_sounds/s/death.mp3",
        "grenade_sounds/smoke/s/1.mp3",
    ] {
        src.file(&format!("audio/{p}"));
    }
    let r = import(&dst.0, &[src.path("audio")]);
    assert_eq!(r.done.len(), 4, "{r:?}");
    for p in [
        "round_sounds/win/s/start.wav",
        "gun_sounds/ak47/s/awp.wav",
        "kill_sounds/s/1.mp3",
        "grenade_sounds/smoke/s/1.mp3",
    ] {
        assert!(dst.path(&format!("audio/{p}")).is_file(), "{p}")
    }
}

#[test]
fn gbk_utf8_zip64_and_encryption() {
    let src = Tree::new();
    let dst = Tree::new();
    let z = src.path("包.zip");
    let gbk = b"kill_sounds/\xd6\xd0\xce\xc4/1.mp3";
    raw_zip(&z, &[(gbk, 0, 1)], 0, false);
    let add = || import(&dst.0, std::slice::from_ref(&z));
    let r = add();
    assert!(dst.path("audio/kill_sounds/中文/1.mp3").exists(), "{r:?}");
    raw_zip(&z, &[("kill_voices/语音/1.wav".as_bytes(), 0, 1)], 0, true);
    let r = add();
    assert!(dst.path("audio/kill_voices/语音/1.wav").exists(), "{r:?}");
    raw_zip(&z, &[(gbk, 0, 1)], 0x800, false);
    assert!(add().done.is_empty());
    raw_zip(&z, &[(b"kill_sounds/locked/1.wav", 0, 1)], 1, false);
    let r = add();
    assert!(r.done.is_empty() && r.skipped[0].contains("密码"), "{r:?}");
    for s in ["a.rar", "b.7z"] {
        assert!(import(&dst.0, &[src.file(s)]).skipped[0].contains("先解压成文件夹再拖进来"));
    }
}

#[test]
fn frame_order_static_and_scaling() {
    let src = Tree::new();
    let dst = Tree::new();
    src.png("素材/2hs/10.png", 2, 1, 10);
    src.png("素材/2hs/2.png", 2, 1, 2);
    src.png("素材/1.png", 8193, 2, 3);
    let r = import(&dst.0, &[src.path("素材")]);
    assert_eq!(r.done.len(), 1, "{r:?}");
    assert!(r.done[0].contains("缩小"));
    let m = dst.metadata("kill_icons/素材/1.json");
    assert_eq!(m["frames"], 1);
    assert_eq!(m["hold_seconds"], 1.5);
    assert!(m["frame_width"].as_u64().unwrap() <= 1024);
    let sheet = image::open(dst.path("kill_icons/素材/2hs.png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(sheet.get_pixel(0, 0)[0], 2);
    assert_eq!(sheet.pixels().next_back().unwrap()[0], 10);
    assert!(!dst.path("kill_icons/素材/2hs").exists());
    let r = import(&dst.0, &[src.png("单图.png", 1, 2, 9)]);
    assert!(dst.path("kill_icons/单图/1.json").exists(), "{r:?}");
}
#[test]
fn broken_atlas_and_bad_crc() {
    let src = Tree::new();
    let dst = Tree::new();
    src.png("包/1.png", 2, 2, 5);
    for s in [
        r#"{"frames":1,"frame_width":2,"frame_height":2,"cols":2,"rows":1}"#,
        r#"{"frames":2,"frame_width":2,"frame_height":2}"#,
        r#"{"frames":0,"frame_width":0,"frame_height":0}"#,
    ] {
        fs::write(src.file("包/1.json"), s).unwrap();
        let r = import(&dst.0, &[src.path("包")]);
        assert!(r.done.is_empty() && !r.skipped.is_empty(), "{r:?}");
    }
    let z = src.path("crc.zip");
    zip(&z, &[("kill_sounds/s/1.wav", 0, 1)]);
    let mut b = fs::read(&z).unwrap();
    let central = b.windows(4).position(|s| s == b"PK\x01\x02").unwrap();
    b[14] ^= 1;
    b[central + 16] ^= 1;
    fs::write(&z, b).unwrap();
    let r = import(&dst.0, &[z]);
    assert!(r.done.is_empty() && !r.skipped.is_empty(), "{r:?}");
    assert_eq!(fs::read_dir(&dst.0).unwrap().count(), 0);
}
#[test]
fn migrate_icons_and_fallback() {
    let src = Tree::new();
    let dst = Tree::new();
    src.png("kill1-1/a.png", 2, 3, 1);
    src.png("kill1-5/a.png", 1, 1, 2);
    src.gif("kill_icons/动画/1.gif");
    src.png("kill_icons/动画/2/3.png", 1, 2, 3);
    src.file("kill_icons/坏图/2/3.png");
    src.file("audio/death/d.wav");
    let copy = || copy_legacy(&src.0, &dst.0, &mut |_, _| true).unwrap();
    let (n, bytes) = copy();
    assert_eq!(n, 10);
    assert!(bytes > 10);
    for s in ["默认/1", "默认/5", "动画/1", "动画/2"] {
        for ext in ["png", "json"] {
            assert!(dst.path(&format!("kill_icons/{s}.{ext}")).exists())
        }
    }
    assert!(!dst.path("kill1-1").exists());
    assert!(!dst.path("kill_icons/动画/1.gif").exists());
    assert_eq!(fs::read(dst.path("kill_icons/坏图/2/3.png")).unwrap(), b"x");
    assert!(dst.path("audio/death/d.wav").exists());
    assert_eq!(copy(), (0, 0));
    let other = Tree::new();
    other.file("kill_icons/默认/keep.png");
    copy_legacy(&src.0, &other.0, &mut |_, _| true).unwrap();
    assert!(!other.path("kill_icons/默认/1.png").exists());
    assert!(other.path("kill_icons/默认/keep.png").exists());
}

#[test]
fn numbered_icon_style() {
    let src = Tree::new();
    let dst = Tree::new();
    src.png("kill_icons/2/3.png", 2, 2, 10);
    fs::write(
        src.file("kill_icons/2/3.json"),
        r#"{"frames":1,"frame_width":2,"frame_height":2}"#,
    )
    .unwrap();
    let r = import(&dst.0, &[src.path("kill_icons")]);
    assert!(dst.path("kill_icons/2/3.png").exists(), "{r:?}");
    assert_eq!(dst.metadata("kill_icons/2/3.json")["frames"], 1);
}

#[test]
fn manage_all_locations() {
    use library::{remove, rename, StyleError::*};
    use model::{Shelf, SoundKind};
    use std::os::windows::fs::OpenOptionsExt;
    let user = Tree::new();
    let builtin = Tree::new();
    let roots = [user.0.clone(), builtin.0.clone()];
    let shelf = Shelf::Sound {
        kind: SoundKind::Kill,
    };
    builtin.file("audio/kill_sounds/other/1.mp3");
    assert!(matches!(remove(&roots, shelf, "other"), Err(BuiltIn)));
    assert!(matches!(remove(&roots, shelf, "absent"), Err(Missing)));
    assert!(matches!(
        rename(&roots, shelf, "abc", "../bad"),
        Err(BadName)
    ));
    let flat = user.file("audio/kill_sounds/abc1.mp3");
    assert_eq!(
        user.scan().resolve(
            &Kill {
                style: "abc",
                weapon: None,
                streak: 1,
                headshot: false
            },
            0
        ),
        Some(flat.as_path())
    );
    let generic = user.file("audio/kill_sounds/abc/1.mp3");
    let gun = user.file("audio/weapon_kill_sounds/ak47/abc/1.mp3");
    assert!(matches!(rename(&roots, shelf, "abc", "other"), Err(Exists)));
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&gun)
        .unwrap();
    assert!(rename(&roots, shelf, "abc", "new").is_err());
    drop(lock);
    assert!(flat.exists() && generic.exists() && gun.exists());
    // 正被读着的只等一小会儿就好
    let busy = fs::File::open(&gun).unwrap();
    let reader = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(busy)
    });
    rename(&roots, shelf, "abc", "ABC").unwrap();
    reader.join().unwrap();
    let lib = user.scan();
    assert!(lib.summary().sounds.iter().any(|s| s.name == "ABC"));
    rename(&roots, shelf, "ABC", "new").unwrap();
    assert!(user.path("audio/kill_sounds/new1.mp3").exists());
    assert!(user
        .path("audio/weapon_kill_sounds/ak47/new/1.mp3")
        .exists());
    assert!(user.path("audio/kill_sounds/new/1.mp3").exists());
    for i in 1..=5 {
        user.file(&format!("kill1-{i}/1.png"));
    }
    rename(&roots, Shelf::Icon, "默认", "new").unwrap();
    for i in 1..=5 {
        assert!(user.path(&format!("kill_icons/new/{i}/1.png")).exists())
    }
    assert!(user.scan().icon_dir("new").is_some());
}

fn wave(t: &Tree, path: &str, byte: u8) -> NewFile {
    let p = t.file(path);
    let mut data=b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x04\0\0\0".to_vec();
    data.extend([byte; 4]);
    fs::write(&p, data).unwrap();
    NewFile {
        path: p.display().to_string(),
        level: Some(1),
        headshot: false,
        cue: None,
    }
}

fn roots(t: &Tree) -> &[PathBuf] {
    std::slice::from_ref(&t.0)
}

#[test]
fn made_sounds_roundtrip() {
    use SoundKind::*;
    let src = Tree::new();
    let a = wave(&src, "a.wav", 1);
    let b = wave(&src, "b.wav", 2);
    for (kind, w) in [
        (Kill, None),
        (Voice, None),
        (Kill, Some("ak47")),
        (Voice, Some("usp")),
        (Gun, Some("ak47")),
        (Reload, Some("awp")),
        (Switch, Some("ak47")),
        (Grenade, Some("smokegrenade")),
        (Cue, None),
        (Death, None),
        (Flash, None),
    ] {
        let lib = Tree::new();
        let dst = Tree::new();
        let files = match kind {
            Kill | Voice => vec![
                a.clone(),
                NewFile {
                    headshot: true,
                    ..b.clone()
                },
            ],
            Cue => [
                Event::BombPlanted,
                Event::BombDefused,
                Event::BombExploded,
                Event::RoundWin,
                Event::RoundStart,
                Event::LowHealth,
            ]
            .into_iter()
            .map(|cue| NewFile {
                cue: Some(cue),
                ..a.clone()
            })
            .collect(),
            Death | Flash | Gun => vec![a.clone(), b.clone()],
            _ => vec![a.clone()],
        };
        let style = NewStyle {
            name: "经典".into(),
            kind,
            weapon: w.map(String::from),
            files,
        };
        let installed = make(&lib.0, roots(&lib), &style).unwrap();
        assert_eq!(installed.weapons, w.into_iter().collect::<Vec<_>>());
        assert!(matches!(
            make(&lib.0, roots(&lib), &style),
            Err(StyleError::Exists)
        ));
        let shelf = Shelf::Sound { kind };
        assert!(folder(roots(&lib), shelf, "经典").unwrap().is_dir());
        let path = src.path("death.zip");
        export(roots(&lib), shelf, "经典", &path).unwrap();
        let report = import(&dst.0, &[path]);
        assert_eq!(report.styles, [installed], "{kind:?} {report:?}");
        assert!(report.skipped.is_empty());
        assert_eq!(lib.scan().summary(), dst.scan().summary());
        let summary = dst.scan().summary();
        assert_eq!(summary.sounds.len(), 1);
        let pack = &summary.sounds[0];
        if kind == Cue {
            assert_eq!(pack.cues.len(), 6)
        }
        if matches!(kind, Kill | Voice) {
            assert!(pack.headshot);
            assert_eq!(pack.levels, [1])
        }
        if matches!(kind, Death | Flash) {
            let want = if kind == Death {
                library::Want::Death { style: "经典" }
            } else {
                library::Want::Flash { style: "经典" }
            };
            let scan = dst.scan();
            for (i, file) in [&a, &b].into_iter().enumerate() {
                assert_eq!(
                    fs::read(scan.resolve(&want, i as u32).unwrap()).unwrap(),
                    fs::read(&file.path).unwrap()
                );
            }
        }
        assert_eq!(check(roots(&dst)), Vec::<String>::new());
    }
}

#[test]
fn make_rejects_bad_input() {
    let src = Tree::new();
    let dst = Tree::new();
    let mut style = NewStyle {
        name: "../x".into(),
        kind: SoundKind::Gun,
        weapon: None,
        files: vec![],
    };
    let run = |s: &NewStyle| make(&dst.0, roots(&dst), s);
    assert!(matches!(run(&style), Err(StyleError::BadName)));
    style.name = "a".into();
    assert!(matches!(run(&style), Err(StyleError::Empty)));
    style.files.push(wave(&src, "a.wav", 1));
    assert!(matches!(run(&style), Err(StyleError::BadWeapon)));
    style.weapon = Some("ak47".into());
    style.files.push(NewFile {
        path: src.file("bad.wav").display().to_string(),
        ..style.files[0].clone()
    });
    assert!(matches!(run(&style), Err(StyleError::BadAudio(_))));
    assert!(dst.scan().summary().sounds.is_empty());
    assert!(!dst.path("audio/gun_sounds/ak47/a").exists());
    style.files[1].path = src.file("fake.txt").display().to_string();
    assert!(matches!(run(&style), Err(StyleError::BadAudio(_))));
}

#[test]
fn merged_roots_and_filtered_zip() {
    let a = Tree::new();
    let b = Tree::new();
    let dst = Tree::new();
    for (t, w) in [(&a, "ak47"), (&b, "awp")] {
        wave(t, &format!("audio/gun_sounds/{w}/a/a.wav"), 1);
        t.file(&format!("audio/gun_sounds/{w}/a/.tmp.wav"));
        t.file(&format!("audio/gun_sounds/{w}/a/$Recycle.Bin/foo.wav"));
    }
    let z = a.path("a.zip");
    export(
        &[a.0.clone(), b.0.clone()],
        Shelf::Sound {
            kind: SoundKind::Gun,
        },
        "a",
        &z,
    )
    .unwrap();
    let zip = zip::ZipArchive::new(fs::File::open(&z).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    assert!(zip
        .file_names()
        .all(|s| s.is_ok_and(|s| s.starts_with("audio/gun_sounds/") && !s.contains(".."))));
    let report = import(&dst.0, &[z]);
    assert_eq!(report.styles.len(), 1);
    assert_eq!(report.styles[0].weapons, ["ak47", "awp"]);
}

#[test]
fn loose_and_natural_overflow() {
    let src = Tree::new();
    let dst = Tree::new();
    for i in [10, 6, 7, 8, 9, 12, 11] {
        wave(&src, &format!("kill_sounds/x/take{i}.wav"), i);
    }
    let z = src.path("unknown.zip");
    zip(&z, &[("u.wav", 0, 1)]);
    let report = import(
        &dst.0,
        &[src.path("kill_sounds"), z, src.file("unknown.wav")],
    );
    assert_eq!(
        report.loose,
        [src.path("unknown.wav").display().to_string()]
    );
    assert_eq!(report.skipped.len(), 3, "{report:?}");
    for i in 1..=5 {
        assert_eq!(
            fs::read(dst.path(&format!("audio/kill_sounds/x/{i}.wav")))
                .unwrap()
                .last(),
            Some(&(i + 5))
        );
    }
}

#[test]
fn health_and_bomb_gaps() {
    let t = Tree::new();
    for (s, f) in [
        ("a", "bomb_defused"),
        ("b", "boom"),
        ("c", "x"),
        ("d", "x"),
        ("d", "y"),
    ] {
        wave(&t, &format!("audio/c4_sounds/{s}/{f}.wav"), 1);
    }
    let summary = t.scan().summary();
    for (s, cues) in [
        ("a", vec![Event::BombDefused]),
        ("b", vec![Event::BombExploded]),
        ("c", vec![Event::BombPlanted]),
        ("d", vec![]),
    ] {
        assert_eq!(
            summary.sounds.iter().find(|p| p.name == s).unwrap().cues,
            cues
        )
    }
    assert!(check(roots(&t)).is_empty());
    fs::create_dir_all(t.path("audio/kill_sounds/empty")).unwrap();
    t.file("audio/gun_sounds/unknown/s/bad.mp3");
    t.file("kill_icons/icon/1.json");
    t.png("kill_icons/icon/2.png", 1, 1, 0);
    fs::write(
        t.file("kill_icons/icon/2.json"),
        r#"{"frame_width":2,"frame_height":1,"frames":1}"#,
    )
    .unwrap();
    fs::File::create(t.file("flash_audio/big/foo.wav"))
        .unwrap()
        .set_len(100 * 1024 * 1024 + 1)
        .unwrap();
    let report = check(roots(&t)).join("\n");
    for expected in ["empty", "unknown", "bad.mp3", "1.json", "2.json", "foo.wav"] {
        assert!(report.contains(expected), "{report}")
    }
}

#[test]
fn animated_import() {
    let src = Tree::new();
    let dst = Tree::new();
    // 自制两帧 1×1 APNG，每帧 100 毫秒。
    let apng = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 8, 97, 99, 84, 76, 0, 0, 0, 2, 0, 0, 0, 0, 243, 141,
        147, 112, 0, 0, 0, 26, 102, 99, 84, 76, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 1, 0, 10, 0, 0, 90, 127, 48, 208, 0, 0, 0, 16, 73, 68, 65, 84, 120, 1, 1, 5, 0,
        250, 255, 0, 0, 0, 0, 255, 1, 4, 1, 0, 121, 126, 94, 49, 0, 0, 0, 26, 102, 99, 84, 76, 0,
        0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 10, 0, 0, 193, 12, 218,
        4, 0, 0, 0, 20, 102, 100, 65, 84, 0, 0, 0, 2, 120, 1, 1, 5, 0, 250, 255, 0, 255, 0, 0, 255,
        5, 0, 1, 255, 152, 78, 6, 81, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    fs::write(src.file("kill_icons/anim/1.png"), apng).unwrap();
    fs::write(src.file("kill_icons/anim/2.apng"), apng).unwrap();
    let mut webp = b"RIFF\0\0\0\0WEBP".to_vec();
    let mut chunk = |name: &[u8], bytes: &[u8]| {
        webp.extend(name);
        webp.extend((bytes.len() as u32).to_le_bytes());
        webp.extend(bytes);
        if bytes.len() % 2 == 1 {
            webp.push(0)
        }
    };
    chunk(b"VP8X", &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    chunk(b"ANIM", &[0; 6]);
    for c in [0, 255] {
        let frame = fs::read(src.png("frame.webp", 1, 1, c)).unwrap();
        let mut body = vec![0; 16];
        body[12] = 100;
        body.extend(&frame[12..]);
        chunk(b"ANMF", &body);
    }
    let len = webp.len() as u32 - 8;
    webp[4..8].copy_from_slice(&len.to_le_bytes());
    fs::write(src.file("kill_icons/anim/3.webp"), webp).unwrap();
    let report = import(&dst.0, &[src.path("kill_icons")]);
    let info = icon_info(roots(&dst), "anim");
    assert_eq!(info.len(), 3, "{report:?}");
    assert!(
        info.iter().all(|v| v.frames == 2 && v.ms == 200),
        "{info:?}"
    );
}
fn slot() -> IconSlot {
    IconSlot {
        level: 2,
        headshot: true,
    }
}

#[test]
fn edit_grid_timing_and_roundtrip() {
    let src = Tree::new();
    let dst = Tree::new();
    let out = Tree::new();
    let p = src.path("grid.png");
    let mut pixels = RgbaImage::from_pixel(10, 5, Rgba([0, 0, 0, 255]));
    pixels[(1, 1)] = Rgba([255, 0, 0, 255]);
    pixels[(8, 3)] = Rgba([255, 0, 0, 255]);
    pixels[(2, 2)] = Rgba([16, 0, 0, 255]);
    pixels.save(&p).unwrap();
    let edit = |act| edit_icon(&dst.0, roots(&dst), "x", slot(), &act);
    let put = |grid| IconAct::Put {
        path: p.display().to_string(),
        cut: IconCut {
            grid,
            trim: true,
            key: Some(10),
        },
    };
    edit(put(Some([2, 1]))).unwrap();
    let png = dst.path("kill_icons/x/2hs.png");
    let data = fs::read(&png).unwrap();
    let sheet = image::open(&png).unwrap().into_rgba8();
    assert_eq!(sheet.dimensions(), (6, 3));
    assert_eq!(sheet[(0, 0)][3], 255);
    assert_eq!(sheet[(5, 2)][3], 255);
    assert_eq!(sheet[(1, 1)][3], 127);
    assert_eq!(sheet[(3, 0)][3], 0);
    for (ms, expected) in [(1, 100), (12000, 10000), (937, 937)] {
        edit(IconAct::Time { ms }).unwrap();
        assert_eq!(
            icon_info(roots(&dst), "x"),
            [model::IconInfo {
                slot: slot(),
                frames: 2,
                ms: expected
            }]
        );
        assert_eq!(fs::read(&png).unwrap(), data);
    }
    assert!(edit(put(Some([0, 1]))).is_err());
    assert_eq!(fs::read(&png).unwrap(), data);
    // 只差大小写的名字不能改到已有的那一套
    assert!(edit_icon(&dst.0, roots(&dst), "X", slot(), &put(None)).is_err());
    assert_eq!(fs::read(&png).unwrap(), data);
    // 元数据已移走，旧图被占用时必须把元数据原样移回。
    {
        use std::os::windows::fs::OpenOptionsExt;
        let json = png.with_extension("json");
        let old = fs::read(&json).unwrap();
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&png)
            .unwrap();
        assert!(edit(put(None)).is_err());
        assert_eq!(fs::read(json).unwrap(), old);
        assert_eq!(fs::read(&png).unwrap(), data);
    }
    let zip = src.path("icons.zip");
    export(roots(&dst), Shelf::Icon, "x", &zip).unwrap();
    let r = import(&out.0, &[zip]);
    assert_eq!(r.styles[0].shelf, Shelf::Icon);
    assert_eq!(icon_info(roots(&out), "x"), icon_info(roots(&dst), "x"));
    assert_eq!(fs::read(out.path("kill_icons/x/2hs.png")).unwrap(), data);
    edit(put(None)).unwrap();
    edit(IconAct::Time { ms: 2345 }).unwrap();
    let info = &icon_info(roots(&dst), "x")[0];
    assert_eq!((info.frames, info.ms), (1, 2345));
    assert!(check(roots(&dst)).is_empty());
}

#[test]
fn still_formats_and_flash_roundtrip() {
    let src = Tree::new();
    let dst = Tree::new();
    let out = Tree::new();
    for ext in ["tga", "tif", "tiff", "bmp", "webp"] {
        let path = src.png(&format!("1.{ext}"), 4, 4, 123);
        edit_icon(
            &dst.0,
            roots(&dst),
            ext,
            slot(),
            &IconAct::Put {
                path: path.display().to_string(),
                cut: IconCut::default(),
            },
        )
        .unwrap();
        assert_eq!(icon_info(roots(&dst), ext)[0].frames, 1);
    }
    for ext in ["webp", "bmp"] {
        dst.png(&format!("flash_images/f/a.{ext}"), 2, 2, 1);
    }
    let z = src.path("flash.zip");
    export(roots(&dst), Shelf::FlashImage, "f", &z).unwrap();
    let r = import(&out.0, &[z]);
    assert_eq!(r.styles[0].shelf, Shelf::FlashImage);
    assert_eq!(out.scan().flash_images("f").len(), 2);
}

#[test]
fn merged_events_and_renamed_icon() {
    let a = Tree::new();
    let b = Tree::new();
    let dst = Tree::new();
    let both = [a.0.clone(), b.0.clone()];
    for (t, key) in [
        (&a, "c4_sounds/x/solo"),
        (&b, "c4_sounds/x/defuse"),
        (&a, "round_sounds/mvp/x/mvp"),
        (&b, "round_sounds/lose/x/lose"),
    ] {
        wave(t, &format!("audio/{key}.wav"), 1);
    }
    let zip = a.path("c4.zip");
    export(
        &both,
        Shelf::Sound {
            kind: SoundKind::Cue,
        },
        "x",
        &zip,
    )
    .unwrap();
    let r = import(&dst.0, std::slice::from_ref(&zip));
    assert_eq!(r.styles.len(), 1);
    let before = Library::scan(&both).summary();
    assert_eq!(before.sounds[0].cues.len(), 4);
    assert_eq!(before, dst.scan().summary());
    a.png("kill_icons/renamed/1.png", 1, 1, 2);
    fs::write(
        a.file("kill_icons/renamed/1.json"),
        r#"{"frame_width":1,"frame_height":1,"frames":1}"#,
    )
    .unwrap();
    fs::write(
        a.file("kill_icons/renamed/style.json"),
        r#"{"name":"old","pack_version":1}"#,
    )
    .unwrap();
    export(&both, Shelf::Icon, "renamed", &zip).unwrap();
    let r = import(&dst.0, &[zip]);
    assert_eq!(r.styles[0].name, "renamed");
    assert!(dst.scan().icon_dir("renamed").is_some());
}

#[test]
fn check_many_styles() {
    let t = Tree::new();
    for i in 0..250 {
        wave(&t, &format!("audio/kill_sounds/s{i}/1.wav"), 1);
    }
    let start = std::time::Instant::now();
    assert!(check(roots(&t)).is_empty());
    eprintln!("check 250: {:?}", start.elapsed());
}

#[test]
fn flat_death_roundtrip_and_archive_failure() {
    let a = Tree::new();
    let dst = Tree::new();
    let shelf = Shelf::Sound {
        kind: SoundKind::Death,
    };
    let style = NewStyle {
        name: "d".into(),
        kind: SoundKind::Death,
        weapon: None,
        files: vec![wave(&a, "input.wav", 9)],
    };
    make(&a.0, roots(&a), &style).unwrap();
    assert_eq!(folder(roots(&a), shelf, "d"), Some(a.path("audio/death")));
    let z = a.path("a.zip");
    export(roots(&a), shelf, "d", &z).unwrap();
    let r = import(&dst.0, std::slice::from_ref(&z));
    assert_eq!(r.styles[0].name, "d");
    assert_eq!(
        fs::read(dst.path("audio/death/d.wav")).unwrap(),
        fs::read(a.path("input.wav")).unwrap()
    );
    let old = fs::read(&z).unwrap();
    fs::File::create(a.path("audio/death/d.wav"))
        .unwrap()
        .set_len(101 * 1024 * 1024)
        .unwrap();
    assert!(matches!(
        export(roots(&a), shelf, "d", &z),
        Err(StyleError::TooLarge)
    ));
    assert_eq!(fs::read(&z).unwrap(), old);
}
