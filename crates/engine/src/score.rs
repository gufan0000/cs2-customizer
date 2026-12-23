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

#[derive(Clone, Copy)]
pub(super) struct Rule<'a> {
    pub dm: bool,
    pub phase: &'a str,
    pub no_stats: bool,
    pub fresh: bool,
}

pub(super) struct Delta {
    count: u32,
    audible: bool,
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
        if delta.count > 1024 {
            return;
        }
        self.round_streak = self.round_streak.saturating_add(delta.count);
        self.life_streak = self.life_streak.saturating_add(delta.count);
        if delta.audible {
            out.push(GameEvent::Kill {
                streak: self.streak(dm),
                headshot: delta.headshot,
                weapon: delta.weapon,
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
        if delta.audible && !fired && !delta.headshot && bomb.state == "planted" {
            self.flush(dm, out);
            self.pending = Some((at.saturating_add(100), delta));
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

    pub fn observe(&mut self, p: &Value, respawn: bool, rule: Rule) -> Option<Delta> {
        let round = number(&p["state"]["round_kills"]);
        let hs = number(&p["state"]["round_killhs"]);
        let total = number(&p["match_stats"]["kills"]);
        let total_delta = total.zip(self.total).map(|(n, old)| n.saturating_sub(old));
        if total.is_some() {
            self.total = total;
        }
        let allowed = rule.dm
            || match rule.phase {
                "live" | "" => true,
                "over" | "gameover" => {
                    round.zip(self.round).is_some_and(|(n, old)| n > old)
                        && (total_delta.is_some_and(|n| n > 0) || rule.no_stats)
                }
                _ => false,
            };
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
            let waiting = self.waiting.is_some();
            if n != old || n == 0 {
                self.waiting = None;
            }
            // A missed zero can leave exactly the previous count on the first
            // kill of a new life or round. Require independent score evidence.
            if n == old && n > 0 && (respawn || self.waiting.is_some()) && total_delta == Some(n) {
                self.waiting = None;
                (n, hs.unwrap_or(0))
            } else if n < old {
                self.life_streak = 0;
                self.round_streak = 0;
                if !rule.dm && !waiting {
                    self.round_streak = n;
                    self.life_streak = n;
                    return None;
                }
                (n, hs.unwrap_or(0))
            } else {
                (n - old, hs.unwrap_or(0).saturating_sub(old_hs.unwrap_or(0)))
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
            headshot: heads > 0,
            audible: rule.fresh && allowed,
            weapon: None,
        })
    }
}
