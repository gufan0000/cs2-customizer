use std::{
    cell::OnceCell,
    ffi::c_void,
    net::{Ipv4Addr, Ipv6Addr},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{HRESULT, HSTRING, PWSTR},
    Win32::{Networking::WinHttp::*, UI::Shell::UrlCombineW},
};
use Error::{Network, Server};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Network,
    Server,
    TooBig,
    Status(u16),
}

pub struct Response {
    pub status: u16,
    pub url: String,
    pub disposition: Option<String>,
}
pub type Headers = [(&'static str, String)];

pub struct Target<'a> {
    host: &'a str,
    port: u16,
    path: String,
    secure: bool,
}

fn public(ip: Ipv4Addr) -> bool {
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !matches!(
            ip.octets(),
            [0 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [192, 0, 0, _]
                | [192, 88, 99, _]
                | [198, 18 | 19, ..]
        )
}

fn host_ok(host: &str) -> bool {
    if let Some(s) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return s.parse::<Ipv6Addr>().is_ok_and(|ip| {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return public(v4);
            }
            matches!(ip.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    ip.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, ..]
                )
        });
    }
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if let Ok(ip) = h.parse() {
        return public(ip);
    }
    // 单段、八进制及十六进制地址在系统解析器里也可能指向回环地址。
    h.len() <= 253
        && h.contains('.')
        && !h.ends_with(".localhost")
        && !h.ends_with(".local")
        && h.split('.').all(|s| {
            (1..=63).contains(&s.len())
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && !h.split('.').all(|s| {
            s.bytes().all(|b| b.is_ascii_digit())
                || s.strip_prefix("0x")
                    .is_some_and(|n| n.bytes().all(|b| b.is_ascii_hexdigit()))
        })
}

impl<'a> Target<'a> {
    pub fn update(url: &'a str, local: bool) -> Result<Self, Error> {
        Self::parse(url, local, false)
    }
    fn parse(url: &'a str, local: bool, music: bool) -> Result<Self, Error> {
        if url.len() > 4096
            || url.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\')
        {
            return Err(Server);
        }
        let (scheme, rest) = url.split_once("://").ok_or(Server)?;
        let secure = scheme.eq_ignore_ascii_case("https");
        let n = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(n);
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) if !authority.ends_with(']') => {
                if !p.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(Server);
                }
                (h, p.parse::<u16>().ok().filter(|&p| p > 0).ok_or(Server)?)
            }
            _ => (authority, if secure { 443 } else { 80 }),
        };
        let loopback = local && scheme == "http" && host == "127.0.0.1";
        if !(loopback || (secure || music && scheme.eq_ignore_ascii_case("http")) && host_ok(host))
        {
            return Err(Server);
        }
        let path = tail.split('#').next().unwrap_or_default();
        Ok(Self {
            host,
            port,
            secure,
            path: if path.starts_with('/') {
                path.into()
            } else {
                format!("/{path}")
            },
        })
    }
    pub fn is_exe(&self) -> bool {
        self.path
            .split('?')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .ends_with(".exe")
    }
}

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Self, Error> {
        if p.is_null() {
            Err(Network)
        } else {
            Ok(Self(p))
        }
    }
    fn header(&self, key: u32) -> Result<Option<String>, Error> {
        let mut buf = [0u16; 4097];
        let mut size = std::mem::size_of_val(&buf) as u32;
        match unsafe {
            WinHttpQueryHeaders(
                self.0,
                key,
                None,
                Some(buf.as_mut_ptr().cast()),
                &mut size,
                null_mut(),
            )
        } {
            Ok(()) => String::from_utf16(&buf[..size as usize / 2])
                .map(Some)
                .map_err(|_| Server),
            Err(e) if e.code() == HRESULT::from_win32(ERROR_WINHTTP_HEADER_NOT_FOUND) => Ok(None),
            _ => Err(Server),
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

struct Context {
    tx: mpsc::Sender<(u32, u32)>,
    buffer: Vec<u8>,
}

// 取消后仍可能有回调，最后一次关闭通知才归还读缓冲区。
unsafe extern "system" fn notify(
    _: *mut c_void,
    ctx: usize,
    status: u32,
    _: *mut c_void,
    size: u32,
) {
    if ctx == 0 {
        return;
    }
    let ctx = ctx as *mut Context;
    if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        drop(Box::from_raw(ctx));
    } else {
        let _ = (*ctx).tx.send((status, size));
    }
}

pub struct Client<'a> {
    agent: String,
    stop: &'a AtomicBool,
    local: bool,
    deadline: Option<Instant>,
    /// 几个请求共用，网站发的访客标识存在里面，用完就没
    session: OnceCell<Handle>,
}

