use crate::{Bus, Msg};
use model::Call;
use std::{
    io::Write,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::{
        mpsc::{self, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Error, Result, HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{Pipes::*, RemoteDesktop::ProcessIdToSessionId, Threading::*, IO::*},
    },
};

pub struct Handle(OwnedHandle);
impl Handle {
    pub fn new(h: HANDLE) -> Result<Self> {
        if h.is_invalid() {
            return Err(Error::from_thread());
        }
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(h.0) }))
    }
    pub fn raw(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
    fn event() -> Result<Self> {
        Self::new(unsafe { CreateEventW(None, false, false, None)? })
    }
}
struct Security(SECURITY_ATTRIBUTES);
impl Security {
    fn current() -> Result<Self> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let token = Handle::new(token)?;
            let mut len = 0;
            let _ = GetTokenInformation(token.raw(), TokenUser, None, 0, &mut len);
            let mut buf = vec![0usize; (len as usize).div_ceil(size_of::<usize>())];
            GetTokenInformation(
                token.raw(),
                TokenUser,
                Some(buf.as_mut_ptr().cast()),
                len,
                &mut len,
            )?;
            let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let mut text = PWSTR::null();
            ConvertSidToStringSidW(sid, &mut text)?;
            let acl = format!("D:P(A;;GA;;;{})", text.to_string().unwrap_or_default());
            LocalFree(Some(HLOCAL(text.0.cast())));
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(acl),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )?;
            Ok(Self(SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as _,
                lpSecurityDescriptor: sd.0,
                ..Default::default()
            }))
        }
    }
}
impl Drop for Security {
    fn drop(&mut self) {
        unsafe {
            LocalFree(Some(HLOCAL(self.0.lpSecurityDescriptor)));
        }
    }
}
const MAX: u32 = 16;
const LIMIT: usize = 4 * 1024 * 1024;
fn create(name: &str, security: &Security, first: bool) -> Result<Handle> {
    let mut flags = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        flags |= FILE_FLAG_FIRST_PIPE_INSTANCE
    }
    Handle::new(unsafe {
        CreateNamedPipeW(
            &HSTRING::from(name),
            flags,
            PIPE_REJECT_REMOTE_CLIENTS | PIPE_TYPE_BYTE,
            MAX + 1,
            65536,
            8192,
            500,
            Some(&security.0),
        )
    })
}

/// 锁和管道的名字。开源版和正式版各用各的，装在一起不会抢
fn names(home: &str, test: Option<&str>) -> Result<(HSTRING, String)> {
    let mut session = 0;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session)? }
    let tail = match test {
        Some(id) => format!("{session}-test-{id}"),
        None => format!("{session}-{}", home.split('\\').next().unwrap_or_default()),
    };
    Ok((
        format!("Local\\fanpai-core-{tail}").into(),
        format!("{}-{tail}", model::PIPE_NAME),
    ))
}
fn say(name: &str, line: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
        {
            return f.write_all(line.as_bytes()).is_ok();
        }
        thread::sleep(Duration::from_millis(20))
    }
    false
}
/// 软件是不是开着。用管理员身份开的那一份碰不得，也算开着
pub fn running(home: &str) -> bool {
    names(home, std::env::var("FANPAI_CORE_TEST").ok().as_deref()).is_ok_and(|(lock, _)| unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &lock) {
            Ok(h) => Handle::new(h).is_ok(),
            Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
        }
    })
}
/// 安装和卸载前让开着的那一份退干净。回 false 是没退成
pub fn stop(home: &str) -> bool {
    if !running(home) {
        return true;
    }
    if !names(home, std::env::var("FANPAI_CORE_TEST").ok().as_deref())
        .is_ok_and(|(_, pipe)| say(&pipe, "{\"cmd\":\"quit\"}\n"))
    {
        return false;
    }
    let until = Instant::now() + Duration::from_secs(8);
    while running(home) {
        if Instant::now() > until {
            return false;
        }
        thread::sleep(Duration::from_millis(50))
    }
    // 看守和界面跟着核心退，给它们一点时间放开文件
    thread::sleep(Duration::from_millis(500));
    true
}

