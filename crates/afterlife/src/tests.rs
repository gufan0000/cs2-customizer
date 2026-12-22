use super::*;
use model::Life::*;
use windows::Win32::Foundation::RECT;

fn life(l: Life) -> Event {
    Event::Life(l, "Casual".into())
}
fn configured() -> State {
    let mut s = State::default();
    s.step(
        Event::Configure(Settings {
            on: true,
            ..Default::default()
        }),
        0,
    );
    s
}
fn death(s: &mut State, t: u64) {
    s.step(life(Alive), t);
    s.step(life(Dead), t);
}
fn open(s: &mut State, t: u64) {
    death(s, t);
    assert_eq!(s.step(Event::Timer, t + 800), Action::Show);
    assert_eq!(s.step(Event::ShowResult(Ok(true)), t + 800), Action::Opened);
}

#[test]
fn baseline_and_mode_are_not_death_edges() {
    let mut s = configured();
    s.step(life(Dead), 0);
    assert_eq!(s.deadline(), None);
    for mode in ["", "competitive"] {
        s.step(life(Alive), 1);
        s.step(Event::Life(Dead, mode.into()), 2);
        s.step(life(Dead), 3);
        assert_eq!(s.deadline(), None);
    }
    s.step(Event::Configure(Settings::default()), 4);
    death(&mut s, 5);
    s.step(Event::Configure(configured().s), 6);
    s.step(life(Dead), 7);
    assert_eq!(s.deadline(), None);
    s.s.modes.clear();
    death(&mut s, 8);
    assert_eq!(s.deadline(), None);
}

#[test]
fn respawn_cancels_timer_and_pending_launch() {
    let mut s = configured();
    death(&mut s, 0);
    assert_eq!(s.step(Event::Timer, 799), Action::None);
    s.step(life(Alive), 799);
    assert_eq!(s.deadline(), None);
    death(&mut s, 800);
    assert_eq!(s.step(Event::Timer, 1600), Action::Show);
    s.step(Event::ShowResult(Ok(false)), 1600);
    assert_eq!(s.deadline(), Some(1700));
    assert_eq!(s.step(life(Alive), 1650), Action::Close);
    assert_eq!(s.step(Event::ShowResult(Ok(true)), 1700), Action::None);
    assert_eq!(s.deadline(), None);
}

#[test]
fn only_successful_opens_count_and_new_match_resets() {
    let mut s = configured();
    s.s.max_per_match = 1;
    death(&mut s, 0);
    s.step(life(Alive), 500);
    open(&mut s, 1000);
    assert_eq!(s.step(life(Away), 2000), Action::Hide(false));
    death(&mut s, 9000);
    assert_eq!(s.deadline(), Some(182000));
    s.step(Event::Match, 10000);
    open(&mut s, 11000);
    assert_eq!(s.step(Event::Match, 12000), Action::Hide(false));
}

#[test]
fn stay_starts_at_show_and_hidden_cache_survives_cancel() {
    let mut s = configured();
    s.s.max_stay_ms = 1000;
    open(&mut s, 0);
    assert_eq!(s.deadline(), Some(1800));
    assert_eq!(s.step(Event::Timer, 1800), Action::Hide(false));
    death(&mut s, 2000);
    assert_eq!(s.deadline(), Some(181800));
    death(&mut s, 6000);
    assert_eq!(s.deadline(), Some(6800));
    assert_eq!(s.step(life(Alive), 6700), Action::None);
    assert_eq!(s.step(Event::Timer, 181800), Action::Close);
    assert_eq!(s.deadline(), None);
}

#[test]
fn preview_bypasses_limits_but_disable_closes() {
    let mut s = configured();
    s.s.modes.clear();
    s.s.max_stay_ms = 1;
    s.step(Event::Preview(true), 0);
    assert_eq!(s.step(Event::Timer, 0), Action::Show);
    s.step(Event::ShowResult(Ok(true)), 100);
    assert_eq!(s.step(Event::Timer, 1600), Action::Feed);
    assert_eq!(s.deadline(), Some(9100));
    assert_eq!(s.step(Event::Timer, 9100), Action::Feed);
    assert_eq!(s.deadline(), None);
    assert_eq!(
        s.step(Event::Configure(Settings::default()), 9200),
        Action::Hide(true)
    );
    assert_eq!(s.deadline(), None);
}

#[test]
fn launch_timeout_and_failure_limit() {
    let mut s = configured();
    for i in 0..3 {
        let t = i * 30000;
        death(&mut s, t);
        assert_eq!(s.step(Event::Timer, t + 800), Action::Show);
        s.step(Event::ShowResult(Ok(false)), t + 900);
        assert_eq!(s.step(Event::Timer, t + 25800), Action::Fail(Why::Timeout));
    }
    death(&mut s, 100000);
    assert_eq!(s.deadline(), None);
    s.step(
        Event::Configure(Settings {
            platform: "kuaishou".into(),
            on: true,
            ..Default::default()
        }),
        100001,
    );
    open(&mut s, 100002);
}

