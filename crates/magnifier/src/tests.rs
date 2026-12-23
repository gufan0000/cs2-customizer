use super::*;
use model::{HoldOrToggle, Magnifier as Config};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[derive(Default)]
struct Fake {
    background: Cell<bool>,
    released: Cell<bool>,
    fail: Cell<bool>,
    blocked: Cell<bool>,
    log: RefCell<Vec<String>>,
    view: Cell<Transform>,
    warmed: Cell<u32>,
}
impl Backend for Rc<Fake> {
    fn current(&self) -> io::Result<Transform> {
        Ok(self.view.get())
    }
    fn set(&self, v: Transform) -> io::Result<()> {
        if self.blocked.get() {
            return Err(io::ErrorKind::Other.into());
        }
        self.view.set(v);
        self.warmed.update(|n| n + u32::from(v == WARM));
        Ok(())
    }
    fn frame(&self) -> Duration {
        Duration::from_millis(8)
    }
    fn screen(&mut self) -> Option<[i32; 4]> {
        (!self.background.get()).then_some([0, 0, 1920, 1080])
    }
    fn held(&self, _: &str) -> bool {
        !self.released.get()
    }
    fn write(&self, on: bool) -> io::Result<()> {
        self.log.borrow_mut().push(on.to_string());
        if self.fail.get() {
            return Err(io::ErrorKind::Other.into());
        }
        Ok(())
    }
    fn tap(&self, key: &str) -> io::Result<()> {
        assert!(!self.background.get());
        self.log.borrow_mut().push(key.into());
        Ok(())
    }
}
fn config() -> Config {
    Config {
        on: true,
        second_key: Some("f8".into()),
        weapons: vec!["ak47".into(), "deagle".into()],
        per_weapon_zoom: [("deagle".into(), 4.)].into(),
        sens_sync: true,
        ..Default::default()
    }
}
fn setup(now: Instant) -> Runtime<Rc<Fake>> {
    let backend = Rc::new(Fake::default());
    backend.view.set((3., 100, 200));
    let mut r = Runtime::new(backend, Arc::default(), now).unwrap();
    assert_eq!(r.last, RESET);
    r.run(Event::Configure(Box::new(config())), now);
    r.run(Event::Weapon(Some("ak47".into())), now);
    r.run(Event::Alive(true), now);
    r
}
fn press(key: &str, down: bool) -> Event {
    Event::Press(input::Press {
        key: key.into(),
        down,
        at: Instant::now(),
    })
}
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
fn open(r: &mut Runtime<Rc<Fake>>, now: Instant) {
    r.run(press("mouse2", true), now);
    r.run(Event::Tick, now + ms(90));
    assert_eq!(r.last, (2., 480, 270));
}
const PAIR: [&str; 4] = ["true", "SCROLLLOCK", "false", "SCROLLLOCK"];
#[test]
fn hold_and_reverse() {
    let t = Instant::now();
    let mut r = setup(t);
    r.run(press("F8", true), t);
    r.run(press("mouse2", true), t + ms(10));
    r.run(press("F8", false), t + ms(20));
    r.run(Event::Tick, t + ms(30));
    let mid = r.last.0;
    assert!((1.5..2.).contains(&mid));
    r.run(press("mouse2", false), t + ms(30));
    assert_eq!(r.last.0, mid);
    r.run(Event::Tick, t + ms(40));
    let back = r.last.0;
    assert!(back < mid);
    r.run(press("mouse2", true), t + ms(40));
    assert_eq!(r.last.0, back);
    r.run(Event::Tick, t + ms(130));
    assert_eq!(r.last.0, 2.);
    r.run(press("mouse2", false), t + ms(131));
    assert!(r.run(Event::Tick, t + ms(221)).is_none());
    assert_eq!(r.last, RESET);
    assert_eq!(*r.backend.log.borrow(), PAIR.repeat(2));
}
#[test]
fn delayed_hold_cancels_and_waits_for_each_key() {
    let t = Instant::now();
    let mut r = setup(t);
    r.run(
        Event::Configure(Box::new(Config {
            hold_delay_ms: 150,
            ..config()
        })),
        t,
    );
    assert!(r.run(press("mouse2", true), t).is_some());
    r.run(press("f8", true), t + ms(100));
    r.run(press("mouse2", false), t + ms(149));
    assert_eq!(r.run(Event::Tick, t + ms(249)), Some(ms(1)));
    assert!(r.backend.log.borrow().is_empty());
    assert_eq!(r.last, RESET);
    r.run(Event::Tick, t + ms(250));
    r.run(Event::Tick, t + ms(340));
    assert_eq!(r.last.0, 2.);

    r.run(press("f8", false), t + ms(400));
    r.run(press("mouse2", true), t + ms(1000));
    r.run(Event::Weapon(Some("deagle".into())), t + ms(1050));
    r.run(Event::Tick, t + ms(1500));
    assert_eq!(r.last, RESET);
}
#[test]
fn toggle_double() {
    let t = Instant::now();
    let mut r = setup(t);
    r.run(
        Event::Configure(Box::new(Config {
            trigger: HoldOrToggle::Toggle,
            hold_delay_ms: 500,
            ..config()
        })),
        t,
    );
    r.backend.released.set(true);
    for i in [0, 2] {
        r.run(press("mouse2", true), t + ms(i));
        r.run(press("mouse2", false), t + ms(i + 1));
    }
    assert_eq!(*r.backend.log.borrow(), PAIR);
    r.run(press("f8", true), t + ms(8));
    r.run(press("f8", false), t + ms(9));
    r.run(Event::Tick, t + ms(100));
    assert_eq!(r.last.0, 2.);
    r.run(Event::Configure(Box::new(config())), t + ms(101));
    assert_eq!(r.last, RESET);
}
#[test]
fn gates() {
    let t = Instant::now();
    for e in [
        Event::Alive(false),
        Event::Weapon(None),
        Event::Weapon(Some("awp".into())),
        Event::Configure(Box::new(Config {
            weapons: vec![],
            ..config()
        })),
        Event::Configure(Box::default()),
        Event::Stop,
        Event::Tick,
    ] {
        let mut r = setup(t);
        open(&mut r, t);
        r.backend.released.set(true);
        r.run(e, t + ms(91));
        assert_eq!(r.last, RESET);
        assert_eq!(*r.backend.log.borrow(), PAIR);
    }
    let mut r = setup(t);
    r.run(Event::Weapon(None), t);
    r.run(press("mouse2", true), t);
    r.run(Event::Weapon(Some("deagle".into())), t);
    assert!(r.run(Event::Tick, t + ms(100)).is_none());
    r.run(press("mouse2", true), t + ms(110));
    r.run(Event::Tick, t + ms(210));
    assert_eq!(r.last.0, 4.);
}
#[test]
fn background_and_return() {
    let t = Instant::now();
    let mut r = setup(t);
    open(&mut r, t);
    r.backend.background.set(true);
    r.run(Event::Tick, t + ms(92));
    assert_eq!(r.last, RESET);
    r.run(press("mouse2", true), t + ms(93));
    assert_eq!(*r.backend.log.borrow(), ["true", "SCROLLLOCK", "false"]);
    r.backend.background.set(false);
    assert!(r.run(Event::Tick, t + ms(300)).is_none());
    assert_eq!(*r.backend.log.borrow(), PAIR);
    assert_eq!(r.last, RESET);
}
#[test]
fn failed_write_or_reset() {
    let t = Instant::now();
    let mut r = setup(t);
    r.backend.fail.set(true);
    open(&mut r, t);
    r.run(Event::Alive(false), t + ms(91));
    assert_eq!(*r.backend.log.borrow(), ["true"]);
    let mut r = setup(t);
    open(&mut r, t);
    r.backend.blocked.set(true);
    r.backend.fail.set(true);
    r.run(Event::Alive(false), t + ms(91));
    assert!(r.zoomed.load(Relaxed));
    assert_eq!(*r.backend.log.borrow(), ["true", "SCROLLLOCK", "false"]);
    r.backend.blocked.set(false);
    r.backend.fail.set(false);
    r.run(Event::Tick, t + ms(120));
    assert_eq!(r.last, RESET);
    assert_eq!(
        *r.backend.log.borrow(),
        ["true", "SCROLLLOCK", "false", "false", "SCROLLLOCK"]
    );
}
#[test]
fn shutdown() {
    for panic in [false, true] {
        let t = Instant::now();
        let mut r = setup(t);
        open(&mut r, t);
        let b = r.backend.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _guard = r;
            assert!(!panic);
        }));
        assert_eq!(result.is_err(), panic);
        assert_eq!(b.view.get(), RESET);
        assert_eq!(*b.log.borrow(), PAIR);
    }
}
#[test]
fn monitors() {
    let mut v = View {
        zoom: 2.,
        offset: [0.; 2],
    };
    assert_eq!(transform(v, [-1920, -100, 0, 980]), (2., -480, 220));
    assert_eq!(transform(v, [1920, 0, 3840, 1080]), (2., 1440, 270));
    v.offset = [-9999., 9999.];
    assert_eq!(transform(v, [-1920, 0, 0, 1080]), (2., -960, 540));
}
#[test]
fn sync_disabled_and_exit_in_background() {
    let t = Instant::now();
    let mut r = setup(t);
    r.run(
        Event::Configure(Box::new(Config {
            sens_sync: false,
            ..config()
        })),
        t,
    );
    open(&mut r, t);
    assert!(r.backend.log.borrow().is_empty());
    r.run(Event::Configure(Box::new(config())), t + ms(100));
    let b = r.backend.clone();
    b.background.set(true);
    drop(r);
    assert_eq!(b.view.get(), RESET);
    assert_eq!(*b.log.borrow(), ["true", "SCROLLLOCK", "false"]);
}
#[test]
fn legacy_zoom_and_offset() {
    let t = Instant::now();
    let mut r = setup(t);
    r.run(
        Event::Configure(Box::new(Config {
            zoom: 8.,
            offset: [10., -3.5],
            ..config()
        })),
        t,
    );
    r.run(press("mouse2", true), t);
    r.run(Event::Tick, t + ms(100));
    assert_eq!(r.last, (8., 850, 469));
}

#[test]
fn warms_up_once_when_turned_on() {
    let now = Instant::now();
    let mut r = Runtime::new(Rc::new(Fake::default()), Arc::default(), now).unwrap();
    r.run(Event::Configure(Box::default()), now);
    assert_eq!(r.backend.warmed.get(), 0);
    for _ in 0..2 {
        r.run(Event::Configure(Box::new(config())), now);
        assert_eq!(r.backend.view.get(), RESET);
    }
    assert_eq!(r.backend.warmed.get(), 1);
}
