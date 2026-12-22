use model::{
    Cue, GameEvent, GameState, Hud, HudEffect, HudRule, HudWhen, Millis, Phase, WeaponClass,
};
use HudWhen::*;

pub struct HudRuntime {
    config: Hud,
    state: GameState,
    // 每类事件只保留最后一次，避免连续射击时堆积。
    events: [Option<Millis>; HudWhen::RoundStart as usize + 1],
    active: Option<(HudWhen, Millis)>,
    next: Option<Millis>,
    color: u8,
    sent: Option<u8>,
}
impl HudRuntime {
    pub fn new(s: &Hud) -> Self {
        Self {
            config: s.clone(),
            state: GameState::default(),
            events: [None; HudWhen::RoundStart as usize + 1],
            active: None,
            next: None,
            color: s.base,
            sent: None,
        }
    }
    pub fn configure(&mut self, s: &Hud, now: Millis) {
        self.config = s.clone();
        self.active = None;
        if !s.on || !s.rules_on {
            self.events.fill(None)
        }
        self.tick(now);
    }
    pub fn event(&mut self, now: Millis, e: &GameEvent, st: &GameState) {
        self.state = st.clone();
        use GameEvent as E;
        if matches!(
            e,
            E::RoundReset
                | E::MatchReset { .. }
                | E::Connected { .. }
                | E::Respawn
                | E::Death
                | E::Spectating { on: true }
        ) {
            self.events.fill(None);
            self.active = None;
        }
        if matches!(e, E::Connected { on: false } | E::MatchReset { .. }) {
            self.state = GameState::default()
        }
        if let E::Spectating { on } = e {
            self.state.spectating = *on
        }
        if matches!(e, E::Death) {
            self.state.alive = false
        }
        if self.config.on && self.config.rules_on && !self.state.spectating {
            let mut trigger = |when: HudWhen| self.events[when as usize] = Some(now);
            match e {
                E::Kill {
                    streak, headshot, ..
                } => {
                    trigger(Kill);
                    if *headshot {
                        trigger(HeadshotKill)
                    }
                    if *streak >= 3 {
                        trigger(MultiKill)
                    }
                }
                E::Death => trigger(Death),
                E::Cue { cue: Cue::RoundWin } => trigger(RoundWin),
                E::Cue {
                    cue: Cue::RoundLose,
                } => trigger(RoundLose),
                _ => {}
            }
        }
        self.tick(now)
    }
    fn matches(&self, when: HudWhen) -> bool {
        let s = &self.state;
        if !s.alive {
            return false;
        }
        match when {
            BombPlanted => s.bomb_planted,
            LowHealth => s.health > 0 && s.health <= self.config.low_health_below,
            Rifle => s.weapon_class == Some(WeaponClass::Rifle),
            Sniper => s.weapon_class == Some(WeaponClass::Sniper),
            Pistol => s.weapon_class == Some(WeaponClass::Pistol),
            Knife => s.weapon_class == Some(WeaponClass::Knife),
            RoundLive => s.phase == Phase::Live,
            RoundStart => s.phase == Phase::Freeze,
            _ => false,
        }
    }
    pub fn tick(&mut self, now: Millis) {
        self.next = None;
        self.color = self.config.base;
        let previous = self.active.take();
        if !self.config.on || !self.config.rules_on || self.state.spectating {
            return;
        }
        let winner = self
            .config
            .rules
            .iter()
            .filter(|r| r.on)
            .filter_map(|r| {
                let when = r.when;
                if self.matches(when) {
                    let start = previous.filter(|p| p.0 == when).map_or(now, |p| p.1);
                    return Some((r, start, None));
                }
                let start = self.events[when as usize]?;
                let end = start.saturating_add(r.hold_ms.into());
                (now < end).then_some((r, start, Some(end)))
            })
            .min_by_key(|(r, ..)| r.when as usize);
        if let Some((r, start, end)) = winner {
            self.active = Some((r.when, start));
            let (color, delay) = effect(r, now.saturating_sub(start));
            self.color = color;
            self.next = end
                .into_iter()
                .chain(delay.and_then(|d| now.checked_add(d)))
                .min();
        }
    }
    pub fn take_change(&mut self) -> Option<String> {
        if self.sent == Some(self.color) || self.color > 10 {
            return None;
        }
        self.sent = Some(self.color);
        Some(format!("cl_hud_color {}\n", self.color))
    }
    pub fn next_tick(&self) -> Option<Millis> {
        self.next
    }
}

fn effect(r: &HudRule, elapsed: u64) -> (u8, Option<u64>) {
    let Some(alt) = r.alt.filter(|&c| c != r.color) else {
        return (r.color, None);
    };
    let ms = u64::from(r.flash_ms);
    match r.effect {
        HudEffect::Flash if elapsed < ms => (alt, Some(ms - elapsed)),
        HudEffect::Blink | HudEffect::Pulse if ms >= 2 => {
            let period = if r.effect == HudEffect::Blink {
                2 * ms
            } else {
                ms
            };
            let phase = elapsed % period;
            if phase < period / 2 {
                (r.color, Some(period / 2 - phase))
            } else {
                (alt, Some(period - phase))
            }
        }
        _ => (r.color, None),
    }
}
