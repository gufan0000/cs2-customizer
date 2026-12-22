//! 往一个输出设备持续送声音：音乐、开麦放音用。没声音时线程睡死，设备拔了等它回来。
use crate::output::{device, name, prepare, with_com, Event};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::*},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{Com::*, Threading::*},
    },
};

pub trait Source: Send {
    /// 填满这一块（交错排列，-1～1）。在声音线程里调用，不许等锁、不许读文件。
    /// 返回 false = 后面暂时没有声音了，等 `Stream::wake` 再来问
    fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) -> bool;
}

struct Shared {
    wake: Event,
    quit: AtomicBool,
    ready: AtomicBool,
}
pub struct Stream {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}
impl Stream {
    /// `to`：设备名字里含有这段字；空 = 跟着系统默认设备走。`buffer_ms` 越大越不怕卡，越小延迟越低
    pub fn start(
        to: Option<String>,
        buffer_ms: u32,
        source: impl Source + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            wake: Event::new()?,
            quit: AtomicBool::new(false),
            ready: AtomicBool::new(false),
        });
        let s = shared.clone();
        let worker = thread::Builder::new().spawn(move || {
            let _ = with_com(|| unsafe { run(&s, to, buffer_ms, source) });
        })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }
    /// 有新声音了
    pub fn wake(&self) {
        self.shared.wake.signal()
    }
    /// 设备在不在。从没放过声音时不去开设备，也是 false
    pub fn ready(&self) -> bool {
        self.shared.ready.load(Acquire)
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.shared.quit.store(true, Release);
        self.shared.wake.signal();
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

/// 现在插着的输出设备名字
pub fn outputs() -> std::io::Result<Vec<String>> {
    let mut out = vec![];
    with_com(|| unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..all.GetCount()? {
            out.extend(all.Item(i).and_then(|d| name(&d)));
        }
        Ok(())
    })?;
    Ok(out)
}

unsafe fn find(en: &IMMDeviceEnumerator, to: &Option<String>) -> Result<IMMDevice> {
    let Some(want) = to else { return device(en) };
    let all = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    for i in 0..all.GetCount()? {
        let d = all.Item(i)?;
        if name(&d).is_ok_and(|n| n.contains(want.as_str())) {
            return Ok(d);
        }
    }
    Err(E_FAIL.into())
}
unsafe fn id(d: &IMMDevice) -> Result<String> {
    crate::output::take_string(d.GetId()?)
}

unsafe fn run(s: &Shared, to: Option<String>, ms: u32, mut src: impl Source) -> Result<()> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    WaitForSingleObject(s.wake.0, INFINITE);
    while !s.quit.load(Acquire) {
        if let Ok(d) = find(&en, &to) {
            let _ = play(s, &en, &d, to.is_none(), ms, &mut src);
            s.ready.store(false, Release);
        }
        if !s.quit.load(Acquire) {
            // 设备没了或开不了：过一会儿再找
            WaitForSingleObject(s.wake.0, 500);
        }
    }
    Ok(())
}
unsafe fn play(
    s: &Shared,
    en: &IMMDeviceEnumerator,
    dev: &IMMDevice,
    follow: bool,
    ms: u32,
    src: &mut impl Source,
) -> Result<()> {
    let mine = id(dev)?;
    let moved = || follow && !device(en).and_then(|d| id(&d)).is_ok_and(|d| d == mine);
    let (out, render, event, ch, rate) = prepare(dev, Some(ms))?;
    let size = out.GetBufferSize()?;
    s.ready.store(true, Release);
    let priority = AvSetMmThreadCharacteristicsW(windows::core::w!("Audio"), &mut 0);
    let mut running = false;
    let mut looked = Instant::now();
    let result = loop {
        if s.quit.load(Acquire) {
            break Ok(());
        }
        // 缓冲里还有存货，问一下默认设备不会断音
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            if moved() {
                break Ok(());
            }
        }
        let free = match out.GetCurrentPadding() {
            Ok(p) => size.saturating_sub(p),
            Err(e) => break Err(e),
        };
        let mut more = true;
        if free > 0 {
            let ptr = match render.GetBuffer(free) {
                Ok(p) => p,
                Err(e) => break Err(e),
            };
            let buf = std::slice::from_raw_parts_mut(ptr.cast::<f32>(), free as usize * ch);
            buf.fill(0.);
            more = src.fill(buf, ch, rate);
            if let Err(e) = render.ReleaseBuffer(free, 0) {
                break Err(e);
            }
        }
        if !running {
            if let Err(e) = out.Start() {
                break Err(e);
            }
            running = true;
        }
        if more {
            if WaitForMultipleObjects(&[s.wake.0, event.0], false, 1500) == WAIT_TIMEOUT {
                break Err(E_FAIL.into());
            }
            continue;
        }
        // 把最后一点放完再停
        WaitForSingleObject(s.wake.0, ms + 50);
        if out.GetCurrentPadding().is_ok_and(|p| p > 0) {
            continue;
        }
        let _ = out.Stop();
        let _ = out.Reset();
        running = false;
        WaitForSingleObject(s.wake.0, INFINITE);
    };
    let _ = out.Stop();
    if let Ok(h) = priority {
        let _ = AvRevertMmThreadCharacteristics(h);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Quiet(Arc<AtomicBool>);
    impl Source for Quiet {
        fn fill(&mut self, _: &mut [f32], channels: usize, rate: u32) -> bool {
            assert!(channels > 0 && rate > 0);
            self.0.store(true, Release);
            false
        }
    }
    /// 只送静音，不会出声。没有声音设备的机器上只看能不能正常收掉
    #[test]
    fn asks_only_after_wake_and_stops() {
        let asked = Arc::new(AtomicBool::new(false));
        let s = Stream::start(None, 60, Quiet(asked.clone())).unwrap();
        thread::sleep(Duration::from_millis(80));
        assert!(!asked.load(Acquire));
        s.wake();
        let end = Instant::now() + Duration::from_secs(2);
        while !asked.load(Acquire) && Instant::now() < end {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(asked.load(Acquire), s.ready());
        drop(s);
        let none = Stream::start(Some("没有这个设备".into()), 60, Quiet(asked)).unwrap();
        none.wake();
        thread::sleep(Duration::from_millis(60));
        assert!(!none.ready());
    }
}
