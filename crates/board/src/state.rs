use model::Soundboard;

#[derive(Default)]
pub(crate) struct State {
    generation: u64,
    pub talking: bool,
    pub held: bool,
    tail: Option<(u64, u64)>,
    watchdog: u64,
}
impl State {
    pub fn reset_for(old: &Soundboard, new: &Soundboard) -> bool {
        !new.on || old.ptt_key != new.ptt_key || old.ptt != new.ptt
    }
    pub fn begin(&mut self, now: u64, ptt: bool) -> bool {
        self.generation += 1;
        self.tail = None;
        if !self.talking {
            self.progress(now)
        }
        self.talking = true;
        ptt && !self.held
    }
    pub fn finished(&mut self, now: u64, delay: u32) {
        self.talking = false;
        if self.held {
            self.tail = Some((self.generation, now + u64::from(delay)));
        }
    }
    pub fn due(&self, now: u64) -> bool {
        self.tail
            .is_some_and(|(g, t)| self.generation == g && !self.talking && now >= t)
    }
    pub fn deadline(&self) -> Option<u64> {
        self.tail.map(|(_, t)| t)
    }
    pub fn stalled(&self, now: u64) -> bool {
        self.talking && now >= self.watchdog
    }
    pub fn sleeping(&self, now: u64) -> bool {
        now + 450 >= self.watchdog
    }
    pub fn progress(&mut self, now: u64) {
        self.watchdog = now + 500;
    }
    pub fn stop(&mut self) {
        self.generation += 1;
        self.talking = false;
        self.tail = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renewed_press_invalidates_the_old_tail() {
        let mut s = State::default();
        assert!(s.begin(0, true));
        s.held = true;
        s.finished(20, 500);
        let stale = s.tail;
        assert!(!s.begin(519, true));
        assert!(!s.due(520));
        s.finished(600, 500);
        assert!(!s.due(1099));
        assert!(s.due(1100));
        s.tail = stale;
        assert!(!s.due(1100));
        s.stop();
        assert!(s.deadline().is_none());
    }
    #[test]
    fn failed_press_has_no_tail() {
        let mut s = State::default();
        assert!(s.begin(0, true));
        assert!(s.stalled(62000));
        s.finished(62000, 0);
        assert!(!s.due(62000));
        assert!(s.begin(62001, true));
    }
}
