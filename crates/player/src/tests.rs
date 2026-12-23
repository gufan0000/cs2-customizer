use super::*;
use audio::Source as _;
use model::{OnDeath, OnRevive, PlayOrder, Playlist, Song};
use std::time::Duration;

fn music(order: PlayOrder) -> Music {
    Music {
        on: true,
        order,
        current: Some("missing".into()),
        playlists: vec![
            Playlist::default(),
            Playlist {
                name: "list".into(),
                songs: ["a", "b", "c"]
                    .into_iter()
                    .map(|v| Song {
                        path: format!("HTTPS://{v}"),
                        title: v.into(),
                        ..Default::default()
                    })
                    .collect(),
            },
        ],
        ..Default::default()
    }
}
fn state(order: PlayOrder) -> State {
    let mut s = State::default();
    s.configure(music(order));
    s
}
const PLAY: MusicAct = MusicAct::Play { index: None };

#[test]
fn link_and_manual_override() {
    let mut s = state(PlayOrder::Sequence);
    s.music.death_volume = Some(0.8);
    s.music.revive_volume = 0.4;
    s.life(Life::Dead);
    assert!(s.playing);
    assert_eq!(s.volume(), 0.8);
    s.life(Life::Alive);
    assert_eq!(s.volume(), 0.4);
    s.life(Life::Away);
    assert!(!s.playing);
    assert_eq!(s.volume(), 0.5);
    s.act(PLAY);
    s.music.on_death = OnDeath::Pause;
    s.life(Life::Dead);
    assert!(!s.playing);
    s.life(Life::Away);
    assert!(s.playing);
    s.life(Life::Dead);
    s.act(MusicAct::Pause);
    s.life(Life::Away);
    assert!(!s.playing);
    s.music.on_death = OnDeath::Lower;
    s.music.death_volume = None;
    s.life(Life::Dead);
    assert_eq!(s.volume(), 0.25);
    let mut m = s.music.clone();
    m.on = false;
    s.configure(m);
    assert!(!s.playing);
    assert_eq!(s.volume(), 0.5);
    s.life(Life::Dead);
    assert!(!s.playing);
    s.act(PLAY);
    assert!(s.playing);
}

#[test]
fn revive_pause_reversible_and_keep() {
    let mut s = state(PlayOrder::Sequence);
    s.music.on_revive = OnRevive::Pause;
    s.life(Life::Dead);
    s.life(Life::Alive);
    assert!(!s.playing);
    s.life(Life::Dead);
    assert!(s.playing);
    s.music.on_revive = OnRevive::Keep;
    s.life(Life::Alive);
    assert!(s.playing);
    s.act(MusicAct::Next);
    s.life(Life::Away);
    assert!(s.playing);
    assert_eq!(s.index, Some(1));
}
#[test]
fn reorder_then_remove() {
    let mut s = state(PlayOrder::Sequence);
    s.act(PLAY);
    s.act(MusicAct::Seek { ms: 400 });
    let r = s.revision;
    let mut m = s.music.clone();
    m.playlists[1].songs.swap(0, 1);
    s.configure(m.clone());
    assert_eq!((s.index, s.revision, s.ms), (Some(1), r, 400));
    m.playlists[1].songs.remove(1);
    s.configure(m);
    assert_eq!(s.song().unwrap().title, "c");
    assert_eq!(s.ms, 0);
    assert!(s.playing);
    s.end(false);
    assert!(!s.playing);
}
#[test]
fn shuffle_rounds_and_failure_bound() {
    let mut s = state(PlayOrder::Shuffle);
    s.act(PLAY);
    s.act(MusicAct::Play { index: Some(2) });
    let mut previous = None;
    for _ in 0..50 {
        let mut round = vec![];
        for _ in 0..3 {
            assert_ne!(previous, s.index);
            previous = s.index;
            round.push(s.index.unwrap());
            s.end(false);
        }
        round.sort();
        assert_eq!(round, [0, 1, 2]);
    }
    for order in [
        PlayOrder::Shuffle,
        PlayOrder::RepeatAll,
        PlayOrder::RepeatOne,
        PlayOrder::Sequence,
    ] {
        let mut s = state(order);
        s.act(PLAY);
        let mut seen = vec![];
        for _ in 0..3 {
            let i = s.index.unwrap();
            assert!(!seen.contains(&i));
            seen.push(i);
            s.end(true);
        }
        assert!(!s.playing);
    }
}
#[test]
fn repeat_and_manual_skip() {
    let mut s = state(PlayOrder::RepeatOne);
    s.act(PLAY);
    s.end(false);
    assert_eq!(s.index, Some(0));
    s.act(MusicAct::Prev);
    assert_eq!(s.index, Some(2));
    s.music.order = PlayOrder::RepeatAll;
    s.end(false);
    assert_eq!(s.index, Some(0));
}

