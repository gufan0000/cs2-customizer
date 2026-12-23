mod keys;
use keys::*;
use std::{
    io,
    mem::size_of,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Instant,
};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        UI::{
            Input::{KeyboardAndMouse::*, *},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Debug)]
pub struct Press {
    pub key: String,
    pub down: bool,
    pub at: Instant,
}

#[derive(Default)]
struct State {
    watch: Vec<(Key, String)>,
    down: Vec<u16>,
    active: Vec<Key>,
}

impl State {
    fn devices(&self) -> [bool; 2] {
        [
            self.watch.iter().any(|(k, _)| k.vk > 6 || k.mods != 0),
            self.watch.iter().any(|(k, _)| k.vk <= 6),
        ]
    }
    fn event(&mut self, vk: u16, down: bool, out: &mut Vec<Press>) {
        if down {
            if self.down.contains(&vk) {
                return;
            }
            self.down.push(vk);
        } else {
            self.down.retain(|v| *v != vk);
        }
        let mut mods = 0;
        for (i, k) in MODS.iter().enumerate() {
            if self.down.contains(k) || self.down.contains(&(k + 1)) {
                mods |= 1 << i
            }
        }
        for &(key, ref name) in &self.watch {
            let start = down && key.vk == vk && (vk <= 6 && key.mods == 0 || key.mods == mods);
            if start {
                self.active.push(key)
            } else if !down
                && (key.vk == vk || key.mods & mods != key.mods)
                && self.active.contains(&key)
            {
                self.active.retain(|k| *k != key);
            } else {
                continue;
            }
            out.push(Press {
                key: name.clone(),
                down: start,
                at: Instant::now(),
            })
        }
    }
    fn mouse(&mut self, flags: u16, out: &mut Vec<Press>) {
        for (i, vk) in MOUSE.into_iter().enumerate() {
            for bit in 0..2 {
                if flags & (1 << (i * 2 + bit)) != 0 {
                    self.event(vk, bit == 0, out)
                }
            }
        }
    }
}

fn register(hwnd: HWND, old: [bool; 2], new: [bool; 2]) -> io::Result<()> {
    let mut changes = Vec::new();
    for (i, usage) in [6, 2].into_iter().enumerate() {
        if old[i] != new[i] {
            changes.push(RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: usage,
                dwFlags: if new[i] {
                    RIDEV_INPUTSINK
                } else {
                    RIDEV_REMOVE
                },
                hwndTarget: if new[i] { hwnd } else { HWND::default() },
            });
        }
    }
    if !changes.is_empty() {
        unsafe { RegisterRawInputDevices(&changes, size_of::<RAWINPUTDEVICE>() as u32)? }
    }
    Ok(())
}

