use crate::{import_legacy, normalize};
use model::*;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{self, Cursor, Read},
    path::Path,
};

#[derive(Debug)]
pub enum FileError {
    NotOurs,
    TooNew,
    Broken,
    Io(io::Error),
}
use FileError::*;

const LIMIT: u64 = 4 * 1024 * 1024;
fn parse(bytes: &[u8]) -> Result<Value, FileError> {
    if bytes.len() as u64 > LIMIT {
        return Err(Broken);
    }
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).map_err(|_| Broken)
}
fn version(v: &Value, max: u64) -> Result<(), FileError> {
    match v.as_u64() {
        Some(n) if n > max => Err(TooNew),
        Some(1..) => Ok(()),
        _ => Err(Broken),
    }
}
pub fn export_xchr(c: &Crosshair) -> Vec<u8> {
    serde_json::to_vec(&json!({"format":"fanpai_xchr","version":1,"crosshair":c})).unwrap()
}
pub fn import_xchr(bytes: &[u8], now: &Crosshair) -> Result<Crosshair, FileError> {
    let v = parse(bytes)?;
    let mut c = now.clone();
    if let Some(format) = v.get("format") {
        if format != "fanpai_xchr" {
            return Err(NotOurs);
        }
        version(&v["version"], 1)?;
        let mut merged = serde_json::to_value(now).unwrap();
        let fields = v["crosshair"].as_object().ok_or(Broken)?;
        if !fields.keys().any(|k| merged.get(k).is_some()) {
            return Err(Broken);
        }
        merged.as_object_mut().unwrap().extend(fields.clone());
        c = serde_json::from_value(merged).map_err(|_| Broken)?;
    } else {
        let points = v
            .get("crosshair_data")
            .ok_or(NotOurs)?
            .as_array()
            .ok_or(Broken)?;
        if points.len() > 961 {
            return Err(Broken);
        }
        let mut grid = [[b'0'; 31]; 31];
        let mut edge = 30;
        for point in points {
            let [x, y]: [usize; 2] = serde_json::from_value(point.clone()).map_err(|_| Broken)?;
            if x > 30 || y > 30 {
                return Err(Broken);
            }
            edge = edge.max(x.max(y) + 1);
            grid[y][x] = b'1';
        }
        c.custom = grid[..edge]
            .iter()
            .map(|r| String::from_utf8(r[..edge].to_vec()).unwrap())
            .collect();
        c.shape = CrosshairShape::Custom;
    }
    let drawn = !c.custom.is_empty();
    let mut s = Settings {
        crosshair: c,
        ..Default::default()
    };
    normalize(&mut s);
    if drawn && s.crosshair.custom.is_empty() {
        return Err(Broken);
    }
    Ok(s.crosshair)
}

// 导入和导出共用一张表，个人项在反序列化前替换，连错误类型也不会影响接收方。
fn personal(v: &mut Value, local: Option<&Value>) {
    for (group, keys) in [
        (
            "general",
            &[
                "gameDir",
                "steamId",
                "gsiPort",
                "autostart",
                "keepRunning",
                "bigText",
                "calmUi",
                "onboarded",
                "debugLog",
            ][..],
        ),
        ("music", &["playlists", "current"]),
        ("soundboard", &["slots", "microphone"]),
        ("afterlife", &["browser", "url", "platform"]),
        ("magnifier", &["baseSens"]),
        ("", &["mapKits"]),
    ] {
        let (dst, src) = if group.is_empty() {
            (&mut *v, local)
        } else {
            if v.get(group).is_none() {
                v[group] = json!({})
            }
            (&mut v[group], local.map(|s| &s[group]))
        };
        if let Some(map) = dst.as_object_mut() {
            for &key in keys {
                if let Some(src) = src {
                    map.insert(key.into(), src[key].clone());
                } else {
                    map.remove(key);
                }
            }
        }
    }
}
pub fn export_kit(name: &str, s: &Settings) -> Vec<u8> {
    let mut v = serde_json::to_value(s).unwrap();
    personal(&mut v, None);
    serde_json::to_vec(&json!({"format":"fanpai_kit","version":1,"name":name,"settings":v}))
        .unwrap()
}

