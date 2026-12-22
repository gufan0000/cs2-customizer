mod files;
mod http;
mod policy;

use http::Client;
use policy::Package;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Idle,
    Checking,
    Ready,
    Getting { percent: u8 },
    Got,
    Failed(Why),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub version: Option<String>,
    pub notes: Vec<String>,
    pub must: bool,
    pub can_get: bool,
    pub page: Option<String>,
    pub step: Step,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    Network,
    Server,
    Disk,
    Checksum,
    Launch,
}

const JSON_LIMIT: u64 = 512 * 1024;
const WEEK: u64 = 604800;
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn cached(dir: &Path, current: &str, time: u64) -> Option<(Info, Option<Package>)> {
    let mut buf = Vec::new();
    fs::File::open(dir.join("policy.json"))
        .ok()?
        .take(JSON_LIMIT * 2 + 1)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() as u64 > JSON_LIMIT * 2 {
        return None;
    }
    let v: Value = serde_json::from_slice(&buf).ok()?;
    if time.checked_sub(v["cached_at"].as_u64()?)? > WEEK {
        return None;
    }
    policy::parse(&v["policy"], v["backup"].as_bool()?, current).ok()
}

fn check(client: &Client, urls: &[String; 2], dir: &Path) -> Result<(Info, Option<Package>), Why> {
    let mut error = Why::Network;
    for (idx, url) in urls.iter().enumerate() {
        let backup = idx == 1;
        let response = client.json(url, JSON_LIMIT);
        if client.stop.load(Ordering::Relaxed) {
            return Err(Why::Network);
        }
        let result =
            response.and_then(|v| policy::parse(&v, backup, client.version).map(|p| (v, p)));
        match result {
            Ok((v, p)) => {
                // 缓存原策略以便软件升级后按新的当前版本重新判定。
                let cache = json!({"cached_at":now(),"backup":backup,"policy":v});
                let _ = files::replace(dir, "policy.json.part", "policy.json", |f| {
                    f.write_all(cache.to_string().as_bytes())
                        .map_err(|_| Why::Disk)
                });
                return Ok(p);
            }
            Err(e) => error = e,
        }
    }
    cached(dir, client.version, now()).ok_or(error)
}

struct Shared {
    dir: PathBuf,
    state: Mutex<(Info, Option<String>)>,
    stop: AtomicBool,
}
enum Command {
    Check,
    Download,
    Stop,
}
pub struct Updater {
    shared: Arc<Shared>,
    tx: mpsc::SyncSender<Command>,
    done: Mutex<mpsc::Receiver<()>>,
}
impl Updater {
    pub fn start(
        urls: [String; 2],
        current: &str,
        dir: &Path,
        on: impl Fn(Info) + Send + 'static,
    ) -> io::Result<Self> {
        if !policy::valid(current) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let dir = dir.join("update");
        files::prepare(&dir)?;
        let info = Info {
            version: None,
            notes: vec![],
            must: false,
            can_get: false,
            page: None,
            step: Step::Idle,
        };
        let shared = Arc::new(Shared {
            dir,
            state: Mutex::new((info, None)),
            stop: AtomicBool::new(false),
        });
        let (tx, rx) = mpsc::sync_channel(2);
        let (finish, done) = mpsc::channel();
        let worker = shared.clone();
        let current = current.to_owned();
        thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                worker.run(urls, current, rx, on);
                let _ = finish.send(());
            })?;
        Ok(Self {
            shared,
            tx,
            done: Mutex::new(done),
        })
    }
    pub fn check(&self) {
        let _ = self.tx.try_send(Command::Check);
    }
    pub fn download(&self) {
        let _ = self.tx.try_send(Command::Download);
    }
    pub fn info(&self) -> Info {
        self.shared.state.lock().unwrap().0.clone()
    }
    pub fn package(&self) -> Result<PathBuf, Why> {
        let hash = self
            .shared
            .state
            .lock()
            .unwrap()
            .1
            .clone()
            .ok_or(Why::Disk)?;
        files::verify(&self.shared.dir, &hash, &self.shared.stop)
    }
}
impl Drop for Updater {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        let _ = self.tx.try_send(Command::Stop);
        // 外部回调也可能阻塞，退出不能无限等待。
        let _ = self
            .done
            .get_mut()
            .unwrap()
            .recv_timeout(Duration::from_millis(600));
    }
}

impl Shared {
    fn run(
        &self,
        urls: [String; 2],
        current: String,
        rx: mpsc::Receiver<Command>,
        on: impl Fn(Info),
    ) {
        let client = Client {
            version: &current,
            stop: &self.stop,
        };
        let mut next = Instant::now() + Duration::from_secs(10);
        let mut package: Option<Package> = None;
        let mut info = self.state.lock().unwrap().0.clone();
        let publish = |i: &Info, p: &Option<Package>| {
            if self.stop.load(Ordering::Relaxed) {
                return;
            }
            let hash = p
                .as_ref()
                .filter(|_| i.step == Step::Got)
                .map(|p| p.hash.clone());
            *self.state.lock().unwrap() = (i.clone(), hash);
            on(i.clone());
        };
        while !self.stop.load(Ordering::Relaxed) {
            let cmd = rx.recv_timeout(next.saturating_duration_since(Instant::now()));
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            match cmd {
                Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(Command::Download) => {
                    let Some(p) = &package else { continue };
                    if info.step == Step::Got
                        && files::verify(&self.dir, &p.hash, &self.stop).is_ok()
                    {
                        continue;
                    }
                    let mut progress = |percent| {
                        info.step = Step::Getting { percent };
                        publish(&info, &package);
                    };
                    progress(0);
                    info.step = match files::download(&self.dir, &client, p, progress) {
                        Ok(()) => Step::Got,
                        Err(e) => Step::Failed(e),
                    };
                }
                _ => {
                    let manual = cmd.is_ok();
                    if manual {
                        let mut checking = info.clone();
                        checking.step = Step::Checking;
                        publish(&checking, &package);
                    } else {
                        next = Instant::now() + Duration::from_secs(6 * 3600);
                    }
                    match check(&client, &urls, &self.dir) {
                        Ok((mut updated, p)) => {
                            if info.version != updated.version || p != package {
                                if files::prepare(&self.dir).is_err() {
                                    updated.step = Step::Failed(Why::Disk);
                                }
                            } else if info.step == Step::Got {
                                updated.step = Step::Got;
                            }
                            package = p;
                            info = updated;
                        }
                        Err(e) if manual => info.step = Step::Failed(e),
                        Err(_) => continue,
                    }
                }
            }
            publish(&info, &package);
        }
    }
}

#[cfg(test)]
mod tests;
