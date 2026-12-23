use super::*;
use model::{ImportReport, Installed, NewStyle, Shelf, WeaponClass, WEAPONS};
use std::{
    collections::BTreeSet,
    io::Read,
    sync::atomic::{AtomicU64, Ordering as AtomicOrder},
};

pub(super) fn safe(s: &str) -> bool {
    if s.is_empty()
        || s.ends_with([' ', '.'])
        || s.chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return false;
    }
    let key = s.split('.').next().unwrap().trim_end().to_ascii_uppercase();
    !matches!(
        key.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) && !["COM", "LPT"].iter().any(|p| {
        key.strip_prefix(p)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    })
}
pub(super) fn allowed(p: &Path) -> bool {
    has(p, VIDEO) || has(p, AUDIO) || has(p, FRAME) || has(p, &["gif", "json"])
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "路径或素材格式无效")
}
fn check(dir: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(dir)?;
    if link(&meta) || !meta.is_dir() {
        return Err(invalid());
    }
    Ok(())
}
pub(super) fn ensure(root: &Path, rel: &Path) -> io::Result<PathBuf> {
    let mut p = root.to_owned();
    check(&p)?;
    for part in rel {
        if !safe(part.to_str().ok_or_else(invalid)?) {
            return Err(invalid());
        }
        p.push(part);
        match fs::create_dir(&p) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => (),
        }
        check(&p)?;
    }
    Ok(p)
}
pub(super) struct Temp(pub(super) PathBuf);
impl Temp {
    pub(super) fn new(root: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(root)?;
        check(root)?;
        loop {
            let p = root.join(format!(
                ".library-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, AtomicOrder::Relaxed)
            ));
            match fs::create_dir(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) -> io::Result<()> {
    check(dir)?;
    if depth > 64 {
        return Err(invalid());
    }
    for e in fs::read_dir(dir)? {
        let e = e?;
        let path = e.path();
        let m = fs::symlink_metadata(&path)?;
        if link(&m) || !safe(name(&path)) {
            // 快捷链接不跟进去，也不因为它放弃整个目录
            continue;
        }
        if m.is_dir() {
            if !name(&path).starts_with('.') {
                walk(&path, depth + 1, out)?
            }
        } else if m.is_file() {
            out.push(path)
        }
    }
    Ok(())
}

// 先处理已有名字的风格，五个平铺的旧目录只补缺失的默认风格。
fn legacy_icon(rel: &Path) -> Option<((bool, String), PathBuf)> {
    let mut parts = rel.iter();
    let top = parts.next()?.to_str()?;
    if top.eq_ignore_ascii_case("kill_icons") {
        let style = parts.next()?.to_str()?;
        let inner = parts.collect::<PathBuf>();
        if !valid(style) || inner.as_os_str().is_empty() {
            return None;
        }
        return Some(((false, style.to_owned()), inner));
    }
    let n = top.strip_prefix("kill1-")?;
    if !matches!(n, "1" | "2" | "3" | "4" | "5") || !has(rel, FRAME) {
        return None;
    }
    Some(((true, "默认".into()), Path::new(n).join(name(rel))))
}

/// 回调统计实际落盘的文件数和字节数，图标以整套为单位发布和取消。
pub fn copy_legacy(
    old: &Path,
    new: &Path,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<(u64, u64)> {
    if !progress(0, 0) {
        return Ok((0, 0));
    }
    let mut paths = Vec::new();
    walk(old, 0, &mut paths)?;
    paths.sort();
    let tmp = Temp::new(new)?;
    let src = old.canonicalize()?;
    let dst = new.canonicalize()?;
    if dst.starts_with(&src) || src.starts_with(&dst) {
        return Err(invalid());
    }
    let (mut n, mut bytes) = (0, 0);
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut regular = vec![];
    for p in paths {
        if !allowed(&p) && !has(&p, &["xchr"]) {
            continue;
        }
        let rel = p.strip_prefix(old).map_err(|_| invalid())?;
        if let Some((key, inner)) = legacy_icon(rel) {
            groups.entry(key).or_default().push((p, inner));
        } else {
            regular.push(p);
        }
    }
    // 声音这些小文件先到位；图标要转格式，慢，放后面
    let copy = |list: Vec<PathBuf>,
                n: &mut u64,
                bytes: &mut u64,
                progress: &mut dyn FnMut(u64, u64) -> bool|
     -> io::Result<bool> {
        for p in list {
            let rel = p.strip_prefix(old).map_err(|_| invalid())?;
            let parent = ensure(new, rel.parent().unwrap())?;
            let target = parent.join(name(&p));
            if target.try_exists()? {
                continue;
            }
            let temp = tmp.0.join("copy");
            let len = fs::copy(&p, &temp)?;
            // 同盘硬链接以原子方式发布完整文件，即便并发写入也不替换已有文件。
            let result = fs::hard_link(&temp, &target);
            fs::remove_file(&temp)?;
            match result {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
            *n += 1;
            *bytes += len;
            if !progress(*n, *bytes) {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if !copy(regular, &mut n, &mut bytes, progress)? {
        return Ok((n, bytes));
    }
    let mut broken = vec![];
    for (i, ((_, style), items)) in groups.into_iter().enumerate() {
        let target = ensure(new, Path::new("kill_icons"))?.join(style);
        if target.try_exists()? {
            continue;
        }
        let dir = tmp.0.join(i.to_string());
        fs::create_dir(&dir)?;
        if atlas::convert(&items, &dir).is_err() {
            // 转换失败只保留原件，半套图集随临时目录清理。
            broken.extend(items.into_iter().map(|(p, _)| p));
            continue;
        }
        let (mut count, mut size) = (0, 0);
        for e in fs::read_dir(&dir)? {
            count += 1;
            size += e?.metadata()?.len();
        }
        match fs::rename(&dir, &target) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        n += count;
        bytes += size;
        if !progress(n, bytes) {
            return Ok((n, bytes));
        }
    }
    copy(broken, &mut n, &mut bytes, progress)?;
    Ok((n, bytes))
}

const CATEGORIES:&[(&str,&str)]=&[
 ("weapon_kill_sounds","武器击杀音效 分枪击杀音效 按枪击杀音效"),
 ("weapon_kill_voices","武器击杀语音 分枪击杀语音"),
 ("kill_sounds","击杀音效 击杀音 杀敌音效 killsound 击杀声"),
 ("kill_voices","击杀语音 报杀 killvoice 语音包"),
 ("death","被击杀音效 死亡音效 阵亡音效 被杀音效 deathsound 死亡 阵亡"),
 ("switch_weapons","切枪音效 切枪 换枪音效 switchweapon switchsounds"),
 ("reload_sounds","换弹音效 换弹 装弹音效 reload"),
 ("grenade_sounds","投掷物音效 道具音效 手雷音效 grenade"),
 ("c4_sounds","c4音效 c4 下包音效 拆包音效 炸弹音效"),
 ("health_warning","血量警告 残血提示 低血量 血量提示"),
 ("round_sounds","回合音效 回合结算 开局音效 胜负音效 回合开始 行动开始 回合胜利 回合失败 比赛开始 比赛结束 半场交换 助攻"),
 ("gun_sounds","枪声替换 枪声 枪音 gunsound 开枪音效"),
 ("flash_images","闪光图片 闪光图 自定闪光 flashimage"),
 ("flash_audio","闪光音频 闪光音效 flashaudio"),
 ("kill_icons","击杀图标 killicon 图标包")];
fn norm(s: &str) -> String {
    s.to_lowercase().replace([' ', '-', '_'], "")
}
fn category(parts: &[&str]) -> Option<&'static str> {
    for s in parts.iter().rev() {
        if let Some(&(c, _)) = CATEGORIES.iter().find(|(c, _)| s.eq_ignore_ascii_case(c)) {
            return Some(c);
        }
    }
    let mut found = BTreeSet::new();
    for part in parts {
        let text = norm(part);
        let hits: Vec<_> = CATEGORIES
            .iter()
            .flat_map(|&(c, words)| words.split_whitespace().map(move |w| (c, w)))
            .filter(|(_, w)| text.contains(w))
            .collect();
        for &(c, w) in &hits {
            if !hits
                .iter()
                .any(|&(_, other)| other != w && other.contains(w))
            {
                found.insert(c);
            }
        }
    }
    if found.len() == 1 {
        found.first().copied()
    } else {
        None
    }
}
// 旧目录中的类别和桶比文件名中的词更可靠，例如 win/风格/start.wav。
fn layout<'a>(parts: &[&'a str]) -> Option<(&'static str, Option<&'a str>)> {
    let dirs = &parts[..parts.len() - 1];
    dirs.iter().enumerate().find_map(|(i, part)| {
        let &(cat, _) = CATEGORIES
            .iter()
            .find(|(key, _)| part.eq_ignore_ascii_case(key))?;
        Some((cat, dirs.get(i + 1).copied()))
    })
}
fn weapon(s: &str) -> Option<&'static Weapon> {
    let original = s.to_ascii_lowercase();
    let s = norm(s);
    let aliases = [
        ("沙鹰", "deagle"),
        ("沙漠之鹰", "deagle"),
        ("deserteagle", "deagle"),
        ("大狙", "awp"),
        ("鸟狙", "ssg08"),
        ("电击枪", "taser"),
        ("zeusx27", "taser"),
        ("dualberettas", "elite"),
        ("r8revolver", "revolver"),
        ("ppbizon", "bizon"),
        ("cz75auto", "cz75a"),
        ("smoke", "smokegrenade"),
        ("ak", "ak47"),
        ("手雷", "hegrenade"),
    ];
    let mut hits = vec![];
    for w in WEAPONS {
        for alias in [w.id, w.name, w.gsi].into_iter().chain(
            aliases
                .iter()
                .filter_map(|&(a, k)| (w.id == k).then_some(a)),
        ) {
            let a = norm(alias);
            if s == a {
                return Some(w);
            }
            if s.contains(&a)
                && (!a.is_ascii()
                    || original
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|part| part == a)
                    || s.match_indices(&a).any(|(i, _)| {
                        let left = s[..i].chars().next_back();
                        let right = s[i + a.len()..].chars().next();
                        !left.is_some_and(|c| c.is_ascii_alphabetic())
                            && !right.is_some_and(|c| c.is_ascii_alphabetic())
                    }))
            {
                hits.push((a, w))
            }
        }
    }
    let mut choices = hits
        .iter()
        .filter(|(a, _)| !hits.iter().any(|(b, _)| b != a && b.contains(a)))
        .map(|v| v.1);
    let first = choices.next()?;
    choices.all(|w| w.id == first.id).then_some(first)
}
fn bucket(cat: &str, parts: &[&str]) -> Option<&'static str> {
    if cat == "round_sounds" {
        let labels = [
            "回合开始",
            "行动开始",
            "回合胜利",
            "回合失败",
            "mvp",
            "助攻",
            "比赛开始",
            "半场交换",
            "比赛结束",
        ];
        for p in parts.iter().rev() {
            for ((key, _), label) in ROUNDS.iter().zip(labels) {
                if p.eq_ignore_ascii_case(key) || p.to_lowercase().contains(label) {
                    return Some(key);
                }
            }
        }
        return None;
    }
    if !matches!(
        cat,
        "gun_sounds"
            | "grenade_sounds"
            | "switch_weapons"
            | "reload_sounds"
            | "weapon_kill_sounds"
            | "weapon_kill_voices"
    ) {
        return Some("");
    }
    let mut candidates = parts
        .iter()
        .filter_map(|p| weapon(p))
        .filter(|w| match cat {
            "gun_sounds" => w.is_gun(),
            "grenade_sounds" => w.class == WeaponClass::Grenade,
            _ => true,
        });
    let w = candidates.next()?;
    if candidates.any(|v| v.id != w.id) {
        return None;
    }
    Some(match cat {
        "gun_sounds" => w.id,
        "grenade_sounds" if w.id == "smokegrenade" => "smoke",
        "grenade_sounds" => w.id,
        _ => w.gsi,
    })
}
fn rank(s: &str) -> Option<usize> {
    let s = s.to_lowercase();
    let mut ranks = BTreeSet::new();
    for (i, words) in [
        "单杀 一杀 首杀 single first one",
        "双杀 二杀 两杀 double second two",
        "三杀 叁杀 triple third three",
        "四杀 肆杀 quad quadra quadruple fourth four",
        "五杀 伍杀 团灭 ace penta quintuple fifth five",
    ]
    .iter()
    .enumerate()
    {
        if words.split_whitespace().any(|w| {
            if w.is_ascii() {
                s.split(|c: char| !c.is_ascii_alphabetic()).any(|x| x == w)
            } else {
                s.contains(w)
            }
        }) {
            ranks.insert(i + 1);
        }
    }
    for n in s
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|x| x.parse::<usize>().ok())
        .filter(|n| (1..=5).contains(n))
    {
        ranks.insert(n);
    }
    if ranks.len() == 1 {
        ranks.first().copied()
    } else {
        None
    }
}
pub(super) fn icon_level(s: &str) -> Option<String> {
    let s = s.to_lowercase();
    let (base, hs) = ["hs", "headshot", "head", "爆头"]
        .iter()
        .find_map(|a| {
            s.strip_suffix(a)
                .map(|v| (v.trim_end_matches(['-', '_', ' ']), "hs"))
        })
        .unwrap_or((&s, ""));
    let n = match base {
        "1" | "kill1" | "1kill" | "single" | "一杀" | "单杀" => 1,
        "2" | "kill2" | "2kill" | "double" | "二杀" | "双杀" => 2,
        "3" | "kill3" | "3kill" | "triple" | "三杀" => 3,
        "4" | "kill4" | "4kill" | "quad" | "四杀" => 4,
        "5" | "kill5" | "5kill" | "ace" | "penta" | "五杀" | "团灭" => 5,
        _ => return None,
    };
    Some(format!("{n}{hs}"))
}

#[derive(Default, serde::Deserialize)]
struct Manifest {
    pack_version: Option<u32>,
    #[serde(alias = "style_name", alias = "title")]
    name: Option<String>,
    #[serde(alias = "spec_key")]
    category: Option<String>,
}
fn manifest(path: &Path) -> io::Result<Manifest> {
    if fs::metadata(path)?.len() > 1024 * 1024 {
        return Err(invalid());
    }
    let mut text = String::new();
    fs::File::open(path)?.read_to_string(&mut text)?;
    let m: Manifest =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| invalid())?;
    if m.pack_version.is_some_and(|n| n != 1)
        || m.name.as_ref().is_some_and(|s| !safe(s) || !valid(s))
    {
        return Err(invalid());
    }
    Ok(m)
}
type Plan = BTreeMap<PathBuf, Vec<(PathBuf, PathBuf)>>;
fn plan(
    base: &Path,
    title: &str,
    paths: &[PathBuf],
    report: &mut ImportReport,
    extracted: bool,
) -> io::Result<Plan> {
    let mut manifests = BTreeMap::new();
    let mut result = Plan::new();
    for p in paths {
        if matches!(
            name(p).to_ascii_lowercase().as_str(),
            "style.json" | "fanpai_pack.json"
        ) {
            manifests.insert(p.parent().unwrap(), manifest(p)?);
        }
    }
    for p in paths {
        let filename = name(p);
        let dir = p.parent().unwrap();
        let rel = dir.strip_prefix(base).map_err(|_| invalid())?;
        let mut parts = vec![title];
        parts.extend(rel.iter().filter_map(|s| s.to_str()));
        let mut style = *parts.last().unwrap();
        parts.push(stem(p));
        let meta = dir.ancestors().find_map(|d| manifests.get(d));
        let layout = layout(if extracted && parts.len() > 2 {
            &parts[1..]
        } else {
            &parts
        });
        let cat = meta
            .and_then(|m| m.category.as_deref())
            .map(|s| category(&[s]))
            .unwrap_or_else(|| layout.map(|v| v.0).or_else(|| category(&parts)));
        let mut skip = |why: &str| report.skipped.push(format!("{filename}：{why}"));
        if !has(p, AUDIO) {
            if filename.eq_ignore_ascii_case("fanpai_pack.json") {
                continue;
            }
            if cat == Some("flash_images") && has(p, FLASH_IMG) {
                style = meta.and_then(|m| m.name.as_deref()).unwrap_or(style);
                if !valid(style) || !safe(style) {
                    return Err(invalid());
                }
                result
                    .entry(Path::new("flash_images").join(style))
                    .or_default()
                    .push((p.clone(), filename.into()));
                continue;
            }
            if !has(p, VIDEO) && cat.is_some_and(|c| c != "kill_icons") {
                if !filename.eq_ignore_ascii_case("style.json") {
                    skip("请将图标放入 kill_icons/风格/ 目录")
                }
                continue;
            }
            let dest = if has(p, VIDEO) {
                let lvl = icon_level(stem(p).trim()).unwrap_or_else(|| "5".into());
                PathBuf::from(format!("{lvl}.{}", ext(p)))
            } else if matches!(
                filename.to_ascii_lowercase().as_str(),
                "style.json" | "preview.png"
            ) {
                PathBuf::from(filename)
            } else if let Some(n) = style
                .strip_prefix("kill1-")
                .filter(|n| matches!(*n, "1" | "2" | "3" | "4" | "5") && has(p, FRAME))
            {
                style = "默认";
                Path::new(n).join(filename)
            } else if has(p, FRAME)
                && !rel.as_os_str().is_empty()
                && icon_level(style).is_some()
                // kill_icons/1/1.png 中的第一层数字是风格名。
                && !parts[parts.len()-3].eq_ignore_ascii_case("kill_icons")
                && !manifests.contains_key(dir)
            {
                let lvl = icon_level(style).unwrap();
                style = parts[parts.len() - 3];
                Path::new(&lvl).join(filename)
            } else if let Some(lvl) =
                icon_level(stem(p)).filter(|_| has(p, FRAME) || has(p, &["gif", "json"]))
            {
                PathBuf::from(format!("{lvl}.{}", ext(p).to_ascii_lowercase()))
            } else if paths.len() == 1
                && (has(p, FRAME) || has(p, &["gif"]))
                && (cat == Some("kill_icons") || base == dir && title == stem(p))
            {
                PathBuf::from(format!("1.{}", ext(p)))
            } else {
                skip("图标用 1.png 和 1.json，闪光图放在 闪光图片/风格/ 下");
                continue;
            };
            // 改名后旧清单可能仍写着原名，导出的标准目录名优先。
            if !(extracted && rel.starts_with("kill_icons") && rel.components().count() >= 2) {
                style = meta.and_then(|m| m.name.as_deref()).unwrap_or(style);
            }
            if !valid(style) || !safe(style) {
                return Err(invalid());
            }
            result
                .entry(Path::new("kill_icons").join(style))
                .or_default()
                .push((p.clone(), dest));
            continue;
        }
        let mut unplaced = |why: &str| -> io::Result<()> {
            if extracted {
                skip(why)
            } else {
                let path = if p.is_absolute() {
                    p.clone()
                } else {
                    std::path::absolute(p)?
                };
                report.loose.push(path.to_string_lossy().into_owned())
            }
            Ok(())
        };
        let Some(cat) = cat else {
            unplaced("请在文件或文件夹名中写明类别，如 击杀音效、击杀语音 或 枪声-AK47")?;
            continue;
        };
        if matches!(cat, "kill_icons" | "flash_images")
            || cat == "flash_audio" && !has(p, &["mp3", "wav"])
        {
            skip("请放入音频类别目录，闪光音频用 MP3 或 WAV");
            continue;
        }
        let explicit = layout
            .filter(|(key, _)| *key == cat)
            .and_then(|(_, part)| part)
            .and_then(|s| bucket(cat, &[s]));
        let Some(w) = explicit.or_else(|| bucket(cat, &parts)) else {
            unplaced(if cat == "round_sounds" {
                "请放入 round_sounds/win/风格/ 等事件目录"
            } else {
                "请标明武器，如 枪声/AK-47/风格/，投掷物用 grenade_sounds/smoke/风格/"
            })?;
            continue;
        };
        let mut parent = if cat == "flash_audio" {
            PathBuf::from(cat)
        } else {
            Path::new("audio").join(cat)
        };
        if !w.is_empty() {
            parent.push(w)
        }
        if cat == "death" && layout.is_none_or(|(_, part)| part.is_none()) {
            style = stem(p)
        } else if let Some(s) = meta.and_then(|m| m.name.as_deref()) {
            style = s
        } else if !extracted && (style == cat || style == w) {
            style = if title == cat || title == w {
                stem(p)
            } else {
                title
            }
        }
        if !valid(style) || !safe(style) {
            skip("请换一个风格名，不能用 0");
            continue;
        }
        result
            .entry(parent.join(style))
            .or_default()
            .push((p.clone(), filename.into()));
    }
    Ok(result)
}

