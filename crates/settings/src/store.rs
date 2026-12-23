use crate::normalize;
use model::{
    proto::Snapshot,
    settings::{Settings, SETTINGS_VERSION},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fmt,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// 用户自己存的和软件自动存的各算各的，谁也挤不掉谁
const MANUAL: usize = 20;
const AUTO: usize = 10;
const FILE: &str = "settings.json";

#[derive(Debug)]
pub enum Opened {
    Existing,
    Fresh,
    Repaired { backup: PathBuf },
}
#[derive(Debug)]
pub enum SetError {
    Stale,
    Io(io::Error),
}
impl From<io::Error> for SetError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl fmt::Display for SetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stale => f.write_str("设置已更新，请重新读取"),
            Self::Io(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for SetError {}

fn retry<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for ms in [10, 20, 40, 80, 160] {
        match op() {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::WouldBlock
                ) || matches!(e.raw_os_error(), Some(32 | 33)) =>
            {
                thread::sleep(Duration::from_millis(ms))
            }
            result => return result,
        }
    }
    op()
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn unique(dir: &Path, kind: &str) -> PathBuf {
    let mut n = now().as_nanos();
    loop {
        let path = dir.join(format!("{kind}-{n}.json"));
        if !path.exists() {
            return path;
        }
        n += 1;
    }
}

/// 写到一半断电、硬盘满了，原来的文件都还在
pub fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = unique(path.parent().unwrap(), "writing");
    let mut file = File::create_new(&tmp)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| retry(|| fs::rename(&tmp, path)));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn save(path: &Path, data: &impl Serialize) -> io::Result<()> {
    write_file(path, &serde_json::to_vec_pretty(data)?)
}

fn future(raw: &Value) -> bool {
    raw["version"]
        .as_u64()
        .is_some_and(|v| v > SETTINGS_VERSION as u64)
}

// 高版本可能添加枚举成员或修改单个字段类型。只跳过无法解析的最小子树。
fn salvage(root: &mut Value, path: &mut String, v: &Value) {
    let slot = root.pointer_mut(path).unwrap();
    *slot = v.clone();
    if Settings::deserialize(&*root).is_ok() {
        return;
    }
    let len = path.len();
    if let Some(map) = v.as_object() {
        *root.pointer_mut(path).unwrap() = serde_json::json!({});
        for (k, value) in map {
            root.pointer_mut(path).unwrap()[k] = Value::Null;
            path.push('/');
            path.push_str(&k.replace('~', "~0").replace('/', "~1"));
            salvage(root, path, value);
            path.truncate(len);
            if Settings::deserialize(&*root).is_err() {
                root.pointer_mut(path)
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .remove(k);
            }
        }
    } else if let Some(items) = v.as_array() {
        *root.pointer_mut(path).unwrap() = Value::Array(vec![]);
        for item in items {
            let array = root.pointer_mut(path).unwrap().as_array_mut().unwrap();
            path.push_str(&format!("/{}", array.len()));
            array.push(Value::Null);
            salvage(root, path, item);
            path.truncate(len);
            if Settings::deserialize(&*root).is_err() {
                root.pointer_mut(path)
                    .unwrap()
                    .as_array_mut()
                    .unwrap()
                    .pop();
            }
        }
    }
}

fn decode(raw: &mut Value) -> io::Result<Settings> {
    if !raw.is_object() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut s = match Settings::deserialize(&*raw) {
        Ok(s) => s,
        Err(_) if future(raw) => {
            let mut good = Value::Null;
            salvage(&mut good, &mut String::new(), raw);
            Settings::deserialize(good)?
        }
        Err(e) => return Err(e.into()),
    };
    // 已知版本用归一化结果更新原始树，避免下次保存又写回无效值。
    // 高版本保留无法识别的值，直到用户实际修改对应字段。
    if future(raw) {
        normalize(&mut s);
    } else {
        let before = serde_json::to_value(&s)?;
        normalize(&mut s);
        merge(raw, &before, &serde_json::to_value(&s)?);
    }
    Ok(s)
}