fn unzip(bytes: &[u8]) -> Result<Value, FileError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Broken)?;
    if zip.len() > 256 || zip.has_duplicate_names() {
        return Err(Broken);
    }
    zip.validate_header_consistency().map_err(|_| Broken)?;
    let mut left = LIMIT;
    let mut bundle = None;
    let mut title = Value::Null;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| Broken)?;
        let name = std::str::from_utf8(entry.name_raw())
            .map_err(|_| Broken)?
            .replace('\\', "/");
        if entry.is_symlink()
            || entry.encrypted()
            || name.contains(':')
            || name
                .strip_suffix('/')
                .unwrap_or(&name)
                .split('/')
                .any(|p| p.is_empty() || p.ends_with(['.', ' ']) || p.chars().any(char::is_control))
        {
            return Err(Broken);
        }
        let size = entry.size();
        left = left.checked_sub(size).ok_or(Broken)?;
        let mut data = vec![];
        entry
            .take(size + 1)
            .read_to_end(&mut data)
            .map_err(|_| Broken)?;
        if data.len() as u64 != size {
            return Err(Broken);
        }
        match name.as_str() {
            "bundle.json" => bundle = Some(parse(&data)?),
            "manifest.json" => {
                if let Ok(meta) = parse(&data) {
                    title = meta["title"].clone()
                }
            }
            _ => {}
        }
    }
    Ok(json!({"name":title,"bundle":bundle.ok_or(NotOurs)?}))
}

fn legacy(bundle: &Value, now: &Settings) -> Result<Settings, FileError> {
    if bundle["schema"] != "fanpai_preset_bundle" {
        return Err(NotOurs);
    }
    version(&bundle["schema_version"], 2)?;
    let items = bundle["items"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 7)
        .ok_or(Broken)?;
    let mut s = now.clone();
    for item in items {
        let p = &item["payload"];
        let kind = item["type"].as_str().ok_or(Broken)?;
        let prefixes: &[&str] = match kind {
            "hud_rules" => &["hud_"],
            "screen_effects" => &["screen_"],
            "special_sound" => &["grenade_", "round_", "health_warning_", "c4_"],
            "crosshair" => &["crosshair_"],
            "flash" => &["flash_"],
            "magnifier" => &["magnifier"],
            "viewmodel" => &["viewmodel_"],
            _ => return Err(Broken),
        };
        let mut raw = json!({});
        for (k, v) in p.as_object().ok_or(Broken)? {
            if prefixes.iter().any(|pre| k.starts_with(pre)) {
                raw[k] = v.clone()
            }
        }
        let (old, report) = import_legacy(&raw);
        if report.settings == 0 {
            return Err(Broken);
        }
        match kind {
            "hud_rules" => s.hud = old.hud,
            "screen_effects" => s.effects = old.effects,
            "special_sound" => {
                let death = s.cues.death.take();
                s.cues = old.cues;
                s.cues.on |= now.cues.on && death.is_some();
                s.cues.death = death;
            }
            "crosshair" => s.crosshair = old.crosshair,
            "flash" => s.flash = old.flash,
            "magnifier" => {
                s.magnifier = old.magnifier;
                s.magnifier.base_sens = now.magnifier.base_sens
            }
            "viewmodel" => s.viewmodel = old.viewmodel,
            _ => unreachable!(),
        }
    }
    Ok(s)
}
pub fn import_kit(path: &Path, now: &Settings) -> Result<(String, Settings), FileError> {
    let mut bytes = vec![];
    File::open(path)
        .map_err(Io)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(Io)?;
    if bytes.len() as u64 > LIMIT {
        return Err(Broken);
    }
    let mut v = if bytes.starts_with(b"PK") {
        unzip(&bytes)?
    } else {
        parse(&bytes)?
    };
    let mut s = if let Some(format) = v.get("format") {
        if format != "fanpai_kit" {
            return Err(NotOurs);
        }
        version(&v["version"], 1)?;
        let mut data = v["settings"].take();
        // serde 也接受按字段顺序排列的数组，不能让它绕过按键过滤。
        if !data.is_object()
            || v["name"].as_str().is_none()
            || ["general", "music", "soundboard", "afterlife", "magnifier"]
                .iter()
                .any(|k| data.get(*k).is_some_and(|v| !v.is_object()))
        {
            return Err(Broken);
        }
        if let Some(n) = data.get("version") {
            version(n, SETTINGS_VERSION.into())?
        }
        personal(&mut data, Some(&serde_json::to_value(now).unwrap()));
        serde_json::from_value(data).map_err(|_| Broken)?
    } else {
        legacy(v.get("bundle").unwrap_or(&v), now)?
    };
    normalize(&mut s);
    let name = v["name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| path.file_stem()?.to_str())
        .ok_or(Broken)?;
    Ok((name.into(), s))
}
