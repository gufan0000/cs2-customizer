//! 手动运行。只提交全零 PCM，不打开游戏会话。
use audio::{Audio, Clip, Group, Play, Repeat};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::FILETIME, System::Threading::*};

fn ticks(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}
fn cpu() -> (u64, u64, u64) {
    unsafe {
        let (mut i, mut k, mut u, mut c, mut e) = Default::default();
        GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).unwrap();
        let total = ticks(k) + ticks(u);
        GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).unwrap();
        (total, ticks(i), ticks(k) + ticks(u))
    }
}
fn main() {
    let a = Audio::start();
    let p = Play {
        clip: Clip::silence(48000, 480),
        group: Group::Preview,
        gain: 1.,
        delay_ms: 0,
        repeat: Repeat::default(),
        fade_in_ms: 0,
        priority: 0,
    };
    let wait = |condition: &dyn Fn(&audio::AudioStatus) -> bool| {
        let t = Instant::now();
        loop {
            let s = a.status();
            if condition(&s) {
                return s;
            }
            assert!(t.elapsed() < Duration::from_secs(15), "{s:?}");
            sleep(Duration::from_millis(1));
        }
    };
    let submit = || {
        let n = a.status().submissions;
        a.play(p.clone());
        wait(&|s| s.submissions > n).latency_ms.unwrap()
    };
    println!("{:?}", wait(&|s| s.device.is_some()));
    println!("initial_ms={}", submit());
    sleep(Duration::from_millis(10200));
    wait(&|s| !s.running);
    let base = cpu();
    let start = Instant::now();
    sleep(Duration::from_secs(10));
    let after = cpu();
    println!(
        "idle_wall={:?} process_ms={} idle_one_core_pct={:.4} idle_system_pct={:.4}",
        start.elapsed(),
        (after.2 - base.2) as f64 / 10000.,
        (after.2 - base.2) as f64 * 1e-5 / start.elapsed().as_secs_f64(),
        100. * (after.2 - base.2) as f64 / (after.0 - base.0) as f64
    );
    assert!(!a.status().running);
    println!("restart_ms={}", submit());
    let base = cpu();
    let mut times = Vec::new();
    for i in 0..200 {
        sleep(Duration::from_millis(20 + (i * 17) % 31));
        times.push(submit())
    }
    let after = cpu();
    times.sort_by(f64::total_cmp);
    println!(
        "n=200 median={} p95={} max={} system_busy_pct={:.2} {:?}",
        times[99],
        times[189],
        times[199],
        100. - 100. * (after.1 - base.1) as f64 / (after.0 - base.0) as f64,
        a.status()
    );
}
