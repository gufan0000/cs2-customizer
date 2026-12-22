//! 和自己开的浏览器说话：收起时让网页暂停，弹出时接着播。
//! 抖音第二次打开会跳到精选网格，偶尔还会停在出错页。替玩家点到「推荐」、刷新一次，看到视频就收手。
use super::browser::Job;
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    fs,
    path::Path,
    ptr::null,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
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

fn endpoint(profile: &Path, job: &Job) -> Option<(u16, String)> {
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
    Some((port, path.to_owned()))
}

/// 收起时记下哪些在播、停掉；弹出时只接着放这些，玩家自己暂停的不碰。
/// 不用媒体键：浏览器把「播放」「暂停」都当切换，还会晚到。
pub(super) fn play(profile: &Path, job: &Job, on: bool) -> Option<Adjustment> {
    let (port, path) = endpoint(profile, job)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let guard = Adjustment(cancel.clone());
    // 有的网站把播放器嵌在框架里；同源的框架在这里一起管，不同源的另算一个目标
    let each = if on {
        "if(v.fanpai){v.fanpai=false;v.play()}"
    } else {
        "if(!v.paused){v.fanpai=true;v.pause()}"
    };
    let script = format!(
        "(function f(d){{if(!d)return;for(const v of d.querySelectorAll('video,audio')){{{each}}}for(const i of d.querySelectorAll('iframe'))try{{f(i.contentDocument)}}catch{{}}}})(document)"
    );
    let run = move |cancel: &Arc<AtomicBool>| {
        let mut page = Page::open(port, &path, cancel)?;
        let mut ok = true;
        for target in page.targets(&["page", "iframe"])? {
            ok &= page.attach(&target).is_some()
                && page
                    .call("Runtime.evaluate", json!({ "expression": script }))
                    .is_some();
        }
        ok.then_some(())
    };
    thread::Builder::new()
        .name("afterlife-play".into())
        .spawn(move || {
            // 一次只办一件，免得旧的「接着播」晚到，盖掉新的「暂停」
            static TURN: Mutex<()> = Mutex::new(());
            let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
            // 整机正忙时可能超时，重复做一遍没有害处
            for _ in 0..4 {
                if cancel.load(Ordering::Acquire) || run(&cancel).is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(200));
            }
        })
        .ok()?;
    Some(guard)
}

pub(super) fn adjust(profile: &Path, job: &Job, done: Arc<AtomicBool>) -> Option<Adjustment> {
    let (port, path) = endpoint(profile, job)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let guard = Adjustment(cancel.clone());
    // 调试端点卡住时不能拖住复活；隐藏会撤销后续点击，关闭作业会断开连接。
    thread::Builder::new()
        .name("afterlife-feed".into())
        .spawn(move || {
            let start = Instant::now();
            let mut tries = 0;
            while !cancel.load(Ordering::Acquire) && start.elapsed() < Duration::from_secs(30) {
                let slow = start.elapsed() > Duration::from_secs(15);
                match look(port, &path, &cancel, slow && tries == 0) {
                    Some(Seen::Video) => {
                        done.store(true, Ordering::Release);
                        break;
                    }
                    Some(Seen::Fixed) => {
                        tries += 1;
                        // 点几次都不行就别再打扰
                        if tries == 4 {
                            break;
                        }
                        thread::sleep(Duration::from_millis(1500));
                    }
                    _ => thread::sleep(Duration::from_millis(500)),
                }
            }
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
    // 连着的时候都得留着
    _keep: [Http; 3],
    session: Option<String>,
    id: u32,
    cancel: Arc<AtomicBool>,
}
/// 看了一眼页面之后
enum Seen {
    Video,
    /// 点了推荐，或者刷新了
    Fixed,
    Loading,
}
impl Page {
    fn open(port: u16, path: &str, cancel: &Arc<AtomicBool>) -> Option<Self> {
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
            Some(Self {
                socket,
                _keep: [req, conn, client],
                session: None,
                id: 0,
                cancel: cancel.clone(),
            })
        }
    }
    fn targets(&mut self, kinds: &[&str]) -> Option<Vec<Value>> {
        let all = self.call("Target.getTargets", json!({}))?;
        let all = all["targetInfos"].as_array()?;
        Some(
            all.iter()
                .filter(|t| kinds.iter().any(|k| t["type"] == *k))
                .cloned()
                .collect(),
        )
    }
    fn attach(&mut self, target: &Value) -> Option<()> {
        self.session = None;
        let r = self.call(
            "Target.attachToTarget",
            json!({"targetId":target["targetId"],"flatten":true}),
        )?;
        self.session = Some(r["sessionId"].as_str()?.to_owned());
        Some(())
    }
    /// 找到几个，最多给 32 个
    fn find(&mut self, query: &str) -> Option<Vec<Value>> {
        let r = self.call("DOM.performSearch", json!({ "query": query }))?;
        let n = r["resultCount"].as_u64()?;
        if n == 0 {
            return Some(vec![]);
        }
        let r = self.call(
            "DOM.getSearchResults",
            json!({"searchId":r["searchId"],"fromIndex":0,"toIndex":n.min(32)}),
        )?;
        r["nodeIds"].as_array().cloned()
    }
    fn recommend(&mut self) -> Option<Seen> {
        let nodes = self.find("//*[self::a or self::span or self::li or self::div or self::p][normalize-space(.)='推荐']")?;
        for id in nodes.iter().rev() {
            let Some(model) = self.call("DOM.getBoxModel", json!({ "nodeId": id })) else {
                continue;
            };
            let b = &model["model"]["content"];
            let x = (b[0].as_f64()? + b[4].as_f64()?) / 2.;
            let y = (b[1].as_f64()? + b[5].as_f64()?) / 2.;
            if !(0.0..200.).contains(&x) || y < 0. {
                continue;
            }
            // 登录框等遮挡时不能误点覆盖物。
            let hit = self.call("DOM.getNodeForLocation", json!({"x":x as i32,"y":y as i32}))?;
            if hit["nodeId"] != *id {
                continue;
            }
            for event in ["mousePressed", "mouseReleased"] {
                self.call(
                    "Input.dispatchMouseEvent",
                    json!({"type":event,"x":x,"y":y,"button":"left","clickCount":1}),
                )?;
            }
            // 挪开，不然左下角一直挂着网址
            self.call(
                "Input.dispatchMouseEvent",
                json!({"type":"mouseMoved","x":x + 200.,"y":y}),
            )?;
            return Some(Seen::Fixed);
        }
        Some(Seen::Loading)
    }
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

fn look(port: u16, path: &str, cancel: &Arc<AtomicBool>, slow: bool) -> Option<Seen> {
    let mut page = Page::open(port, path, cancel)?;
    let targets = page.targets(&["page"])?;
    let [target] = &targets[..] else { return None };
    let url = target["url"].as_str()?;
    if !url.starts_with("https://www.douyin.com/") {
        return None;
    }
    let landed = landing(url);
    page.attach(target)?;
    page.call("DOM.enable", json!({}))?;
    page.call("DOM.getDocument", json!({"depth":1}))?;
    if landed {
        return page.recommend();
    }
    if !page.find("//video")?.is_empty() {
        return Some(Seen::Video);
    }
    // 正在登录的不能刷新，会把刚填的冲掉
    let stuck = slow
        && page
            .find("//input[contains(@placeholder,'手机号')]")?
            .is_empty();
    if stuck || !page.find("//*[text()='服务器出现问题']")?.is_empty() {
        page.call("Page.reload", json!({}))?;
        return Some(Seen::Fixed);
    }
    Some(Seen::Loading)
}
