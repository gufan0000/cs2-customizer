use crate::{
    mix::{INTERRUPTS, N},
    Clip, Group, Mixer, Play,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, Result, GUID, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::*,
        Media::Audio::*,
        System::{
            Com::{StructuredStorage::*, *},
            Threading::*,
        },
    },
};

#[derive(Clone, Debug, Default)]
pub struct AudioStatus {
    pub device: Option<String>,
    pub playing: bool,
    pub last_error: Option<String>,
    /// play 到首块 ReleaseBuffer 成功（冷启动还包括 Start），不含硬件排队。
    pub latency_ms: Option<f64>,
    pub submissions: u64,
    pub running: bool,
    pub sample_rate: u32,
}

enum Command {
    Play(Play, Instant),
    Stop(Group, u32),
}
#[derive(Default)]
struct Pending {
    slots: [Option<Command>; N],
    shots: [Option<Play>; 4],
    // 在播 5 路、待连发 5 路、回合 2 路，另留 6 个排队位置。
    overlap: [Option<(Arc<Clip>, bool)>; 18],
    stop_round: bool,
    // 停完马上又开枪时，停也不能丢
    stop_gun: Option<u32>,
    // 最后一个 Arc 由生产者释放，避免在实时线程回收大块 PCM。
    current: [Option<Arc<Clip>>; N],
    retired: [Option<Arc<Clip>>; N],
}
impl Pending {
    // 只在非实时线程释放最后一份引用。
    fn collect(&mut self) {
        self.retired.fill(None);
        for entry in &mut self.overlap {
            if let Some((clip, false)) = entry {
                let queued=self.shots.iter().flatten().any(|p|Arc::ptr_eq(clip,&p.clip))
                    || [Group::Gun,Group::Round].iter().any(|g|matches!(&self.slots[*g as usize],Some(Command::Play(p,_)) if Arc::ptr_eq(clip,&p.clip)));
                if !queued {
                    *entry = None;
                }
            }
        }
    }
    fn stop(&mut self, g: Group, ms: u32) {
        if g == Group::Round {
            self.stop_round = true;
        }
        if g == Group::Gun {
            self.shots.fill(None);
            self.stop_gun = Some(ms);
        }
        self.slots[g as usize] = Some(Command::Stop(g, ms))
    }
    fn play(&mut self, p: Play, at: Instant) {
        self.retired.fill(None);
        let i = p.group as usize;
        if p.group == Group::Round
            && matches!(&self.slots[i],Some(Command::Play(old,_)) if old.priority>p.priority)
        {
            return;
        }
        if p.group == Group::Gun {
            if let Some(Command::Play(old, _)) = self.slots[i].take() {
                self.shots.rotate_left(1);
                self.shots[3] = Some(old);
            }
        }
        if matches!(p.group, Group::Gun | Group::Round) {
            self.slots[i] = None;
            self.collect();
            if !self
                .overlap
                .iter()
                .flatten()
                .any(|(c, _)| Arc::ptr_eq(c, &p.clip))
            {
                if let Some(entry) = self.overlap.iter_mut().find(|e| e.is_none()) {
                    *entry = Some((p.clip.clone(), false));
                }
            }
        }
        for &g in INTERRUPTS[i] {
            self.stop(g, 8)
        }
        self.slots[i] = Some(Command::Play(p, at))
    }
}

