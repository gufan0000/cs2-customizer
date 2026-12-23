use super::*;
use audio::Source;
use mix::Ring;
use model::BoardMode;

/// 真的出声那边拿不到锁就让出一小块；测试里要等到锁，不然忙的时候会碰上
struct Ear(Bus);
impl Ear {
    fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) -> bool {
        out.fill(0.);
        self.0.lock().unwrap().fill(out, channels, rate)
    }
}

struct Fake(bool, SyncSender<Bus>);
impl Backend for Fake {
    fn probe(&mut self, _: Option<&str>, bus: &Bus) -> Result<Option<Option<String>>, Why> {
        let _ = self.1.try_send(bus.clone());
        Ok(self.0.then(|| Some("default".into())))
    }
    fn ready(&self) -> bool {
        true
    }
    fn wake(&self) {}
    fn monitor(&mut self, local: &Bus, voice: Voice) -> bool {
        local.lock().unwrap().play(voice);
        let _ = self.1.try_send(local.clone());
        true
    }
    fn close(&mut self, _: &Bus) {}
}

fn enabled() -> Soundboard {
    Soundboard {
        on: true,
        ..Default::default()
    }
}
fn setup(cable: bool, fail: bool) -> (Board, Receiver<bool>, Ear) {
    let (tx, rx) = mpsc::sync_channel(16);
    let (send, recv) = mpsc::sync_channel(1);
    let b = Board::spawn(
        Fake(cable, send),
        move |down| {
            tx.send(down).unwrap();
            if fail {
                Err(io::Error::other("test"))
            } else {
                Ok(())
            }
        },
        |_| {},
    )
    .unwrap();
    b.configure(&enabled());
    (b, rx, Ear(recv.recv().unwrap()))
}
fn press(b: &Board, rx: &Receiver<bool>) {
    b.forward(Clip::silence(1000, 10), 1.);
    assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap());
}

#[test]
fn stop_change_disable_drop_and_bad_slot_release_once() {
    let (b, keys, _) = setup(true, false);
    b.stop();
    press(&b, &keys);
    b.stop();
    b.stop();
    assert!(!keys.recv().unwrap());
    press(&b, &keys);
    let mut s = enabled();
    s.ptt_key = "k".into();
    b.configure(&s);
    assert!(!keys.try_recv().unwrap());
    press(&b, &keys);
    b.configure(&Soundboard::default());
    assert!(!keys.try_recv().unwrap());
    b.configure(&s);
    press(&b, &keys);
    b.play(99);
    assert!(!keys.recv_timeout(Duration::from_secs(2)).unwrap());
    press(&b, &keys);
    drop(b);
    assert_eq!(keys.into_iter().collect::<Vec<_>>(), [false]);
}

#[test]
fn no_cable_or_failed_press_never_sends_up() {
    let (b, keys, _) = setup(false, false);
    b.forward(Clip::silence(1000, 10), 1.);
    b.stop();
    assert!(!b.status().cable);
    assert!(keys.try_recv().is_err());
    let (b, keys, _) = setup(true, true);
    press(&b, &keys);
    b.configure(&enabled());
    assert!(b.status().talking);
    drop(b);
    assert!(keys.try_recv().is_err());
}

#[test]
fn render_completion_and_overlap() {
    let (b, keys, mut out) = setup(true, false);
    let s = Soundboard {
        ptt_release_ms: 0,
        ..enabled()
    };
    b.configure(&s);
    press(&b, &keys);
    b.forward(Clip::silence(1000, 20), 1.);
    b.configure(&s);
    assert!(out.fill(&mut [0.; 10], 1, 1000));
    assert!(keys.try_recv().is_err());
    assert!(!out.fill(&mut [0.; 10], 1, 1000));
    assert!(!keys.recv_timeout(Duration::from_secs(2)).unwrap());
}

#[test]
fn panic_after_press_still_releases() {
    let (tx, rx) = mpsc::sync_channel(4);
    let (send, _) = mpsc::sync_channel(1);
    let b = Board::spawn(
        Fake(true, send),
        move |down| {
            tx.send(down).unwrap();
            Ok(())
        },
        |r| {
            if matches!(r,Report::Status(s) if s.talking) {
                panic!("test")
            }
        },
    )
    .unwrap();
    b.configure(&enabled());
    press(&b, &rx);
    assert!(!rx.recv_timeout(Duration::from_secs(2)).unwrap());
    drop(b);
}