#[test]
fn reverse_ramp_resample_and_no_wait() {
    let shared = Shared::default();
    let mut src = Source(shared.clone(), thread::current());
    let mut sound = Sound::new(8000);
    sound.pcm.extend([[1., 1.]; 4000]);
    sound.ready = true;
    sound.ramp(true, 1., 100);
    shared.lock().unwrap().replace(sound);
    let mut out = [0.; 800];
    src.fill(&mut out, 1, 16000);
    assert!((out[799] - 0.5).abs() < 0.001);
    let mut bus = shared.lock().unwrap();
    assert_eq!(bus.sound.pcm.len(), 3600);
    bus.sound.ramp(false, 0., 100);
    assert!(src.fill(&mut out, 1, 16000));
    assert_eq!(out, [0.; 800]);
    drop(bus);
    src.fill(&mut out, 1, 16000);
    assert!((out[799] - 0.25).abs() < 0.001);
    shared.lock().unwrap().sound.ramp(true, 1., 100);
    src.fill(&mut out, 1, 16000);
    assert!((out[0] - 0.25).abs() < 0.001);
    assert!(out[799] > 0.6);
}

fn wav() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(32036u32.to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    for n in [16u32, 65537, 8000, 16000, 1048578] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend(b"data");
    bytes.extend(32000u32.to_le_bytes());
    for i in 0..16000i16 {
        bytes.extend(i.to_le_bytes());
    }
    bytes
}
fn receive<T>(rx: &Receiver<T>) -> T {
    rx.recv_timeout(Duration::from_secs(3)).unwrap()
}
#[test]
fn scan_seek_pause_restart_and_eof() {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let nested = dir.join("nested");
    fs::create_dir(&nested).unwrap();
    let file = nested.join("sample.wav");
    fs::write(&file, wav()).unwrap();
    fs::write(dir.join("broken.mp3"), [0; 64]).unwrap();
    let found = songs(std::slice::from_ref(&dir));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].seconds, 2);
    assert_eq!(found[0].title, "sample");
    let t = Track::open(&file, 713).unwrap();
    assert_eq!(t.frames[0][0], 5704. / 32768.);
    drop(t);
    let mut m = music(PlayOrder::Sequence);
    m.playlists[1].songs = found;
    let (tx, rx) = mpsc::channel();
    let (kick, woken) = mpsc::channel();
    let mut src = None;
    let p = Player::with_output(
        &dir,
        move |r| tx.send(r).unwrap(),
        |s| {
            src = Some(s);
            Ok(move || kick.send(()).unwrap())
        },
    )
    .unwrap();
    let mut src = src.unwrap();
    p.configure(&m);
    p.act(PLAY);
    assert!(matches!(receive(&rx),Report::Now(Some(n)) if n.playing && n.total_ms==2000));
    receive(&woken);
    p.act(MusicAct::Seek { ms: 713 });
    assert!(matches!(receive(&rx),Report::Now(Some(n)) if n.at_ms==713));
    receive(&woken);
    let mut out = [0.; 800];
    for _ in 0..100 {
        src.fill(&mut out, 1, 8000);
        if p.now().unwrap().at_ms > 713 {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(p.now().unwrap().at_ms, 813);
    p.act(MusicAct::Pause);
    assert!(matches!(receive(&rx),Report::Now(Some(n)) if !n.playing));
    // 机器忙时数据可能还没跟上，等渐弱真的走完
    for _ in 0..500 {
        src.fill(&mut out, 1, 8000);
        if p.now().unwrap().at_ms >= 822 {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    let at = p.now().unwrap().at_ms;
    assert!((822..=824).contains(&at));
    let saved = dir.join("music-state.json");
    for _ in 0..200 {
        if saved.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(saved.exists());
    drop(p);
    drop(src);
    let (tx, rx) = mpsc::channel();
    let mut src = None;
    let (kick, woken) = mpsc::channel();
    let p = Player::with_output(
        &dir,
        move |r| tx.send(r).unwrap(),
        |s| {
            src = Some(s);
            Ok(move || kick.send(()).unwrap())
        },
    )
    .unwrap();
    p.configure(&m);
    p.act(PLAY);
    for playing in [false, true] {
        assert!(matches!(receive(&rx),Report::Now(Some(n)) if n.playing==playing && n.at_ms==at));
    }
    receive(&woken);
    let mut src = src.unwrap();
    for _ in 0..200 {
        src.fill(&mut out, 1, 8000);
        thread::sleep(Duration::from_millis(2));
        if p.now().is_none() {
            break;
        }
    }
    assert!(matches!(receive(&rx), Report::Now(None)));
    p.configure(&music(PlayOrder::RepeatOne));
    p.act(PLAY);
    for _ in 0..3 {
        assert!(matches!(receive(&rx), Report::Failed { why: Why::Url, .. }));
    }
    assert!(matches!(receive(&rx), Report::Now(None)));
    drop(p);
    assert!(rx.try_recv().is_err());
    fs::remove_dir_all(dir).unwrap();
}
