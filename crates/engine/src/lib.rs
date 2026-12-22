//! Deterministic GSI state machine. All deadlines use the caller's monotonic clock.
mod arms;
mod score;
pub mod server;

use arms::Arms;
use model::{Cue, GameEvent as Event, GameMode, GameState, Millis, Phase, Team};
use score::Score;
use serde_json::Value;

#[derive(Default, Clone)]
pub struct EngineConfig {
    pub mode: GameMode,
    pub steam_id: Option<String>,
}

#[derive(Default)]
struct Bomb {
    state: &'static str,
    exploded: Option<Millis>,
}

#[derive(Default)]
pub struct Engine {
    cfg: EngineConfig,
    provider: Option<String>,
    owner: Option<String>,
    disconnect: Option<Millis>,
    game: GameState,
    participated: bool,
    winner: Option<Team>,
    decided: bool,
    bomb: Bomb,
    mvps: Option<u32>,
    assists: Option<u32>,
    vitals: Option<(u32, u32)>,
    last_death: Option<Millis>,
    flash: u32,
    arms: Arms,
    score: Score,
}

fn number(v: &Value) -> Option<u32> {
    v.as_u64()?.try_into().ok()
}
fn id(v: &Value) -> Option<&str> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty())
}
fn fresh(at: Millis, now: Millis) -> bool {
    now.saturating_sub(at) <= 500
}
fn team(v: &Value) -> Option<Team> {
    match v.as_str()? {
        "T" | "t" => Some(Team::T),
        "CT" | "ct" => Some(Team::Ct),
        _ => None,
    }
}
fn cue(out: &mut Vec<Event>, cue: Cue) {
    out.push(Event::Cue { cue });
}

fn phase(d: &Value, prev: Phase) -> Phase {
    match d["map"]["phase"].as_str() {
        Some("warmup") => Phase::Warmup,
        Some("gameover") => Phase::GameOver,
        _ => match d["round"]["phase"].as_str() {
            Some("freezetime") => Phase::Freeze,
            Some("over") => Phase::Over,
            Some("live") => Phase::Live,
            _ if d["map"]["phase"] == "live"
                && matches!(prev, Phase::None | Phase::Warmup | Phase::GameOver) =>
            {
                Phase::Live
            }
            _ => prev,
        },
    }
}

impl Engine {
    pub fn new(cfg: EngineConfig) -> Self {
        Self {
            cfg,
            ..Self::default()
        }
    }
    /// Both life and round streaks are maintained even while the other mode is active.
    pub fn configure(&mut self, cfg: EngineConfig) {
        self.cfg = cfg;
        self.game.streak = self.score.streak(self.dm());
    }
    fn dm(&self) -> bool {
        self.cfg.mode == GameMode::Deathmatch
    }
    pub fn state(&self) -> &GameState {
        &self.game
    }
    pub fn self_id(&self) -> Option<&str> {
        self.provider.as_deref()
    }

