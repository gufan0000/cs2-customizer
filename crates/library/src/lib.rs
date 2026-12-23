//! 索引只保存路径。重新扫描后由调用方整体替换。
mod archive;
mod atlas;
mod health;
mod install;
mod manage;
pub use health::check;
pub use install::{copy_legacy, import};
pub use install::{export, make};
pub use manage::{edit_icon, folder, icon_info};
pub use manage::{remove, rename, StyleError};
use model::{
    Cue, PerWeapon,
    SoundKind::{self, *},
    Weapon,
};
use std::{
    cmp::Ordering,
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy)]
pub enum Want<'a> {
    Kill {
        style: &'a str,
        weapon: Option<&'a str>,
        streak: u32,
        headshot: bool,
    },
    Voice {
        style: &'a str,
        weapon: Option<&'a str>,
        streak: u32,
        headshot: bool,
    },
    Gun {
        style: &'a str,
        weapon: &'a str,
    },
    Switch {
        style: &'a str,
        weapon: &'a str,
    },
    Reload {
        style: &'a str,
        weapon: &'a str,
    },
    Death {
        style: &'a str,
    },
    Grenade {
        style: &'a str,
        weapon: &'a str,
    },
    Cue {
        cue: Cue,
        style: &'a str,
    },
    Flash {
        style: &'a str,
    },
}

fn valid(s: &str) -> bool {
    let s = s.trim();
    !s.starts_with('.')
        && !["", "0", "none", "off", "disabled", "不启用", "未启用"]
            .iter()
            .any(|key| s.eq_ignore_ascii_case(key))
}
pub fn style_for<'a>(
    default: &'a Option<String>,
    per: &'a PerWeapon,
    weapon: Option<&str>,
) -> Option<&'a str> {
    weapon
        .and_then(|w| per.get(id(w)))
        .unwrap_or(default)
        .as_deref()
        .filter(|s| valid(s))
}
fn id(w: &str) -> &str {
    if w == "smoke" {
        "smokegrenade"
    } else {
        Weapon::by_gsi(w).map_or(w, |w| w.id)
    }
}
const AUDIO: &[&str] = &["mp3", "wav", "ogg"];
const VIDEO: &[&str] = &["mp4", "mov", "webm", "avi", "mkv", "m4v", "wmv"];
const FRAME: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "webp", "tga", "tif", "tiff", "apng",
];
const FLASH_IMG: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];
const ROUNDS: &[(&str, Cue)] = &[
    ("start", Cue::RoundStart),
    ("action", Cue::RoundAction),
    ("win", Cue::RoundWin),
    ("lose", Cue::RoundLose),
    ("mvp", Cue::Mvp),
    ("assist", Cue::Assist),
    ("match_start", Cue::MatchStart),
    ("halftime", Cue::Halftime),
    ("match_end", Cue::MatchEnd),
];
const BOMB: &[(Cue, &[&str])] = &[
    (
        Cue::BombPlanted,
        &["planted", "install", "bomb", "下包", "安放"],
    ),
    (Cue::BombDefused, &["defused", "defuse", "拆除", "拆包"]),
    (Cue::BombExploded, &["exploded", "explode", "boom", "爆炸"]),
];
fn bomb_cue(p: &Path) -> Option<Cue> {
    // bomb_defused 中的 bomb 不能把拆除声也算成安放声。
    let s = stem(p).to_lowercase();
    BOMB.iter()
        .rev()
        .find(|(_, tokens)| tokens.iter().any(|t| s.contains(t)))
        .map(|v| v.0)
}
fn name(p: &Path) -> &str {
    p.file_name().and_then(|v| v.to_str()).unwrap_or("")
}
fn stem(p: &Path) -> &str {
    p.file_stem().and_then(|v| v.to_str()).unwrap_or("")
}
fn ext(p: &Path) -> &str {
    p.extension().and_then(|v| v.to_str()).unwrap_or("")
}
fn has(p: &Path, exts: &[&str]) -> bool {
    exts.iter().any(|e| e.eq_ignore_ascii_case(ext(p)))
}
fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}
fn entries(dir: &Path, dirs: bool) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_type()
                .is_ok_and(|t| if dirs { t.is_dir() } else { t.is_file() })
        })
        .map(|e| e.path())
        .collect();
    v.sort_by_cached_key(|p| name(p).to_lowercase());
    v
}
fn files(dir: &Path, exts: &[&str]) -> Vec<PathBuf> {
    entries(dir, false)
        .into_iter()
        .filter(|p| has(p, exts))
        .collect()
}
fn natural(a: &str, b: &str) -> Ordering {
    fn chunks(s: &str) -> impl Iterator<Item = &str> {
        let mut tail = s;
        std::iter::from_fn(move || {
            let digit = tail.as_bytes().first()?.is_ascii_digit();
            let n = tail
                .find(|c: char| c.is_ascii_digit() != digit)
                .unwrap_or(tail.len());
            let (h, t) = tail.split_at(n);
            tail = t;
            Some(h)
        })
    }
    let (a1, b1) = (a.to_lowercase(), b.to_lowercase());
    let key = |s: &str| s.as_bytes()[0].is_ascii_digit();
    for (x, y) in chunks(&a1).zip(chunks(&b1)) {
        let ord = if key(x) && key(y) {
            let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            x.len().cmp(&y.len()).then(x.cmp(y))
        } else {
            x.cmp(y)
        };
        if !ord.is_eq() {
            return ord;
        }
    }
    chunks(&a1).count().cmp(&chunks(&b1).count()).then(a.cmp(b))
}
fn exact<'a>(paths: &'a [PathBuf], s: &str) -> Option<&'a PathBuf> {
    AUDIO.iter().find_map(|e| {
        paths
            .iter()
            .find(|p| stem(p).eq_ignore_ascii_case(s) && ext(p).eq_ignore_ascii_case(e))
    })
}
// 散放的编号文件和风格目录共享名字；纯编号仍留给旧版的默认回退。
fn flat_style(p: &Path) -> Option<(&str, u32, bool)> {
    let s = stem(p);
    let base = s.strip_suffix("-headshot").unwrap_or(s);
    let n = base.chars().next_back()?.to_digit(10)?;
    if !(1..=5).contains(&n) {
        return None;
    }
    let style = &base[..base.len() - 1];
    (valid(style) && !style.ends_with('-')).then_some((style, n, base != s))
}
fn level(s: &str) -> bool {
    matches!(
        s.strip_suffix("hs").unwrap_or(s),
        "1" | "2" | "3" | "4" | "5"
    )
}
fn icons(dir: &Path) -> bool {
    let paths = entries(dir, false);
    paths.iter().any(|p| {
        level(&stem(p).to_lowercase())
            && (has(p, &["gif"])
                || has(p, &["png"])
                    && paths
                        .iter()
                        .any(|q| has(q, &["json"]) && stem(p).eq_ignore_ascii_case(stem(q))))
    }) || entries(dir, true)
        .iter()
        .any(|d| level(&name(d).to_lowercase()) && !files(d, FRAME).is_empty())
}