#[test]
fn foreign_and_recycled_windows_are_rejected() {
    let member = |id| matches!(id, 42 | 43);
    let class = "Chrome_WidgetWin_1";
    assert!(window::accepts(class, 43, member));
    assert!(!window::accepts(class, 50, member));
    assert!(!window::accepts(class, 0, |_| true));
    assert!(!window::accepts("SDL_app", 42, member));
    assert!(!window::accepts(class, 43, |_| false));
}

#[test]
fn negative_monitor_and_side() {
    assert_eq!(window::title_height(96), 32);
    assert_eq!(window::title_height(120), 40);
    assert_eq!(window::title_height(144), 48);
    let mut s = Settings::default();
    let area = RECT {
        left: -1920,
        right: 0,
        top: -300,
        bottom: 700,
    };
    assert_eq!(window::rect(area, &s), (-485, -210, 461, 820));
    s.side = model::Side::Left;
    assert_eq!(window::rect(area, &s), (-1896, -210, 461, 820));
}

#[test]
fn custom_is_one_web_argument() {
    let mut s = Settings {
        platform: "custom".into(),
        mobile: false,
        ..Default::default()
    };
    let args = |s: &Settings| {
        browser::command(
            Path::new(r"C:\Program Files\chrome.exe"),
            Path::new(r"C:\用户 甲\browser"),
            s,
        )
    };
    for url in [
        "javascript:alert(1)",
        "file:///C:/",
        "https://",
        "http:///a",
        "https://a\" --foo",
        "https://a/ --foo",
        "http://a\0",
        "https://a\\",
        "https://x\t--flag",
    ] {
        s.url = Some(url.into());
        assert_eq!(args(&s), Err(Why::Url));
    }
    s.url = Some("https://a.invalid/?k=1&v=%20--flag".into());
    let line = String::from_utf16(&args(&s).unwrap()).unwrap();
    assert!(line.contains(r#""--app=https://a.invalid/?k=1&v=%20--flag""#));
    assert!(line.contains(r#""--user-data-dir=C:\用户 甲\browser""#));
    assert!(!line.contains("--user-agent") && !line.contains("--remote-debugging"));
}

#[test]
fn presets_and_landing_are_scoped() {
    for (platform, host) in [
        ("douyin", "www.douyin.com"),
        ("bilibili", "m.bilibili.com"),
        ("kuaishou", "www.kuaishou.com"),
        ("custom", "www.douyin.com"),
    ] {
        let s = Settings {
            platform: platform.into(),
            ..Default::default()
        };
        assert_eq!(browser::url(&s).unwrap(), format!("https://{host}/"));
    }
    assert!(feed::landing("https://www.douyin.com/jingxuan?foo"));
    assert!(!feed::landing("https://www.douyin.com/?jingxuan"));
    assert!(!feed::landing("https://example.invalid/jingxuan"));
}

#[test]
fn cancelled_previews_keep_idle_deadline() {
    let mut s = configured();
    open(&mut s, 0);
    s.step(life(Alive), 1000);
    s.step(Event::Preview(true), 2000);
    s.step(Event::Preview(true), 2001);
    s.step(Event::Preview(false), 2002);
    assert_eq!(s.deadline(), Some(181000));
    assert_eq!(s.step(Event::Timer, 181000), Action::Close);
}

#[test]
fn worker_reuses_then_closes_on_drop() {
    struct Fake(Vec<&'static str>, mpsc::Sender<Vec<&'static str>>);
    impl Backend for Fake {
        fn show(&mut self, _: &Settings, _: bool) -> Result<bool, Why> {
            self.0.push("show");
            Ok(true)
        }
        fn hide(&mut self) -> Result<(), Why> {
            self.0.push("hide");
            Ok(())
        }
        fn close(&mut self) {
            self.0.push("close");
        }
        fn feed(&mut self) {
            panic!()
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = self.1.send(std::mem::take(&mut self.0));
        }
    }
    let (tx, rx) = mpsc::sync_channel(8);
    let (out, reports) = mpsc::channel();
    let (log, calls) = mpsc::channel();
    let worker = thread::spawn(move || run(rx, Fake(Vec::new(), log), |r| out.send(r).unwrap()));
    let app = Afterlife {
        tx,
        worker: Some(worker),
    };
    app.configure(&configured().s);
    for _ in 0..2 {
        app.try_it(true);
        assert_eq!(
            reports.recv_timeout(Duration::from_secs(2)),
            Ok(Report::Opened)
        );
        app.try_it(false);
        assert_eq!(
            reports.recv_timeout(Duration::from_secs(2)),
            Ok(Report::Hidden)
        );
    }
    drop(app);
    assert_eq!(
        calls.recv().unwrap(),
        ["show", "hide", "show", "hide", "close"]
    );
}
