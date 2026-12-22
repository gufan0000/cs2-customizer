mod names;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    },
};
use Why::*;

#[derive(Debug, PartialEq, Eq)]
pub enum Why {
    NotLink,
    Unsupported(&'static str),
    Paid,
    Gone,
    Network,
    /// 平台不肯给，换个时间再试也没用
    Refused,
    TooBig,
    NotAudio,
    Disk,
    Stopped,
}
impl From<net::Error> for Why {
    fn from(e: net::Error) -> Self {
        match e {
            net::Error::TooBig => TooBig,
            net::Error::Status(404 | 410) => Gone,
            net::Error::Status(402) => Paid,
            // B 站的风控回 412 和 567
            net::Error::Status(401 | 403 | 412 | 451 | 567) => Refused,
            _ => Network,
        }
    }
}
impl From<io::Error> for Why {
    fn from(_: io::Error) -> Self {
        Disk
    }
}

pub struct Source {
    /// 同一首歌的几个地址，前一个下不动就换下一个
    pub urls: Vec<String>,
    pub headers: Vec<(&'static str, String)>,
    pub title: String,
    pub artist: String,
    pub seconds: u32,
}
pub trait Site: Send + Sync {
    /// 告诉用户可以去哪儿复制链接。认得链接、但多半下不来的不报名字
    fn name(&self) -> Option<&'static str>;
    fn find(&self, link: &str, net: &net::Client) -> Option<Result<Source, Why>>;
}
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Got {
    pub file: PathBuf,
    pub title: String,
    pub artist: String,
    pub seconds: u32,
    #[serde(skip)]
    pub link: String,
}

const LIMIT: u64 = 100 * 1024 * 1024;
const INDEX: &str = "songs.json";
type Index = BTreeMap<String, Got>;
static COMMIT: Mutex<()> = Mutex::new(());

fn load(dir: &Path) -> Result<Index, Why> {
    match fs::read(dir.join(INDEX)) {
        Ok(data) => serde_json::from_slice(&data).map_err(|_| Disk),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Index::new()),
        Err(_) => Err(Disk),
    }
}
fn cached(dir: &Path, index: &Index, link: &str) -> Option<Got> {
    let mut got = index.get(link)?.clone();
    if got.file.file_name()? != got.file.as_os_str() || got.file.to_str()?.contains(':') {
        return None;
    }
    got.link = link.into();
    got.file = dir.join(got.file);
    got.file.is_file().then_some(got)
}

struct Temp(PathBuf);
impl Temp {
    fn new(dir: &Path) -> io::Result<(Self, File)> {
        static ID: AtomicUsize = AtomicUsize::new(0);
        loop {
            let path = dir.join(format!(
                ".song-{}-{}.part",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            match File::create_new(&path) {
                Ok(f) => return Ok((Self(path), f)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn save(dir: &Path, tmp: &Temp, mut got: Got, ext: &str, stop: &AtomicBool) -> Result<Got, Why> {
    let _lock = COMMIT.lock().map_err(|_| Disk)?;
    check(stop)?;
    let mut index = load(dir)?;
    if let Some(hit) = cached(dir, &index, &got.link) {
        return Ok(hit);
    }
    let stem = names::stem(&got.artist, &got.title);
    for i in 1.. {
        let suffix = if i == 1 {
            String::new()
        } else {
            format!(" ({i})")
        };
        got.file = format!("{stem}{suffix}.{ext}").into();
        if !dir.join(&got.file).try_exists()? {
            break;
        }
    }
    index.insert(got.link.clone(), got.clone());
    let (manifest, mut out) = Temp::new(dir)?;
    serde_json::to_writer(&mut out, &index).map_err(|_| Disk)?;
    out.sync_all()?;
    drop(out);
    check(stop)?;
    got.file = dir.join(&got.file);
    fs::rename(&tmp.0, &got.file)?;
    if fs::rename(&manifest.0, dir.join(INDEX)).is_err() {
        let _ = fs::remove_file(&got.file);
        return Err(Disk);
    }
    Ok(got)
}
fn check(stop: &AtomicBool) -> Result<(), Why> {
    if stop.load(Ordering::Relaxed) {
        Err(Stopped)
    } else {
        Ok(())
    }
}

pub fn fetch(
    dir: &Path,
    text: &str,
    sites: &[Box<dyn Site>],
    stop: &AtomicBool,
    on: &dyn Fn(u8),
) -> Result<Got, Why> {
    let result = download(dir, text, sites, stop, on);
    if result.is_ok() {
        on(100)
    } else {
        check(stop)?
    }
    result
}
fn download(
    dir: &Path,
    text: &str,
    sites: &[Box<dyn Site>],
    stop: &AtomicBool,
    on: &dyn Fn(u8),
) -> Result<Got, Why> {
    check(stop)?;
    let link = names::first(text).ok_or(NotLink)?;
    {
        let _lock = COMMIT.lock().map_err(|_| Disk)?;
        if let Some(hit) = cached(dir, &load(dir)?, &link) {
            return Ok(hit);
        }
    }
    #[cfg(test)]
    let client = net::Client::loopback(stop);
    #[cfg(not(test))]
    let client = net::Client::new(stop);
    let source = sites
        .iter()
        .find_map(|site| site.find(&link, &client))
        .transpose()?;
    let direct = source.is_none();
    let src = match source {
        Some(s) => s,
        None if names::direct(&link) => Source {
            urls: vec![link.clone()],
            headers: vec![],
            title: String::new(),
            artist: String::new(),
            seconds: 0,
        },
        None => return Err(NotLink),
    };
    check(stop)?;
    fs::create_dir_all(dir)?;
    // 上次下到一半就退出了软件，留下的半截文件没有用
    for f in fs::read_dir(dir)?.flatten() {
        let name = f.file_name();
        let name = name.to_string_lossy();
        let mine = format!(".song-{}-", std::process::id());
        if name.starts_with(".song-") && name.ends_with(".part") && !name.starts_with(&mine) {
            let _ = fs::remove_file(f.path());
        }
    }
    let mut last = 0;
    on(0);
    let mut got = Err(Gone);
    for url in &src.urls {
        let (tmp, mut out) = Temp::new(dir)?;
        let mut count = 0;
        let response = client.get(url, LIMIT, false, &src.headers, |data, total| {
            out.write_all(data)?;
            count += data.len() as u64;
            if let Some(n) = total {
                let p = (100 * count / n).min(99) as u8;
                if p > last {
                    on(p);
                    last = p
                }
            }
            Ok::<_, Why>(())
        });
        check(stop)?;
        got = response.and_then(|r| {
            out.sync_all()?;
            Ok((tmp, r))
        });
        if !matches!(got, Err(Network | Refused | Gone)) {
            break;
        }
    }
    let (tmp, response) = got?;
    let ext = names::format(&tmp.0)?.ok_or(NotAudio)?;
    // 容器标识无法区分 Ogg Opus 和 Vorbis，交给实际播放器试解首帧。
    if player::songs(std::slice::from_ref(&tmp.0)).is_empty() {
        return Err(NotAudio);
    }
    let title = if direct {
        names::title(&link, response.disposition.as_deref())
    } else {
        src.title
    };
    save(
        dir,
        &tmp,
        Got {
            file: PathBuf::new(),
            title,
            artist: src.artist,
            seconds: src.seconds,
            link,
        },
        ext,
        stop,
    )
}