impl<'a> Client<'a> {
    pub fn update(version: &str, stop: &'a AtomicBool, local: bool) -> Self {
        Self {
            agent: format!("FanPai/{version}"),
            stop,
            local,
            deadline: None,
            session: OnceCell::new(),
        }
    }
    pub fn new(stop: &'a AtomicBool) -> Self {
        let agent = concat!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 ",
            "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
        );
        Self {
            agent: agent.into(),
            stop,
            local: false,
            deadline: Some(Instant::now() + Duration::from_secs(300)),
            session: OnceCell::new(),
        }
    }
    pub fn loopback(stop: &'a AtomicBool) -> Self {
        Self {
            local: true,
            ..Self::new(stop)
        }
    }
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.deadline.is_some_and(|d| Instant::now() >= d)
    }
    pub fn resolve(&self, url: &str) -> Result<String, Error> {
        self.request(url, 0, false, &[], true, |_, _| Ok::<_, Error>(()))
            .map(|r| r.url)
    }
    pub fn get<E: From<Error>>(
        &self,
        start: &str,
        limit: u64,
        json: bool,
        headers: &Headers,
        chunk: impl FnMut(&[u8], Option<u64>) -> Result<(), E>,
    ) -> Result<Response, E> {
        self.request(start, limit, json, headers, false, chunk)
    }
    fn request<E: From<Error>>(
        &self,
        start: &str,
        limit: u64,
        json: bool,
        headers: &Headers,
        resolve: bool,
        mut chunk: impl FnMut(&[u8], Option<u64>) -> Result<(), E>,
    ) -> Result<Response, E> {
        let music = self.deadline.is_some();
        let timeout = if json || resolve { 8000 } else { 30000 };
        let proxy = if self.local {
            WINHTTP_ACCESS_TYPE_NO_PROXY
        } else {
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
        };
        let session = match self.session.get() {
            Some(s) => s,
            None => {
                let ua = HSTRING::from(self.agent.as_str());
                let s = unsafe { WinHttpOpen(&ua, proxy, None, None, WINHTTP_FLAG_ASYNC) };
                let s = Handle::new(s)?;
                self.session.get_or_init(|| s)
            }
        };
        let mut url = start.to_owned();
        let mut seen = Vec::new();
        for _ in 0..=5 {
            let t = Target::parse(&url, self.local, music)?;
            if self.local && (t.secure || t.host != "127.0.0.1") {
                return Err(Server.into());
            }
            if seen.contains(&url) {
                return Err(Server.into());
            }
            seen.push(url.clone());
            if self.cancelled() {
                return Err(Network.into());
            }
            let Pending {
                req,
                _connection,
                rx,
                buf,
            } = Pending::send(session, t, json, headers, music, timeout)?;
            let wait = |expected| loop {
                if self.cancelled() {
                    return Err(Network);
                }
                match rx.recv_timeout(Duration::from_millis(80)) {
                    Ok((event, len)) if event == expected => return Ok(len as usize),
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    _ => return Err(Network),
                }
            };
            wait(WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE)?;
            unsafe { WinHttpReceiveResponse(req.0, null_mut()) }.map_err(|_| Network)?;
            wait(WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE)?;
            let status = req
                .header(WINHTTP_QUERY_STATUS_CODE)?
                .ok_or(Server)?
                .parse::<u16>()
                .map_err(|_| Server)?;
            match status {
                301 | 302 | 303 | 307 | 308 => {
                    url = req.redirect(&url)?;
                    continue;
                }
                200 => (),
                // 自己要了分段才认；都是从头要到尾，长度照常核对
                206 if music && headers.iter().any(|(k, _)| *k == "Range") => (),
                502..=504 if json && !music => {
                    return Ok(Response {
                        status,
                        url,
                        disposition: None,
                    })
                }
                _ if music => return Err(Error::Status(status).into()),
                _ => return Err(Server.into()),
            }
            let response = Response {
                status,
                url,
                disposition: if music {
                    req.header(WINHTTP_QUERY_CONTENT_DISPOSITION).ok().flatten()
                } else {
                    None
                },
            };
            if resolve {
                return Ok(response);
            }
            // 自动解压后只能按实际读取的字节数限量。
            let total = if music && json {
                None
            } else {
                req.header(WINHTTP_QUERY_CONTENT_LENGTH)?
                    .map(|s| s.parse::<u64>())
                    .transpose()
                    .map_err(|_| Server)?
            };
            if total.is_some_and(|n| n > limit) {
                return Err(Error::TooBig.into());
            }
            let mut read = 0;
            loop {
                unsafe { WinHttpReadData(req.0, buf.cast(), 65536, null_mut()) }
                    .map_err(|_| Network)?;
                let n = wait(WINHTTP_CALLBACK_STATUS_READ_COMPLETE)?;
                if n == 0 {
                    return if total.is_some_and(|t| t != read) {
                        Err(Network.into())
                    } else {
                        Ok(response)
                    };
                }
                read += n as u64;
                if read > limit {
                    return Err(Error::TooBig.into());
                }
                if total.is_some_and(|t| read > t) {
                    return Err(Server.into());
                }
                // 收到完成通知后到下次读取前，缓冲区只由当前线程访问。
                chunk(unsafe { std::slice::from_raw_parts(buf, n) }, total)?;
            }
        }
        Err(Server.into())
    }
}