pub(crate) struct Event(pub(crate) HANDLE);
// 内核事件可跨线程触发，最后一个持有者退出才关闭。
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Event {
    pub(crate) fn new() -> Result<Self> {
        unsafe { CreateEventW(None, false, false, None).map(Self) }
    }
    pub(crate) fn signal(&self) {
        unsafe {
            let _ = SetEvent(self.0);
        }
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Default)]
struct Shared {
    wake: Option<Event>,
    pending: Mutex<Pending>,
    info: Mutex<AudioStatus>,
    quit: AtomicBool,
    reopen: AtomicBool,
    warm: AtomicBool,
    normalize: AtomicBool,
    playing: AtomicBool,
    running: AtomicBool,
    us: AtomicU64,
    submitted: AtomicU64,
}
impl Shared {
    fn connected(&self, name: Option<String>, rate: u32) {
        let mut info = self.info.lock().unwrap();
        info.device = name;
        info.sample_rate = rate;
    }
    // 驱动刚恢复时属性存储可能还没准备好，不能因取名失败而关掉流。
    fn refresh_name(&self, lookup: impl FnOnce() -> Result<String>) {
        {
            let info = self.info.lock().unwrap();
            if info.sample_rate == 0 || info.device.is_some() {
                return;
            }
        }
        if let Ok(label) = lookup() {
            let mut info = self.info.lock().unwrap();
            if info.sample_rate != 0 {
                info.device = Some(label)
            }
        }
    }
    fn disconnected(&self) {
        self.running.store(false, Release);
        self.playing.store(false, Release);
        let mut info = self.info.lock().unwrap();
        info.device = None;
        info.sample_rate = 0;
    }
    fn wake(&self) {
        if let Some(e) = &self.wake {
            e.signal()
        }
    }
    fn error(&self, e: windows::core::Error) {
        self.info.lock().unwrap().last_error = Some(e.to_string())
    }
}
pub struct Audio {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}
impl Audio {
    pub fn start() -> Self {
        let shared = Arc::new(Shared {
            wake: Event::new().ok(),
            normalize: AtomicBool::new(true),
            ..Default::default()
        });
        let state = shared.clone();
        let worker = if shared.wake.is_some() {
            Some(thread::spawn(move || {
                if let Err(e) = with_com(|| monitor(&state)) {
                    state.error(e)
                }
            }))
        } else {
            shared.error(E_FAIL.into());
            None
        };
        Self { shared, worker }
    }
    pub fn play(&self, p: Play) {
        let at = Instant::now();
        self.shared.pending.lock().unwrap().play(p, at);
        self.shared.wake()
    }
    pub fn stop(&self, g: Group, fade_ms: u32) {
        self.shared.pending.lock().unwrap().stop(g, fade_ms);
        self.shared.wake()
    }
    pub fn stop_all(&self) {
        let mut q = self.shared.pending.lock().unwrap();
        for g in [
            Group::Kill,
            Group::Voice,
            Group::Gun,
            Group::Switch,
            Group::Reload,
            Group::Death,
            Group::Round,
            Group::LowHealth,
            Group::Bomb,
            Group::Grenade,
            Group::Assist,
            Group::Flash,
            Group::Preview,
        ] {
            q.stop(g, 0)
        }
        drop(q);
        self.shared.wake()
    }
    pub fn set_warm(&self, warm: bool) {
        self.shared.warm.store(warm, Release);
        self.shared.wake()
    }
    pub fn set_normalize(&self, on: bool) {
        self.shared.normalize.store(on, Release)
    }
    pub fn status(&self) -> AudioStatus {
        let s = &self.shared;
        let mut info = s.info.lock().unwrap().clone();
        info.playing = s.playing.load(Acquire);
        info.running = s.running.load(Acquire);
        info.submissions = s.submitted.load(Acquire);
        info.latency_ms = (info.submissions > 0).then(|| s.us.load(Acquire) as f64 / 1000.);
        info
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.shared.quit.store(true, Release);
        self.shared.wake();
        if let Some(t) = self.worker.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}
pub(crate) fn with_com(f: impl FnOnce() -> Result<()>) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }
    let r = f();
    unsafe {
        CoUninitialize();
    }
    r
}
pub(crate) unsafe fn take_string(p: PWSTR) -> Result<String> {
    let text = p.to_string();
    CoTaskMemFree(Some(p.0.cast()));
    Ok(text?)
}
pub(crate) unsafe fn device(en: &IMMDeviceEnumerator) -> Result<IMMDevice> {
    en.GetDefaultAudioEndpoint(eRender, eConsole)
}
pub(crate) unsafe fn name(dev: &IMMDevice) -> Result<String> {
    let mut v = dev
        .OpenPropertyStore(STGM_READ)?
        .GetValue(&PKEY_Device_FriendlyName)?;
    let p = PropVariantToStringAlloc(&v);
    PropVariantClear(&mut v)?;
    take_string(p?)
}

#[derive(Default)]
struct Route(Option<String>);
impl Route {
    fn changed(&mut self, next: Option<String>, failed: bool) -> bool {
        if self.0 == next && !failed {
            return false;
        }
        self.0 = next;
        true
    }
}

