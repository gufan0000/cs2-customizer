//! 只测会出错的逻辑：什么时候亮、什么时候收、备哪几张图。画得好不好看靠 examples/shots 出图人眼看。
use crate::{fx::Fx, icon::Icon, stage::Scene, window::Wake, Look, Show};
use model::KillIcon;
use std::{fs, path::PathBuf, sync::mpsc::channel};

const DT: f32 = 1.0 / 60.0;
const WIDE: f32 = 16.0 / 9.0;

struct Dir(PathBuf);
impl Dir {
    /// 只有名字没有内容：挑哪一档只看文件在不在
    fn new(tag: &str, names: &[&str]) -> Self {
        let d = std::env::temp_dir().join(format!("fanpai-overlay-{tag}-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        for n in names {
            fs::write(d.join(format!("{n}.png")), b"").unwrap();
            fs::write(d.join(format!("{n}.json")), b"").unwrap();
        }
        Self(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn icon(d: &Dir) -> Icon {
    let mut i = Icon::new(KillIcon {
        on: true,
        style: Some("x".into()),
        ..Default::default()
    });
    i.aim(Some(&d.0));
    i
}
fn names(i: &mut Icon) -> Vec<String> {
    i.todo().into_iter().map(|v| v.1).collect()
}

#[test]
fn icons_keep_only_what_comes_next() {
    let d = Dir::new("next", &["1", "1hs", "2", "3", "3hs"]);
    let mut i = icon(&d);
    assert_eq!(names(&mut i), ["1", "1hs"]);
    assert!(names(&mut i).is_empty(), "已经在解码的不重复要");
    i.expect(2);
    assert_eq!(names(&mut i), ["2"], "这一档没有爆头图，用普通的");
    i.expect(6);
    assert_eq!(names(&mut i), ["3", "3hs"], "没有的档用它有的最高一档");
}

#[test]
fn icon_waits_for_picture_and_missing_style_shows_nothing() {
    let d = Dir::new("late", &["1"]);
    let mut i = icon(&d);
    i.kill(1, false);
    assert!(i.playing(), "图没解码完也记着这次击杀");
    let empty = Dir::new("empty", &[]);
    let mut i = icon(&empty);
    i.kill(1, true);
    assert!(!i.playing());
}

#[test]
fn built_in_icon_plays_without_any_files() {
    for fade in [true, false] {
        let mut i = Icon::new(KillIcon {
            on: true,
            fade,
            ..Default::default()
        });
        i.kill(3, true);
        let r = i.rect(1920, 1080).unwrap();
        assert_eq!(r[0] + r[2] / 2.0, 960.0);
        let mut secs = 0.0;
        while i.playing() {
            i.step(DT);
            secs += DT;
            assert!(secs < 3.0, "停不下来");
        }
    }
}
#[test]
fn brief_flash_clears_faster() {
    let secs = |held: usize| {
        let mut f = flash(false, true);
        f.flashed(true);
        (0..held).for_each(|_| f.step(DT, WIDE));
        f.flashed(false);
        let mut n = 0;
        while f.veiled() {
            f.step(DT, WIDE);
            n += 1;
        }
        n
    };
    assert!(secs(1) * 3 < secs(80), "擦到一下很快就退干净");
}

fn flash(fade_in: bool, fade_out: bool) -> Fx {
    let l = model::Flash {
        on: true,
        fade_in,
        fade_out,
        opacity: 0.6,
        fade_ms: 1000,
        ..Default::default()
    };
    Fx::new(Default::default(), l)
}
#[test]
fn flash_fades_out_and_clears_at_once() {
    let mut f = flash(false, true);
    f.flashed(true);
    (0..80).for_each(|_| f.step(DT, WIDE));
    assert!((f.uniforms(100, 50).flash - 0.6).abs() < 1e-4);
    f.flashed(false);
    for _ in 0..30 {
        f.step(DT, WIDE);
    }
    let half = f.uniforms(100, 50).flash;
    assert!((half - 0.3).abs() < 0.02, "{half}");
    for _ in 0..40 {
        f.step(DT, WIDE);
    }
    assert!(!f.wide(), "淡完就不再画");

    f.flashed(true);
    f.step(DT, WIDE);
    f.clear_flash();
    assert!(!f.wide());

    let mut f = flash(false, false);
    f.flashed(true);
    f.step(DT, WIDE);
    f.flashed(false);
    f.step(DT, WIDE);
    assert!(!f.wide(), "不淡出就立刻没");

    // 只要图片、不要底色
    let mut f = flash(false, false);
    f.flash.opacity = 0.0;
    f.flash.image_opacity = 0.5;
    f.flashed(true);
    f.step(DT, WIDE);
    assert_eq!((f.uniforms(100, 50).flash, f.picture()), (0.0, 0.5));
}

#[test]
fn kill_effect_ends_and_five_kill_bursts_twice() {
    let mut l = Look::default();
    l.effects.on = true;
    let run = |n| {
        let mut f = Fx::new(l.effects.clone(), l.flash.clone());
        f.kill(n, false, WIDE);
        let mut most = 0;
        let mut secs = 0.0;
        while f.wide() {
            f.step(DT, WIDE);
            secs += DT;
            most = most.max(f.dots(1080).len());
            assert!(secs < 6.0, "停不下来");
        }
        (most, secs)
    };
    let (one, _) = run(1);
    let (five, _) = run(5);
    assert!(five > one);
}

fn scene(l: Look) -> Scene {
    let mut s = Scene::new(channel().0, Wake::new().unwrap());
    s.apply(Show::Look(Box::new(l)), WIDE);
    s
}
fn kill(streak: u32) -> Show {
    Show::Kill {
        streak,
        headshot: false,
        preview: false,
    }
}
#[test]
fn only_what_is_on_plays() {
    let mut s = scene(Look::default());
    s.apply(kill(3), WIDE);
    s.apply(Show::Flash { on: true }, WIDE);
    assert!(!s.busy(true), "全关着什么都不画");

    let mut l = Look::default();
    l.crosshair.on = true;
    let mut s = scene(l);
    assert!(!s.busy(true), "不动的准心不用一直画");
    s.apply(kill(1), WIDE);
    assert!(s.busy(true) && !s.busy(false), "准心动画只在游戏里算数");
    for _ in 0..60 {
        s.step(DT, WIDE);
    }
    assert!(!s.busy(true));
}
#[test]
fn trying_flash_stops_by_itself() {
    let mut l = Look::default();
    l.flash.on = true;
    l.flash.fade_out = false;
    let mut s = scene(l);
    s.apply(Show::FlashPreview { ms: 500 }, WIDE);
    s.step(DT, WIDE);
    assert!(s.playing());
    for _ in 0..40 {
        s.step(DT, WIDE);
    }
    assert!(!s.playing());

    s.apply(Show::Flash { on: true }, WIDE);
    s.step(DT, WIDE);
    let off = Look::default();
    s.apply(Show::Look(Box::new(off)), WIDE);
    assert!(!s.playing(), "关掉闪光时立刻收掉");
}
