//! 设置窗口。自己不管任何功能，只把界面的话转给核心；关窗就整个退出。
#![windows_subsystem = "windows"]

use std::{
    fs::OpenOptions,
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{
    http::{header, Response, StatusCode},
    Emitter, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, ProcessFailedEventHandler};
use windows::{
    core::{w, HSTRING},
    Win32::{
        System::Threading::CREATE_NO_WINDOW,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

type Pipe = BufReader<std::fs::File>;

fn open(first: &str) -> io::Result<Pipe> {
    let name = std::env::var(model::PIPE_ENV).map_err(io::Error::other)?;
    let mut tries = 0;
    let mut file = loop {
        match OpenOptions::new().read(true).write(true).open(&name) {
            Ok(f) => break f,
            // 核心正在接别的连接（ERROR_PIPE_BUSY）
            Err(e) if e.raw_os_error() == Some(231) && tries < 100 => {
                tries += 1;
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    };
    file.write_all(first.as_bytes())?;
    file.write_all(b"\n")?;
    Ok(BufReader::new(file))
}

fn ask(body: &str) -> Result<Value, String> {
    let gone = |_| "软件的后台没有在运行。关掉这个窗口，重新打开软件".to_string();
    let mut line = String::new();
    open(body).map_err(gone)?.read_line(&mut line).map_err(gone)?;
    let mut v: Value = serde_json::from_str(&line).map_err(|e| gone(e.into()))?;
    match v.get("err").and_then(Value::as_str) {
        Some(e) => Err(e.into()),
        None => Ok(v["ok"].take()),
    }
}

#[tauri::command(async)]
fn call(body: String) -> Result<String, String> {
    // 界面传来的必须是一行认得的命令，别的一律不往核心送
    let call: model::Call = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    ask(&serde_json::to_string(&call).map_err(|e| e.to_string())?).map(|v| v.to_string())
}

#[tauri::command(async)]
fn choose(window: WebviewWindow, folder: bool) -> Vec<PathBuf> {
    let d = rfd::FileDialog::new().set_parent(&window);
    if folder {
        d.pick_folder().into_iter().collect()
    } else {
        d.pick_files().unwrap_or_default()
    }
}

#[tauri::command(async)]
fn choose_save(window: WebviewWindow, name: String) -> Option<PathBuf> {
    let ext = name.rsplit_once('.').map(|v| v.1.to_owned()).unwrap_or_default();
    rfd::FileDialog::new().set_parent(&window).add_filter("帆派助手的文件", &[ext]).set_file_name(name).save_file()
}

#[tauri::command]
fn open_url(url: String) {
    if url.starts_with("https://") || url.starts_with("http://") {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    }
}

/// `fan://localhost/icon/<风格>/<文件>` 是击杀图标素材，`fan://localhost/flash/<名字>` 是闪光图。文件在哪由核心说了算
fn asset(path: &str) -> Option<(Vec<u8>, &'static str)> {
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    let call = match parts.next()? {
        "icon" => model::Call::IconFile { style: unescape(parts.next()?)?, name: unescape(parts.next()?)? },
        "flash" => model::Call::FlashFile { name: unescape(parts.next()?)? },
        _ => return None,
    };
    let v = ask(&serde_json::to_string(&call).ok()?).ok()?;
    let file = PathBuf::from(v.as_str()?);
    let mime = match file.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "json" => "application/json",
        _ => return None,
    };
    Some((std::fs::read(file).ok()?, mime))
}
fn unescape(s: &str) -> Option<String> {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Size {
    w: f64,
    h: f64,
    max: bool,
}
fn data_dir() -> PathBuf {
    std::env::var_os("FANPAI_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}
fn save_size(w: &tauri::Window) -> Option<()> {
    let max = w.is_maximized().ok()?;
    let file = data_dir().join("window.json");
    let scale = w.scale_factor().ok()?;
    let mut s = w.inner_size().ok()?.to_logical::<f64>(scale);
    if max {
        // 最大化时别把铺满的尺寸当成平时的尺寸
        if let Some(old) = load_size() {
            s = (old.w, old.h).into();
        }
    }
    std::fs::write(file, serde_json::to_vec(&Size { w: s.width, h: s.height, max }).ok()?).ok()
}
fn load_size() -> Option<Size> {
    serde_json::from_slice(&std::fs::read(data_dir().join("window.json")).ok()?).ok()
}

/// 网页那部分是单独的进程，电脑太忙时可能被系统结束掉，不管的话窗口就一直是空的。
/// 页面没了就重新载入；整个浏览器内核没了，或者一分钟内反复出事，就退出，让核心重新开窗
fn revive(win: &WebviewWindow) -> tauri::Result<()> {
    win.with_webview(|v| unsafe {
        let Ok(view) = v.controller().CoreWebView2() else { return };
        let mut last: Vec<Instant> = vec![];
        let handler = ProcessFailedEventHandler::create(Box::new(move |view, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(a) = args {
                a.ProcessFailedKind(&mut kind)?;
            }
            last.retain(|t| t.elapsed() < Duration::from_secs(60));
            match (kind, view) {
                (COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, Some(view)) if last.len() < 3 => {
                    last.push(Instant::now());
                    view.Reload()
                }
                (COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED | COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, _) => std::process::exit(model::UI_BROKEN),
                _ => Ok(()),
            }
        }));
        let _ = view.add_ProcessFailed(&handler, &mut 0);
    })
}

fn main() {
    if std::env::var_os(model::PIPE_ENV).is_none() {
        // 直接点开的：叫醒核心，由它来开窗
        if let Ok(me) = std::env::current_exe() {
            // 装好以后核心叫软件自己的名字，旧版留下的快捷方式才接得上
            let core = ["帆派助手.exe", "fanpai-core.exe"].map(|n| me.with_file_name(n)).into_iter().find(|p| p.exists());
            let _ = core.map(|p| Command::new(p).creation_flags(CREATE_NO_WINDOW.0).spawn());
        }
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![call, choose, choose_save, open_url])
        .register_asynchronous_uri_scheme_protocol("fan", |_, req, reply| {
            let path = req.uri().path().to_owned();
            thread::spawn(move || {
                let r = Response::builder().header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*");
                reply.respond(match asset(&path) {
                    Some((body, mime)) => r.header(header::CONTENT_TYPE, mime).body(body),
                    None => r.status(StatusCode::NOT_FOUND).body(vec![]),
                }.unwrap_or_default());
            });
        })
        .setup(|app| {
            let size = load_size().unwrap_or(Size { w: 1280., h: 820., max: false });
            let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title(std::env::var("FANPAI_NAME").unwrap_or_default())
                .inner_size(size.w.max(900.), size.h.max(640.))
                .min_inner_size(900., 640.)
                .center()
                // 贴准心分享码要读剪贴板，不开就会弹浏览器的询问框
                .enable_clipboard_access()
                .decorations(false)
                .shadow(true)
                .background_color(tauri::window::Color(10, 9, 12, 255))
                .data_directory(data_dir().join("webview"))
                .maximized(size.max)
                .build()?;
            revive(&win)?;
            let handle = app.handle().clone();
            let _ = thread::Builder::new().name("push".into()).spawn(move || {
                if let Ok(pipe) = open(r#"{"cmd":"listen"}"#) {
                    for line in pipe.lines().map_while(Result::ok) {
                        // 核心要这个窗口露面：用户又点了一次图标
                        if line == r#"{"type":"show"}"# {
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        } else {
                            let _ = handle.emit("push", line);
                        }
                    }
                }
                // 核心没了，这个窗口也没有用了
                handle.exit(0);
            });
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { .. } = e {
                save_size(w);
            }
        })
        .build(tauri::generate_context!())
        .expect("界面启动失败")
        .run(|app, e| {
            if let tauri::RunEvent::WindowEvent { event: WindowEvent::Destroyed, .. } = e {
                app.exit(0);
            }
        });
}