// 在普通线程检查默认设备；流失效时即使端点 ID 没变也重新打开。
fn monitor(s: &Arc<Shared>) -> Result<()> {
    let en: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let mut route = Route::default();
    let mut worker: Option<JoinHandle<()>> = None;
    while !s.quit.load(Acquire) {
        {
            let mut q = s.pending.lock().unwrap();
            q.collect();
        }
        let next = unsafe {
            device(&en).and_then(|d| {
                let id = take_string(d.GetId()?)?;
                if route.0.as_ref() == Some(&id) {
                    s.refresh_name(|| name(&d));
                }
                Ok(id)
            })
        };
        if let Err(e) = &next {
            if route.0.is_some() || s.info.lock().unwrap().last_error.is_none() {
                s.error(e.clone())
            }
        }
        if route.changed(next.ok(), worker.as_ref().is_some_and(|t| t.is_finished())) {
            if let Some(t) = worker.take() {
                s.reopen.store(true, Release);
                s.wake();
                let _ = t.join();
            }
            if let Some(id) = route.0.clone() {
                s.reopen.store(false, Release);
                let shared = s.clone();
                worker = Some(thread::spawn(move || {
                    if let Err(e) = with_com(|| unsafe { open(&shared, &id) }) {
                        shared.error(e)
                    }
                    shared.disconnected();
                }));
            }
        }
        thread::park_timeout(Duration::from_secs(1));
    }
    s.wake();
    if let Some(t) = worker {
        let _ = t.join();
    }
    Ok(())
}

type Prepared = (IAudioClient, IAudioRenderClient, Event, usize, u32);
/// 按设备自己的格式开一条共享流，事件驱动。`buffer_ms` 空 = 尽量低的延迟
pub(crate) unsafe fn prepare(dev: &IMMDevice, buffer_ms: Option<u32>) -> Result<Prepared> {
    let out: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
    let fmt = out.GetMixFormat()?;
    let f = *fmt;
    let rate = f.nSamplesPerSec;
    let ch = f.nChannels as usize;
    let ok = (1000..=768000).contains(&rate)
        && ch > 0
        && f.wBitsPerSample == 32
        && f.nBlockAlign as usize == 4 * ch
        && (f.wFormatTag == 3
            || (f.wFormatTag == 65534
                && f.cbSize >= 22
                && std::ptr::addr_of!((*fmt.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat)
                    .read_unaligned()
                    == GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71)));
    let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
    let init = if let (true, Some(ms)) = (ok, buffer_ms) {
        out.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags,
            i64::from(ms) * 10_000,
            0,
            fmt,
            None,
        )
    } else if ok {
        out.cast::<IAudioClient3>()
            .and_then(|v| {
                let (mut def, mut step, mut min, mut max) = (0, 0, 0, 0);
                v.GetSharedModeEnginePeriod(fmt, &mut def, &mut step, &mut min, &mut max)?;
                v.InitializeSharedAudioStream(flags, min, fmt, None)
            })
            .or_else(|_| out.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, fmt, None))
    } else {
        Err(E_INVALIDARG.into())
    };
    CoTaskMemFree(Some(fmt.cast()));
    init?;
    let event = Event::new()?;
    out.SetEventHandle(event.0)?;
    let render: IAudioRenderClient = out.GetService()?;
    Ok((out, render, event, ch, rate))
}

unsafe fn open(s: &Shared, id: &str) -> Result<()> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    // 监控线程选定后默认端点还可能再变。绑定同一 ID，避免状态与实际流错位。
    let dev = en.GetDevice(&windows::core::HSTRING::from(id))?;
    let (out, render, event, ch, rate) = prepare(&dev, None)?;
    let size = out.GetBufferSize()?;
    let mut playback = Playback::new(rate);
    s.connected(name(&dev).inspect_err(|e| s.error(e.clone())).ok(), rate);
    let priority = AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut 0);
    if let Err(e) = &priority {
        s.error(e.clone())
    }
    let result = render_loop(s, &out, &render, event.0, size, ch, &mut playback);
    if let Ok(h) = priority {
        let _ = AvRevertMmThreadCharacteristics(h);
    }
    let _ = out.Stop();
    // 已经退出实时循环，允许等待队列锁。新命令（含 stop）始终优先。
    playback.requeue(&mut s.pending.lock().unwrap());
    result
}

