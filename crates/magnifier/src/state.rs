use input::Press;
use model::{HoldOrToggle, Magnifier as Config, Weapon};
use std::time::Instant;

pub enum Event {
    Configure(Box<Config>),
    Weapon(Option<String>),
    Alive(bool),
    Press(Press),
    Tick,
    Stop,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub zoom: f32,
    pub offset: [f32; 2],
}
pub const NORMAL: View = View {
    zoom: 1.,
    offset: [0.; 2],
};

pub struct State {
    config: Config,
    weapon: Option<String>,
    alive: bool,
    pressed: [bool; 2],
    active: bool,
    from: View,
    target: View,
    start: Instant,
}

pub struct Plan<'a> {
    pub view: View,
    pub animating: bool,
    pub sync: Option<&'a str>,
}

impl State {
    pub fn new(now: Instant) -> Self {
        Self {
            config: Config::default(),
            weapon: None,
            alive: false,
            pressed: [false; 2],
            active: false,
            from: NORMAL,
            target: NORMAL,
            start: now,
        }
    }
    fn keys(&self) -> [Option<&str>; 2] {
        [Some(&self.config.key), self.config.second_key.as_deref()]
    }
    pub fn listening(&self) -> bool {
        self.active || self.from != NORMAL || self.target != NORMAL
    }
    pub fn accepts(&self, key: &str) -> bool {
        self.config.on
            && self
                .keys()
                .into_iter()
                .flatten()
                .any(|k| k.eq_ignore_ascii_case(key))
    }
    fn sample(&self, now: Instant) -> View {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() / 0.09).min(1.);
        if t >= 1. || self.from == self.target {
            return self.target;
        }
        let blend = |a: f32, b: f32| b + (a - b) * (1. - t).powi(3);
        View {
            zoom: blend(self.from.zoom, self.target.zoom),
            offset: std::array::from_fn(|i| blend(self.from.offset[i], self.target.offset[i])),
        }
    }
    pub fn step(
        &mut self,
        event: Event,
        now: Instant,
        foreground: bool,
        held: impl Fn(&str) -> bool,
    ) -> Plan<'_> {
        let mut reset = !foreground;
        match event {
            Event::Stop => reset = true,
            Event::Configure(m) => {
                reset |= self.config.trigger != m.trigger
                    || self.config.key != m.key
                    || self.config.second_key != m.second_key;
                self.config = *m;
            }
            Event::Weapon(w) => self.weapon = w,
            Event::Alive(a) => self.alive = a,
            Event::Press(p) => {
                if let Some(i) = self
                    .keys()
                    .iter()
                    .position(|k| k.is_some_and(|k| k.eq_ignore_ascii_case(&p.key)))
                {
                    if self.config.trigger == HoldOrToggle::Toggle {
                        if p.down {
                            self.active = !self.active
                        }
                    } else {
                        self.pressed[i] = p.down;
                        self.active = self.pressed.contains(&true)
                    }
                }
            }
            Event::Tick if self.active && self.config.trigger == HoldOrToggle::Hold => {
                for i in 0..2 {
                    if self.pressed[i] && !self.keys()[i].is_some_and(&held) {
                        self.pressed[i] = false;
                    }
                }
                reset |= !self.pressed.contains(&true);
            }
            Event::Tick => (),
        }
        let m = &self.config;
        let weapon = self
            .weapon
            .as_ref()
            .filter(|id| m.weapons.contains(id) && Weapon::by_id(id).is_some());
        if reset || !m.on || !self.alive || weapon.is_none() {
            self.active = false;
            self.pressed = [false; 2];
            self.from = NORMAL;
            self.target = NORMAL;
        }
        let target = if self.active {
            let zoom = weapon
                .and_then(|id| m.per_weapon_zoom.get(id))
                .copied()
                .unwrap_or(m.zoom);
            View {
                zoom: if zoom.is_finite() {
                    zoom.clamp(1., 32.)
                } else {
                    2.
                },
                offset: m.offset.map(|v| if v.is_finite() { v } else { 0. }),
            }
        } else {
            NORMAL
        };
        let view = self.sample(now);
        if self.target != target {
            self.from = view;
            self.target = target;
            self.start = now;
        }
        if view == target {
            self.from = target
        }
        Plan {
            view,
            animating: view != target,
            sync: (target.zoom > 1. && m.sens_sync).then_some(&m.sync_key),
        }
    }
}