fn numbered(paths: &mut Vec<(PathBuf, PathBuf)>, skipped: &mut Vec<String>) -> io::Result<()> {
    let mut occupied = BTreeSet::new();
    let mut unknown = vec![];
    for (i, (_, dest)) in paths.iter_mut().enumerate() {
        let s = stem(dest).to_lowercase();
        let base = s.split('-').next().unwrap();
        let follow = s
            .strip_prefix(base)
            .unwrap()
            .strip_prefix("-headshot")
            .unwrap_or(&s[base.len()..]);
        if matches!(base, "1" | "2" | "3" | "4" | "5")
            && (follow.is_empty()
                || follow
                    .strip_prefix('-')
                    .is_some_and(|x| x.parse::<u64>().is_ok()))
        {
            if follow.is_empty() && s == base {
                occupied.insert(base.parse::<usize>().unwrap());
            }
            continue;
        }
        if let Some(n) = rank(&s) {
            let hs = if s.contains("爆头") || s.contains("headshot") {
                "-headshot"
            } else {
                occupied.insert(n);
                ""
            };
            *dest = format!("{n}{hs}.{}", ext(dest)).into();
        } else {
            unknown.push(i)
        }
    }
    unknown.sort_by(|&a, &b| natural(name(&paths[a].0), name(&paths[b].0)));
    for i in unknown {
        let Some(n) = (1..=5).find(|n| occupied.insert(*n)) else {
            skipped.push(format!("{}：> 5", name(&paths[i].0)));
            paths[i].1.clear();
            continue;
        };
        paths[i].1 = format!("{n}.{}", ext(&paths[i].1)).into();
    }
    paths.retain(|(_, p)| !p.as_os_str().is_empty());
    if occupied.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "请补充普通击杀文件，如 1.mp3",
        ));
    }
    Ok(())
}
struct Staged {
    dest: PathBuf,
    dir: PathBuf,
    reduced: bool,
}
fn stage(
    tmp: &Path,
    mut plan: Plan,
    extracted: bool,
    skipped: &mut Vec<String>,
) -> io::Result<Vec<Staged>> {
    let mut ready = vec![];
    for (i, (dest, paths)) in plan.iter_mut().enumerate() {
        let dir = tmp.join(i.to_string());
        let cat = dest.iter().nth(1).and_then(|s| s.to_str()).unwrap_or("");
        if dest.starts_with("audio")
            && matches!(
                cat,
                "kill_sounds" | "kill_voices" | "weapon_kill_sounds" | "weapon_kill_voices"
            )
        {
            numbered(paths, skipped)?
        }
        fs::create_dir(&dir)?;
        if dest.starts_with("kill_icons") {
            let reduced = atlas::convert(paths, &dir)?;
            ready.push(Staged {
                dest: dest.clone(),
                dir,
                reduced,
            });
            continue;
        }
        for (p, relative) in paths.iter() {
            let target = dir.join(relative);
            fs::create_dir_all(target.parent().unwrap())?;
            if extracted {
                // 只重排临时目录内的解压结果，不移动拖入的原件。
                if target.try_exists()? {
                    return Err(invalid());
                }
                fs::rename(p, &target)?;
            } else {
                let mut file = fs::File::create_new(&target)?;
                io::copy(&mut fs::File::open(p)?, &mut file)?;
            }
        }
        if dest.starts_with("audio/death") && paths.len() == 1 && stem(&paths[0].1) == name(dest) {
            for (_, filename) in paths.iter() {
                ready.push(Staged {
                    dest: dest.clone(),
                    dir: dir.join(filename),
                    reduced: false,
                })
            }
            continue;
        }
        ready.push(Staged {
            dest: dest.clone(),
            dir,
            reduced: false,
        });
    }
    Ok(ready)
}
fn publish(root: &Path, dest: &Path, staged: &Path) -> io::Result<String> {
    let parent = ensure(root, dest.parent().unwrap())?;
    let death = dest.starts_with("audio/death");
    let mut taken: BTreeSet<_> = entries(&parent, true)
        .iter()
        .map(|p| name(p).to_lowercase())
        .collect();
    if death {
        taken.extend(files(&parent, AUDIO).iter().map(|p| stem(p).to_lowercase()));
    }
    for n in 1u64.. {
        let s = if n == 1 {
            name(dest).to_owned()
        } else {
            format!("{} {n}", name(dest))
        };
        if taken.contains(&s.to_lowercase()) {
            continue;
        }
        let target = if death && staged.is_file() {
            parent.join(format!("{s}.{}", ext(staged)))
        } else {
            parent.join(&s)
        };
        if target.try_exists()? {
            continue;
        }
        match fs::rename(staged, &target) {
            Ok(()) => return Ok(s),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
fn one(root: &Path, src: &Path, r: &mut ImportReport) -> io::Result<()> {
    let m = fs::symlink_metadata(src)?;
    if link(&m) || !safe(name(src)) {
        return Err(invalid());
    }
    let tmp = Temp::new(root)?;
    let mut paths = vec![];
    let mut base = src.to_path_buf();
    let title = if m.is_dir() { name(src) } else { stem(src) };
    if m.is_dir() {
        if tmp.0.canonicalize()?.starts_with(src.canonicalize()?) {
            return Err(invalid());
        }
        walk(src, 0, &mut paths)?;
    } else if has(src, &["zip"]) {
        base = tmp.0.join("input");
        fs::create_dir(&base)?;
        for p in archive::extract(src, &base)? {
            r.skipped.push(format!("{}：不支持的文件类型", p.display()))
        }
        walk(&base, 0, &mut paths)?;
    } else if has(src, &["rar", "7z"]) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "先解压成文件夹再拖进来",
        ));
    } else if allowed(src) {
        base = src.parent().ok_or_else(invalid)?.to_owned();
        paths.push(src.to_owned())
    } else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "请使用 MP3、WAV、OGG 或素材 ZIP",
        ));
    }
    paths.sort();
    let before = r.skipped.len() + r.loose.len();
    // 单独拖入现有目录中的一个风格时保留最近的类别和武器上下文。
    let mut label = title;
    if !has(src, &["zip"]) {
        if let Some(parent) = src.ancestors().skip(1).take(3).find(|p| {
            CATEGORIES
                .iter()
                .any(|(key, _)| name(p).eq_ignore_ascii_case(key))
        }) {
            base = parent.to_path_buf();
            label = name(parent);
        }
    }
    let extracted = m.is_file() && has(src, &["zip"]);
    let plan = plan(&base, label, &paths, r, extracted)?;
    if plan.is_empty() && before == r.skipped.len() + r.loose.len() {
        return Err(invalid());
    }
    let ready = stage(&tmp.0, plan, extracted, &mut r.skipped)?;
    for Staged { dest, dir, reduced } in ready {
        let s = publish(root, &dest, &dir)?;
        let key = dest
            .strip_prefix("audio")
            .unwrap_or(&dest)
            .iter()
            .next()
            .unwrap()
            .to_string_lossy();
        let shelf = match key.as_ref() {
            "kill_icons" => Shelf::Icon,
            "flash_images" => Shelf::FlashImage,
            k => Shelf::Sound {
                kind: match k {
                    "kill_sounds" | "weapon_kill_sounds" => Kill,
                    "kill_voices" | "weapon_kill_voices" => Voice,
                    "gun_sounds" => Gun,
                    "switch_weapons" => Switch,
                    "reload_sounds" => Reload,
                    "grenade_sounds" => Grenade,
                    "death" => Death,
                    "flash_audio" => Flash,
                    _ => Cue,
                },
            },
        };
        let idx = r
            .styles
            .iter()
            .position(|v| v.name == s && v.shelf == shelf)
            .unwrap_or_else(|| {
                r.styles.push(Installed {
                    shelf,
                    name: s.clone(),
                    weapons: vec![],
                });
                r.styles.len() - 1
            });
        if matches!(
            key.as_ref(),
            "weapon_kill_sounds"
                | "weapon_kill_voices"
                | "gun_sounds"
                | "switch_weapons"
                | "reload_sounds"
                | "grenade_sounds"
        ) {
            let weapons = &mut r.styles[idx].weapons;
            weapons.push(id(name(dest.parent().unwrap())).to_owned());
            weapons.sort();
            weapons.dedup();
        }
        let label = CATEGORIES
            .iter()
            .find(|v| v.0 == key)
            .and_then(|v| v.1.split_whitespace().next())
            .unwrap_or(&key);
        let note = if reduced {
            "（图集过大，已缩小或减少帧数）"
        } else {
            ""
        };
        r.done.push(format!("{label}：{s}{note}"));
    }
    Ok(())
}
pub fn import(root: &Path, paths: &[PathBuf]) -> ImportReport {
    let mut report = ImportReport::default();
    for src in paths {
        if let Err(e) = one(root, src, &mut report) {
            report.skipped.push(format!("{}：{e}", name(src)))
        }
    }
    report
}