#[derive(Default)]
struct Bank {
    count: u32,
    simple: Vec<PathBuf>,
    levels: BTreeMap<(u32, bool), Vec<PathBuf>>,
    cues: BTreeMap<Cue, PathBuf>,
}
impl Bank {
    fn numbered(&mut self, paths: &[PathBuf], variants: bool) {
        for n in 1..=5 {
            for hs in [false, true] {
                let base = format!("{n}{}", if hs { "-headshot" } else { "" });
                let Some(p) = exact(paths, &base) else {
                    continue;
                };
                let mut list = vec![p.clone()];
                if variants {
                    let prefix = format!("{base}-");
                    let mut extra: Vec<_> = paths
                        .iter()
                        .filter_map(|p| {
                            let suffix = stem(p).to_ascii_lowercase();
                            let num = suffix.strip_prefix(&prefix)?;
                            num.bytes()
                                .all(|b| b.is_ascii_digit())
                                .then_some((num.parse::<u64>().ok()?, p))
                        })
                        .collect();
                    extra.sort();
                    list.extend(extra.into_iter().take(4).map(|(_, p)| p.clone()));
                }
                self.levels.insert((n, hs), list);
            }
        }
    }
    fn choose(&self, n: u32, hs: bool) -> Option<&[PathBuf]> {
        if n == 0 {
            return None;
        }
        let n = n.min(5);
        let first = self.levels.keys().find(|k| !k.1)?;
        if hs {
            let target =
                if self.levels.len() == 2 && first.0 == 1 && self.levels.contains_key(&(1, true)) {
                    1
                } else {
                    n
                };
            if let Some(paths) = self.levels.get(&(target, true)) {
                return Some(paths);
            }
        }
        self.levels
            .range(..=(n, false))
            .rev()
            .find(|(k, _)| !k.1)
            .map(|(_, v)| v.as_slice())
            .or_else(|| Some(&self.levels[first]))
    }
}