impl Handle {
    fn redirect(&self, url: &str) -> Result<String, Error> {
        let loc = self.header(WINHTTP_QUERY_LOCATION)?.ok_or(Server)?;
        if loc.is_empty()
            || loc.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\')
        {
            return Err(Server);
        }
        let mut out = [0u16; 4097];
        let mut n = out.len() as u32;
        unsafe {
            UrlCombineW(
                &HSTRING::from(url),
                &HSTRING::from(loc),
                Some(PWSTR(out.as_mut_ptr())),
                &mut n,
                0,
            )
        }
        .map_err(|_| Server)?;
        String::from_utf16(&out[..n as usize]).map_err(|_| Server)
    }
}

struct Pending {
    req: Handle,
    _connection: Handle,
    rx: mpsc::Receiver<(u32, u32)>,
    buf: *mut u8,
}
impl Pending {
    fn send(
        session: &Handle,
        t: Target<'_>,
        json: bool,
        extra: &Headers,
        music: bool,
        timeout: i32,
    ) -> Result<Self, Error> {
        let flags = if t.secure {
            WINHTTP_FLAG_SECURE
        } else {
            Default::default()
        };
        let conn =
            unsafe { Handle::new(WinHttpConnect(session.0, &HSTRING::from(t.host), t.port, 0))? };
        let req = unsafe {
            Handle::new(WinHttpOpenRequest(
                conn.0,
                None,
                &HSTRING::from(&t.path),
                None,
                None,
                null(),
                flags,
            ))?
        };
        unsafe { WinHttpSetTimeouts(req.0, timeout, timeout, timeout, timeout) }
            .map_err(|_| Network)?;
        if music && json {
            unsafe {
                WinHttpSetOption(
                    Some(req.0),
                    WINHTTP_OPTION_DECOMPRESSION,
                    Some(&WINHTTP_DECOMPRESSION_FLAG_GZIP.to_ne_bytes()),
                )
            }
            .map_err(|_| Network)?;
        }
        let mut disable = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        if !music {
            disable |= WINHTTP_DISABLE_COOKIES
        }
        let (tx, rx) = mpsc::channel();
        let mut ctx = Box::new(Context {
            tx,
            buffer: vec![0; 65536],
        });
        let buf = ctx.buffer.as_mut_ptr();
        let mask = WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE
            | WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE
            | WINHTTP_CALLBACK_STATUS_READ_COMPLETE
            | WINHTTP_CALLBACK_STATUS_REQUEST_ERROR
            | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING;
        for (key, value) in extra {
            if key.is_empty()
                || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                || value.contains(char::is_control)
            {
                return Err(Server);
            }
            let h = HSTRING::from(format!("{key}: {value}\r\n"));
            unsafe {
                WinHttpAddRequestHeaders(
                    req.0,
                    &h[..],
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                )
            }
            .map_err(|_| Network)?;
        }
        let headers = HSTRING::from("Accept: application/json\r\n");
        unsafe {
            WinHttpSetOption(
                Some(req.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&disable.to_ne_bytes()),
            )
            .map_err(|_| Network)?;
            if WinHttpSetStatusCallback(req.0, Some(notify), mask, 0).is_some() {
                return Err(Network);
            }
            let ptr = Box::into_raw(ctx) as usize;
            if WinHttpSetOption(
                Some(req.0),
                WINHTTP_OPTION_CONTEXT_VALUE,
                Some(&ptr.to_ne_bytes()),
            )
            .is_err()
            {
                drop(Box::from_raw(ptr as *mut Context));
                return Err(Network);
            }
            WinHttpSendRequest(req.0, json.then_some(&headers[..]), None, 0, 0, ptr)
                .map_err(|_| Network)?;
        }

        Ok(Self {
            req,
            _connection: conn,
            rx,
            buf,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn policies_are_separate() {
        let http = "http://example.org/music";
        assert!(Target::update(http, false).is_err());
        assert!(Target::parse(http, false, true).is_ok());
        for private in ["http://127.0.0.1", "https://10.0.0.1", "http://[::1]"] {
            assert!(Target::update(private, false).is_err());
            assert!(Target::parse(private, false, true).is_err());
        }
    }
    #[test]
    fn deadline_applies_before_send() {
        let stop = AtomicBool::new(false);
        let mut c = Client::loopback(&stop);
        c.deadline = Some(Instant::now());
        assert_eq!(c.resolve("http://127.0.0.1/"), Err(Network));
    }
}