fn destination(
    new: &NewStyle,
    weapon: Option<&Weapon>,
    f: &model::NewFile,
) -> Result<(PathBuf, String), StyleError> {
    use StyleError::*;
    let mut dir = PathBuf::from("audio");
    let base = match new.kind {
        Kill | Voice => {
            let lvl = f.level.filter(|n| (1..=5).contains(n)).ok_or(BadSlot)?;
            let cat = if new.kind == Kill {
                "kill_sounds"
            } else {
                "kill_voices"
            };
            if let Some(w) = weapon {
                dir.push(format!("weapon_{cat}"));
                dir.push(w.gsi)
            } else {
                dir.push(cat)
            }
            format!("{lvl}{}", if f.headshot { "-headshot" } else { "" })
        }
        Cue => {
            let cue = f.cue.ok_or(BadSlot)?;
            if let Some(&(key, _)) = ROUNDS.iter().find(|v| v.1 == cue) {
                dir.push("round_sounds");
                dir.push(key);
                key.into()
            } else if let Some((_, tokens)) = BOMB.iter().find(|v| v.0 == cue) {
                dir.push("c4_sounds");
                tokens[0].into()
            } else if cue == Cue::LowHealth {
                dir.push("health_warning");
                "1".into()
            } else {
                return Err(BadSlot);
            }
        }
        Gun | Switch | Reload | Grenade => {
            let w = weapon.ok_or(BadWeapon)?;
            let cat = match new.kind {
                Gun => "gun_sounds",
                Switch => "switch_weapons",
                Reload => "reload_sounds",
                _ => "grenade_sounds",
            };
            dir.push(cat);
            dir.push(bucket(cat, &[w.id]).ok_or(BadWeapon)?);
            "1".into()
        }
        Death => {
            dir.push("death");
            if new.files.len() == 1 {
                new.name.clone()
            } else {
                "1".into()
            }
        }
        Flash => {
            dir = "flash_audio".into();
            "1".into()
        }
    };
    Ok((dir.join(&new.name), base))
}

