//! 道具瞄点：按键 → 选位置 → 选道具 → 出站位图和瞄准图。
//! 图放在 `utility_guides/<地图>/<T|CT>/<位置>/<名字>_站位.jpg` 和 `<名字>_瞄准.jpg`。
use crate::words;
use model::{GameState, HoldOrToggle, Team, Utility, UtilitySort};
use overlay::{Guide, Menu, Show};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// 菜单开着时才听的键
pub const DIGITS: [&str; 21] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "num0", "num1", "num2", "num3", "num4",
    "num5", "num6", "num7", "num8", "num9", "escape",
];
const PAGE: usize = 8;

#[derive(Clone, Debug)]
struct Spot {
    name: String,
    images: [PathBuf; 2],
}
type Places = Vec<(String, Vec<Spot>)>;
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Used {
    n: u32,
    /// Unix 秒
    at: u64,
}
#[derive(Default)]
enum Open {
    #[default]
    No,
    /// 正在选位置，或已经选了第几个位置、在选道具
    Pick { place: Option<usize>, page: usize },
    /// 图亮着，到这个时刻为止
    Picture {
        until: Option<u64>,
        renew: Option<u64>,
        guide: Guide,
    },
}
#[derive(Default)]
pub struct Aim {
    open: Open,
    places: Places,
    map: String,
    used: BTreeMap<String, Used>,
    file: PathBuf,
}

fn dirs(p: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<_> = fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(n, _)| !n.starts_with('.'))
        .collect();
    out.sort();
    out
}
fn spots(p: &Path) -> Vec<Spot> {
    let mut half = BTreeMap::<String, [Option<PathBuf>; 2]>::new();
    for e in fs::read_dir(p).into_iter().flatten().flatten() {
        let path = e.path();
        let image = path.extension().is_some_and(|x| {
            ["jpg", "jpeg", "png"]
                .iter()
                .any(|v| x.eq_ignore_ascii_case(v))
        });
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()).filter(|_| image) else {
            continue;
        };
        for (i, end) in ["_站位", "_瞄准"].iter().enumerate() {
            if let Some(name) = stem.strip_suffix(end) {
                half.entry(name.into()).or_default()[i] = Some(path.clone());
            }
        }
    }
    half.into_iter()
        .filter_map(|(name, [a, b])| {
            Some(Spot {
                name,
                images: [a?, b?],
            })
        })
        .collect()
}
/// 这张图、这个阵营的瞄点。直接放在地图下面的位置两边都看得到
fn load(roots: &[PathBuf], map: &str, team: Team) -> Places {
    let side = match team {
        Team::T => "T",
        Team::Ct => "CT",
    };
    let mut out: Places = vec![];
    for root in roots {
        let map = root.join("utility_guides").join(map);
        let shared = dirs(&map)
            .into_iter()
            .filter(|(n, _)| n != "T" && n != "CT");
        for (place, dir) in dirs(&map.join(side)).into_iter().chain(shared) {
            let found = spots(&dir);
            if found.is_empty() {
                continue;
            }
            match out.iter_mut().find(|p| p.0 == place) {
                Some((_, have)) => {
                    for s in found {
                        if !have.iter().any(|h| h.name == s.name) {
                            have.push(s)
                        }
                    }
                }
                None => out.push((place, found)),
            }
        }
    }
    out
}

pub fn maps(roots: &[PathBuf]) -> Vec<model::AimMap> {
    let names: std::collections::BTreeSet<_> = roots
        .iter()
        .flat_map(|r| dirs(&r.join("utility_guides")))
        .map(|(name, _)| name)
        .collect();
    names
        .into_iter()
        .filter_map(|map| {
            // 两队都能看到的公用图只算一次，同名但分阵营的图各算一次。
            let spots = [Team::T, Team::Ct]
                .into_iter()
                .flat_map(|side| load(roots, &map, side))
                .flat_map(|(_, v)| v.into_iter().map(|s| s.images))
                .collect::<std::collections::HashSet<_>>()
                .len() as u32;
            (spots > 0).then_some(model::AimMap { map, spots })
        })
        .collect()
}

