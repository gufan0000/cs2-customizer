use crate::{pipe::Handle, Bus, Msg};
use std::{
    env,
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::{mpsc, OnceLock},
    thread,
    time::Duration,
};
use windows::{
    core::{w, Error, Result, HSTRING, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::*,
        Media::Audio::*,
        System::{
            Com::{StructuredStorage::*, *},
            JobObjects::*,
            LibraryLoader::GetModuleHandleW,
            Registry::*,
            Threading::*,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub fn autostart(on: bool) -> Result<()> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value = w!("FanTool帆派助手");
    unsafe {
        if on {
            let exe = env::current_exe().map_err(|_| Error::from_thread())?;
            let command = HSTRING::from(format!("\"{}\" --background", exe.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                value,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                ((command.len() + 1) * 2) as _,
            )
            .ok()
        } else {
            let e = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, value);
            if e == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                e.ok()
            }
        }
    }
}
pub fn open(file: &Path) -> bool {
    let file = HSTRING::from(file);
    unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL).0 as usize > 32 }
}
pub fn microphones() -> Result<Vec<String>> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = (|| {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            let mut names = vec![];
            for i in 0..devices.GetCount()? {
                let Ok(mut value) = devices
                    .Item(i)
                    .and_then(|d| d.OpenPropertyStore(STGM_READ))
                    .and_then(|p| p.GetValue(&PKEY_Device_FriendlyName))
                else {
                    continue;
                };
                let name = PropVariantToStringAlloc(&value);
                let _ = PropVariantClear(&mut value);
                if let Ok(name) = name {
                    if let Ok(s) = name.to_string() {
                        names.push(s)
                    }
                    CoTaskMemFree(Some(name.0.cast()));
                }
            }
            Ok(names)
        })();
        CoUninitialize();
        result
    }
}
pub struct Ui {
    job: Handle,
    pub pid: u32,
    pub connected: bool,
    pub closing: Option<u64>,
    pub pending_show: bool,
}
impl Ui {
    pub fn launch(exe: &Path, pipe: &str, tx: Bus) -> Result<Self> {
        let mut vars: Vec<_> = env::vars_os()
            .filter(|(k, _)| !k.eq_ignore_ascii_case(model::PIPE_ENV))
            .collect();
        vars.push((model::PIPE_ENV.into(), pipe.into()));
        vars.sort_by_cached_key(|(k, _)| k.to_string_lossy().to_uppercase());
        let mut block = Vec::new();
        for (k, v) in vars {
            block.extend(k.encode_wide());
            block.push(b'=' as u16);
            block.extend(v.encode_wide());
            block.push(0)
        }
        block.push(0);
        unsafe {
            let job = Handle::new(CreateJobObjectW(None, None)?)?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.raw(),
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as _,
            )?;
            let si = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as _,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            let mut command = HSTRING::from(format!("\"{}\"", exe.display())).to_vec();
            command.push(0);
            CreateProcessW(
                &HSTRING::from(exe.as_os_str()),
                Some(PWSTR(command.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                Some(block.as_ptr().cast()),
                None,
                &si,
                &mut pi,
            )?;
            let process = Handle::new(pi.hProcess)?;
            let main_thread = Handle::new(pi.hThread)?;
            if let Err(e) = AssignProcessToJobObject(job.raw(), process.raw()) {
                let _ = TerminateProcess(process.raw(), 1);
                return Err(e);
            }
            let pid = pi.dwProcessId;
            let _ = AllowSetForegroundWindow(pid);
            if ResumeThread(main_thread.raw()) == u32::MAX {
                return Err(Error::from_thread());
            }
            thread::spawn(move || {
                WaitForSingleObject(process.raw(), INFINITE);
                let _ = tx.send(Msg::UiExit(pid));
            });
            Ok(Self {
                job,
                pid,
                connected: false,
                closing: None,
                pending_show: false,
            })
        }
    }
    pub fn foreground(&self) {
        unsafe {
            let _ = AllowSetForegroundWindow(self.pid);
        }
    }
    pub fn terminate(&self) {
        unsafe {
            let _ = TerminateJobObject(self.job.raw(), 1);
        }
    }
}

const CALLBACK: u32 = WM_APP + 1;
static BUS: OnceLock<Bus> = OnceLock::new();
static RESTART: OnceLock<u32> = OnceLock::new();
fn icon() -> Result<HICON> {
    let ico = include_bytes!("../../ui/src-tauri/icons/icon.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let entry = ico[6..]
        .as_chunks::<16>()
        .0
        .iter()
        .take(count)
        .min_by_key(|e| e[0].abs_diff(16))
        .unwrap();
    let n = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
    let pos = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
    unsafe { CreateIconFromResourceEx(&ico[pos..pos + n], true, 0x30000, 16, 16, LR_DEFAULTCOLOR) }
}
fn notify(hwnd: HWND, op: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let icon = if op == NIM_ADD { icon().ok() } else { None };
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE,
            uCallbackMessage: CALLBACK,
            hIcon: icon.unwrap_or_default(),
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(op, &data);
        if let Some(i) = icon {
            let _ = DestroyIcon(i);
        }
    }
}
unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let post = |m| {
        if let Some(bus) = BUS.get() {
            if matches!(m, Msg::Quit | Msg::Shutdown(_)) {
                let _ = bus.send(m);
            } else {
                let _ = bus.try_send(m);
            }
        }
    };
    match msg {
        CALLBACK => match l.0 as u32 {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => post(Msg::Show),
            WM_RBUTTONUP => {
                if let Ok(menu) = CreatePopupMenu() {
                    let _ = AppendMenuW(menu, MF_STRING, 1, w!("打开设置"));
                    let _ = AppendMenuW(menu, MF_STRING, 2, w!("退出"));
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    let _ = SetForegroundWindow(hwnd);
                    match TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        p.x,
                        p.y,
                        None,
                        hwnd,
                        None,
                    )
                    .0
                    {
                        1 => post(Msg::Show),
                        2 => post(Msg::Quit),
                        _ => {}
                    }
                    let _ = DestroyMenu(menu);
                    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                }
            }
            _ => {}
        },
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION if w.0 != 0 => {
            let (ack, rx) = mpsc::sync_channel(1);
            post(Msg::Shutdown(ack));
            let _ = rx.recv_timeout(Duration::from_millis(1800));
        }
        WM_CLOSE => {
            notify(hwnd, NIM_DELETE);
            let _ = DestroyWindow(hwnd);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ if RESTART.get() == Some(&msg) && msg != 0 => notify(hwnd, NIM_ADD),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    LRESULT(0)
}
pub struct Tray(isize, mpsc::Receiver<()>);
impl Tray {
    pub fn start(tx: Bus) -> Option<Self> {
        BUS.set(tx).ok()?;
        let (send, rx) = mpsc::sync_channel(1);
        let (done, end) = mpsc::sync_channel(1);
        thread::spawn(move || unsafe {
            let Ok(module) = GetModuleHandleW(None) else {
                return;
            };
            let class = WNDCLASSW {
                lpfnWndProc: Some(wnd),
                hInstance: module.into(),
                lpszClassName: w!("FanpaiCoreTray"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return;
            }
            let _ = RESTART.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            let Ok(h) = CreateWindowExW(
                Default::default(),
                class.lpszClassName,
                None,
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(class.hInstance),
                None,
            ) else {
                return;
            };
            notify(h, NIM_ADD);
            let _ = send.send(h.0 as isize);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                DispatchMessageW(&m);
            }
            let _ = done.send(());
        });
        Some(Self(rx.recv().ok()?, end))
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let _ = self.1.recv_timeout(Duration::from_millis(150));
    }
}
