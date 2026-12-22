use super::{browser::Job, Settings, Why};
use model::Side;
use windows::{
    core::{Owned, BOOL, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Threading::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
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

fn transfer(job: &Job, h: HWND, g: HWND, to_game: bool) -> bool {
    unsafe {
        let (from, to) = if to_game { (h, g) } else { (g, h) };
        if GetForegroundWindow() != from || !game(g) || !owned(job, h) {
            return true;
        }
        let tid = GetCurrentThreadId();
        let other = GetWindowThreadProcessId(from, None);
        let attached = AttachThreadInput(tid, other, true).as_bool();
        if GetForegroundWindow() == from && owned(job, h) && game(g) {
            let _ = SetForegroundWindow(to);
        }
        if attached {
            let _ = AttachThreadInput(tid, other, false);
        }
        // 系统前台锁可能静默拒绝，不能只看错误码。
        GetForegroundWindow() == to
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
        // 跨屏后窗口 DPI 才更新，Chromium 自绘的标题栏要按新屏的 32 逻辑像素裁掉。
        let mut title = 0;
        for _ in 0..2 {
            if !owned(job, h) {
                return Err(Why::Window);
            }
            title = title_height(GetDpiForWindow(h));
            SetWindowPos(
                h,
                Some(HWND_TOPMOST),
                x,
                y - title,
                w,
                height + title,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .map_err(|_| Why::Window)?;
            if title_height(GetDpiForWindow(h)) == title {
                break;
            }
        }
        if !owned(job, h) {
            return Err(Why::Window);
        }
        let region = CreateRectRgn(0, title, w, height + title);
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

pub(super) fn media(job: &Job, h: HWND, id: isize) -> Result<(), Why> {
    if !owned(job, h) {
        return Err(Why::Window);
    }
    unsafe {
        PostMessageW(
            Some(h),
            WM_APPCOMMAND,
            WPARAM(h.0 as usize),
            LPARAM(id << 16),
        )
        .map_err(|_| Why::Audio)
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