struct Playback {
    mix: Mixer,
    // 首块提交成功前保留命令，避免拔出设备恰好发生在出队与 ReleaseBuffer 之间。
    waiting: [Option<(Play, Instant, u64)>; N],
}
impl Playback {
    fn new(rate: u32) -> Self {
        Self {
            mix: Mixer::new(rate),
            waiting: [const { None }; N],
        }
    }
    fn apply(&mut self, q: &mut Pending) {
        if std::mem::take(&mut q.stop_round) {
            self.mix.stop(Group::Round, 1000);
        }
        if let Some(ms) = q.stop_gun.take() {
            self.mix.stop(Group::Gun, ms);
        }
        for p in q.shots.iter_mut().filter_map(Option::take) {
            self.mix.replace(p);
        }
        for (i, stamp) in self.waiting.iter_mut().enumerate() {
            match q.slots[i].take() {
                Some(Command::Play(p, at)) => {
                    if !self.mix.accepts(&p) {
                        q.retired[i] = Some(p.clip);
                        continue;
                    }
                    *stamp = (p.gain.is_finite() && p.gain > 0. && p.repeat.count > 0).then_some((
                        p.clone(),
                        at,
                        (p.delay_ms as u64 * self.mix.rate as u64 + 500) / 1000,
                    ));
                    // 入队先清空 retired，旧声部释放引用后生产者才能取回尾音。
                    q.retired[i] = q.current[i].replace(p.clip.clone());
                    self.mix.replace(p)
                }
                Some(Command::Stop(g, ms)) => {
                    *stamp = None;
                    self.mix.stop(g, ms)
                }
                None => (),
            }
            if !self.mix.has_voice(i) && q.retired[i].is_none() {
                q.retired[i] = q.current[i].take();
            }
        }
        for (clip, active) in q.overlap.iter_mut().flatten() {
            *active = self.mix.overlaps(clip);
        }
    }
    fn submitted(&mut self, s: &Shared, free: u32) {
        for stamp in &mut self.waiting {
            if let Some((_, at, delay)) = stamp {
                if *delay < free as u64 {
                    s.us.store(at.elapsed().as_micros() as u64, Release);
                    s.submitted.fetch_add(1, Release);
                    *stamp = None;
                } else {
                    *delay -= free as u64
                }
            }
        }
    }
    fn requeue(&mut self, q: &mut Pending) {
        // 已退出实时循环。下个端点不能继承已播声部，也不能在实时线程回收它们。
        q.current.fill(None);
        q.retired.fill(None);
        for (_, active) in q.overlap.iter_mut().flatten() {
            *active = false;
        }
        for (slot, old) in q.slots.iter_mut().zip(&mut self.waiting) {
            if let Some((play, at, _)) = old.take() {
                if slot.is_none() {
                    *slot = Some(Command::Play(play, at))
                }
            }
        }
    }
}

