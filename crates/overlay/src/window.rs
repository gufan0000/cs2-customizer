//! 窗口、消息循环和节拍。跟着游戏画面走，游戏切到后台就收起来。
use crate::{
    stage::{Ready, Scene, Stage},
    Show,
};
use std::{
    cell::Cell,
    io,
    sync::{
        mpsc::{channel, Receiver, TryRecvError},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{w, Owned, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{Accessibility::*, HiDpi::*, WindowsAndMessaging::*},
    },
};

const FRAME: Duration = Duration::from_micros(16_667);
/// 离开游戏这么久以后把显存还回去
const KEEP: Duration = Duration::from_secs(60);

/// 叫醒画面线程
#[derive(Clone)]
pub struct Wake(Arc<Event>);
struct Event(Owned<HANDLE>);
// 事件句柄本来就能跨线程用
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Wake {
    pub fn new() -> io::Result<Self> {
        let h = unsafe { CreateEventW(None, false, false, None) }?;
        Ok(Self(Arc::new(Event(unsafe { Owned::new(h) }))))
    }
    pub fn set(&self) {
        let _ = unsafe { SetEvent(*self.0 .0) };
    }
}

thread_local! {
    /// 前台窗口换了，或者显示器变了
    static MOVED: Cell<bool> = const { Cell::new(true) };
}
unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_WINDOW.0 {
        MOVED.set(true);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DISPLAYCHANGE => MOVED.set(true),
        _ => (),
    }
    DefWindowProcW(h, m, w, l)
}

/// 前台是不是 CS2。只问进程名，不碰游戏内存
pub fn is_game(hwnd: HWND) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let p = Owned::new(p);
        let (mut buf, mut n) = ([0u16; 512], 512);
        QueryFullProcessImageNameW(*p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok()
            && String::from_utf16_lossy(&buf[..n as usize])
                .rsplit('\\')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case("cs2.exe"))
    }
}
/// 游戏画面的位置，不含标题栏
fn client(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r).ok()?;
        let mut p = POINT::default();
        ClientToScreen(hwnd, &mut p).ok().ok()?;
        (r.right > 100 && r.bottom > 100).then_some(RECT {
            left: p.x,
            top: p.y,
            right: p.x + r.right,
            bottom: p.y + r.bottom,
        })
    }
}
pub fn primary() -> RECT {
    unsafe {
        // 按真实像素问，不按缩放后的
        let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut i = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(m, &mut i);
        SetThreadDpiAwarenessContext(old);
        i.rcMonitor
    }
}

