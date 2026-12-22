use super::{browser::Job, Settings, Why};
use model::Side;
use windows::{
    core::{w, Owned, BOOL, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::Threading::*,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

fn pid(h: HWND) -> u32 {
    let mut id = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut id));
    }
    id
}
fn class(h: HWND) -> String {
    let mut buf = [0; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n as usize])
}
pub(super) fn accepts(class: &str, pid: u32, member: impl FnOnce(u32) -> bool) -> bool {
    class == "Chrome_WidgetWin_1" && pid != 0 && member(pid)
}

pub(super) fn owned(job: &Job, h: HWND) -> bool {
    !h.is_invalid() && accepts(&class(h), pid(h), |id| job.owns(id))
}
fn game(h: HWND) -> bool {
    unsafe {
        if h.is_invalid() || !IsWindowVisible(h).as_bool() {
            return false;
        }
        if class(h) != "SDL_app" {
            let mut title = [0; 64];
            let n = GetWindowTextW(h, &mut title) as usize;
            if String::from_utf16_lossy(&title[..n]) != "Counter-Strike 2" {
                return false;
            }
        }
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid(h)) else {
            return false;
        };
        let p = Owned::new(p);
        let mut path = [0; 1024];
        let mut n = path.len() as u32;
        QueryFullProcessImageNameW(*p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).is_ok()
            && String::from_utf16_lossy(&path[..n as usize])
                .rsplit('\\')
                .next()
                .is_some_and(|v| v.eq_ignore_ascii_case("cs2.exe"))
    }
}

pub(super) fn find(job: Option<&Job>) -> Option<HWND> {
    struct Search<'a> {
        job: Option<&'a Job>,
        hit: Option<HWND>,
    }
    unsafe extern "system" fn visit(h: HWND, data: LPARAM) -> BOOL {
        let s = &mut *(data.0 as *mut Search<'_>);
        if IsWindowVisible(h).as_bool()
            && match s.job {
                None => game(h),
                Some(j) => {
                    owned(j, h) && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER).is_err()
                }
            }
        {
            s.hit = Some(h);
            return false.into();
        }
        true.into()
    }
    let mut s = Search { job, hit: None };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM((&raw mut s) as isize));
    }
    s.hit
}

pub(super) fn rect(area: RECT, s: &Settings) -> (i32, i32, i32, i32) {
    let height = area.bottom - area.top;
    let width = area.right - area.left;
    let margin = 24.min(width / 4);
    let h = ((height as f32 * s.height.clamp(0.3, 1.)) as i32)
        .max(240)
        .min(height)
        .min((width - 2 * margin) * 16 / 9);
    let w = h * 9 / 16;
    let x = if s.side == Side::Left {
        area.left + margin
    } else {
        area.right - w - margin
    };
    (x, area.top + (height - h) / 2, w, h)
}

pub(super) fn title_height(dpi: u32) -> i32 {
    ((dpi.max(96) + 1) / 3) as i32
}

/// 网页离窗口左、上、右、下各多远
unsafe fn edges(h: HWND) -> Option<[i32; 4]> {
    let page = FindWindowExW(Some(h), None, w!("Chrome_RenderWidgetHostHWND"), None).ok()?;
    let (mut a, mut b) = (RECT::default(), RECT::default());
    GetWindowRect(h, &mut a).ok()?;
    GetWindowRect(page, &mut b).ok()?;
    let e = [
        b.left - a.left,
        b.top - a.top,
        a.right - b.right,
        a.bottom - b.bottom,
    ];
    // 还没排好版时量到的不能用
    e.iter().all(|v| (0..=150).contains(v)).then_some(e)
}
fn transfer(job: &Job, h: HWND, g: HWND, to_game: bool) -> bool {
    unsafe {
        let (from, to) = if to_game { (h, g) } else { (g, h) };
        if GetForegroundWindow() != from || !game(g) || !owned(job, h) {
            return true;
        }
        let tid = GetCurrentThreadId();
        // 系统只让「刚有过输入」的程序换前台，还会不声不响地拒绝：先发一个不动的鼠标事件，再看真换过去没有。
        for _ in 0..6 {
            let now = GetForegroundWindow();
            if now != from && !now.is_invalid() || !game(g) || !owned(job, h) {
                return true;
            }
            let still = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT::default(),
                },
            };
            SendInput(&[still], size_of::<INPUT>() as i32);
            let other = GetWindowThreadProcessId(from, None);
            let attached = AttachThreadInput(tid, other, true).as_bool();
            let _ = SetForegroundWindow(to);
            if attached {
                let _ = AttachThreadInput(tid, other, false);
            }
            for _ in 0..5 {
                let now = GetForegroundWindow();
                if now == to {
                    return true;
                }
                // 玩家自己切去了别处，不抢
                if now != from && !now.is_invalid() {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        false
    }
}

pub(super) fn place(job: &Job, h: HWND, s: &Settings, preview: bool) -> Result<(), Why> {
    unsafe {
        let g = find(None).unwrap_or_default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(MonitorFromWindow(g, MONITOR_DEFAULTTOPRIMARY), &mut info).as_bool()
            || !owned(job, h)
        {
            return Err(Why::Window);
        }
        let (x, y, w, height) = rect(info.rcWork, s);
        let style = GetWindowLongW(h, GWL_STYLE);
        SetWindowLongW(
            h,
            GWL_STYLE,
            style & !((WS_CAPTION | WS_THICKFRAME).0 as i32),
        );
        // 窗口底下垫着系统的浅色底，裁剪管不到它，会在顶上露一条
        let none = DWMSBT_NONE;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw const none).cast(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
        // 只露出网页那一块。边框多宽要摆好才量得到，跨屏后还会变。
        let mut edge = [0, title_height(GetDpiForWindow(h)), 0, 0];
        for _ in 0..3 {
            if !owned(job, h) {
                return Err(Why::Window);
            }
            let [l, t, r, b] = edge;
            SetWindowPos(
                h,
                Some(HWND_TOPMOST),
                x - l,
                y - t,
                w + l + r,
                height + t + b,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .map_err(|_| Why::Window)?;
            let now = edges(h).unwrap_or([0, title_height(GetDpiForWindow(h)), 0, 0]);
            if now == edge {
                break;
            }
            edge = now;
        }
        if !owned(job, h) {
            return Err(Why::Window);
        }
        let [l, t, ..] = edge;
        let region = CreateRectRgn(l, t, l + w, t + height);
        if region.is_invalid() {
            return Err(Why::Window);
        }
        if SetWindowRgn(h, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
            return Err(Why::Window);
        }
        // 游戏捕获鼠标，只有游戏在前台时才需要交给竖窗。
        if !preview {
            transfer(job, h, g, false);
        }
        Ok(())
    }
}

pub(super) fn hide(job: &Job, h: HWND) -> Result<(), Why> {
    unsafe {
        // 隐藏会触发系统另选前台，必须趁原窗口还在时核实并移交。
        let focus =
            GetForegroundWindow() != h || find(None).is_none_or(|g| transfer(job, h, g, true));
        if !owned(job, h) {
            return Err(Why::Window);
        }
        let _ = ShowWindow(h, SW_HIDE);
        if IsWindowVisible(h).as_bool() {
            return Err(Why::Window);
        }
        if !focus {
            return Err(Why::Focus);
        }
        Ok(())
    }
}