pub fn make(root: &Path, roots: &[PathBuf], new: &NewStyle) -> Result<Installed, StyleError> {
    use StyleError::*;
    let s = &new.name;
    if !safe(s) || !valid(s) || s.trim() != s {
        return Err(BadName);
    }
    if new.files.is_empty() {
        return Err(Empty);
    }
    let shelf = Shelf::Sound { kind: new.kind };
    for r in std::iter::once(root).chain(roots.iter().map(PathBuf::as_path)) {
        if !manage::parts(r, shelf, s, s)?.is_empty() {
            return Err(Exists);
        }
    }
    let weapon = new
        .weapon
        .as_deref()
        .filter(|w| !w.is_empty())
        .map(|w| Weapon::by_id(id(w)).ok_or(BadWeapon))
        .transpose()?;
    if weapon.is_some() && matches!(new.kind, Death | Flash | Cue) {
        return Err(BadWeapon);
    }
    if matches!(new.kind, Kill | Voice) && new.files.iter().all(|f| f.headshot) {
        return Err(BadSlot);
    }
    let mut plan = Plan::new();
    let mut counts = BTreeMap::new();
    for f in &new.files {
        let (dest, base) = destination(new, weapon, f)?;
        let p = Path::new(&f.path);
        if !has(p, AUDIO) || new.kind == Flash && has(p, &["ogg"]) {
            return Err(BadAudio(p.into()));
        }
        let m = fs::symlink_metadata(p)?;
        if m.len() > health::MAX_FILE {
            return Err(TooLarge);
        }
        if !m.is_file() || link(&m) || !health::audio(p) {
            return Err(BadAudio(p.into()));
        }
        let n = counts.entry((dest.clone(), base.clone())).or_insert(0usize);
        *n += 1;
        let key = match new.kind {
            Death | Flash if new.files.len() > 1 => format!("{:05}", *n),
            Gun if *n <= 5 => n.to_string(),
            _ if *n == 1 => base,
            Kill | Voice if *n <= 5 && (new.kind == Kill || weapon.is_none()) => {
                format!("{base}-{n}")
            }
            _ => return Err(BadSlot),
        };
        plan.entry(dest)
            .or_default()
            .push((p.into(), format!("{key}.{}", ext(p)).into()));
    }
    let tmp = Temp::new(root)?;
    let ready = stage(&tmp.0, plan, false, &mut vec![])?;
    let mut moves = vec![];
    for item in &ready {
        let parent = ensure(root, item.dest.parent().unwrap())?;
        let flat = item.dir.is_file();
        let target = if flat {
            parent.join(name(&item.dir))
        } else {
            root.join(&item.dest)
        };
        moves.push((item.dir.clone(), target));
    }
    for (i, (src, dst)) in moves.iter().enumerate() {
        if let Err(e) = manage::move_one(src, dst) {
            for (from, to) in moves[..i].iter().rev() {
                manage::move_one(to, from)?
            }
            return Err(e.into());
        }
    }
    Ok(Installed {
        shelf,
        name: s.clone(),
        weapons: weapon.into_iter().map(|w| w.id.to_owned()).collect(),
    })
}