const TAG: u32 = 0x46505359;
fn raw(msg: &MSG, state: &Mutex<State>, out: &mut Vec<Press>) -> bool {
    let mut data = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    unsafe {
        if GetRawInputData(
            HRAWINPUT(msg.lParam.0 as _),
            RID_INPUT,
            Some((&raw mut data).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        ) == u32::MAX
        {
            return false;
        }
        match RID_DEVICE_INFO_TYPE(data.header.dwType) {
            RIM_TYPEMOUSE => {
                let flags = data.data.mouse.Anonymous.Anonymous.usButtonFlags;
                if flags & 1023 == 0 {
                    return false;
                } else {
                    state.lock().unwrap().mouse(flags, out)
                }
            }
            // 鼠标宏、改键软件发的键没有设备号，也要认；只跳过自己发的
            RIM_TYPEKEYBOARD => {
                let k = data.data.keyboard;
                if k.ExtraInformation != TAG && k.VKey != 255 && (k.Flags & 4 == 0 || k.VKey == 19)
                {
                    state
                        .lock()
                        .unwrap()
                        .event(keyboard(k), k.Flags & 1 == 0, out);
                }
            }
            _ => (),
        }
        true
    }
}

pub struct Listener {
    window: isize,
    state: Arc<Mutex<State>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Listener {
    pub fn start(on: impl Fn(Press) + Send + 'static) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let worker = thread::Builder::new().spawn(move || unsafe {
            let hwnd = match CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                None,
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    let _ = tx.send(Err(io::Error::from(e)));
                    return;
                }
            };
            let _ = tx.send(Ok(hwnd.0 as isize));
            let mut msg = MSG::default();
            let mut out = Vec::new();
            let mut timer = false;
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                match msg.message {
                    WM_INPUT => {
                        if !raw(&msg, &shared, &mut out) {
                            DispatchMessageW(&msg);
                            continue;
                        }
                    }
                    WM_TIMER => {
                        // 跨桌面时可能漏掉 break，不能让下次按下永远被当成重复。
                        let mut s = shared.lock().unwrap();
                        for vk in s.down.clone() {
                            if !(Key { vk, mods: 0 }).held() {
                                s.event(vk, false, &mut out)
                            }
                        }
                        if s.down.is_empty() {
                            let _ = KillTimer(Some(hwnd), 1);
                            timer = false;
                        }
                    }
                    WM_APP => break,
                    _ => (),
                }
                DispatchMessageW(&msg);
                if msg.message == WM_INPUT
                    && !timer
                    && (!out.is_empty() || !shared.lock().unwrap().down.is_empty())
                {
                    timer = SetTimer(Some(hwnd), 1, 50, None) != 0;
                }
                for p in out.drain(..) {
                    on(p)
                }
            }
            let _ = DestroyWindow(hwnd);
        })?;
        let window = rx.recv().map_err(io::Error::other)??;
        Ok(Self {
            window,
            state,
            worker: Some(worker),
        })
    }

    pub fn running(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| !w.is_finished())
    }
    pub fn watch(&self, keys: &[String]) -> Vec<String> {
        let mut bad = Vec::new();
        let mut s = self.state.lock().unwrap();
        let old = s.devices();
        let mut watch = Vec::new();
        for name in keys {
            let lower = name.to_ascii_lowercase();
            if let Some(k) = Key::parse(&lower) {
                if !watch.iter().any(|(key, _)| *key == k) {
                    watch.push((k, lower))
                }
            } else {
                bad.push(name.clone())
            }
        }
        let mut next = State {
            watch,
            ..Default::default()
        };
        let devices = next.devices();
        if register(HWND(self.window as _), old, devices).is_err() {
            return keys.to_vec();
        }
        next.active = s
            .active
            .iter()
            .copied()
            .filter(|k| next.watch.iter().any(|w| w.0 == *k))
            .collect();
        next.down = s
            .down
            .iter()
            .copied()
            .filter(|v| devices[usize::from(*v <= 6)])
            .collect();
        if devices[0] && !old[0] {
            for vk in (160..=165).chain([91, 92]) {
                if unsafe { GetAsyncKeyState(vk) } < 0 {
                    next.down.push(vk as u16)
                }
            }
        }
        *s = next;
        bad
    }

    pub fn held(key: &str) -> bool {
        Key::parse(&key.to_ascii_lowercase()).is_some_and(Key::held)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.watch(&[]);
        unsafe {
            let _ = PostMessageW(Some(HWND(self.window as _)), WM_APP, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.worker.take() {
            if t.thread().id() != thread::current().id() {
                let _ = t.join();
            }
        }
    }
}

/// 按下和松开都发出去
pub fn tap(key: &str) -> io::Result<()> {
    send(key, &[true, false])
}
/// 只按下或只松开。按下之后一定要记得松开
pub fn press(key: &str, down: bool) -> io::Result<()> {
    send(key, &[down])
}
fn send(key: &str, steps: &[bool]) -> io::Result<()> {
    let key = Key::parse(&key.to_ascii_lowercase())
        .filter(|k| k.mods == 0 && k.vk > 6)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let ext = match key.vk {
        NUM_ENTER | 33..=40 | 45 | 46 | 111 | 144 | 163 | 165 => KEYEVENTF_EXTENDEDKEY,
        _ => Default::default(),
    };
    let all: Vec<INPUT> = steps
        .iter()
        .map(|down| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(key.vk & 255),
                    // 游戏按扫描码认键
                    wScan: unsafe { MapVirtualKeyW(u32::from(key.vk & 255), MAPVK_VK_TO_VSC) }
                        as u16,
                    dwFlags: if *down { ext } else { ext | KEYEVENTF_KEYUP },
                    dwExtraInfo: TAG as usize,
                    ..Default::default()
                },
            },
        })
        .collect();
    unsafe {
        let size = size_of::<INPUT>() as i32;
        let sent = SendInput(&all, size) as usize;
        if sent == all.len() {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        // 按下了却没松开，补一次
        if sent > 0 {
            SendInput(&all[sent..], size);
        }
        Err(e)
    }
}
#[cfg(test)]
mod tests;