struct Window {
    hwnd: HWND,
    hooks: [HWINEVENTHOOK; 2],
    shown: bool,
}
impl Window {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = w!("FanPaiOverlay");
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: inst,
                lpszClassName: class,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOREDIRECTIONBITMAP,
                class,
                w!(""),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(inst),
                None,
            )?;
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            // 前台换了；窗口拖完或改完大小
            let hooks = [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND].map(|e| {
                SetWinEventHook(
                    e,
                    e,
                    None,
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            });
            Ok(Self {
                hwnd,
                hooks,
                shown: false,
            })
        }
    }
    fn place(&mut self, r: RECT, show: bool) {
        unsafe {
            if show {
                // 每次都重新顶到最上面：游戏重回前台时可能盖住我们
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                );
            } else if self.shown {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        self.shown = show;
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            for h in self.hooks {
                let _ = UnhookWinEvent(h);
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub fn run(rx: Receiver<Show>, wake: Wake, fixed: Option<[i32; 4]>) {
    let Ok(mut win) = Window::new() else { return };
    let timer = unsafe {
        CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
    };
    let Ok(timer) = timer.map(|t| unsafe { Owned::new(t) }) else {
        return;
    };
    let (tx, ready) = channel::<Ready>();
    let mut scene = Scene::new(tx, wake.clone());
    let mut stage: Option<Stage> = None;
    let (mut game, mut area) = (false, primary());
    // 在设置界面里点了「试一下」，还没放完
    let mut trying = false;
    let mut last = Instant::now();
    let mut used = Instant::now();
    let mut retry = Instant::now();

    loop {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        let mut place = MOVED.replace(false);
        let h = unsafe { GetForegroundWindow() };
        if place || game {
            // 在游戏里改分辨率不会有通知，趁醒着看一眼
            let (g, a) = match fixed {
                Some([left, top, right, bottom]) => (
                    true,
                    RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                ),
                None => {
                    let g = is_game(h);
                    (g, g.then(|| client(h)).flatten().unwrap_or_else(primary))
                }
            };
            place |= (g, a) != (game, area);
            (game, area) = (g, a);
        }
        let size = [area.right - area.left, area.bottom - area.top].map(|v| v.max(1) as u32);
        let aspect = size[0] as f32 / size[1] as f32;

        let was_busy = scene.busy(game);
        loop {
            match rx.try_recv() {
                Ok(s) => {
                    let play = match &s {
                        Show::Kill { preview, .. } => *preview || game,
                        Show::FlashPreview { .. } => true,
                        // 切出去以后不闪，但「不闪了」一定要听
                        Show::Flash { on } => game || !on,
                        Show::Look(_) => {
                            place = true;
                            true
                        }
                        Show::Hint { .. } => game,
                        Show::Menu(v) => game || v.is_none(),
                        Show::Guide(v) => game || v.is_none(),
                        Show::Clear => true,
                    };
                    if matches!(
                        s,
                        Show::Kill { preview: true, .. } | Show::FlashPreview { .. }
                    ) && !trying
                    {
                        trying = true;
                        place = true;
                    }
                    if play {
                        scene.apply(s, aspect);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        if place && !game && !trying {
            // 切出游戏：没放完的一起收掉，不留在桌面上
            scene.stop();
        }

        let now = Instant::now();
        let on = scene.look.on() || scene.talking();
        let show = on && (game || trying);
        if show {
            used = now;
            if stage.is_none() && now >= retry {
                match Stage::new(win.hwnd, size) {
                    Ok(s) => {
                        stage = Some(s);
                        scene.live();
                        place = true;
                    }
                    Err(_) => retry = now + Duration::from_secs(2),
                }
            }
        } else if stage.is_some() && (!on || now - used >= KEEP) {
            stage = None;
            scene.lost();
        }
        let mut ok = true;
        while let Ok(r) = ready.try_recv() {
            ok &= scene.ready(stage.as_ref(), r).is_ok();
        }

        let busy = scene.busy(game);
        if busy {
            // 刚从静止醒来的第一帧，不把睡着的那段时间也算进去
            let dt = if was_busy { now - last } else { FRAME };
            scene.step(dt.as_secs_f32().min(0.1), aspect);
        }
        last = now;
        if trying && !scene.playing() {
            trying = false;
            place = true;
        }
        let show = show && (game || trying);
        if place {
            win.place(area, show && stage.is_some());
        }
        if let Some(s) = &mut stage {
            if s.resize(size) {
                scene.dirty();
            }
            if busy || was_busy || place {
                ok &= scene.draw(s, game).is_ok();
            }
        }
        if !ok {
            // 显卡驱动重启、换显卡、睡眠唤醒：全部重来
            stage = None;
            scene.lost();
            win.place(area, false);
            retry = now + Duration::from_millis(500);
        }

        let ticking = stage.is_some() && scene.busy(game) && {
            let next = FRAME.saturating_sub(now.elapsed());
            let due = -(next.as_nanos() as i64 / 100).max(1);
            unsafe { SetWaitableTimer(*timer, &due, 0, None, None, false) }.is_ok()
        };
        let handles = [*wake.0 .0, *timer];
        let nap = if show && stage.is_none() {
            500
        } else if game {
            2000
        } else if stage.is_some() {
            KEEP.as_millis() as u32 + 100
        } else {
            INFINITE
        };
        let nap = scene
            .sleep()
            .map_or(nap, |d| nap.min(d.as_millis() as u32 + 1));
        unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(&handles[..1 + usize::from(ticking)]),
                nap,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }
    }
}
