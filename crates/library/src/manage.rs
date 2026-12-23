use super::*;
use model::{IconAct, IconInfo, IconSlot, Shelf};
use windows::{
    core::HSTRING,
    Win32::{Storage::FileSystem::MoveFileW, System::Com::*, UI::Shell::*},
};

#[derive(Debug)]
pub enum StyleError {
    BuiltIn,
    Missing,
    Exists,
    BadName,
    Empty,
    BadWeapon,
    BadSlot,
    BadAudio(PathBuf),
    BadIcon,
    TooLarge,
    Io(io::Error),
}
use StyleError::*;
impl From<io::Error> for StyleError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::AlreadyExists {
            Exists
        } else {
            Io(e)
        }
    }
}

fn present(p: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(m) if link(&m) => Err(io::ErrorKind::InvalidInput.into()),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

// 返回源路径和目标路径。旧版平铺图标改名后必须进入有风格名的目录。
pub(super) fn parts(
    root: &Path,
    shelf: Shelf,
    from: &str,
    to: &str,
) -> io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut out = vec![];
    if !present(root)? {
        return Ok(out);
    }
    let mut parents = vec![];
    let audio = root.join("audio");
    match shelf {
        Shelf::Icon => {
            parents.push(root.join("kill_icons"));
            if from == "默认" {
                for n in 1..=5 {
                    let dir = root.join(format!("kill1-{n}"));
                    if present(&dir)? && dir.is_dir() {
                        out.push((dir, root.join("kill_icons").join(to).join(n.to_string())))
                    }
                }
            }
        }
        Shelf::FlashImage => parents.push(root.join("flash_images")),
        Shelf::Sound { kind: Flash } => parents.push(root.join("flash_audio")),
        Shelf::Sound { kind } => {
            if !present(&audio)? {
                return Ok(out);
            }
            let category = match kind {
                Kill => {
                    parents.push(audio.join("kill_sounds"));
                    "weapon_kill_sounds"
                }
                Voice => {
                    parents.push(audio.join("kill_voices"));
                    "weapon_kill_voices"
                }
                Gun => "gun_sounds",
                Switch => "switch_weapons",
                Reload => "reload_sounds",
                Grenade => "grenade_sounds",
                Cue => {
                    parents.extend([audio.join("health_warning"), audio.join("c4_sounds")]);
                    "round_sounds"
                }
                Death => {
                    parents.push(audio.join("death"));
                    ""
                }
                Flash => unreachable!(),
            };
            let base = audio.join(category);
            if !category.is_empty() && present(&base)? {
                for e in fs::read_dir(base)? {
                    let d = e?.path();
                    let w = Weapon::by_id(id(name(&d)));
                    if kind == Gun && !w.is_some_and(Weapon::is_gun)
                        || kind == Grenade
                            && !w.is_some_and(|w| w.class == model::WeaponClass::Grenade)
                        || kind == Cue
                            && !ROUNDS.iter().any(|(k, _)| name(&d).eq_ignore_ascii_case(k))
                    {
                        continue;
                    }
                    if d.is_dir() {
                        parents.push(d)
                    }
                }
            }
        }
    }
    for dir in parents {
        if !present(&dir)? {
            continue;
        }
        for e in fs::read_dir(&dir)? {
            let e = e?;
            let p = e.path();
            let dest = if e.file_type()?.is_dir() {
                if name(&p).to_lowercase() != from.to_lowercase() {
                    continue;
                }
                dir.join(to)
            } else if has(&p, AUDIO) {
                let suffix = match shelf {
                    Shelf::Sound { kind: Death }
                        if stem(&p).to_lowercase() == from.to_lowercase() =>
                    {
                        ""
                    }
                    Shelf::Sound { kind: Kill | Voice } => {
                        let Some((style, _, _)) = flat_style(&p) else {
                            continue;
                        };
                        if style.to_lowercase() != from.to_lowercase() {
                            continue;
                        }
                        &stem(&p)[style.len()..]
                    }
                    _ => continue,
                };
                dir.join(format!("{to}{suffix}.{}", ext(&p)))
            } else {
                continue;
            };
            if present(&p)? {
                out.push((p, dest))
            }
        }
    }
    Ok(out)
}

