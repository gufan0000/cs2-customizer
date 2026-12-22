//! 登录后可能被重定向到精选网格。只在专用抖音窗口首次显示后尝试一次，失败保留原页。
use super::browser::Job;
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    fs,
    path::Path,
    ptr::null,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};
use windows::{
    core::{w, HSTRING},
    Win32::{NetworkManagement::IpHelper::*, Networking::WinHttp::*},
};

fn listener(port: u16, job: &Job) -> bool {
    // 资料夹里的端口文件可能来自上次运行，不能单凭它连接调试服务。
    let mut rows = vec![0u32; 16384];
    let mut size = (rows.len() * 4) as u32;
    unsafe {
        if GetExtendedTcpTable(
            Some(rows.as_mut_ptr().cast()),
            &mut size,
            false,
            2,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        ) != 0
        {
            return false;
        }
    }
    rows[1..].chunks_exact(6).take(rows[0] as usize).any(|r| {
        r[1].to_ne_bytes() == [127, 0, 0, 1] && u16::from_be(r[2] as u16) == port && job.owns(r[5])
    })
}

pub(super) struct Adjustment(Arc<AtomicBool>);
impl Drop for Adjustment {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub(super) fn adjust(profile: &Path, job: &Job) -> Option<Adjustment> {
    let file = fs::read_to_string(profile.join("DevToolsActivePort")).ok()?;
    let mut lines = file.lines();
    let port = lines.next()?.parse().ok()?;
    let path = lines.next()?;
    let guid = path.strip_prefix("/devtools/browser/")?;
    if guid.len() != 36
        || !guid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        || !listener(port, job)
    {
        return None;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let guard = Adjustment(cancel.clone());
    let path = path.to_owned();
    // 调试端点卡住时不能拖住复活；隐藏会撤销后续点击，关闭作业会断开连接。
    thread::Builder::new()
        .name("afterlife-feed".into())
        .spawn(move || {
            let _ = click(port, &path, cancel);
        })
        .ok()?;
    Some(guard)
}

struct Http(*mut c_void);
impl Http {
    fn new(p: *mut c_void) -> Option<Self> {
        if p.is_null() {
            None
        } else {
            Some(Self(p))
        }
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

struct Page {
    socket: Http,
    session: Option<String>,
    id: u32,
    cancel: Arc<AtomicBool>,
}
impl Page {
    fn call(&mut self, method: &str, params: Value) -> Option<Value> {
        if self.cancel.load(Ordering::Acquire) {
            return None;
        }
        self.id += 1;
        let mut request = json!({"id":self.id,"method":method,"params":params});
        if let Some(session) = &self.session {
            request["sessionId"] = json!(session);
        }
        unsafe {
            if WinHttpWebSocketSend(
                self.socket.0,
                WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE,
                Some(request.to_string().as_bytes()),
            ) != 0
            {
                return None;
            }
            let mut bytes = Vec::new();
            let mut block = [0u8; 8192];
            for _ in 0..128 {
                let mut n = 0;
                let mut kind = WINHTTP_WEB_SOCKET_BUFFER_TYPE::default();
                if WinHttpWebSocketReceive(
                    self.socket.0,
                    block.as_mut_ptr().cast(),
                    block.len() as u32,
                    &mut n,
                    &mut kind,
                ) != 0
                {
                    return None;
                }
                bytes.extend_from_slice(&block[..n as usize]);
                if kind == WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE {
                    continue;
                }
                if kind != WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE {
                    return None;
                }
                let packet: Value = serde_json::from_slice(&bytes).ok()?;
                if packet["id"] == self.id {
                    return packet.get("result").cloned();
                }
                bytes.clear();
            }
        }
        None
    }
}

pub(super) fn landing(url: &str) -> bool {
    url.split(['?', '#']).next() == Some("https://www.douyin.com/jingxuan")
}

fn click(port: u16, path: &str, cancel: Arc<AtomicBool>) -> Option<()> {
    unsafe {
        let client = Http::new(WinHttpOpen(
            w!("afterlife"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(client.0, 300, 300, 300, 500).ok()?;
        let conn = Http::new(WinHttpConnect(client.0, w!("127.0.0.1"), port, 0))?;
        let req = Http::new(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &HSTRING::from(path),
            None,
            None,
            null(),
            WINHTTP_OPEN_REQUEST_FLAGS(0),
        ))?;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
        )
        .ok()?;
        WinHttpSetOption(Some(req.0), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None).ok()?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).ok()?;
        let socket = Http::new(WinHttpWebSocketCompleteUpgrade(req.0, None))?;
        let mut page = Page {
            socket,
            session: None,
            id: 0,
            cancel,
        };
        let targets = page.call("Target.getTargets", json!({}))?;
        let mut pages = targets["targetInfos"]
            .as_array()?
            .iter()
            .filter(|t| t["type"] == "page");
        let target = pages.next()?;
        if pages.next().is_some() || !landing(target["url"].as_str()?) {
            return None;
        }
        let attached = page.call(
            "Target.attachToTarget",
            json!({"targetId":target["targetId"],"flatten":true}),
        )?;
        page.session = Some(attached["sessionId"].as_str()?.to_owned());
        page.call("DOM.enable", json!({}))?;
        page.call("DOM.getDocument", json!({"depth":1}))?;
        let result=page.call("DOM.performSearch",json!({"query":"//*[self::a or self::span or self::li or self::div or self::p][normalize-space(.)='推荐']"}))?;
        let count = result["resultCount"].as_u64()?;
        if !(1..=32).contains(&count) {
            return None;
        }
        let nodes = page.call(
            "DOM.getSearchResults",
            json!({"searchId":result["searchId"],"fromIndex":0,"toIndex":count}),
        )?;
        for id in nodes["nodeIds"].as_array()?.iter().rev() {
            let Some(model) = page.call("DOM.getBoxModel", json!({"nodeId":id})) else {
                continue;
            };
            let b = &model["model"]["content"];
            let x = (b[0].as_f64()? + b[4].as_f64()?) / 2.;
            let y = (b[1].as_f64()? + b[5].as_f64()?) / 2.;
            if !(0.0..200.).contains(&x) || y < 0. {
                continue;
            }
            // 登录框等遮挡时不能误点覆盖物。
            let hit = page.call("DOM.getNodeForLocation", json!({"x":x as i32,"y":y as i32}))?;
            if hit["nodeId"] != *id {
                continue;
            }
            for event in ["mousePressed", "mouseReleased"] {
                page.call(
                    "Input.dispatchMouseEvent",
                    json!({"type":event,"x":x,"y":y,"button":"left","clickCount":1}),
                )?;
            }
            break;
        }
    }
    Some(())
}