#[test]
fn slots_restart_replace_resample_and_limit() {
    let mut out = Ear(Bus::default());
    let clip = Clip::from_pcm(100, vec![[0.; 2], [0.4; 2], [0.8; 2]]);
    for _ in 0..2 {
        out.0
            .lock()
            .unwrap()
            .play(Voice::new(clip.clone(), 1., false));
        let mut samples = [0.; 3];
        assert!(out.fill(&mut samples, 1, 200));
        assert_eq!(samples, [0., 0.2, 0.4]);
    }
    let loud = Clip::from_pcm(100, vec![[0.4; 2]; 6001]);
    out.0
        .lock()
        .unwrap()
        .play(Voice::new(loud.clone(), 9., false));
    let mut sample = [0.];
    out.fill(&mut sample, 1, 100);
    assert!(sample[0] > 0.8 && sample[0] < 1.);
    out.0.lock().unwrap().play(Voice::new(loud, 1.5, true));
    assert!(out.fill(&mut sample, 1, 100));
    assert!(sample[0] > 0.8 && sample[0] < 1.);
    assert!(!out.fill(&mut [0.; 5999], 1, 100));
    let bus = out.0.clone();
    let mut out = mix::Output(bus.clone());
    let guard = bus.lock().unwrap();
    assert!(out.fill(&mut sample, 1, 100));
    assert_eq!(sample, [0.]);
    drop(guard);
}

#[test]
fn mic_fades_and_stays_private_during_tail() {
    for mode in [BoardMode::Auto, BoardMode::Replace, BoardMode::Mix] {
        let ring = Ring::new(1000);
        ring.push(std::iter::repeat_n(0.5, 40));
        let mut out = Ear(Bus::default());
        out.0.lock().unwrap().set_mic(Some(ring));
        let mut samples = [0.; 10];
        out.fill(&mut samples, 1, 1000);
        assert_eq!(samples[9], 0.5);
        {
            let mut bus = out.0.lock().unwrap();
            bus.mode = mode;
            bus.held = true;
            bus.play(Voice::new(Clip::silence(1000, 10), 1., false));
        }
        out.fill(&mut samples, 1, 1000);
        assert_eq!(samples[9], if mode == BoardMode::Mix { 0.5 } else { 0. });
        out.fill(&mut samples, 1, 1000);
        assert_eq!(samples[9], 0.);
    }
}

#[test]
fn independent_clocks_stay_bounded() {
    for adjust in [-1, 1] {
        let ring = Ring::new(44100);
        let mut out = Ear(Bus::default());
        out.0.lock().unwrap().set_mic(Some(ring.clone()));
        for block in 0..3000 {
            let n = 441 + if block % 4 == 0 { adjust } else { 0 };
            ring.push(std::iter::repeat_n(0.25, n as usize));
            let mut samples = [0.; 480];
            out.fill(&mut samples, 1, 48000);
            if block > 3 {
                assert!(samples.iter().all(|x| *x == 0.25));
            }
        }
    }
}

#[test]
fn slot_gain_and_cancelled_decode() {
    let (send, recv) = mpsc::sync_channel(2);
    let board = Board::spawn(Fake(true, send), |_| Ok(()), |_| {}).unwrap();
    let s = Soundboard {
        volume: 0.25,
        slots: vec![model::BoardSlot {
            volume: 0.5,
            ..Default::default()
        }],
        ..enabled()
    };
    board.configure(&s);
    let mut cable = Ear(recv.recv().unwrap());
    let done = || Command::Loaded(1, 0, Ok(Clip::from_pcm(100, vec![[0.4; 2]; 5])));
    board.tx.send(done()).unwrap();
    let mut local = Ear(recv.recv_timeout(Duration::from_secs(2)).unwrap());
    let mut buf = [0.; 2];
    cable.fill(&mut buf, 2, 100);
    assert_eq!(buf, [0.05; 2]);
    local.fill(&mut buf, 2, 100);
    assert_eq!(buf, [0.2; 2]);
    board.stop();
    board.tx.send(done()).unwrap();
    board.configure(&s);
    assert!(!board.status().talking);
}

#[test]
fn stalled_output_releases_even_when_ready() {
    let (b, keys, _) = setup(true, false);
    press(&b, &keys);
    assert!(!keys.recv_timeout(Duration::from_secs(2)).unwrap());
}

#[test]
fn two_gains_multiply_before_limiting() {
    let mut out = Ear(Bus::default());
    let clip = Clip::from_pcm(100, vec![[0.1; 2], [1.; 2]]);
    out.0
        .lock()
        .unwrap()
        .play(Voice::new(clip, gain(2.) * gain(2.), false));
    let mut buf = [0.; 2];
    out.fill(&mut buf, 1, 100);
    assert_eq!(buf[0], 0.4);
    assert!((0.8..=1.).contains(&buf[1]));
}