// 用上次可见的字段做差异比较，保留未知子字段，同时允许删除已知字典项。
fn merge(raw: &mut Value, old: &Value, new: &Value) {
    if old == new && !raw.is_null() {
        return;
    }
    match (raw, old, new) {
        (Value::Object(dst), Value::Object(before), Value::Object(after)) => {
            for k in before.keys() {
                if !after.contains_key(k) {
                    dst.remove(k);
                }
            }
            for (k, v) in after {
                if let (Some(prev), Some(out)) = (before.get(k), dst.get_mut(k)) {
                    merge(out, prev, v)
                } else {
                    dst.insert(k.clone(), v.clone());
                }
            }
        }
        (Value::Array(dst), Value::Array(before), Value::Array(after)) => {
            let original = std::mem::take(dst);
            for (i, v) in after.iter().enumerate() {
                let index = ["when", "path", "name"]
                    .iter()
                    .find(|k| v.get(**k).is_some())
                    .map_or(Some(i), |k| before.iter().position(|p| p[*k] == v[*k]));
                if let Some(j) = index.filter(|&j| j < before.len() && j < original.len()) {
                    let mut item = original[j].clone();
                    merge(&mut item, &before[j], v);
                    dst.push(item)
                } else {
                    dst.push(v.clone())
                }
            }
        }
        (dst, _, v) => *dst = v.clone(),
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    meta: Snapshot,
    settings: Value,
}

pub struct Store {
    dir: PathBuf,
    rev: u32,
    current: Settings,
    raw: Value,
    original: Option<Vec<u8>>,
}

impl Store {
    pub fn open(dir: &Path) -> io::Result<(Self, Opened)> {
        fs::create_dir_all(dir)?;
        let path = dir.join(FILE);
        let mut store = Self {
            dir: dir.into(),
            rev: 0,
            current: Settings::default(),
            raw: Value::Null,
            original: None,
        };
        let state = match retry(|| fs::read(&path)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Opened::Fresh,
            Err(e) => return Err(e),
            Ok(bytes) => {
                if let Some((raw, s)) = serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .and_then(|mut v| decode(&mut v).ok().map(|s| (v, s)))
                {
                    if future(&raw) {
                        store.original = Some(bytes);
                    }
                    store.raw = raw;
                    store.current = s;
                    return Ok((store, Opened::Existing));
                }
                let backup = unique(dir, "broken");
                retry(|| fs::rename(&path, &backup))?;
                Opened::Repaired { backup }
            }
        };
        store.raw = serde_json::to_value(&store.current)?;
        save(&path, &store.raw)?;
        Ok((store, state))
    }
    pub fn get(&self) -> (u32, &Settings) {
        (self.rev, &self.current)
    }
    pub fn set(&mut self, base: u32, mut s: Settings) -> Result<u32, SetError> {
        if base != self.rev {
            return Err(SetError::Stale);
        }
        s.version = self.current.version;
        normalize(&mut s);
        let mut raw = self.raw.clone();
        merge(
            &mut raw,
            &serde_json::to_value(&self.current)?,
            &serde_json::to_value(&s)?,
        );
        self.commit(raw, s)
    }
    fn commit(&mut self, raw: Value, s: Settings) -> Result<u32, SetError> {
        if let Some(bytes) = &self.original {
            write_file(&unique(&self.dir, "future"), bytes)?;
        }
        save(&self.dir.join(FILE), &raw)?;
        self.original = None;
        self.current = s;
        self.raw = raw;
        self.rev = self.rev.wrapping_add(1);
        Ok(self.rev)
    }
    pub fn keep_legacy(&self, raw: &Value) -> io::Result<()> {
        save(&self.dir.join("legacy.json"), raw)
    }
    fn read_snapshot(&self, id: &str) -> io::Result<Saved> {
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let path = self.dir.join(format!("snapshot-{id}.json"));
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let saved: Saved = serde_json::from_slice(&retry(|| fs::read(&path))?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if saved.meta.id != id {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(saved)
    }
    pub fn load_snapshot(&self, id: &str) -> io::Result<Settings> {
        let saved = self.read_snapshot(id)?;
        let s: Settings = serde_json::from_value(saved.settings)?;
        if s.version > SETTINGS_VERSION {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(s)
    }
    pub fn rename_snapshot(&self, id: &str, name: &str) -> io::Result<()> {
        let mut saved = self.read_snapshot(id)?;
        saved.meta.name = name.into();
        save(&self.dir.join(format!("snapshot-{id}.json")), &saved)
    }
    pub fn update_snapshot(&mut self, id: &str) -> io::Result<()> {
        let mut saved = self.read_snapshot(id)?;
        self.write_snapshot(&saved.meta.name, true, saved.settings, Some(id))?;
        saved.settings = self.raw.clone();
        saved.meta.at = now().as_secs() as u32;
        save(&self.dir.join(format!("snapshot-{id}.json")), &saved)
    }
    pub fn delete_snapshot(&self, id: &str) -> io::Result<()> {
        self.read_snapshot(id)?;
        retry(|| fs::remove_file(self.dir.join(format!("snapshot-{id}.json"))))
    }
    fn list(&self) -> io::Result<Vec<Snapshot>> {
        let mut list = vec![];
        for entry in fs::read_dir(&self.dir)? {
            let name = entry?.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|s| s.strip_prefix("snapshot-")?.strip_suffix(".json"))
            {
                match self.read_snapshot(id) {
                    Ok(saved) => list.push(saved.meta),
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::InvalidData
                                | io::ErrorKind::InvalidInput
                                | io::ErrorKind::UnexpectedEof
                        ) =>
                    {
                        continue
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        list.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(list)
    }
    pub fn snapshots(&self) -> Vec<Snapshot> {
        let mut list = self.list().unwrap_or_default();
        // 更新过的方案也算新的
        list.sort_by(|a, b| b.at.cmp(&a.at));
        list
    }
    pub fn take_snapshot(&mut self, name: &str, auto: bool) -> io::Result<Snapshot> {
        self.write_snapshot(name, auto, self.raw.clone(), None)
    }
    /// 把另一份设置直接存成方案，不动现在用的
    pub fn add_snapshot(&mut self, name: &str, s: &Settings) -> io::Result<Snapshot> {
        self.write_snapshot(name, false, serde_json::to_value(s)?, None)
    }
    fn write_snapshot(
        &mut self,
        name: &str,
        auto: bool,
        settings: Value,
        keep: Option<&str>,
    ) -> io::Result<Snapshot> {
        let list = self.list()?;
        let same = list.iter().filter(|s| s.auto == auto).count();
        if !auto && same >= MANUAL {
            return Err(io::Error::other(format!(
                "最多存 {MANUAL} 份，先删掉用不着的"
            )));
        }
        let remove = if auto {
            (same + 1).saturating_sub(AUTO)
        } else {
            0
        };
        let oldest: Vec<_> = list
            .iter()
            .rev()
            .filter(|s| s.auto && Some(s.id.as_str()) != keep)
            .take(remove)
            .collect();
        let time = now();
        let last = list
            .first()
            .and_then(|s| u128::from_str_radix(&s.id, 16).ok())
            .unwrap_or_default();
        let n = time
            .as_nanos()
            .max(last.checked_add(1).ok_or(io::ErrorKind::InvalidData)?);
        let id = format!("{n:032x}");
        let path = self.dir.join(format!("snapshot-{id}.json"));
        let meta = Snapshot {
            id,
            name: name.into(),
            at: time.as_secs() as u32,
            auto,
        };
        save(
            &path,
            &Saved {
                meta: meta.clone(),
                settings,
            },
        )?;
        for s in oldest {
            retry(|| fs::remove_file(self.dir.join(format!("snapshot-{}.json", s.id))))?;
        }
        Ok(meta)
    }
    pub fn restore(&mut self, id: &str) -> Result<u32, SetError> {
        let mut saved = self.read_snapshot(id)?;
        let s = decode(&mut saved.settings)?;
        self.take_snapshot("恢复前", true)?;
        self.commit(saved.settings, s)
    }
}
impl From<serde_json::Error> for SetError {
    fn from(e: serde_json::Error) -> Self {
        Self::Io(e.into())
    }
}
