use super::number;
use model::{GameEvent, Millis};
use serde_json::Value;

#[derive(Default)]
pub(super) struct Score {
    round: Option<u32>,
    total: Option<u32>,
    hs: Option<u32>,
    pub waiting: Option<Millis>,
    round_streak: u32,
    life_streak: u32,
    pending: Option<(Millis, Delta)>,
}

pub(super) struct Delta {
    count: u32,
    pub headshot: bool,
    pub weapon: Option<String>,
}

impl Score {
    pub fn reset(&mut self, at: Millis) {
        self.waiting = self
            .round
            .filter(|&n| n > 0)
            .map(|_| at.saturating_add(15000));
        self.round_streak = 0;
        self.life_streak = 0;
        self.pending = None;
    }

    pub fn deadline(&self) -> Option<Millis> {
        self.pending
            .as_ref()
            .map(|p| p.0)
            .into_iter()
            .chain(self.waiting)
            .min()
    }

    pub fn tick(&mut self, at: Millis, dm: bool, out: &mut Vec<GameEvent>) {
        if self.waiting.is_some_and(|t| at >= t) {
            self.waiting = None;
        }
        if self.pending.as_ref().is_some_and(|p| at >= p.0) {
            self.flush(dm, out);
        }
    }

    pub fn flush(&mut self, dm: bool, out: &mut Vec<GameEvent>) {
        if let Some((_, delta)) = self.pending.take() {
            self.emit(delta, dm, out);
        }
    }

    pub fn streak(&self, dm: bool) -> u32 {
        if dm {
            self.life_streak
        } else {
            self.round_streak
        }
    }

    fn emit(&mut self, delta: Delta, dm: bool, out: &mut Vec<GameEvent>) {
        // Reject corrupt counters before expanding untrusted input into events.
        if delta.count > 1024 {
            return;
        }
        for _ in 0..delta.count {
            self.round_streak = self.round_streak.saturating_add(1);
            self.life_streak = self.life_streak.saturating_add(1);
            out.push(GameEvent::Kill {
                streak: self.streak(dm),
                headshot: delta.headshot,
                weapon: delta.weapon.clone(),
            });
        }
    }

    pub fn award(
        &mut self,
        delta: Delta,
        at: Millis,
        fired: bool,
        bomb: &super::Bomb,
        dm: bool,
        out: &mut Vec<GameEvent>,
    ) {
        if !fired && bomb.exploded.is_some_and(|t| at.saturating_sub(t) <= 1000) {
            return;
        }
        // A split update can deliver the scoreboard just before the explosion.
        if !fired && !delta.headshot && bomb.state == "planted" {
            if let Some((_, prior)) = &mut self.pending {
                prior.count = prior.count.saturating_add(delta.count);
            } else {
                self.pending = Some((at.saturating_add(100), delta));
            }
        } else {
            self.flush(dm, out);
            self.emit(delta, dm, out);
        }
    }

    pub fn discard_pending(&mut self) {
        self.pending = None;
    }

    pub fn fell(&self, p: &Value) -> bool {
        self.round
            .zip(number(&p["state"]["round_kills"]))
            .is_some_and(|(a, b)| b < a)
    }

    pub fn observe(&mut self, p: &Value, respawn: bool) -> Option<Delta> {
        let round = number(&p["state"]["round_kills"]);
        let hs = number(&p["state"]["round_killhs"]);
        let total = number(&p["match_stats"]["kills"]);
        let total_delta = total.zip(self.total).map(|(n, old)| n.saturating_sub(old));
        self.total = total;
        if respawn {
            self.life_streak = 0;
        }
        let (count, heads) = if let Some(n) = round {
            let old = self.round.replace(n);
            let old_hs = std::mem::replace(&mut self.hs, hs);
            let Some(old) = old else {
                // First sighting midway through a round seeds the visible level silently.
                self.round_streak = n;
                if !respawn {
                    self.life_streak = n;
                }
                return None;
            };
            if n != old || n == 0 {
                self.waiting = None;
            }
            // A missed zero can leave exactly the previous count on the first
            // kill of a new life or round. Require independent score evidence.
            if n == old && n > 0 && (respawn || self.waiting.is_some()) && total_delta == Some(n) {
                self.waiting = None;
                (n, hs.unwrap_or(0))
            } else if n < old {
                (n, hs.unwrap_or(0))
            } else {
                (
                    n - old,
                    hs.zip(old_hs).map_or(0, |(a, b)| a.saturating_sub(b)),
                )
            }
        } else {
            let delta = total_delta?;
            if let Some(n) = &mut self.round {
                *n = n.saturating_add(delta);
            }
            if delta > 0 {
                self.hs = None;
            }
            (delta, 0)
        };
        (count > 0).then_some(Delta {
            count,
            headshot: heads >= count,
            weapon: None,
        })
    }
}
