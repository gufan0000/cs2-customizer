//! 在指定的一块屏幕上开真窗口，边放边量占用。只该指到虚拟屏上。
//! `cargo run -p overlay --example live -- 左 上 右 下 [图标目录] [闪光图片]`
use model::KillIcon;
use overlay::{Look, Overlay, Show};
use std::{thread::sleep, time::Duration};
use windows::Win32::{
    Foundation::FILETIME,
    System::{ProcessStatus::*, Threading::*},
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

fn cpu() -> f64 {
    let mut t = [FILETIME::default(); 4];
    let [a, b, k, u] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u).unwrap() };
    let v = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) as f64;
    (v(t[2]) + v(t[3])) / 1e7
}
fn memory() -> f64 {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of_val(&m) as u32;
    unsafe {
        GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), size).unwrap();
    }
    m.PrivateUsage as f64 / 1048576.0
}
/// 过 `secs` 秒，报这段时间占了一个核的百分之几
fn watch(name: &str, secs: u64) {
    let c = cpu();
    sleep(Duration::from_secs(secs));
    println!(
        "{name}：处理器 {:.2}%（单核），内存 {:.1} MB",
        (cpu() - c) / secs as f64 * 100.0,
        memory()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let at: Vec<i32> = args.iter().take(4).map(|v| v.parse().unwrap()).collect();
    let o = Overlay::start_in(Some([at[0], at[1], at[2], at[3]])).unwrap();
    watch("什么都没开", 2);

    let mut l = Look::default();
    l.crosshair.on = true;
    o.show(Show::Look(Box::new(l.clone())));
    sleep(Duration::from_millis(500));
    watch("只有准心", 4);

    l.effects.on = true;
    l.icon = KillIcon {
        on: true,
        ..Default::default()
    };
    l.icon_dir = args.get(4).map(Into::into);
    l.flash.on = true;
    l.flash_images = args.get(5).map(Into::into).into_iter().collect();
    l.flash.image = l.flash_images.first().map(|_| String::new());
    o.show(Show::Look(Box::new(l)));
    sleep(Duration::from_millis(1500));
    watch("全开，没人击杀", 3);

    let c = cpu();
    for streak in 1..=5 {
        o.show(Show::Kill {
            streak,
            headshot: false,
            preview: false,
        });
        sleep(Duration::from_millis(1000));
    }
    println!(
        "连着五杀 5 秒：处理器 {:.2}%，内存 {:.1} MB",
        (cpu() - c) / 5.0 * 100.0,
        memory()
    );
    let c = cpu();
    o.show(Show::Flash { on: true });
    sleep(Duration::from_secs(2));
    o.show(Show::Flash { on: false });
    sleep(Duration::from_secs(2));
    println!("被闪 4 秒：处理器 {:.2}%", (cpu() - c) / 4.0 * 100.0);
    watch("放完以后", 3);
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    println!("没抢前台：{}", pid != std::process::id());
}
