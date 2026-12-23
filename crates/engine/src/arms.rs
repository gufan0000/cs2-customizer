use super::{fresh, number};
use model::{GameEvent as Event, Millis, Weapon, WeaponClass};
use serde_json::Value;
use std::collections::HashMap;

type Kind = &'static Weapon;

#[derive(Default)]
struct Inventory {
    held: Option<Kind>,
    reloading: bool,
    slots: HashMap<String, (Kind, u32)>,
    clips: HashMap<&'static str, u32>,
    grenades: HashMap<&'static str, u32>,
}

impl Inventory {
    fn read(data: &Value) -> Option<Self> {
        let mut inv = Self::default();
        for (slot, entry) in data.as_object()? {
            let Some(w) = entry["name"].as_str().and_then(Weapon::by_gsi) else {
                continue;
            };
            match entry["state"].as_str() {
                Some("active") => {
                    inv.held = Some(w);
                    inv.reloading = false;
                }
                Some("reloading") if inv.held.is_none() => {
                    inv.held = Some(w);
                    inv.reloading = true;
                }
                _ => (),
            }
            if w.class == WeaponClass::Grenade {
                let n = inv.grenades.entry(w.id).or_default();
                *n = n.saturating_add(number(&entry["ammo_reserve"]).unwrap_or(1));
            } else if w.is_gun() {
                if let Some(n) = number(&entry["ammo_clip"]) {
                    inv.slots.insert(slot.clone(), (w, n));
                    inv.clips.insert(w.id, n);
                }
            }
        }
        Some(inv)
    }

    fn spent(&self, next: &Self, w: Kind) -> Option<u32> {
        let delta = self.clips.get(w.id)?.checked_sub(*next.clips.get(w.id)?)?;
        (1..=3).contains(&delta).then_some(delta)
    }
}

#[derive(Default)]
pub(super) struct Arms {
    inventory: Inventory,
    paused: bool,
    last_shot: Option<Millis>,
    fired: Option<(Millis, Kind)>,
    grenade: Option<(Millis, Kind)>,
    switch: Option<(Millis, Kind)>,
    reload: Option<Kind>,
}

impl Arms {
    pub fn cancel_switch(&mut self) {
        self.switch = None;
    }
    pub fn deadline(&self) -> Option<Millis> {
        self.switch.map(|s| s.0)
    }

    pub fn tick(&mut self, at: Millis, now: Millis, out: &mut Vec<Event>) {
        if let Some((due, w)) = self.switch {
            if at >= due {
                self.switch = None;
                if fresh(due, now) {
                    out.push(Event::WeaponSwitched {
                        weapon: w.id.into(),
                        class: w.class,
                    });
                }
            }
        }
    }

    pub fn clear(&mut self, out: &mut Vec<Event>) {
        if self.reload.is_some() {
            out.push(Event::ReloadEnded { finished: false });
        }
        *self = Self::default();
    }

    pub fn held(&self) -> Option<Kind> {
        self.inventory.held
    }

    pub fn attribution(&self, at: Millis, headshot: bool) -> Option<String> {
        if !headshot {
            if let Some((until, w)) = self.grenade {
                if at <= until {
                    return Some(w.id.into());
                }
            }
        }
        // 打完一枪马上换刀跑，击杀那一包会晚一拍，还算枪的；拿刀久一点就是刀杀。
        // 电击枪自己会掉弹，只让位给同一包的证据。
        let ttl = match self.held().map(|w| w.class) {
            Some(WeaponClass::Knife) => 300,
            Some(WeaponClass::Taser) => 0,
            Some(_) => 1200,
            None => 600,
        };
        self.fired
            .filter(|(t, _)| at.saturating_sub(*t) <= ttl)
            .map(|(_, w)| w)
            .or(self.held())
            .map(|w| w.id.into())
    }

    // Inactive clips can identify a kill on a quick switch, but never produce Shot.
    pub fn observe(
        &mut self,
        player: &Value,
        at: Millis,
        now: Millis,
        alive: bool,
        quiet: bool,
        out: &mut Vec<Event>,
    ) -> bool {
        let data = &player["weapons"];
        let paused = player["activity"] != "playing";
        let reseed = std::mem::replace(&mut self.paused, paused) || paused;
        let quiet = reseed || quiet;
        let next = Inventory::read(data).unwrap_or_default();
        let prev = std::mem::replace(&mut self.inventory, next);
        let held = self.held();
        let same = held == prev.held;
        let audible = alive && !quiet && fresh(at, now);
        if quiet || !alive || !same {
            self.switch = None;
            self.last_shot = None;
        }
        if let Some(w) = self.reload {
            if paused || !alive || !self.inventory.reloading || held != Some(w) {
                let finished = alive
                    && held == Some(w)
                    && self
                        .inventory
                        .clips
                        .get(w.id)
                        .zip(prev.clips.get(w.id))
                        .is_some_and(|(new, old)| new > old);
                out.push(Event::ReloadEnded { finished });
                self.reload = None;
            }
        }
        if let Some(w) = held {
            if audible && !same && prev.held.is_some() {
                self.switch = Some((at.saturating_add(50), w));
            }
            if audible && self.inventory.reloading && (!same || !prev.reloading) && w.is_gun() {
                self.reload = Some(w);
                out.push(Event::ReloadStarted {
                    weapon: w.id.into(),
                });
            }
        }
        if let Some(w) = prev.held.filter(|w| w.class == WeaponClass::Grenade) {
            let count = |inv: &Inventory| inv.grenades.get(w.id).copied().unwrap_or(0);
            if alive && !quiet && data.is_object() && count(&prev) > count(&self.inventory) {
                if audible {
                    out.push(Event::GrenadeThrown {
                        weapon: w.id.into(),
                    });
                }
                let window = match w.id {
                    "hegrenade" => 5000,
                    "molotov" | "incgrenade" => 10000,
                    _ => 0,
                };
                if window > 0 {
                    self.grenade = Some((at.saturating_add(window), w));
                    self.fired = None;
                }
            }
        }

        if reseed {
            self.fired = None;
            return false;
        }
        // 归因看全部槽位，枪声只看手持武器的小幅掉弹。
        let inferred = self
            .inventory
            .slots
            .iter()
            .filter_map(|(slot, &(w, n))| {
                let &(old, ammo) = prev.slots.get(slot)?;
                (old == w && ammo > n).then(|| {
                    (
                        (
                            Some(w) == held && !self.inventory.reloading,
                            ammo - n,
                            w.gsi,
                        ),
                        w,
                    )
                })
            })
            .max_by_key(|(key, _)| *key)
            .map(|(_, w)| w)
            .or_else(|| {
                [prev.held, held]
                    .into_iter()
                    .flatten()
                    .find(|&w| prev.spent(&self.inventory, w).is_some())
            });
        if let Some(w) = inferred {
            self.fired = Some((at, w));
            self.grenade = None;
        }
        if audible && same && !prev.reloading && !self.inventory.reloading {
            if let Some((w, count)) = held.and_then(|w| Some((w, prev.spent(&self.inventory, w)?)))
            {
                let gap = self.last_shot.map(|t| at.saturating_sub(t));
                let gate = u64::from(w.period_ms).div_ceil(2).min(60);
                if gap.is_none_or(|d| d >= gate) {
                    let burst = gap.is_some_and(|d| d <= if w.auto { 300 } else { 240 });
                    out.push(Event::Shot {
                        weapon: w.id.into(),
                        count,
                        burst,
                    });
                    self.last_shot = Some(at);
                }
            }
        }
        inferred.is_some()
    }
}
