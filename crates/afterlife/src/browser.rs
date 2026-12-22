use super::{window, Backend, Settings, Why};
use std::{
    env,
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, Owned, BOOL, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{Com::*, JobObjects::*, Threading::*},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

const UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";

pub(super) fn url(s: &Settings) -> Result<&str, Why> {
    let custom = s.url.as_deref().unwrap_or_default().trim();
    let url = match s.platform.as_str() {
        "bilibili" => {
            if s.mobile {
                "https://m.bilibili.com/"
            } else {
                "https://www.bilibili.com/"
            }
        }
        "kuaishou" => "https://www.kuaishou.com/",
        "custom" if !custom.is_empty() => custom,
        _ => "https://www.douyin.com/",
    };
    let (scheme, rest) = url.split_once("://").ok_or(Why::Url)?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || host.is_empty()
        || host.starts_with(':')
        || host.contains('@')
        || url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\'))
    {
        return Err(Why::Url);
    }
    Ok(url)
}

fn executable(s: &Settings) -> Result<PathBuf, Why> {
    if let Some(name) = s
        .browser
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        let path = PathBuf::from(name);
        if path.is_absolute()
            && path.is_file()
            && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.eq_ignore_ascii_case("chrome.exe") || n.eq_ignore_ascii_case("msedge.exe")
            })
        {
            return Ok(path);
        }
        return Err(Why::Browser);
    }
    for app in [
        r"Microsoft\Edge\Application\msedge.exe",
        r"Google\Chrome\Application\chrome.exe",
    ] {
        for dir in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(root) = env::var_os(dir) {
                let path = PathBuf::from(root).join(app);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    Err(Why::Browser)
}

pub(super) fn command(exe: &Path, profile: &Path, s: &Settings) -> Result<Vec<u16>, Why> {
    let url = url(s)?;
    let mut args = vec![
        exe.to_str().ok_or(Why::Browser)?.to_owned(),
        format!("--user-data-dir={}", profile.to_str().ok_or(Why::Profile)?),
        format!("--app={url}"),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-sync".into(),
        "--disable-background-mode".into(),
        "--disable-features=EdgeSyncPromo,SyncPromo,PrivacySandboxSettings4".into(),
        "--autoplay-policy=no-user-gesture-required".into(),
        // 只开给本机，端口每次随机；暂停、接着播、调抖音的画面都走它
        "--remote-debugging-port=0".into(),
    ];
    if s.mobile {
        args.push(format!("--user-agent={UA}"));
    }
    // 每项独立加引号，拒绝可能提前结束引号或截断命令行的输入。
    if args
        .iter()
        .any(|a| a.contains(['"', '\0']) || a.ends_with('\\'))
    {
        return Err(Why::Launch);
    }
    Ok(format!("\"{}\"\0", args.join("\" \""))
        .encode_utf16()
        .collect())
}

pub(super) struct Job {
    handle: Owned<HANDLE>,
    _lock: File,
}

impl Job {
    fn start(profile: &Path, s: &Settings) -> Result<Self, Why> {
        let exe = executable(s)?;
        let mut line = command(&exe, profile, s)?;
        fs::create_dir_all(profile).map_err(|_| Why::Profile)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(profile.join("afterlife.lock"))
            .map_err(|_| Why::Profile)?;
        let program: Vec<_> = exe
            .to_str()
            .ok_or(Why::Browser)?
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe {
            let handle = Owned::new(CreateJobObjectW(None, None).map_err(|_| Why::Launch)?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                *handle,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
            .map_err(|_| Why::Launch)?;
            let info = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                dwFlags: STARTF_USESHOWWINDOW,
                wShowWindow: SW_SHOWNOACTIVATE.0 as u16,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            // 先挂起再纳入私有作业，避免首批子进程逃出；主程序被强杀也会回收。
            CreateProcessW(
                PCWSTR(program.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_SUSPENDED,
                None,
                None,
                &info,
                &mut pi,
            )
            .map_err(|_| Why::Launch)?;
            let root = Owned::new(pi.hProcess);
            let thread = Owned::new(pi.hThread);
            if AssignProcessToJobObject(*handle, *root).is_err()
                || ResumeThread(*thread) == u32::MAX
            {
                let _ = TerminateProcess(*root, 1);
                return Err(Why::Launch);
            }
            Ok(Self {
                handle,
                _lock: lock,
            })
        }
    }
    /// 还有没有进程活着。不能只看最先开的那个：Edge 会换个新进程接着跑，它自己马上退出
    fn alive(&self) -> bool {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        unsafe {
            QueryInformationJobObject(
                Some(*self.handle),
                JobObjectBasicAccountingInformation,
                (&raw mut info).cast(),
                size_of_val(&info) as u32,
                None,
            )
        }
        .is_err()
            || info.ActiveProcesses > 0
    }
    pub fn owns(&self, pid: u32) -> bool {
        unsafe {
            let Ok(proc) = OpenProcess(PROCESS_QUERY_INFORMATION, false, pid) else {
                return false;
            };
            let proc = Owned::new(proc);
            let mut yes = BOOL::default();
            IsProcessInJob(*proc, Some(*self.handle), &mut yes).is_ok() && yes.as_bool()
        }
    }
    /// 返回找到几路声音
    fn mute(&self, mute: bool) -> windows::core::Result<u32> {
        unsafe {
            let mut found = 0;
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..list.GetCount()? {
                let Ok(sessions) = list
                    .Item(i)
                    .and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                    .and_then(|m| m.GetSessionEnumerator())
                else {
                    continue;
                };
                for j in 0..sessions.GetCount()? {
                    let Ok(ctrl) = sessions
                        .GetSession(j)
                        .and_then(|c| c.cast::<IAudioSessionControl2>())
                    else {
                        continue;
                    };
                    let mut pid = 0;
                    // 非零成功码也可能表示多个进程共享会话，不能碰。
                    if (ctrl.vtable().GetProcessId)(ctrl.as_raw(), &mut pid) == S_OK
                        && self.owns(pid)
                    {
                        ctrl.cast::<ISimpleAudioVolume>()?
                            .SetMute(mute, std::ptr::null())?;
                        found += 1;
                    }
                }
            }
            Ok(found)
        }
    }
}

pub(super) struct Browser {
    profile: PathBuf,
    job: Option<Job>,
    hwnd: HWND,
    com: bool,
    /// 抖音的画面调好了没有；别的网站不用调
    adjust: Option<Arc<AtomicBool>>,
    pending: Option<super::feed::Adjustment>,
    /// 正在让网页暂停或接着播
    playing: Option<super::feed::Adjustment>,
}

impl Browser {
    pub fn new(profile: PathBuf) -> Self {
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        Self {
            profile,
            job: None,
            hwnd: HWND::default(),
            com: false,
            adjust: None,
            pending: None,
            playing: None,
        }
    }
}

impl Backend for Browser {
    fn show(&mut self, s: &Settings, preview: bool) -> Result<bool, Why> {
        if !self.hwnd.is_invalid()
            && !self
                .job
                .as_ref()
                .is_some_and(|j| window::owned(j, self.hwnd))
        {
            self.close();
        }
        if self.job.is_none() {
            if !self.com {
                unsafe {
                    CoInitializeEx(None, COINIT_MULTITHREADED)
                        .ok()
                        .map_err(|_| Why::Audio)?;
                }
                self.com = true;
            }
            self.job = Some(Job::start(&self.profile, s)?);
            self.adjust = (s.platform == "douyin").then(Arc::default);
            return Ok(false);
        }
        let job = self.job.as_ref().unwrap();
        if self.hwnd.is_invalid() {
            let Some(h) = window::find(Some(job)) else {
                if !job.alive() {
                    return Err(Why::Launch);
                }
                return Ok(false);
            };
            self.hwnd = h;
        }
        let h = self.hwnd;
        let resume = unsafe { !IsWindowVisible(h).as_bool() };
        window::place(job, h, s, preview)?;
        if resume {
            job.mute(false).map_err(|_| Why::Audio)?;
            self.playing = super::feed::play(&self.profile, job, true);
        }
        Ok(true)
    }
    fn hide(&mut self) -> Result<(), Why> {
        self.pending = None;
        let job = self.job.as_ref().ok_or(Why::Window)?;
        let h = self.hwnd;
        self.playing = super::feed::play(&self.profile, job, false);
        let mute = job.mute(true).map_err(|_| Why::Audio);
        let hidden = window::hide(job, h);
        // 一路都没找到，说明它可能待会儿才出声，留着就没人管了
        if mute? == 0 {
            self.close()
        }
        hidden
    }
    fn close(&mut self) {
        self.pending = None;
        self.playing = None;
        if let Some(job) = self.job.take() {
            // Windows 会按程序记住静音，不还原的话玩家自己的浏览器也没声音。窗口已经没了也要还原
            let unmute = || job.mute(false);
            unsafe {
                if window::owned(&job, self.hwnd) {
                    if IsWindowVisible(self.hwnd).as_bool() {
                        let _ = window::hide(&job, self.hwnd);
                    }
                    let _ = unmute();
                    if window::owned(&job, self.hwnd)
                        && PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
                    {
                        // 先让浏览器落盘登录态，超时才由作业对象兜底。
                        let until = Instant::now() + Duration::from_secs(1);
                        while job.alive() && Instant::now() < until {
                            thread::sleep(Duration::from_millis(20))
                        }
                    }
                } else {
                    let _ = unmute();
                }
            }
            self.hwnd = HWND::default();
        }
    }
    fn feed(&mut self) {
        let Some(job) = &self.job else { return };
        // 上次没来得及还原的静音
        let _ = job.mute(false);
        if let Some(done) = &self.adjust {
            if self.pending.is_none()
                && !done.load(Ordering::Acquire)
                && window::owned(job, self.hwnd)
            {
                self.pending = super::feed::adjust(&self.profile, job, done.clone());
            }
        }
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        self.close();
        if self.com {
            unsafe {
                CoUninitialize();
            }
        }
    }
}