    pub fn next_tick(&self) -> Option<Millis> {
        [self.disconnect, self.arms.deadline(), self.score.deadline()]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn tick(&mut self, now: Millis, out: &mut Vec<Event>) {
        self.advance(now, now, out);
    }

    fn advance(&mut self, at: Millis, now: Millis, out: &mut Vec<Event>) {
        self.arms.tick(at, now, out);
        self.score.tick(at, self.dm(), out);
        self.game.streak = self.score.streak(self.dm());
        if self.disconnect.is_some_and(|t| at >= t) {
            self.clear(out);
            self.disconnect = None;
            self.game.connected = false;
            self.provider = None;
            out.push(Event::Connected { on: false });
        }
    }

    fn set_flash(&mut self, amount: u32, out: &mut Vec<Event>) {
        if amount != self.flash {
            self.flash = amount;
            out.push(Event::Flashed { amount });
        }
    }

    fn clear(&mut self, out: &mut Vec<Event>) {
        self.set_flash(0, out);
        self.arms.clear(out);
        *self = Self {
            cfg: std::mem::take(&mut self.cfg),
            provider: self.provider.take(),
            disconnect: self.disconnect,
            game: GameState {
                connected: self.game.connected,
                ..Default::default()
            },
            ..Default::default()
        };
    }

    fn reset_round(&mut self, at: Millis, out: &mut Vec<Event>) {
        self.score.flush(self.dm(), out);
        self.score.reset(at);
        self.game.streak = 0;
        self.winner = None;
        self.decided = false;
        self.bomb = Bomb::default();
        self.game.bomb_planted = false;
        self.set_flash(0, out);
        self.arms.clear(out);
        out.push(Event::RoundReset);
    }

    /// Append events in receive order. Queue age only gates time-sensitive effects.
    pub fn packet(&mut self, received: Millis, now: Millis, d: &Value, out: &mut Vec<Event>) {
        if !d.is_object() {
            return;
        }
        self.advance(received, now, out);
        if !self.game.connected {
            self.game.connected = true;
            out.push(Event::Connected { on: true });
        }
        // Two missed 15 s heartbeats.
        self.disconnect = Some(received.saturating_add(30000));
        if let Some(s) = id(&d["provider"]["steamid"]) {
            if self.provider.as_deref() != Some(s) {
                self.provider = Some(s.into());
            }
        }
        let p = &d["player"];
        let map = &d["map"];
        if !map.is_object()
            && (!p.is_object() || p["activity"] == "menu" || self.game.map.is_some())
        {
            if self.game.map.is_some() || self.owner.is_some() {
                self.clear(out);
                out.push(Event::MatchReset { map: String::new() });
            }
            self.game.in_menu = true;
            return;
        }
        let restart = self.update_match(d, out);
        let round = number(&map["round"]);
        let target = id(&p["steamid"]);
        let mine = target.is_some() && target == self.owner.as_deref();
        let was_watching = self.game.spectating;
        let watching = !mine;
        if target.is_some() && was_watching != watching {
            self.game.spectating = watching;
            self.arms.clear(out);
            self.set_flash(0, out);
            out.push(Event::Spectating { on: watching });
        }
        self.participated |= mine;
        let old = self.game.phase;
        let next = phase(d, old);
        let first = old == Phase::None && self.vitals.is_none();
        let warm_end = old == Phase::Warmup && next != old;
        let respawn = mine
            && self.vitals.is_some_and(|v| v.0 == 0)
            && number(&p["state"]["health"]).is_some_and(|hp| hp > 0);
        // map.round often advances on the last kill, one phase before the new round.
        let boundary = warm_end
            || (old == Phase::Over && matches!(next, Phase::Freeze | Phase::Live))
            || (next == Phase::Freeze && old != next)
            || (round.is_some_and(|r| r != self.game.round)
                && !matches!(next, Phase::Over | Phase::GameOver));
        let fell =
            mine && self.score.fell(p) && self.score.waiting.is_none() && !(self.dm() && respawn);
        let reset = (!first && boundary) || fell || restart;
        if reset {
            self.reset_round(received, out);
        }
        self.game.phase = next;
        if let Some(r) = round {
            self.game.round = r;
        }
        if !first && old != next {
            if warm_end && map["phase"] == "live" {
                self.mvps = None;
                self.assists = None;
                cue(out, Cue::MatchStart);
            }
            match next {
                Phase::Freeze => cue(out, Cue::RoundStart),
                Phase::Live => cue(out, Cue::RoundAction),
                Phase::GameOver => cue(out, Cue::MatchEnd),
                _ => (),
            }
        }
        self.update_bomb(d, received, out);
        if self.participated {
            self.stats(d, mine, !first && !warm_end, out);
        }
        if mine {
            // The first frame of a round can still carry the previous flash flag.
            if !reset && number(&p["state"]["health"]).unwrap_or(self.game.health) > 0 {
                if let Some(amount) = number(&p["state"]["flashed"]) {
                    if amount == 0 || fresh(received, now) {
                        self.set_flash(amount.min(255), out);
                    }
                }
            }
            self.player(
                p,
                received,
                now,
                reset || old != next || was_watching,
                respawn,
                out,
            );
        }
        if let Some(w) = team(&d["round"]["win_team"]) {
            self.winner = Some(w);
        }
        if matches!(next, Phase::Over | Phase::GameOver) && !self.decided {
            if let Some(w) = self.winner {
                self.decided = true;
                if !first {
                    if let Some(t) = self.game.team {
                        cue(
                            out,
                            if w == t {
                                Cue::RoundWin
                            } else {
                                Cue::RoundLose
                            },
                        );
                    }
                }
            }
        }
        self.game.streak = self.score.streak(self.dm());
    }

    fn update_match(&mut self, d: &Value, out: &mut Vec<Event>) -> bool {
        let map = &d["map"];
        let own = self
            .provider
            .as_deref()
            .or(self.cfg.steam_id.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let changed = self.owner.is_some() && own != self.owner.as_deref();
        let name = id(&map["name"]);
        let round = number(&map["round"]);
        let next = phase(d, self.game.phase);
        let restart = matches!(self.game.phase, Phase::GameOver) && next != Phase::GameOver
            || next == Phase::Warmup && !matches!(self.game.phase, Phase::None | Phase::Warmup)
            || (self.game.phase != Phase::Warmup && round.is_some_and(|r| r < self.game.round));
        if changed || restart || name.is_some() && name != self.game.map.as_deref() {
            self.clear(out);
            self.game.map = name.map(String::from);
            out.push(Event::MatchReset {
                map: name.unwrap_or_default().into(),
            });
        }
        if self.owner.is_none() {
            self.owner = self
                .provider
                .as_ref()
                .or(self.cfg.steam_id.as_ref())
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
        }
        if let Some(mode) = id(&map["mode"]) {
            if self.game.mode.as_deref() != Some(mode) {
                self.game.mode = Some(mode.into());
            }
        }
        restart
    }

    fn update_bomb(&mut self, d: &Value, at: Millis, out: &mut Vec<Event>) {
        let Some(raw) = id(&d["round"]["bomb"])
            .or_else(|| id(&d["bomb"]["state"]))
            .or_else(|| id(&d["bomb"]))
        else {
            return;
        };
        let (state, event) = if raw.eq_ignore_ascii_case("planted") {
            ("planted", Cue::BombPlanted)
        } else if raw.eq_ignore_ascii_case("exploded") {
            ("exploded", Cue::BombExploded)
        } else if raw.eq_ignore_ascii_case("defused") {
            ("defused", Cue::BombDefused)
        } else {
            return;
        };
        if state == self.bomb.state {
            return;
        }
        self.bomb.state = state;
        self.game.bomb_planted = state == "planted";
        if state == "exploded" {
            self.bomb.exploded = Some(at);
            self.score.discard_pending();
        }
        cue(out, event);
    }

    fn stats(&mut self, d: &Value, mine: bool, can_swap: bool, out: &mut Vec<Event>) {
        let Some(sid) = self.owner.as_deref() else {
            return;
        };
        let all = d["allplayers"].as_object().and_then(|a| {
            a.get(sid)
                .or_else(|| a.values().find(|p| id(&p["steamid"]) == Some(sid)))
        });
        let p = if mine { &d["player"] } else { &Value::Null };
        if mine {
            if let Some(t) = all
                .and_then(|a| team(&a["team"]))
                .or_else(|| team(&p["team"]))
            {
                if self.game.team != Some(t) {
                    let swap =
                        self.game.team.is_some() && can_swap && self.game.phase != Phase::Warmup;
                    self.game.team = Some(t);
                    out.push(Event::TeamChanged { team: Some(t) });
                    if swap {
                        cue(out, Cue::Halftime);
                    }
                }
            }
        }
        for (key, prev, event) in [
            ("mvps", &mut self.mvps, Cue::Mvp),
            ("assists", &mut self.assists, Cue::Assist),
        ] {
            if let Some(n) = all
                .and_then(|a| number(&a["match_stats"][key]))
                .or_else(|| number(&p["match_stats"][key]))
            {
                if prev.replace(n).is_some_and(|old| n > old) {
                    cue(out, event);
                }
            }
        }
    }

    fn player(
        &mut self,
        p: &Value,
        at: Millis,
        now: Millis,
        quiet: bool,
        respawn: bool,
        out: &mut Vec<Event>,
    ) {
        let s = &p["state"];
        if let Some(a) = id(&p["activity"]) {
            self.game.in_menu = matches!(a, "menu" | "console");
        }
        if let Some(health) = number(&s["health"]) {
            let armor = number(&s["armor"]).unwrap_or_else(|| self.vitals.map_or(0, |v| v.1));
            let previous = self.vitals.replace((health, armor));
            self.game.health = health;
            self.game.alive = health > 0;
            if let Some(v) = previous {
                if v != (health, armor) {
                    out.push(Event::HealthChanged { health, armor });
                }
                if health == 0
                    && v.0 > 0
                    && self.last_death.is_none_or(|t| at.saturating_sub(t) >= 5000)
                {
                    self.last_death = Some(at);
                    out.push(Event::Death);
                }
                if respawn {
                    self.arms.clear(out);
                    self.score.flush(self.dm(), out);
                    out.push(Event::Respawn);
                }
            }
        }
        if !self.game.alive {
            self.set_flash(0, out);
        }
        let fired = self.arms.observe(
            &p["weapons"],
            at,
            now,
            self.game.alive,
            quiet || respawn,
            out,
        );
        let held = self.arms.held();
        if self.game.weapon.as_deref() != held.map(|w| w.id) {
            self.game.weapon = held.map(|w| w.id.into());
            self.game.weapon_class = held.map(|w| w.class);
        }
        let dm = self.dm();
        if let Some(mut delta) = self.score.observe(p, respawn) {
            delta.weapon = self.arms.attribution(at, delta.headshot);
            self.score.award(delta, at, fired, &self.bomb, dm, out);
        }
        if !self.game.alive {
            self.arms.clear(out);
        }
    }
}
