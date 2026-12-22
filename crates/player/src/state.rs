use model::{Life, Music, MusicAct, OnDeath, OnRevive, PlayOrder, Song};

#[derive(Default)]
pub(super) struct State {
    pub music: Music,
    list: usize,
    pub index: Option<usize>,
    pub playing: bool,
    pub ms: u32,
    pub revision: u64,
    restore: Option<bool>,
    temporary: Option<f32>,
    bag: Vec<usize>,
    bad: std::collections::HashSet<usize>,
    first_round: bool,
    seed: u64,
    saved: Option<(String, u32)>,
}

impl State {
    pub fn new(saved: Option<(String, u32)>, seed: u64) -> Self {
        Self {
            saved,
            seed,
            ..Default::default()
        }
    }
    fn songs(&self) -> &[Song] {
        self.music
            .playlists
            .get(self.list)
            .map_or(&[], |p| &p.songs)
    }
    pub fn song(&self) -> Option<&Song> {
        self.songs().get(self.index?)
    }
    pub fn fade_ms(&self, linked: bool, playing: bool, volume: f32) -> u32 {
        if !linked || !self.music.fade || (playing == self.playing && volume == self.volume()) {
            10
        } else if self.playing && (!playing || self.volume() > volume) {
            self.music.fade_in_ms
        } else {
            self.music.fade_out_ms
        }
    }
    pub fn volume(&self) -> f32 {
        self.temporary.unwrap_or(self.music.volume).clamp(0., 1.)
    }
    fn select(&mut self, index: Option<usize>, ms: u32) {
        self.index = index;
        self.ms = ms;
        self.revision += 1;
        if index.is_none() {
            self.playing = false;
        }
    }
    pub fn configure(&mut self, m: Music) {
        let list = m
            .playlists
            .iter()
            .position(|p| Some(&p.name) == m.current.as_ref())
            .or_else(|| m.playlists.iter().position(|p| !p.songs.is_empty()))
            .unwrap_or_default();
        let next = m
            .playlists
            .get(list)
            .map_or(&[][..], |p| p.songs.as_slice());
        if m.volume != self.music.volume {
            self.temporary = None;
        }
        if !m.on {
            self.restore();
        }
        if self.music.order != m.order || self.songs() != next {
            self.first_round = true;
            self.bag.clear();
            self.bad.clear();
        }
        if let Some(i) = self.index {
            let path = &self.songs()[i].path;
            if next.get(i).is_none_or(|s| &s.path != path) {
                if let Some(j) = next.iter().position(|s| &s.path == path) {
                    self.index = Some(j);
                } else {
                    let successor = self.songs()[i + 1..]
                        .iter()
                        .find_map(|s| next.iter().position(|n| n.path == s.path));
                    self.select(
                        successor.or_else(|| {
                            (!next.is_empty()).then_some(if i < next.len() { i } else { 0 })
                        }),
                        0,
                    );
                }
            }
        } else if !next.is_empty() {
            if let Some((path, ms)) = self.saved.take() {
                if let Some(i) = next.iter().position(|s| s.path == path) {
                    self.select(Some(i), ms);
                }
            }
        }
        self.music = m;
        self.list = list;
    }
    fn play(&mut self) {
        if self.songs().is_empty() {
            return;
        }
        if self.index.is_none() {
            self.select(Some(0), 0);
        }
        self.playing = true;
    }
    fn restore(&mut self) {
        self.temporary = None;
        if let Some(was) = self.restore.take() {
            self.playing = was && self.index.is_some();
        }
    }
    pub fn life(&mut self, life: Life) {
        if !self.music.on {
            return;
        }
        if life == Life::Away {
            self.restore();
            return;
        }
        self.restore.get_or_insert(self.playing);
        match life {
            Life::Dead => match self.music.on_death {
                OnDeath::Play | OnDeath::Lower => {
                    self.temporary = self.music.death_volume.or_else(|| {
                        (self.music.on_death == OnDeath::Lower).then_some(self.music.volume * 0.5)
                    });
                    self.play();
                }
                OnDeath::Pause => self.playing = false,
                OnDeath::Nothing => {}
            },
            Life::Alive => match self.music.on_revive {
                OnRevive::Pause => self.playing = false,
                OnRevive::Lower => self.temporary = Some(self.music.revive_volume),
                OnRevive::Keep => {}
            },
            Life::Away => unreachable!(),
        }
    }
    pub fn act(&mut self, act: MusicAct) {
        let n = self.songs().len();
        if n == 0 {
            return;
        }
        match act {
            MusicAct::Play { index: Some(i) } if (i as usize) < n => {
                self.first_round = true;
                self.bag.clear();
                self.select(Some(i as usize), 0);
                self.play();
            }
            MusicAct::Play { index: Some(_) } => return,
            MusicAct::Play { index: None } => self.play(),
            MusicAct::Pause => self.playing = false,
            MusicAct::Seek { ms } => {
                if self.index.is_some() {
                    self.select(self.index, ms);
                }
                return;
            }
            MusicAct::Next | MusicAct::Prev => {
                self.bad.clear();
                self.playing = true;
                if self.index.is_none() {
                    self.play();
                } else if act == MusicAct::Prev && self.music.order != PlayOrder::Shuffle {
                    self.select(Some((self.index.unwrap() + n - 1) % n), 0);
                } else {
                    self.advance(false);
                }
            }
        }
        self.bad.clear();
        if self.restore.is_some() {
            self.restore = Some(self.playing);
        }
    }
    pub fn end(&mut self, failed: bool) {
        if failed {
            self.bad.insert(self.index.unwrap());
        } else {
            self.bad.clear();
        }
        self.advance(!failed);
    }
    fn advance(&mut self, natural: bool) {
        let n = self.songs().len();
        let i = self.index.unwrap();
        let next = match self.music.order {
            _ if self.bad.len() >= n => None,
            PlayOrder::Sequence => (i + 1 < n).then_some(i + 1),
            PlayOrder::RepeatOne if natural => Some(i),
            PlayOrder::Shuffle => {
                if self.bag.is_empty() {
                    self.bag = (0..n).filter(|j| !self.bad.contains(j)).collect();
                    // 首轮已选中的歌算一次；往后每轮只在首抽避开上一轮末曲。
                    if let Some(k) = self.bag.iter().position(|&j| j == i) {
                        let last = self.bag.len() - 1;
                        self.bag.swap(k, last);
                        if self.first_round && n > 1 {
                            self.bag.pop();
                        }
                    }
                    self.first_round = false;
                }
                let len = self.bag.len();
                let count = if len > 1 && self.bag.last() == Some(&i) {
                    len - 1
                } else {
                    len
                };
                self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                Some(self.bag.swap_remove((self.seed >> 32) as usize % count))
            }
            _ => Some((i + 1) % n),
        };
        if next.is_none() {
            self.bad.clear();
            self.first_round = true;
            self.bag.clear();
            self.restore = None;
        }
        self.select(next, 0);
    }
}