pub fn export(roots: &[PathBuf], shelf: Shelf, name_: &str, to: &Path) -> Result<(), StyleError> {
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};
    use StyleError::*;
    if !safe(name_) || !valid(name_) {
        return Err(BadName);
    }
    let mut members = BTreeMap::new();
    let mut seen_dirs = BTreeSet::new();
    let mut bombs = vec![];
    for root in roots {
        for (src, dst) in manage::parts(root, shelf, name_, name_)? {
            let rel = dst.strip_prefix(root).map_err(|_| invalid())?;
            let mut add = |path: PathBuf, relative: PathBuf| {
                let key = relative.to_string_lossy().replace('\\', "/");
                members.entry(key.to_lowercase()).or_insert((key, path));
            };
            if src.is_file() {
                if matches!(shelf, Shelf::Sound { kind: Kill | Voice }) {
                    let (prefix, _, _) = flat_style(&src).ok_or_else(invalid)?;
                    let suffix = &name(&src)[prefix.len()..];
                    add(src.clone(), rel.parent().unwrap().join(name_).join(suffix));
                } else {
                    add(src, rel.into())
                }
                continue;
            }
            if rel.starts_with("audio/c4_sounds") {
                let paths = files(&src, AUDIO)
                    .into_iter()
                    .filter(|p| !name(p).starts_with(['.', '~', '$']))
                    .collect::<Vec<_>>();
                if !paths.is_empty() {
                    bombs.push((rel.to_owned(), paths));
                }
                continue;
            }
            if seen_dirs.contains(rel) {
                continue;
            }
            let mut paths = vec![];
            walk(&src, 0, &mut paths)?;
            for p in paths {
                let sub = p.strip_prefix(&src).unwrap();
                let depth = sub.components().count();
                if sub
                    .iter()
                    .any(|s| s.to_string_lossy().starts_with(['.', '~', '$']))
                {
                    continue;
                }
                let include = match shelf {
                    Shelf::Sound { .. } => depth == 1 && has(&p, AUDIO),
                    Shelf::FlashImage => depth == 1 && has(&p, FLASH_IMG),
                    Shelf::Icon if src.parent() == Some(root) => depth == 1 && has(&p, FRAME),
                    Shelf::Icon => match depth {
                        1 => {
                            matches!(name(&p), "style.json" | "preview.png")
                                || level(&stem(&p).to_lowercase()) && allowed(&p)
                        }
                        2 => level(&name(p.parent().unwrap()).to_lowercase()) && has(&p, FRAME),
                        _ => false,
                    },
                };
                if include {
                    seen_dirs.insert(rel.to_owned());
                    add(p.clone(), rel.join(sub))
                }
            }
        }
    }
    // 多个根里的 C4 目录按事件合并，单独的无名安放声合并后也得能认出。
    let merge = bombs.len() > 1;
    let mut selected = BTreeSet::new();
    for (rel, paths) in bombs {
        let single = paths.len() == 1;
        for p in paths {
            let mut file = name(&p).to_owned();
            if merge {
                let cue = bomb_cue(&p).or_else(|| single.then_some(Cue::BombPlanted));
                if let Some(cue) = cue {
                    if !selected.insert(cue) {
                        continue;
                    }
                    if bomb_cue(&p).is_none() {
                        file = format!("planted-{file}")
                    }
                }
            }
            let key = rel.join(file).to_string_lossy().replace('\\', "/");
            members.entry(key.to_lowercase()).or_insert((key, p));
        }
    }
    if members.is_empty() {
        return Err(Missing);
    }
    if members.len() > 5000 {
        return Err(TooLarge);
    }
    let parent = to
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = Temp::new(parent)?;
    let file = temp.0.join("pack.zip");
    let mut zip = ZipWriter::new(fs::File::create_new(&file)?);
    // 已压缩的素材直接存储，避免纯色图等触发解包倍率限制。
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut total = 0;
    for (key, p) in members.into_values() {
        if !key.split('/').all(safe) {
            return Err(BadName);
        }
        let mut input = fs::File::open(p)?;
        let len = input.metadata()?.len();
        if len > health::MAX_FILE || total + len > 500 * 1024 * 1024 {
            return Err(TooLarge);
        }
        total += len;
        zip.start_file(key, options).map_err(io::Error::other)?;
        if io::copy(&mut input.by_ref().take(len + 1), &mut zip)? != len {
            return Err(invalid().into());
        }
    }
    zip.finish().map_err(io::Error::other)?.sync_all()?;
    fs::rename(file, to)?;
    Ok(())
}