type Styles = BTreeMap<String, Bank>;
#[derive(Default)]
pub struct Library {
    banks: BTreeMap<SoundKind, BTreeMap<String, Styles>>,
    // 老的无风格键先探测 default，再找散放的击杀音和首个能提供该档的通用风格。
    fallback: BTreeMap<SoundKind, Bank>,
    icons: BTreeMap<String, PathBuf>,
    images: BTreeMap<String, Vec<PathBuf>>,
}
impl Library {
    pub fn scan(roots: &[PathBuf]) -> Self {
        let mut out = Self::default();
        for root in roots {
            let audio = root.join("audio");
            for (cat, kind) in [
                ("kill_sounds", Kill),
                ("kill_voices", Voice),
                ("health_warning", Cue),
                ("c4_sounds", Cue),
            ] {
                out.styles(&audio.join(cat), kind, "", cat)
            }
            for (cat, kind) in [
                ("weapon_kill_sounds", Kill),
                ("weapon_kill_voices", Voice),
                ("gun_sounds", Gun),
                ("switch_weapons", Switch),
                ("reload_sounds", Reload),
                ("grenade_sounds", Grenade),
            ] {
                for d in entries(&audio.join(cat), true) {
                    let w = id(name(&d));
                    if kind == Gun && !Weapon::by_id(w).is_some_and(Weapon::is_gun)
                        || kind == Grenade
                            && !Weapon::by_id(w)
                                .is_some_and(|w| w.class == model::WeaponClass::Grenade)
                    {
                        continue;
                    }
                    out.styles(&d, kind, w, cat);
                }
            }
            for &(key, _) in ROUNDS {
                out.styles(&audio.join("round_sounds").join(key), Cue, "", key)
            }
            out.styles(&root.join("flash_audio"), Flash, "", "");
            out.styles(&audio.join("death"), Death, "", "");
            let mut deaths = files(&audio.join("death"), AUDIO);
            deaths.sort_by_key(|p| AUDIO.iter().position(|e| ext(p).eq_ignore_ascii_case(e)));
            for p in deaths {
                if valid(stem(&p)) {
                    let b = out.bank(Death, "", stem(&p));
                    if b.simple.is_empty() {
                        b.simple.push(p);
                        b.count = 1;
                    }
                }
            }
            for d in entries(&root.join("kill_icons"), true) {
                if valid(name(&d)) && icons(&d) {
                    out.icons.entry(name(&d).into()).or_insert(d);
                }
            }
            if (1..=5).any(|n| !files(&root.join(format!("kill1-{n}")), FRAME).is_empty()) {
                out.icons.entry("默认".into()).or_insert(root.clone());
            }
            for d in entries(&root.join("flash_images"), true) {
                let v = files(&d, FLASH_IMG);
                if valid(name(&d)) && !v.is_empty() {
                    out.images.entry(name(&d).into()).or_insert(v);
                }
            }
        }
        for kind in [Kill, Voice] {
            let mut fallback = Bank::default();
            let styles = out.banks.get(&kind).and_then(|by_weapon| by_weapon.get(""));
            let mut merge = |bank: &Bank| {
                for (&key, paths) in &bank.levels {
                    fallback.levels.entry(key).or_insert_with(|| paths.clone());
                }
            };
            if let Some(b) = styles.and_then(|s| s.get("default")) {
                merge(b)
            }
            if kind == Kill {
                for root in roots {
                    let mut flat = Bank::default();
                    flat.numbered(&files(&root.join("audio/kill_sounds"), AUDIO), true);
                    merge(&flat);
                }
            }
            if let Some(styles) = styles {
                let mut ordered: Vec<_> = styles.iter().collect();
                ordered.sort_by_cached_key(|(s, _)| s.to_lowercase());
                for (_, bank) in ordered {
                    merge(bank)
                }
            }
            out.fallback.insert(kind, fallback);
        }
        out
    }
    fn bank(&mut self, k: SoundKind, w: &str, s: &str) -> &mut Bank {
        self.banks
            .entry(k)
            .or_default()
            .entry(w.into())
            .or_default()
            .entry(s.into())
            .or_default()
    }
    fn styles(&mut self, parent: &Path, k: SoundKind, w: &str, key: &str) {
        for dir in entries(parent, true) {
            if !valid(name(&dir)) {
                continue;
            }
            let paths = files(&dir, if k == Flash { &["mp3", "wav"] } else { AUDIO });
            if paths.is_empty() {
                continue;
            }
            let b = self.bank(k, w, name(&dir));
            if k == Cue {
                let before = b.cues.len();
                if key == "c4_sounds" {
                    for p in &paths {
                        let cue =
                            bomb_cue(p).or_else(|| (paths.len() == 1).then_some(Cue::BombPlanted));
                        if let Some(cue) = cue {
                            b.cues.entry(cue).or_insert_with(|| p.clone());
                        }
                    }
                } else {
                    let cue = ROUNDS
                        .iter()
                        .find(|v| v.0 == key)
                        .map_or(Cue::LowHealth, |v| v.1);
                    b.cues.entry(cue).or_insert_with(|| {
                        if cue == Cue::LowHealth {
                            paths[0].clone()
                        } else {
                            exact(&paths, key).unwrap_or(&paths[0]).clone()
                        }
                    });
                }
                if b.cues.len() > before {
                    b.count += paths.len() as u32
                }
            } else if b.count == 0 {
                b.count = paths.len() as u32;
                match k {
                    Kill | Voice => b.numbered(&paths, k == Kill || w.is_empty()),
                    Gun => b.simple = paths.into_iter().take(5).collect(),
                    Flash | Death => b.simple = paths,
                    _ => b.simple.push(paths[0].clone()),
                }
            }
        }
        if matches!(k, Kill | Voice) {
            let mut paths = files(parent, AUDIO);
            paths.sort_by_key(|p| AUDIO.iter().position(|e| ext(p).eq_ignore_ascii_case(e)));
            for p in paths {
                if let Some((style, n, hs)) = flat_style(&p) {
                    let b = self.bank(k, w, style);
                    if let std::collections::btree_map::Entry::Vacant(slot) =
                        b.levels.entry((n, hs))
                    {
                        slot.insert(vec![p]);
                        b.count += 1;
                    }
                }
            }
        }
    }
    pub fn has_style(&self, kind: SoundKind, weapon: Option<&str>, style: &str) -> bool {
        let Some(banks) = self.banks.get(&kind) else {
            return false;
        };
        let has = |w: &str| banks.get(id(w)).is_some_and(|b| b.contains_key(style));
        match weapon {
            Some(w) if has(w) => true,
            _ if matches!(kind, Kill | Voice) => {
                has("") || style == "default" && self.fallback.contains_key(&kind)
            }
            Some(_) => false,
            None => banks.values().any(|b| b.contains_key(style)),
        }
    }
    pub fn summary(&self) -> model::Library {
        let mut out = model::Library {
            icons: self.icons.keys().cloned().collect(),
            flash_images: self.images.keys().cloned().collect(),
            ..Default::default()
        };
        for names in [&mut out.icons, &mut out.flash_images] {
            names.sort_by(|a, b| natural(a, b))
        }
        for (&kind, weapons) in &self.banks {
            for (w, styles) in weapons {
                for (name, b) in styles {
                    out.sounds.push(model::Pack {
                        kind,
                        name: name.clone(),
                        weapon: (!w.is_empty()).then(|| w.clone()),
                        levels: b
                            .levels
                            .keys()
                            .filter_map(|&(n, h)| (!h).then_some(n))
                            .collect(),
                        headshot: b.levels.keys().any(|k| k.1),
                        files: b.count,
                        cues: b.cues.keys().copied().collect(),
                    });
                }
            }
        }
        out.sounds.sort_by(|a, b| {
            a.kind
                .cmp(&b.kind)
                .then(a.weapon.cmp(&b.weapon))
                .then_with(|| natural(&a.name, &b.name))
        });
        out
    }
    pub fn resolve(&self, want: &Want, pick: u32) -> Option<&Path> {
        let get = |k, w: &str, s: &str| self.banks.get(&k)?.get(id(w))?.get(s);
        let paths = match *want {
            Want::Kill {
                style,
                weapon,
                streak,
                headshot,
            }
            | Want::Voice {
                style,
                weapon,
                streak,
                headshot,
            } => {
                let k = if matches!(want, Want::Kill { .. }) {
                    Kill
                } else {
                    Voice
                };
                let bank = weapon
                    .and_then(|w| get(k, w, style))
                    .or_else(|| get(k, "", style));
                if streak == 0 || bank.is_none() && style != "default" {
                    return None;
                }
                bank.and_then(|b| b.choose(streak, headshot)).or_else(|| {
                    let generic = &self.fallback.get(&k)?.levels;
                    [streak.min(5), 1].into_iter().find_map(|n| {
                        generic
                            .get(&(n, headshot))
                            .or_else(|| generic.get(&(n, false)))
                            .map(Vec::as_slice)
                    })
                })?
            }
            Want::Gun { style, weapon } => &get(Gun, weapon, style)?.simple,
            Want::Switch { style, weapon } => &get(Switch, weapon, style)?.simple,
            Want::Reload { style, weapon } => &get(Reload, weapon, style)?.simple,
            Want::Grenade { style, weapon } => &get(Grenade, weapon, style)?.simple,
            Want::Death { style } => &get(Death, "", style)?.simple,
            Want::Flash { style } => &get(Flash, "", style)?.simple,
            Want::Cue { style, cue } => {
                return get(Cue, "", style)?.cues.get(&cue).map(PathBuf::as_path)
            }
        };
        paths.get(pick as usize % paths.len()).map(PathBuf::as_path)
    }
    pub fn icon_dir(&self, style: &str) -> Option<&Path> {
        self.icons.get(style).map(PathBuf::as_path)
    }
    pub fn flash_images(&self, style: &str) -> &[PathBuf] {
        self.images.get(style).map_or(&[], Vec::as_slice)
    }
}