pub(super) fn move_one(src: &Path, dst: &Path) -> io::Result<()> {
    // std::fs::rename 在 Windows 上会覆盖检查后才出现的同名文件。
    // 刚换上的那一套正被读进内存，或者杀毒软件正在扫，文件夹会有一小会儿动不了
    let mut left = 15;
    loop {
        let e = match unsafe { MoveFileW(&HSTRING::from(src), &HSTRING::from(dst)) } {
            Ok(()) => return Ok(()),
            Err(e) => e.code().0 & 0xffff,
        };
        if left == 0 || !matches!(e, 5 | 32 | 33) {
            return Err(io::Error::from_raw_os_error(e));
        }
        left -= 1;
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
fn recycle(dir: &Path) -> io::Result<()> {
    let path = std::path::absolute(dir)?;
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOperationFlags(FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE)?;
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_path()), None)?;
            op.DeleteItem(&item, None)?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() || path.try_exists()? {
                return Err(io::ErrorKind::Interrupted.into());
            }
            Ok(())
        })();
        CoUninitialize();
        result
    })
    .join()
    .map_err(|_| io::ErrorKind::Other)?
}

fn change(
    roots: &[PathBuf],
    shelf: Shelf,
    from: &str,
    to: Option<&str>,
    trash: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), StyleError> {
    for s in [Some(from), to].into_iter().flatten() {
        if !valid(s) || !install::safe(s) {
            return Err(BadName);
        }
    }
    let (root, others) = roots.split_first().ok_or(Missing)?;
    let mut plan = parts(root, shelf, from, to.unwrap_or(from))?;
    if plan.is_empty() {
        for other in others {
            if !parts(other, shelf, from, from)?.is_empty() {
                return Err(BuiltIn);
            }
        }
        return Err(Missing);
    }
    if let Some(to) = to {
        if to == from {
            return Ok(());
        }
        // 散放的文件把名字和编号连在一起，有的名字改完就认不回来了
        let flat = matches!(shelf, Shelf::Sound { kind: Kill | Voice });
        let lost = |p: &Path| flat_style(p).is_none_or(|v| v.0 != to);
        if flat && plan.iter().any(|(src, dst)| src.is_file() && lost(dst)) {
            return Err(BadName);
        }
        if to.to_lowercase() != from.to_lowercase() {
            for root in roots {
                if !parts(root, shelf, to, to)?.is_empty() {
                    return Err(Exists);
                }
            }
        }
    }
    // 先整体暂存，回收站只提交一次。失败时仅移除空目录，绝不递归删除回退失败的素材。
    let stage = root.join(format!(
        ".style-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&stage)?;
    let mut moves: Vec<(PathBuf, PathBuf)> = vec![];
    let mut dirs = vec![stage.clone()];
    plan.sort_by_key(|(src, _)| (src.parent() == Some(root), src.components().count()));
    let result = (|| -> io::Result<()> {
        for (src, _) in &plan {
            let tmp = stage.join(src.strip_prefix(root).unwrap());
            fs::create_dir_all(tmp.parent().unwrap())?;
            dirs.extend(
                tmp.parent()
                    .unwrap()
                    .ancestors()
                    .take_while(|p| *p != stage)
                    .map(PathBuf::from),
            );
            move_one(src, &tmp)?;
            moves.push((src.clone(), tmp));
        }
        if to.is_none() {
            return trash(&stage);
        }
        for (i, (_, dest)) in plan.iter().enumerate() {
            let parent = dest.parent().unwrap();
            if !parent.try_exists()? {
                if !parent.parent().unwrap().try_exists()? {
                    fs::create_dir(parent.parent().unwrap())?;
                    dirs.push(parent.parent().unwrap().into())
                }
                fs::create_dir(parent)?;
                dirs.push(parent.into());
            }
            let tmp = moves[i].1.clone();
            move_one(&tmp, dest)?;
            moves.push((tmp, dest.clone()));
        }
        Ok(())
    })();
    let mut result = result;
    if result.is_err() {
        for (src, dst) in moves.into_iter().rev() {
            if let Err(e) = move_one(&dst, &src) {
                result = Err(e)
            }
        }
    }
    dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for d in dirs {
        let _ = fs::remove_dir(d);
    }
    result.map_err(Into::into)
}
pub fn rename(roots: &[PathBuf], shelf: Shelf, from: &str, to: &str) -> Result<(), StyleError> {
    change(roots, shelf, from, Some(to), |_| unreachable!())
}
pub fn remove(roots: &[PathBuf], shelf: Shelf, name: &str) -> Result<(), StyleError> {
    change(roots, shelf, name, None, recycle)
}

#[test]
fn recycle_failure_restores_all() {
    let root = std::env::temp_dir().join(format!("fp-fail-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let paths = ["audio/health_warning/a", "audio/round_sounds/win/a"];
    for p in paths {
        fs::create_dir_all(root.join(p)).unwrap();
        fs::write(root.join(p).join("1.wav"), b"x").unwrap();
    }
    let result = change(
        std::slice::from_ref(&root),
        Shelf::Sound { kind: Cue },
        "a",
        None,
        |stage| {
            for p in paths {
                assert!(stage.join(p).join("1.wav").is_file());
                assert!(!root.join(p).exists())
            }
            Err(io::ErrorKind::Interrupted.into())
        },
    );
    assert!(matches!(result, Err(Io(_))));
    for p in paths {
        assert!(root.join(p).join("1.wav").is_file())
    }
    fs::remove_dir_all(root).unwrap()
}

pub fn folder(roots: &[PathBuf], shelf: Shelf, style: &str) -> Option<PathBuf> {
    if !valid(style) || !install::safe(style) {
        return None;
    }
    roots.iter().find_map(|root| {
        let (p, _) = parts(root, shelf, style, style).ok()?.into_iter().next()?;
        if p.is_file() || shelf == Shelf::Icon && p.parent() == Some(root) {
            Some(p.parent()?.into())
        } else {
            Some(p)
        }
    })
}

fn key(slot: IconSlot) -> String {
    format!("{}{}", slot.level, if slot.headshot { "hs" } else { "" })
}

pub fn icon_info(roots: &[PathBuf], style: &str) -> Vec<IconInfo> {
    let mut result = vec![];
    let Some(dir) = folder(roots, Shelf::Icon, style) else {
        return result;
    };
    for level in 1..=5 {
        for headshot in [false, true] {
            let slot = IconSlot { level, headshot };
            let path = dir.join(key(slot)).with_extension("json");
            if let Ok((frames, ms)) = atlas::info(&path) {
                result.push(IconInfo { slot, frames, ms })
            }
        }
    }
    result
}

pub fn edit_icon(
    root: &Path,
    roots: &[PathBuf],
    style: &str,
    slot: IconSlot,
    act: &IconAct,
) -> Result<(), StyleError> {
    edit(root, roots, style, slot, act, recycle)
}

fn edit(
    root: &Path,
    roots: &[PathBuf],
    style: &str,
    slot: IconSlot,
    act: &IconAct,
    trash: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), StyleError> {
    if !valid(style) || !install::safe(style) || style.trim() != style {
        return Err(BadName);
    }
    if !(1..=5).contains(&slot.level) {
        return Err(BadSlot);
    }
    let dir = root.join("kill_icons").join(style);
    let exists = present(root)? && present(&root.join("kill_icons"))? && present(&dir)?;
    if exists
        && !fs::read_dir(root.join("kill_icons"))?
            .flatten()
            .any(|e| e.file_name() == style)
    {
        // Windows 不分大小写：新做「alpha」不能改到已有的「Alpha」
        return Err(Exists);
    }
    if !exists {
        if folder(roots, Shelf::Icon, style).is_some() {
            return Err(BuiltIn);
        }
        if !matches!(act, IconAct::Put { .. }) {
            return Err(Missing);
        }
    }
    let k = key(slot);
    let tmp = install::Temp::new(root)?;
    let new = tmp.0.join("new");
    fs::create_dir(&new)?;
    let old = tmp.0.join("old");
    let mut targets = vec![];
    for suffix in [".json", ".png", ".gif", ""] {
        let p = dir.join(format!("{k}{suffix}"));
        if present(&p)? {
            if p.is_dir() != suffix.is_empty() {
                return Err(BadIcon);
            }
            targets.push(p);
        }
    }
    match act {
        IconAct::Put { path, cut } => {
            let path = Path::new(path);
            let m = fs::symlink_metadata(path)?;
            if m.len() > health::MAX_FILE {
                return Err(TooLarge);
            }
            if !m.is_file() || link(&m) {
                return Err(BadIcon);
            }
            atlas::put(path, cut, &new.join(&k)).map_err(|_| BadIcon)?;
            install::ensure(root, Path::new("kill_icons"))?;
            if !exists {
                return move_one(&new, &dir).map_err(Into::into);
            }
        }
        IconAct::Time { ms } => {
            let json = dir.join(&k).with_extension("json");
            if !targets.contains(&json) {
                return Err(Missing);
            }
            let out = new.join(name(&json));
            atlas::time(&json, &out, *ms).map_err(|_| BadIcon)?;
            return fs::rename(out, json).map_err(Into::into);
        }
        IconAct::Remove => {
            if targets.is_empty() {
                return Err(Missing);
            }
            let mut last = true;
            for entry in fs::read_dir(&dir)? {
                let p = entry?.path();
                if !targets.contains(&p) && !matches!(name(&p), "preview.png" | "style.json") {
                    last = false;
                    break;
                }
            }
            if last {
                targets = vec![dir.clone()]
            }
        }
    }
    fs::create_dir(&old)?;
    let mut moves = vec![];
    let result = (|| -> io::Result<()> {
        for src in targets {
            let dst = old.join(name(&src));
            move_one(&src, &dst)?;
            moves.push((src, dst));
        }
        if matches!(act, IconAct::Remove) {
            return trash(&old);
        }
        for suffix in ["png", "json"] {
            let src = new.join(&k).with_extension(suffix);
            let dst = dir.join(name(&src));
            move_one(&src, &dst)?;
            moves.push((src, dst));
        }
        Ok(())
    })();
    if let Err(e) = result {
        let mut failed = None;
        for (src, dst) in moves.into_iter().rev() {
            if let Err(err) = move_one(&dst, &src) {
                failed = Some(err)
            }
        }
        if let Some(err) = failed {
            // 回退受阻时保留备份，不能由临时目录析构清掉。
            std::mem::forget(tmp);
            return Err(err.into());
        }
        return Err(e.into());
    }
    Ok(())
}

#[test]
fn trash_one_slot() {
    let path = std::env::temp_dir().join(format!("library-slots-{}", std::process::id()));
    let root = install::Temp::new(&path).unwrap();
    let dir = root.0.join("kill_icons/x");
    fs::create_dir_all(&dir).unwrap();
    for f in ["1.png", "1.json", "2.png", "2.json", "style.json"] {
        fs::write(dir.join(f), f).unwrap()
    }
    let remove = |level, fail| {
        edit(
            &root.0,
            &[],
            "x",
            IconSlot {
                level,
                headshot: false,
            },
            &IconAct::Remove,
            |stage| {
                if fail {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                fs::remove_dir_all(stage)
            },
        )
    };
    assert!(remove(1, true).is_err());
    assert_eq!(fs::read(dir.join("1.png")).unwrap(), b"1.png");
    assert!(dir.join("1.json").exists());
    remove(1, false).unwrap();
    assert!(!dir.join("1.png").exists() && dir.join("2.png").exists());
    assert!(remove(2, true).is_err());
    assert!(dir.join("2.png").exists());
    remove(2, false).unwrap();
    assert!(!dir.exists());
    drop(root);
    fs::remove_dir(path).unwrap()
}
