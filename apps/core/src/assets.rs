use super::*;
use library::StyleError;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

pub fn plain(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.trim() == name
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && !matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !matches!(
            base.as_bytes(),
            [b'C', b'O', b'M', b'0'..=b'9'] | [b'L', b'P', b'T', b'0'..=b'9']
        )
}

// 同名替换文件也要让缩略图和声音缓存失效。目录遍历和排序都在请求线程。
fn stamp(dir: &Path, depth: u8, h: &mut DefaultHasher) {
    let mut entries: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Ok(meta) = entry.metadata() else { continue };
        let path = entry.path();
        if meta.is_dir() && depth > 0 && !meta.is_symlink() {
            stamp(&path, depth - 1, h)
        } else if meta.is_file()
            && path.extension().is_some_and(|ext| {
                [
                    "mp3", "wav", "ogg", "png", "jpg", "jpeg", "gif", "webp", "bmp", "tga", "tif",
                    "tiff", "apng", "json",
                ]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
            })
        {
            path.hash(h);
            meta.len().hash(h);
            meta.modified().ok().hash(h);
        }
    }
}
pub struct Scan {
    pub lib: library::Library,
    pub stamp: u64,
}
impl Scan {
    pub fn new(roots: &[PathBuf]) -> Box<Self> {
        let lib = library::Library::scan(roots);
        let mut hash = DefaultHasher::new();
        for root in roots {
            for sub in [
                "audio",
                "kill_icons",
                "flash_audio",
                "flash_images",
                "kill1-1",
                "kill1-2",
                "kill1-3",
                "kill1-4",
                "kill1-5",
            ] {
                stamp(&root.join(sub), 5, &mut hash);
            }
        }
        Box::new(Self {
            lib,
            stamp: hash.finish(),
        })
    }
}
fn aim_folder(root: &Path, map: Option<&str>) -> Result<PathBuf, StyleError> {
    let map = map.filter(|v| !v.is_empty());
    if map.is_some_and(|name| !plain(name)) {
        return Err(StyleError::BadName);
    }
    let base = root.canonicalize()?;
    let mut dir = root.to_owned();
    for component in std::iter::once("utility_guides").chain(map) {
        dir.push(component);
        if let Err(e) = fs::create_dir(&dir) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.into());
            }
        }
        if !dir.is_dir() || !dir.canonicalize()?.starts_with(&base) {
            return Err(StyleError::BadName);
        }
    }
    Ok(dir)
}
pub fn check(roots: &[PathBuf]) -> Check {
    let issues = library::check(roots);
    let mut examples = vec![];
    for issue in issues.iter().take(3) {
        let Some((file, reason)) = issue.rsplit_once(" [") else {
            examples.push(issue.clone());
            continue;
        };
        let file = Path::new(file);
        let name = if matches!(reason, "atlas_mismatch]" | "bad_audio]") {
            file.parent().unwrap_or(file)
        } else {
            file
        };
        let name = name.file_name().unwrap_or_default().to_string_lossy();
        let reason = match reason {
            "atlas_mismatch]" => "坏图标",
            "empty]" => "空文件夹",
            "bad_audio]" => "声音放不了",
            ">100 MiB]" => "超过 100 MB",
            "unknown_weapon]" => "不认识的武器",
            _ => reason.trim_end_matches(']'),
        };
        examples.push(format!("「{name}」{reason}"));
    }
    Check {
        id: "library".into(),
        ok: issues.is_empty(),
        now: examples.join("；"),
    }
}

pub fn request(c: Call, roots: Vec<PathBuf>, tx: Bus, test: bool) -> Reply {
    Box::new(move || {
        let _guard = IMPORT.lock().unwrap_or_else(|e| e.into_inner());
        let open = |path: PathBuf| {
            if test || win::open(&path) {
                json!({"ok":null})
            } else {
                json!({"err":"打不开文件夹"})
            }
        };
        let run = || -> Result<Value, StyleError> {
            let result = match c {
                Call::MakeStyle { make } => json!(library::make(&roots[0], &roots, &make)?),
                Call::EditIcon { style, slot, act } => {
                    library::edit_icon(&roots[0], &roots, &style, slot, &act)?;
                    Value::Null
                }
                Call::IconInfo { style } => {
                    return Ok(json!({"ok":library::icon_info(&roots,&style)}))
                }
                Call::ExportStyle { shelf, name, path } => {
                    library::export(&roots, shelf, &name, path.as_ref())?;
                    return Ok(json!({"ok":null}));
                }
                Call::OpenStyle { shelf, name } => {
                    return Ok(open(
                        library::folder(&roots, shelf, &name).ok_or(StyleError::Missing)?,
                    ))
                }
                Call::OpenAim { map } => return Ok(open(aim_folder(&roots[0], map.as_deref())?)),
                Call::Rescan => Value::Null,
                _ => unreachable!(),
            };
            let _ = tx.send(Msg::LibraryChanged(Scan::new(&roots)));
            Ok(json!({"ok":result}))
        };
        run().unwrap_or_else(|e| json!({"err":words::style(&e)}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rescan_is_deferred_and_detects_same_name_replacement() {
        let root = env::temp_dir().join(format!("fanpai-rescan-{}", std::process::id()));
        let dir = root.join("audio/kill_sounds/A");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("1.wav");
        fs::write(&file, [1]).unwrap();
        let (tx, rx) = mpsc::sync_channel(1);
        let scan = || {
            let job = request(Call::Rescan, vec![root.clone()], tx.clone(), true);
            assert!(rx.try_recv().is_err());
            job();
            let Msg::LibraryChanged(s) = rx.recv().unwrap() else {
                panic!()
            };
            s.stamp
        };
        let first = scan();
        assert_eq!(first, scan());
        fs::write(dir.join("desktop.ini"), []).unwrap();
        assert_eq!(first, scan());
        fs::write(file, [2, 3]).unwrap();
        assert_ne!(first, scan());
        fs::remove_dir_all(root).unwrap();
    }
}
