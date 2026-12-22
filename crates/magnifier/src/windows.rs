use super::{Backend, Transform};
use ::windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Threading::*,
        UI::{HiDpi::*, Magnification::*, WindowsAndMessaging::*},
    },
};
use std::{io, time::Duration};

pub struct Desktop<F> {
    write: F,
    display: HMONITOR,
    rect: RECT,
    frame: Duration,
}

impl<F> Desktop<F> {
    pub fn open(write: F) -> io::Result<Self> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            MagInitialize().ok()?;
        }
        Ok(Self {
            write,
            display: HMONITOR::default(),
            rect: RECT::default(),
            frame: Duration::from_secs_f64(1. / 60.),
        })
    }
}
impl<F> Drop for Desktop<F> {
    fn drop(&mut self) {
        unsafe {
            let _ = MagUninitialize();
        }
    }
}

fn game() -> Option<HWND> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result.ok()?;
        let exe = name[..len as usize].rsplit(|c| *c == 92).next()?;
        (exe.len() == 7
            && exe
                .iter()
                .zip(b"cs2.exe")
                .all(|(&a, b)| a == *b as u16 || a == b.to_ascii_uppercase() as u16))
        .then_some(hwnd)
    }
}

impl<F: Fn(bool) -> io::Result<()>> Backend for Desktop<F> {
    fn current(&self) -> io::Result<Transform> {
        let mut v = Transform::default();
        unsafe {
            MagGetFullscreenTransform(&mut v.0, &mut v.1, &mut v.2).ok()?;
        }
        Ok(v)
    }
    fn set(&self, v: Transform) -> io::Result<()> {
        // 准心属于游戏画面，鼠标相对位移仍由游戏读取。系统光标随画面放大，不重映射输入。
        unsafe {
            MagSetFullscreenTransform(v.0, v.1, v.2).ok()?;
        }
        Ok(())
    }
    fn screen(&mut self) -> Option<[i32; 4]> {
        unsafe {
            let monitor = MonitorFromWindow(game()?, MONITOR_DEFAULTTONULL);
            if monitor.is_invalid() {
                return None;
            }
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(monitor, &mut info.monitorInfo).ok().ok()?;
            let r = info.monitorInfo.rcMonitor;
            if self.display != monitor || self.rect != r {
                self.display = monitor;
                self.rect = r;
                let mut mode = DEVMODEW {
                    dmSize: size_of::<DEVMODEW>() as u16,
                    ..Default::default()
                };
                let hz = if EnumDisplaySettingsW(
                    PCWSTR(info.szDevice.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut mode,
                )
                .as_bool()
                    && mode.dmDisplayFrequency > 1
                {
                    mode.dmDisplayFrequency
                } else {
                    60
                };
                self.frame = Duration::from_secs_f64(1. / hz as f64);
            }
            Some([r.left, r.top, r.right, r.bottom])
        }
    }
    fn frame(&self) -> Duration {
        self.frame
    }
    fn held(&self, key: &str) -> bool {
        input::Listener::held(key)
    }
    fn write(&self, on: bool) -> io::Result<()> {
        (self.write)(on)
    }
    fn tap(&self, key: &str) -> io::Result<()> {
        if game().is_none() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        input::tap(key)
    }
}
