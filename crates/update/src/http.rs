use super::Why::{self, Network, Server};
use std::{
    ffi::c_void,
    net::{Ipv4Addr, Ipv6Addr},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use windows::{
    core::{HRESULT, HSTRING, PWSTR},
    Win32::{Networking::WinHttp::*, UI::Shell::UrlCombineW},
};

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
    pub fn parse(url: &'a str) -> Result<Self, Why> {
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
        #[cfg(test)]
        let local = scheme == "http" && host == "127.0.0.1";
        #[cfg(not(test))]
        let local = false;
        if !(local || secure && host_ok(host)) {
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
    fn new(p: *mut c_void) -> Result<Self, Why> {
        if p.is_null() {
            Err(Network)
        } else {
            Ok(Self(p))
        }
    }
    fn header(&self, key: u32) -> Result<Option<String>, Why> {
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
    pub version: &'a str,
    pub stop: &'a AtomicBool,
}

impl Client<'_> {
    pub fn json(&self, url: &str, limit: u64) -> Result<serde_json::Value, Why> {
        let mut bytes = Vec::new();
        for attempt in 0..=2 {
            if attempt == 2 {
                for _ in 0..6 {
                    if self.stop.load(Ordering::Relaxed) {
                        return Err(Network);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            bytes.clear();
            let result = self.get(url, limit, true, |data, _| {
                bytes.extend_from_slice(data);
                Ok(())
            });
            match result {
                Ok(200) => {
                    return serde_json::from_slice(
                        bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes),
                    )
                    .map_err(|_| Server)
                }
                Ok(502..=504) | Err(Network)
                    if attempt < 2 && !self.stop.load(Ordering::Relaxed) =>
                {
                    continue
                }
                Err(e) => return Err(e),
                _ => return Err(Server),
            }
        }
        Err(Network)
    }

    pub fn get(
        &self,
        start: &str,
        limit: u64,
        json: bool,
        mut chunk: impl FnMut(&[u8], Option<u64>) -> Result<(), Why>,
    ) -> Result<u16, Why> {
        let timeout = if json { 8000 } else { 30000 };
        #[cfg(test)]
        let proxy = WINHTTP_ACCESS_TYPE_NO_PROXY;
        #[cfg(not(test))]
        let proxy = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let ua = HSTRING::from(format!("FanPai/{}", self.version));
        let session =
            unsafe { Handle::new(WinHttpOpen(&ua, proxy, None, None, WINHTTP_FLAG_ASYNC))? };
        unsafe { WinHttpSetTimeouts(session.0, timeout, timeout, timeout, timeout) }
            .map_err(|_| Network)?;
        let mut url = start.to_owned();
        let mut seen = Vec::new();
        for _ in 0..=5 {
            let t = Target::parse(&url)?;
            #[cfg(test)]
            if t.secure {
                return Err(Server);
            }
            if seen.contains(&url) {
                return Err(Server);
            }
            seen.push(url.clone());
            if self.stop.load(Ordering::Relaxed) {
                return Err(Network);
            }
            let Pending {
                req,
                _connection,
                rx,
                buf,
            } = Pending::send(&session, t, json)?;
            let wait = |expected| loop {
                if self.stop.load(Ordering::Relaxed) {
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
                502..=504 if json => return Ok(status),
                _ => return Err(Server),
            }
            let total = req
                .header(WINHTTP_QUERY_CONTENT_LENGTH)?
                .map(|s| s.parse::<u64>())
                .transpose()
                .map_err(|_| Server)?;
            if total.is_some_and(|n| n > limit) {
                return Err(Server);
            }
            let mut read = 0;
            loop {
                unsafe { WinHttpReadData(req.0, buf.cast(), 65536, null_mut()) }
                    .map_err(|_| Network)?;
                let n = wait(WINHTTP_CALLBACK_STATUS_READ_COMPLETE)?;
                if n == 0 {
                    return if total.is_some_and(|t| t != read) {
                        Err(Network)
                    } else {
                        Ok(status)
                    };
                }
                read += n as u64;
                if read > limit || total.is_some_and(|t| read > t) {
                    return Err(Server);
                }
                // 收到完成通知后到下次读取前，缓冲区只由当前线程访问。
                chunk(unsafe { std::slice::from_raw_parts(buf, n) }, total)?;
            }
        }
        Err(Server)
    }
}

impl Handle {
    fn redirect(&self, url: &str) -> Result<String, Why> {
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
    fn send(session: &Handle, t: Target<'_>, json: bool) -> Result<Self, Why> {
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
        let disable =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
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
