use audio::{Duck, Group, Repeat};
use library::{style_for, Want};
use model::{GameEvent as E, SoundKind as K, *};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

#[derive(Debug)]
pub enum Action {
    Play(Sound),
    Duck(Duck),
    Stop(Group),
    Skip(K, &'static str),
    Kit(String),
    Preload,
    // Downstream consumers subscribe here, after spectator filtering.
    Dispatch(E),
}
#[derive(Debug)]
pub struct Sound {
    pub kind: K,
    pub style: String,
    pub path: Option<PathBuf>,
    pub gain: f32,
    pub repeat: Repeat,
    pub duck: Option<Duck>,
}

#[derive(Clone, Copy, Default)]
pub struct Target<'a> {
    pub weapon: Option<&'a str>,
    pub streak: u32,
    pub headshot: bool,
    pub cue: Option<Cue>,
}
impl<'a> Target<'a> {
    fn want(self, k: K, style: &'a str) -> Option<Want<'a>> {
        let Self {
            weapon,
            streak,
            headshot,
            cue,
        } = self;
        Some(match k {
            K::Kill => Want::Kill {
                style,
                weapon,
                streak,
                headshot,
            },
            K::Voice => Want::Voice {
                style,
                weapon,
                streak,
                headshot,
            },
            K::Switch => Want::Switch {
                style,
                weapon: weapon?,
            },
            K::Gun => Want::Gun {
                style,
                weapon: weapon?,
            },
            K::Reload => Want::Reload {
                style,
                weapon: weapon?,
            },
            K::Grenade => Want::Grenade {
                style,
                weapon: weapon?,
            },
            K::Death => Want::Death { style },
            K::Cue => Want::Cue { style, cue: cue? },
            K::Flash => Want::Flash { style },
        })
    }
    fn selection(self, s: &'a Settings, k: K) -> (bool, Option<&'a str>, f32) {
        let v = &s.volume;
        macro_rules! pick {
            ($f:ident) => {{
                let p = &s.$f;
                (p.on, style_for(&p.style, &p.per_weapon, self.weapon), v.$f)
            }};
        }
        match k {
            K::Kill => pick!(kill_sound),
            K::Voice => pick!(kill_voice),
            K::Gun => pick!(gun_sound),
            K::Switch => pick!(switch_sound),
            K::Reload => pick!(reload_sound),
            K::Death => (s.cues.on, s.cues.death.as_deref(), v.death),
            K::Grenade => (
                s.cues.on,
                self.weapon
                    .and_then(|w| s.cues.grenades.get(w))
                    .map(String::as_str),
                v.cues,
            ),
            K::Cue => (
                s.cues.on,
                self.cue
                    .and_then(|c| s.cues.styles.get(&c))
                    .map(String::as_str),
                v.cues,
            ),
            K::Flash => (
                s.flash.on && s.flash.sound,
                s.flash.sound_style.as_deref(),
                s.flash.sound_volume,
            ),
        }
    }
}

pub struct Brain {
    pub s: Settings,
    pub lib: library::Library,
    last: HashMap<K, PathBuf>,
    seed: u64,
    flashes: u32,
    map: String,
    pub low_at: Option<u64>,
}
impl Brain {
    pub fn new(s: Settings, lib: library::Library, seed: u64) -> Self {
        Self {
            s,
            lib,
            seed: seed | 1,
            last: HashMap::new(),
            map: String::new(),
            flashes: 0,
            low_at: None,
        }
    }
    pub fn kit(&self, mut kit: Settings) -> Settings {
        kit.general = self.s.general.clone();
        kit.map_kits = self.s.map_kits.clone();
        kit
    }
    pub fn missing(&self, checks: &mut Vec<Check>) {
        let s = &self.s;
        let mut report = |feature: &str, style: &str| {
            checks.push(Check {
                id: "missing".into(),
                ok: false,
                now: format!("{feature}用的「{style}」找不到了，去换一套"),
            })
        };
        macro_rules! picks {
            ($kind:ident, $field:ident) => {{
                let p = &s.$field;
                (K::$kind, p.on, &p.style, &p.per_weapon)
            }};
        }
        for (kind, on, style, per) in [
            picks!(Kill, kill_sound),
            picks!(Voice, kill_voice),
            picks!(Gun, gun_sound),
            picks!(Switch, switch_sound),
            picks!(Reload, reload_sound),
        ] {
            if !on {
                continue;
            }
            let picks = style.iter().map(|v| (None, v)).chain(
                per.iter()
                    .filter_map(|(w, v)| Some((Some(w.as_str()), v.as_ref()?))),
            );
            for (weapon, name) in picks {
                if !self.lib.has_style(kind, weapon, name) {
                    report(crate::words::kind(kind), name);
                    break;
                }
            }
        }
        if s.cues.on {
            if let Some((_, name)) = s.cues.styles.iter().find(|(cue, style)| {
                self.lib
                    .resolve(&Want::Cue { cue: **cue, style }, 0)
                    .is_none()
            }) {
                report(crate::words::kind(K::Cue), name);
            }
            if let Some((_, name)) = s
                .cues
                .grenades
                .iter()
                .find(|(w, v)| !self.lib.has_style(K::Grenade, Some(w), v))
            {
                report(crate::words::kind(K::Grenade), name);
            }
        }
        for (k, on, style) in [
            (K::Death, s.cues.on, &s.cues.death),
            (K::Flash, s.flash.on && s.flash.sound, &s.flash.sound_style),
        ] {
            if let Some(name) = style
                .as_ref()
                .filter(|v| on && !self.lib.has_style(k, None, v))
            {
                report(crate::words::kind(k), name);
            }
        }
        if let Some(name) = s
            .kill_icon
            .style
            .as_ref()
            .filter(|v| s.kill_icon.on && self.lib.icon_dir(v).is_none())
        {
            report("击杀图标", name);
        }
    }
    pub fn held_paths(&self, weapon: &str) -> Vec<PathBuf> {
        let t = Target {
            weapon: Some(weapon),
            ..Default::default()
        };
        let mut paths = vec![];
        for k in [K::Gun, K::Reload, K::Switch] {
            let (on, style, _) = t.selection(&self.s, k);
            if let Some(w) = style.filter(|_| on).and_then(|s| t.want(k, s)) {
                for i in 0..64 {
                    let Some(p) = self.lib.resolve(&w, i) else {
                        break;
                    };
                    if i > 0 && self.lib.resolve(&w, 0) == Some(p) {
                        break;
                    }
                    paths.push(p.to_owned());
                }
            }
        }
        paths
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        let mut paths = HashSet::new();
        let mut add = |k, t: Target| {
            let (on, style, _) = t.selection(&self.s, k);
            if !on {
                return;
            }
            if let Some(w) = style.and_then(|s| t.want(k, s)) {
                for i in 0..64 {
                    let Some(p) = self.lib.resolve(&w, i) else {
                        break;
                    };
                    paths.insert(p.to_owned());
                    if i > 0 && self.lib.resolve(&w, 0) == Some(p) {
                        break;
                    }
                }
            }
        };
        for weapon in std::iter::once(None).chain(WEAPONS.iter().map(|w| Some(w.id))) {
            let t = Target {
                weapon,
                ..Default::default()
            };
            for k in [K::Gun, K::Switch, K::Reload, K::Grenade] {
                add(k, t)
            }
            for streak in 1..=5 {
                for headshot in [false, self.s.kill_sound.headshot] {
                    for k in [K::Kill, K::Voice] {
                        add(
                            k,
                            Target {
                                streak,
                                headshot,
                                ..t
                            },
                        )
                    }
                }
            }
        }
        add(K::Death, Target::default());
        add(K::Flash, Target::default());
        for &cue in self.s.cues.styles.keys() {
            add(
                K::Cue,
                Target {
                    cue: Some(cue),
                    ..Default::default()
                },
            )
        }
        paths.into_iter().collect()
    }
    pub fn resolve(&self, k: K, t: Target, style: &str) -> Option<PathBuf> {
        self.lib.resolve(&t.want(k, style)?, 0).map(Into::into)
    }
    fn sound(&mut self, k: K, t: Target, preview: bool, override_style: Option<&str>) -> Action {
        let (on, style, volume) = t.selection(&self.s, k);
        if !preview && !on {
            return Action::Skip(k, "disabled");
        }
        let Some(style) = override_style.or(style) else {
            return Action::Skip(k, "unselected");
        };
        let gain = (volume * self.s.volume.master).clamp(0., 1.).powf(1.6);
        if gain == 0. {
            return Action::Skip(k, "zero_volume");
        }
        let Some(want) = t.want(k, style) else {
            return Action::Skip(k, "missing_target");
        };
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let mut i = self.seed as u32;
        if k == K::Flash {
            i = match self.s.flash.sound_rotation {
                Rotation::Random => i,
                Rotation::Fixed => 0,
                Rotation::Sequence => {
                    self.flashes = self.flashes.wrapping_add(1);
                    self.flashes - 1
                }
            }
        }
        let Some(mut path) = self.lib.resolve(&want, i) else {
            return Action::Skip(k, "missing_level");
        };
        let random = k != K::Flash || self.s.flash.sound_rotation == Rotation::Random;
        if random && self.last.get(&k).is_some_and(|p| p == path) {
            path = self
                .lib
                .resolve(&want, if i == u32::MAX { i - 1 } else { i + 1 })
                .unwrap_or(path);
        }
        self.last.insert(k, path.to_owned());
        Action::Play(Sound {
            kind: k,
            style: style.to_owned(),
            path: Some(path.to_owned()),
            gain,
            repeat: Repeat::default(),
            duck: None,
        })
    }
    fn kill(
        &mut self,
        streak: u32,
        headshot: bool,
        weapon: Option<&str>,
        preview: bool,
    ) -> Vec<Action> {
        let t = Target {
            weapon,
            streak,
            headshot: headshot && self.s.kill_sound.headshot,
            cue: None,
        };
        [K::Kill, K::Voice]
            .map(|k| self.sound(k, t, preview, None))
            .into()
    }
    pub fn preview(&mut self, p: Preview) -> Vec<Action> {
        vec![match p {
            Preview::Kill {
                streak,
                headshot,
                weapon,
            } => return self.kill(streak, headshot, weapon.as_deref(), true),
            Preview::Cue { cue, style } => self.sound(
                K::Cue,
                Target {
                    cue: Some(cue),
                    ..Default::default()
                },
                true,
                Some(&style),
            ),
            Preview::Sound {
                kind,
                style,
                weapon,
                level,
            } => self.sound(
                kind,
                Target {
                    weapon: weapon.as_deref(),
                    streak: level,
                    ..Default::default()
                },
                true,
                Some(&style),
            ),
            Preview::Screen { .. } | Preview::Flash { .. } | Preview::Hint | Preview::Aim => {
                return vec![]
            }
            Preview::Test => Action::Play(Sound {
                kind: K::Cue,
                style: "测试音".into(),
                path: None,
                gain: 0.35,
                repeat: Repeat::default(),
                duck: None,
            }),
        }]
    }
    pub fn low(&mut self, st: &GameState, now: u64) -> Option<Action> {
        if !st.alive
            || st.health == 0
            || st.health >= self.s.cues.low_health_below
            || st.spectating
            || !st.connected
        {
            self.low_at = None;
            return None;
        }
        if self.low_at.is_some_and(|at| at > now) {
            return None;
        }
        let a = self.sound(
            K::Cue,
            Target {
                cue: Some(Cue::LowHealth),
                ..Default::default()
            },
            false,
            None,
        );
        let interval = self.s.cues.low_health_every_ms;
        // Zero cooldown permits a new health event immediately, never a busy timer.
        self.low_at =
            (interval > 0 && matches!(a, Action::Play(_))).then_some(now + u64::from(interval));
        Some(a)
    }
    pub fn event(&mut self, e: &E, st: &GameState, now: u64) -> Vec<Action> {
        let mut out = vec![];
        match e {
            E::MatchReset { map } => {
                self.low_at = None;
                if self.map != *map {
                    self.map.clone_from(map);
                    if !map.is_empty() && self.s.map_kits.on {
                        if let Some(id) = self.s.map_kits.maps.get(map) {
                            out.push(Action::Kit(id.clone()))
                        }
                    }
                }
                out.push(Action::Preload)
            }
            E::RoundReset
            | E::Death
            | E::Respawn
            | E::Connected { on: false }
            | E::Spectating { on: true } => self.low_at = None,
            E::ReloadEnded { finished: false } => out.push(Action::Stop(Group::Reload)),
            _ => {}
        }
        if st.spectating
            && self.s.general.mute_spectating
            && !(st.team.is_some()
                && matches!(e,E::Cue{cue} if !matches!(cue,Cue::Assist|Cue::LowHealth)))
        {
            if let Some(k) = kind(e) {
                out.push(Action::Skip(k, "spectating"))
            }
            return out;
        }
        out.push(Action::Dispatch(e.clone()));
        let mut t = Target::default();
        match e {
            E::Kill {
                streak,
                headshot,
                weapon,
            } => out.extend(self.kill(*streak, *headshot, weapon.as_deref(), false)),
            E::Shot {
                weapon,
                count,
                burst,
            } if *count > 0 => {
                t.weapon = Some(weapon);
                let mut a = self.sound(K::Gun, t, false, None);
                if let Action::Play(p) = &mut a {
                    let every_ms =
                        Weapon::by_id(weapon).map_or(100, |w| u32::from(w.period_ms).max(1));
                    p.repeat = Repeat {
                        count: *count,
                        every_ms,
                    };
                    if self.s.gun_sound.duck {
                        let mut d = audio::duck_for(weapon, &self.s.gun_sound, *burst);
                        d.hold_ms = d.hold_ms.saturating_add(every_ms.saturating_mul(count - 1));
                        p.duck = Some(d)
                    }
                }
                out.push(a)
            }
            E::Death => {
                let cues = &self.s.cues;
                if cues.on && cues.death_duck && !st.spectating {
                    out.push(Action::Duck(Duck::death(
                        &self.s.gun_sound,
                        cues.death.is_some(),
                    )));
                }
                if cues.on && cues.death.is_some() {
                    out.push(self.sound(K::Death, t, false, None));
                }
            }
            E::HealthChanged { .. } => out.extend(self.low(st, now)),
            E::Flashed { amount: 0 } => {
                if self.s.flash.sound_stop {
                    out.push(Action::Stop(Group::Flash))
                }
            }
            E::Shot { .. } => {}
            _ => {
                if let Some(k) = kind(e) {
                    match e {
                        E::WeaponSwitched { weapon, .. }
                        | E::ReloadStarted { weapon }
                        | E::GrenadeThrown { weapon } => t.weapon = Some(weapon),
                        E::Cue { cue } => t.cue = Some(*cue),
                        _ => {}
                    }
                    let action = self.sound(k, t, false, None);
                    if k == K::Switch && !matches!(action, Action::Play(_)) {
                        out.extend([Action::Stop(Group::Switch), Action::Stop(Group::Reload)]);
                    }
                    out.push(action)
                }
            }
        }
        out
    }
}
fn kind(e: &E) -> Option<K> {
    Some(match e {
        E::Kill { .. } => K::Kill,
        E::Death => K::Death,
        E::Shot { .. } => K::Gun,
        E::WeaponSwitched { .. } => K::Switch,
        E::ReloadStarted { .. } => K::Reload,
        E::GrenadeThrown { .. } => K::Grenade,
        E::Cue { .. } => K::Cue,
        E::Flashed { amount } if *amount > 0 => K::Flash,
        _ => return None,
    })
}
#[cfg(test)]
mod tests;