pub fn start(
    tx: Bus,
    home: &str,
    test: Option<&str>,
    show: bool,
) -> Result<Option<(Handle, String)>> {
    let (lock, name) = names(home, test)?;
    let security = Security::current()?;
    let lock = match unsafe { CreateMutexW(Some(&security.0), false, &lock) } {
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            if show && test.is_none() {
                crate::win::tell("软件正用管理员身份开着。点屏幕右下角的小图标打开它。")
            }
            return Ok(None);
        }
        lock => lock?,
    };
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let lock = Handle::new(lock)?;
    if exists {
        if show {
            say(&name, "{\"cmd\":\"show\"}\n");
        }
        return Ok(None);
    }
    let first = create(&name, &security, true)?;
    let address = name.clone();
    thread::spawn(move || {
        if serve(address, first, tx.clone()).is_err() {
            let _ = tx.send(Msg::Quit);
        }
    });
    Ok(Some((lock, name)))
}
fn serve(name: String, mut pipe: Handle, tx: Bus) -> Result<()> {
    let security = Security::current()?;
    let (done, closed) = mpsc::sync_channel(MAX as usize);
    let mut active = 0;
    let mut id = 0u64;
    loop {
        let event = Handle::event()?;
        let mut op = OVERLAPPED {
            hEvent: event.raw(),
            ..Default::default()
        };
        if let Err(e) = unsafe { ConnectNamedPipe(pipe.raw(), Some(&mut op)) } {
            if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                if let Err(error) = finish(pipe.raw(), &op, Err(e), INFINITE) {
                    // A client can close between CreateNamedPipe and ConnectNamedPipe.
                    if [ERROR_NO_DATA, ERROR_BROKEN_PIPE, ERROR_PIPE_NOT_CONNECTED]
                        .iter()
                        .any(|c| c.to_hresult() == error.code())
                    {
                        pipe = create(&name, &security, false)?;
                        continue;
                    }
                    return Err(error);
                }
            }
        }
        while closed.try_recv().is_ok() {
            active -= 1;
        }
        if active == MAX {
            closed.recv().unwrap();
            active -= 1;
        }
        // Keep a server handle alive continuously, including between clients.
        let next = create(&name, &security, false)?;
        let bus = tx.clone();
        let done = done.clone();
        id += 1;
        thread::spawn(move || {
            let _ = connection(id, &pipe, &bus);
            drop(pipe);
            let _ = done.send(());
        });
        active += 1;
        pipe = next;
    }
}
// All buffers and OVERLAPPED storage must outlive cancellation.
fn cancel(h: HANDLE, op: &OVERLAPPED) {
    unsafe {
        let _ = CancelIoEx(h, Some(op));
        let _ = GetOverlappedResult(h, op, &mut 0, true);
    }
}
fn finish(h: HANDLE, op: &OVERLAPPED, r: Result<()>, ms: u32) -> Result<usize> {
    if let Err(e) = r {
        if e.code() != ERROR_IO_PENDING.to_hresult() {
            return Err(e);
        }
        if unsafe { WaitForSingleObject(op.hEvent, ms) } != WAIT_OBJECT_0 {
            cancel(h, op);
            return Err(ERROR_TIMEOUT.into());
        }
    }
    let mut n = 0;
    unsafe { GetOverlappedResult(h, op, &mut n, false)? };
    Ok(n as usize)
}
fn transfer(h: HANDLE, buf: &mut [u8], write: bool, ms: u32) -> Result<usize> {
    let event = Handle::event()?;
    let mut op = OVERLAPPED {
        hEvent: event.raw(),
        ..Default::default()
    };
    let r = unsafe {
        if write {
            WriteFile(h, Some(buf), None, Some(&mut op))
        } else {
            ReadFile(h, Some(buf), None, Some(&mut op))
        }
    };
    finish(h, &op, r, ms)
}
fn send(h: HANDLE, mut bytes: Vec<u8>) -> Result<()> {
    if bytes.len() > LIMIT {
        bytes = br#"{"err":"response_too_large"}"#.to_vec();
    }
    bytes.push(b'\n');
    if transfer(h, &mut bytes, true, 500)? != bytes.len() {
        return Err(ERROR_WRITE_FAULT.into());
    }
    Ok(())
}
pub struct Subscriber {
    pub id: u64,
    pub pid: u32,
    queue: Option<SyncSender<Arc<Vec<u8>>>>,
    ready: Arc<Handle>,
}
impl Subscriber {
    pub fn push(&self, line: &Arc<Vec<u8>>) -> bool {
        self.queue.as_ref().unwrap().try_send(line.clone()).is_ok()
            && unsafe { SetEvent(self.ready.raw()).is_ok() }
    }
}
impl Drop for Subscriber {
    fn drop(&mut self) {
        self.queue.take();
        unsafe {
            let _ = SetEvent(self.ready.raw());
        }
    }
}
fn listen(id: u64, h: HANDLE, tx: &Bus) -> Result<()> {
    let ready = Arc::new(Handle::event()?);
    let (queue, rx) = mpsc::sync_channel(16);
    let eof = Handle::event()?;
    let mut op = OVERLAPPED {
        hEvent: eof.raw(),
        ..Default::default()
    };
    let mut byte = [0u8];
    match unsafe { ReadFile(h, Some(&mut byte), None, Some(&mut op)) } {
        Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {}
        _ => return Ok(()),
    }
    let mut pid = 0;
    unsafe {
        let _ = GetNamedPipeClientProcessId(h, &mut pid);
    }
    let _ = tx.send(Msg::Listen(Subscriber {
        id,
        pid,
        queue: Some(queue),
        ready: ready.clone(),
    }));
    'outer: while unsafe { WaitForMultipleObjects(&[eof.raw(), ready.raw()], false, INFINITE) }
        == WAIT_EVENT(1)
    {
        loop {
            match rx.try_recv() {
                Ok(line) => {
                    if send(h, (*line).clone()).is_err() {
                        break 'outer;
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => break 'outer,
                Err(_) => break,
            }
        }
    }
    cancel(h, &op);
    let _ = tx.send(Msg::Closed(id));
    Ok(())
}
fn connection(id: u64, pipe: &Handle, tx: &Bus) -> Result<()> {
    let h = pipe.raw();
    let mut line = Vec::new();
    let mut buf = [0u8; 8192];
    let start = Instant::now();
    loop {
        let ms = 5000u32.saturating_sub(start.elapsed().as_millis() as u32);
        if ms == 0 {
            return Ok(());
        }
        let n = transfer(h, &mut buf, false, ms)?;
        if n == 0 {
            return Ok(());
        }
        let end = buf[..n].iter().position(|&x| x == b'\n');
        line.extend_from_slice(&buf[..end.unwrap_or(n)]);
        if line.len() > LIMIT || end.is_some() {
            break;
        }
    }
    let mut quit = false;
    let bytes = if line == br#"{"cmd":"show"}"# {
        let _ = tx.send(Msg::Show);
        return Ok(());
    } else if let Some(c) = (line.len() <= LIMIT)
        .then(|| serde_json::from_slice::<Call>(&line).ok())
        .flatten()
    {
        if matches!(c, Call::Listen) {
            return listen(id, h, tx);
        }
        quit = matches!(c, Call::Quit);
        let elevate = matches!(c, Call::Elevate);
        let (reply, rx) = mpsc::sync_channel(1);
        if tx.send(Msg::Request(c, reply)).is_err() {
            return Ok(());
        }
        let Ok(reply) = rx.recv() else { return Ok(()) };
        let result = reply();
        quit |= elevate && result.get("ok").is_some();
        serde_json::to_vec(&result).unwrap()
    } else {
        br#"{"err":"bad_request"}"#.to_vec()
    };
    let result = send(h, bytes);
    if result.is_ok() {
        // Give the client a bounded opportunity to drain the response.
        let _ = transfer(h, &mut buf[..1], false, if quit { 100 } else { 500 });
    }
    if quit {
        let _ = tx.send(Msg::Quit);
    }
    result
}