// 画面层一张卡最多留十分钟，提前续上，最后一段仍按原定时刻结束。
fn duration(g: &mut Guide, now: u64, until: Option<u64>) -> Option<u64> {
    let left = until.map_or(u64::MAX, |t| t.saturating_sub(now));
    g.ms = left.min(600_000) as u32;
    (left > 600_000).then_some(now + 590_000)
}
fn picture(s: &Utility, spot: Spot, ms: u32) -> Guide {
    Guide {
        title: spot.name,
        images: spot.images,
        opacity: s.opacity,
        scale: s.scale,
        x: s.x,
        y: s.y,
        ms,
    }
}
pub fn preview(roots: &[PathBuf], s: &Utility) -> Option<Show> {
    for root in roots {
        for (map, _) in dirs(&root.join("utility_guides")) {
            for side in [Team::T, Team::Ct] {
                if let Some(spot) = load(std::slice::from_ref(root), &map, side)
                    .into_iter()
                    .flat_map(|(_, v)| v)
                    .next()
                {
                    return Some(Show::Guide(Some(picture(s, spot, 4000))));
                }
            }
        }
    }
    None
}
impl Aim {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("aim-used.json");
        let used = fs::read(&file)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        Self {
            used,
            file,
            ..Default::default()
        }
    }
    /// 菜单开着，要听数字键
    pub fn picking(&self) -> bool {
        matches!(self.open, Open::Pick { .. })
    }
    fn key(&self, place: &str, spot: &str) -> String {
        format!("{}/{place}/{spot}", self.map)
    }
    fn sort(&mut self, by: UtilitySort) {
        if by == UtilitySort::Manual {
            return;
        }
        let score = |u: Used| match by {
            UtilitySort::Recent => u.at,
            _ => u.n.into(),
        };
        let mut places = std::mem::take(&mut self.places);
        let rank = |place: &str, s: &Spot| {
            score(
                self.used
                    .get(&self.key(place, &s.name))
                    .copied()
                    .unwrap_or_default(),
            )
        };
        for (place, spots) in &mut places {
            spots.sort_by_key(|s| Reverse(rank(place, s)));
        }
        places.sort_by_key(|(place, spots)| {
            let all = spots.iter().map(|s| rank(place, s));
            Reverse(if by == UtilitySort::Recent {
                all.max().unwrap_or(0)
            } else {
                all.sum()
            })
        });
        self.places = places;
    }
    fn menu(&self, s: &Utility) -> Show {
        let Open::Pick { place, page } = self.open else {
            return Show::Menu(None);
        };
        let names: Vec<&str> = match place {
            None => self.places.iter().map(|p| p.0.as_str()).collect(),
            Some(i) => self.places[i].1.iter().map(|s| s.name.as_str()).collect(),
        };
        let more = names.len() > 9;
        let mut items: Vec<String> = names
            .into_iter()
            .skip(page * PAGE)
            .take(if more { PAGE } else { 9 })
            .map(Into::into)
            .collect();
        if more {
            while items.len() < PAGE {
                items.push(String::new())
            }
            items.push("下一页".into());
        }
        Show::Menu(Some(Menu {
            title: match place {
                None => format!("{} · 选位置", words::map(&self.map)),
                Some(i) => format!("{} · 选道具", self.places[i].0),
            },
            items,
            foot: match place {
                None => "按数字选，0 或 Esc 关闭",
                Some(_) => "按数字选，0 返回，Esc 关闭",
            }
            .into(),
            opacity: s.menu_opacity,
        }))
    }
    pub fn close(&mut self) -> Vec<Show> {
        match std::mem::take(&mut self.open) {
            Open::No => vec![],
            Open::Pick { .. } => vec![Show::Menu(None)],
            Open::Picture { .. } => vec![Show::Guide(None)],
        }
    }
    /// 按下或松开了瞄点键。`Err` 是打不开的原因
    pub fn hotkey(
        &mut self,
        down: bool,
        s: &Utility,
        st: &GameState,
        roots: &[PathBuf],
        now: u64,
    ) -> Result<Vec<Show>, String> {
        let on = match self.open {
            Open::No => false,
            Open::Pick { .. } => true,
            Open::Picture { until, .. } => until.is_none_or(|end| now < end),
        };
        if !down {
            return Ok(if s.trigger == HoldOrToggle::Hold {
                self.close()
            } else {
                vec![]
            });
        }
        if on {
            return Ok(self.close());
        }
        let (Some(map), Some(team), true) =
            (&st.map, st.team, st.alive && st.connected && !st.spectating)
        else {
            return Ok(vec![]);
        };
        // 创意工坊的图名前面带一串编号
        self.map = map.rsplit('/').next().unwrap_or(map).to_owned();
        if !crate::assets::plain(&self.map) {
            return Ok(vec![]);
        }
        self.places = load(roots, &self.map, team);
        if self.places.is_empty() {
            return Err(format!("{}还没有瞄点图", words::map(&self.map)));
        }
        self.sort(s.sort);
        self.open = Open::Pick {
            place: None,
            page: 0,
        };
        Ok(vec![Show::Guide(None), self.menu(s)])
    }
    /// 菜单开着时按了数字或 Esc
    pub fn digit(&mut self, key: &str, s: &Utility, now: u64) -> Vec<Show> {
        let Open::Pick { place, page } = self.open else {
            return vec![];
        };
        let Ok(n) = key.trim_start_matches("num").parse::<usize>() else {
            return self.close();
        };
        let len = match place {
            None => self.places.len(),
            Some(i) => self.places[i].1.len(),
        };
        if n == 0 {
            if place.is_none() {
                return self.close();
            }
            self.open = Open::Pick {
                place: None,
                page: 0,
            };
            return vec![self.menu(s)];
        }
        if len > 9 && n == 9 {
            let page = if (page + 1) * PAGE < len { page + 1 } else { 0 };
            self.open = Open::Pick { place, page };
            return vec![self.menu(s)];
        }
        let i = page * PAGE + n - 1;
        if i >= len {
            return vec![];
        }
        let Some(p) = place else {
            self.open = Open::Pick {
                place: Some(i),
                page: 0,
            };
            return vec![self.menu(s)];
        };
        let (name, spot) = (self.places[p].0.clone(), self.places[p].1[i].clone());
        let used = self.used.entry(self.key(&name, &spot.name)).or_default();
        used.n = used.n.saturating_add(1);
        used.at = std::time::SystemTime::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_secs();
        if let Ok(v) = serde_json::to_vec(&self.used) {
            // 丢了只影响排序
            let _ = fs::write(&self.file, v);
        }
        // 按住才显示的，松手时收；旧版里 0 也是一直留着
        let until =
            (s.trigger != HoldOrToggle::Hold && s.show_ms != 0).then(|| now + u64::from(s.show_ms));
        let mut guide = picture(s, spot, 0);
        let renew = duration(&mut guide, now, until);
        self.open = Open::Picture {
            until,
            renew,
            guide: guide.clone(),
        };
        vec![Show::Menu(None), Show::Guide(Some(guide))]
    }
    pub fn renewal(&self) -> Option<u64> {
        match self.open {
            Open::Picture { renew, .. } => renew,
            _ => None,
        }
    }
    pub fn renew(&mut self, now: u64) -> Option<Show> {
        if !crate::due(self.renewal(), now) {
            return None;
        }
        let Open::Picture {
            until,
            renew,
            guide,
        } = &mut self.open
        else {
            return None;
        };
        if until.is_some_and(|t| now >= t) {
            self.open = Open::No;
            return Some(Show::Guide(None));
        }
        *renew = duration(guide, now, *until);
        Some(Show::Guide(Some(guide.clone())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn title(v: &[Show]) -> (String, usize) {
        v.iter()
            .find_map(|s| match s {
                Show::Menu(Some(m)) => Some((m.title.clone(), m.items.len())),
                _ => None,
            })
            .unwrap()
    }
    #[test]
    fn pick_sort_page_and_close() {
        let root = std::env::current_exe()
            .unwrap()
            .with_file_name(format!("aim-{}", std::process::id()));
        let map = root.join("utility_guides/de_inferno");
        for (place, n) in [("T/香蕉道", 11), ("T/中路", 1), ("CT/A点", 1), ("通用", 1)] {
            let d = map.join(place);
            fs::create_dir_all(&d).unwrap();
            for i in 0..n {
                fs::write(d.join(format!("雷{i:02}_站位.jpg")), []).unwrap();
                fs::write(d.join(format!("雷{i:02}_瞄准.PNG")), []).unwrap();
            }
            fs::write(d.join("缺一张_站位.jpg"), []).unwrap();
        }
        let roots = [root.clone()];
        let s = Utility::default();
        let mut st = GameState {
            connected: true,
            alive: true,
            map: Some("workshop/123/de_inferno".into()),
            team: Some(Team::T),
            ..Default::default()
        };
        let mut a = Aim::new(&root);
        let v = a.hotkey(true, &s, &st, &roots, 0).unwrap();
        assert_eq!(title(&v), ("炼狱小镇 · 选位置".into(), 3), "对面的不显示");
        let i = a.places.iter().position(|p| p.0 == "香蕉道").unwrap() + 1;
        assert_eq!(title(&a.digit(&i.to_string(), &s, 0)).1, 9);
        a.digit("9", &s, 0);
        assert!(a.digit("4", &s, 0).is_empty(), "空的一行按了没反应");
        let v = a.digit("num3", &s, 0);
        assert!(matches!(&v[1], Show::Guide(Some(g)) if g.title == "雷10"));
        assert!(!a.picking());
        // 图还亮着，再按就收；收了再按重新开菜单，用过的排最前
        a.hotkey(true, &s, &st, &roots, 9_999).unwrap();
        assert!(matches!(a.open, Open::No));
        let mut a = Aim::new(&root);
        a.hotkey(true, &s, &st, &roots, 20_000).unwrap();
        assert_eq!(a.places[0].0, "香蕉道");
        assert_eq!(a.places[0].1[0].name, "雷10");
        a.digit("1", &s, 0);
        a.digit("0", &s, 0);
        assert!(a.picking());
        a.digit("escape", &s, 0);
        assert!(!a.picking());
        st.spectating = true;
        assert!(a.hotkey(true, &s, &st, &roots, 0).unwrap().is_empty());
        st.spectating = false;
        assert!(matches!(preview(&roots,&s),Some(Show::Guide(Some(g))) if g.ms==4000));
        let s = Utility {
            show_ms: 0,
            trigger: HoldOrToggle::Toggle,
            ..s
        };
        a.hotkey(true, &s, &st, &roots, 0).unwrap();
        a.digit("1", &s, 0);
        a.digit("1", &s, 0);
        assert!(a.renew(590000).is_some());
        assert!(a.renew(1180000).is_some());
        assert!(matches!(
            a.hotkey(true, &s, &st, &roots, 1200000).unwrap().as_slice(),
            [Show::Guide(None)]
        ));
        st.alive = false;
        assert!(a.hotkey(true, &s, &st, &roots, 0).unwrap().is_empty());
        st.alive = true;
        st.map = Some("de_none".into());
        assert!(a.hotkey(true, &s, &st, &roots, 0).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