unsafe fn render_loop(
    s: &Shared,
    out: &IAudioClient,
    render: &IAudioRenderClient,
    event: HANDLE,
    size: u32,
    ch: usize,
    playback: &mut Playback,
) -> Result<()> {
    let wake = s.wake.as_ref().unwrap().0;
    let mut running = false;
    let mut idle = Instant::now();
    while !s.quit.load(Acquire) && !s.reopen.load(Acquire) {
        let free = size.saturating_sub(out.GetCurrentPadding()?);
        if free > 0 {
            playback.mix.normalize = s.normalize.load(Acquire);
            if let Ok(mut q) = s.pending.try_lock() {
                if s.reopen.load(Acquire) {
                    break;
                }
                playback.apply(&mut q);
            } else if !running {
                // 空闲时没有下一次设备事件。锁竞争时保留唤醒，切勿漏收。
                WaitForSingleObject(wake, 1);
                continue;
            }
            let active = playback.mix.active();
            if active || s.warm.load(Acquire) {
                idle = Instant::now()
            }
            if running && !active && idle.elapsed() >= Duration::from_secs(10) {
                out.Stop()?;
                out.Reset()?;
                running = false;
                s.running.store(false, Release);
            }
            if running || active || s.warm.load(Acquire) {
                let ptr = render.GetBuffer(free)?;
                let samples = std::slice::from_raw_parts_mut(ptr.cast::<f32>(), free as usize * ch);
                playback.mix.render(samples, ch);
                render.ReleaseBuffer(free, 0)?;
                if !running {
                    out.Start()?;
                    running = true;
                    s.running.store(true, Release)
                }
                s.playing.store(active, Release);
                playback.submitted(s, free);
            }
        }
        let result = if running {
            WaitForMultipleObjects(&[wake, event], false, 1500)
        } else {
            WaitForSingleObject(wake, INFINITE)
        };
        if result == WAIT_FAILED || result == WAIT_TIMEOUT {
            return Err(E_FAIL.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Repeat;

    fn tone(level: f32) -> Play {
        Play {
            clip: Arc::new(Clip {
                rate: 48000,
                frames: vec![[level; 2]; 480].into_boxed_slice(),
                gain: 1.,
            }),
            group: Group::Preview,
            gain: 1.,
            delay_ms: 0,
            repeat: Repeat::default(),
            fade_in_ms: 0,
            priority: 0,
        }
    }

    fn fake_audio() -> Audio {
        Audio {
            shared: Arc::new(Shared::default()),
            worker: None,
        }
    }
    fn block(audio: &Audio, device: &mut Playback, success: bool) -> f32 {
        device.apply(&mut audio.shared.pending.lock().unwrap());
        let mut data = [0.; 64];
        device.mix.render(&mut data, 2);
        if success {
            device.submitted(&audio.shared, 32)
        }
        data[0]
    }
    fn lose(audio: &Audio, device: &mut Playback) {
        device.requeue(&mut audio.shared.pending.lock().unwrap());
        audio.shared.disconnected();
        let status = audio.status();
        assert_eq!(status.device, None);
        assert_eq!(status.sample_rate, 0);
        assert!(!status.running && !status.playing)
    }

    #[test]
    fn default_switch_drops_old_voice_and_updates_name() {
        let mut route = Route::default();
        let a = fake_audio();
        assert!(route.changed(Some("id-a".into()), false));
        a.shared.connected(Some("first".into()), 48000);
        let mut old = Playback::new(48000);
        assert_eq!(a.status().device.as_deref(), Some("first"));
        a.play(tone(0.1));
        assert_eq!(block(&a, &mut old, true), 0.1);
        assert!(route.changed(Some("id-b".into()), false));
        lose(&a, &mut old);
        a.shared.connected(Some("second".into()), 96000);
        let mut new = Playback::new(96000);
        assert_eq!(a.status().device.as_deref(), Some("second"));
        assert_eq!(a.status().sample_rate, 96000);
        assert_eq!(block(&a, &mut new, true), 0.);
        a.play(tone(0.2));
        assert_eq!(block(&a, &mut new, true), 0.2);
        assert_eq!(a.status().submissions, 2);
    }

    #[test]
    fn first_request_while_offline_survives_missing_name() {
        let a = fake_audio();
        a.play(tone(0.4));
        a.shared.connected(None, 48000);
        let mut back = Playback::new(48000);
        assert_eq!(block(&a, &mut back, true), 0.4);
        assert_eq!(a.status().submissions, 1);
        assert!(a.status().device.is_none());
        a.shared.refresh_name(|| Ok("restored".into()));
        assert_eq!(a.status().device.as_deref(), Some("restored"));
    }
    #[test]
    fn loss_before_first_submission_retries_unless_superseded() {
        let mut route = Route::default();
        let a = fake_audio();
        assert!(route.changed(Some("id".into()), false));
        assert!(!route.changed(Some("id".into()), false));
        assert!(route.changed(Some("id".into()), true));
        for expected in [0.2, 0.3, 0.] {
            let mut old = Playback::new(48000);
            a.play(tone(0.2));
            assert_eq!(block(&a, &mut old, false), 0.2);
            if expected == 0.3 {
                a.play(tone(expected))
            }
            if expected == 0. {
                a.stop(Group::Preview, 0)
            }
            assert!(route.changed(None, false));
            lose(&a, &mut old);
            assert!(route.changed(Some("id".into()), false));
            a.shared.connected(Some("back".into()), 44100);
            let mut new = Playback::new(44100);
            assert_eq!(block(&a, &mut new, true), expected);
            assert_eq!(a.status().device.as_deref(), Some("back"));
        }
        assert_eq!(a.status().submissions, 2)
    }

    #[test]
    fn queued_gun_packets_are_not_coalesced() {
        let a = fake_audio();
        let mut device = Playback::new(48000);
        for _ in 0..5 {
            let mut p = tone(0.1);
            p.group = Group::Gun;
            a.play(p);
        }
        assert_eq!(block(&a, &mut device, true), 0.5);
        a.stop(Group::Gun, 0);
        assert_eq!(block(&a, &mut device, true), 0.);
    }
}
