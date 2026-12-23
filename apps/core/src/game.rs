use crate::words;
use crate::{Bus, Msg};
use model::{Diagnosis, Settings, Status};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::SystemTime,
};

fn hud_record(data: &Path, pid: u32) -> PathBuf {
    data.join(format!("hud-{pid}.json"))
}
pub fn arm_hud(data: &Path, game: &Path, base: u8) -> io::Result<()> {
    let path = hud_record(data, std::process::id());
    let tmp = path.with_extension("tmp");
    let bytes = serde_json::to_vec(&(game, base))?;
    let mut f = fs::File::create_new(&tmp)?;
    let result = (|| {
        io::Write::write_all(&mut f, &bytes)?;
        drop(f);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn disarm_hud(data: &Path, pid: u32) {
    let _ = fs::remove_file(hud_record(data, pid));
}
pub fn recover_hud(data: &Path, pid: u32, running: impl Fn() -> bool) {
    let path = hud_record(data, pid);
    let Ok(bytes) = fs::read(path) else { return };
    if let Ok((game, base)) = serde_json::from_slice::<(PathBuf, u8)>(&bytes) {
        if base <= 10
            && game.is_absolute()
            && game.join("game/csgo/cfg").join(MAIN).is_file()
            && !running()
        {
            let out = cfg::Output {
                files: vec![cfg::CfgFile {
                    name: HUD,
                    text: format!("cl_hud_color {base}\n"),
                }],
            };
            // 文件可能正被占用，多试几次
            for _ in 0..10 {
                if running() || apply(&game, &out).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
    }
    disarm_hud(data, pid);
}

const HUD: &str = "fanpai_hud_runtime.cfg";
const GSI: &str = "gamestate_integration_fanpai.cfg";
const MAIN: &str = "fanpai.cfg";
pub fn compile(s: &Settings) -> Result<cfg::Output, String> {
    cfg::compile(s, s.general.gsi_port).map_err(|p| {
        p.into_iter()
            .map(|p| p.message)
            .collect::<Vec<_>>()
            .join("\n")
    })
}
pub struct Game {
    fixed: Option<PathBuf>,
    auto: Option<PathBuf>,
    dir: Option<PathBuf>,
    installed: bool,
    admin: bool,
    started: Option<SystemTime>,
    pub repair_at: Option<u64>,
    pub hud_at: Option<u64>,
    color: Option<String>,
    failed_until: u64,
    repair_failed: bool,
    scanning: bool,
    pub status: Status,
}
impl Game {
    pub fn new(fixed: Option<PathBuf>, s: &Settings) -> Self {
        let mut g = Self {
            fixed,
            auto: None,
            dir: None,
            installed: false,
            admin: false,
            started: None,
            repair_at: None,
            hud_at: None,
            color: None,
            failed_until: 0,
            repair_failed: false,
            scanning: false,
            status: Status::default(),
        };
        g.locate(s);
        g
    }
    pub fn probe(&mut self, bus: &Bus, s: &Settings) {
        if self.fixed.is_some() || self.scanning {
            return;
        }
        self.scanning = true;
        let find = s.general.game_dir.is_none() && self.auto.is_none();
        let bus = bus.clone();
        thread::spawn(move || {
            let running = cfg::running_game();
            let dir = if find {
                cfg::find_games().into_iter().next()
            } else {
                None
            };
            let admin = running.as_ref().is_some_and(crate::win::needs_admin);
            let _ = bus.send(Msg::Probe(running, dir, admin));
        });
    }
    pub fn probed(
        &mut self,
        running: Option<cfg::RunningGame>,
        auto: Option<PathBuf>,
        admin: bool,
        s: &Settings,
    ) {
        self.scanning = false;
        if auto.is_some() {
            self.auto = auto
        }
        self.admin = admin;
        self.status.game_running = running.is_some();
        self.started = running.and_then(|r| r.started);
        self.locate(s);
    }
    fn locate(&mut self, s: &Settings) {
        let dir = self
            .fixed
            .clone()
            .or_else(|| {
                s.general
                    .game_dir
                    .as_ref()
                    .map(PathBuf::from)
                    .or_else(|| self.auto.clone())
            })
            .filter(|p| p.is_absolute() && cfg::is_game_dir(p));
        if dir != self.dir {
            self.repair_at = None;
            self.failed_until = 0;
            self.repair_failed = false;
            self.hud_at = None;
            self.installed = dir
                .as_ref()
                .is_some_and(|p| p.join("game/csgo/cfg").join(MAIN).is_file());
            if self.installed && self.color.is_some() {
                self.hud_at = Some(0);
            }
            self.status.game_dir = dir.as_ref().map(|p| p.to_string_lossy().into_owned());
            self.dir = dir;
        }
        self.refresh(s);
    }
    fn refresh(&mut self, s: &Settings) {
        self.status.gsi_port = s.general.gsi_port;
        self.status.game_files_ok = false;
        self.status.game_needs_restart = false;
        let Some(game) = &self.dir else { return };
        if let Ok(mut out) = compile(s) {
            out.files.retain(|f| !f.name.ends_with("_runtime.cfg"));
            self.status.game_files_ok = cfg::inspect(game, &out).is_empty();
            self.status.game_needs_restart =
                self.started.is_some_and(|start| needs_restart(game, start));
        }
    }
    pub fn changed(&mut self, old: &Settings, s: &Settings, now: u64) {
        let moved = old.general.game_dir != s.general.game_dir;
        let changed = moved || compile(old) != compile(s);
        if moved {
            self.locate(s)
        }
        self.status.gsi_port = s.general.gsi_port;
        if !self.allowed(s) {
            self.repair_at = None;
            self.repair_failed = false
        } else if changed {
            self.repair_at = Some(now + 1000)
        }
    }
    fn allowed(&self, s: &Settings) -> bool {
        s.general.onboarded && self.installed && self.dir.is_some()
    }
    pub fn files_failed(&self) -> bool {
        self.repair_failed || self.failed_until != 0
    }
    pub fn repair(&mut self, s: &Settings, now: u64) -> Result<(), String> {
        self.repair_at = None;
        self.locate(s);
        let game = self.dir.as_ref().ok_or(words::NO_GAME)?;
        let mut out = compile(s)?;
        if let Some(text) = &self.color {
            if let Some(f) = out.files.iter_mut().find(|f| f.name == HUD) {
                f.text.clone_from(text)
            }
        }
        let result = apply(game, &out);
        if result.is_ok() {
            self.installed = true;
            self.repair_failed = false;
            self.failed_until = 0;
            self.hud_at = None;
        } else if self.allowed(s) {
            self.repair_failed = true;
            self.repair_at = Some(now + 5000);
        }
        self.refresh(s);
        result.map_err(|e| words::io(&e))
    }
    pub fn port_changed(&mut self, s: &Settings, now: u64) -> Result<(), String> {
        let Some(game) = &self.dir else { return Ok(()) };
        if !self.allowed(s) {
            return Ok(());
        }
        let mut out = compile(s)?;
        out.files.retain(|f| f.name == GSI);
        if let Err(e) = apply(game, &out) {
            self.repair_failed = true;
            self.repair_at = Some(now + 5000);
            return Err(e.to_string());
        }
        self.refresh(s);
        Ok(())
    }
    /// 装过文件的游戏目录
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref().filter(|_| self.installed)
    }
    pub fn color(&mut self, text: String, now: u64) {
        self.color = Some(text);
        if self.installed {
            self.hud_at = Some(now.max(self.failed_until))
        }
    }
    pub fn write_color(&mut self, now: u64) {
        self.hud_at = None;
        let (Some(game), Some(text)) = (&self.dir, &self.color) else {
            return;
        };
        if !self.installed {
            return;
        }
        let out = cfg::Output {
            files: vec![cfg::CfgFile {
                name: HUD,
                text: text.clone(),
            }],
        };
        if apply(game, &out).is_err() {
            self.failed_until = now + 30000;
            self.hud_at = Some(self.failed_until);
        } else {
            self.failed_until = 0;
        }
    }
    pub fn diagnose(&mut self, s: &Settings, data: bool) -> Diagnosis {
        self.locate(s);
        let mut checks = words::checks(&self.status, data, s.volume.master);
        checks.push(model::Check {
            id: "exclusiveFullscreen".into(),
            ok: !self.status.exclusive_fullscreen,
            now: if self.status.exclusive_fullscreen {
                "CS2 设成了独占全屏，画面类功能会被挡住".into()
            } else {
                String::new()
            },
        });
        if self.admin {
            checks.push(model::Check {
                id: "admin".into(),
                ok: false,
                now: "CS2 是用管理员身份开的，软件收不到你的按键。点下面让软件也用管理员身份重开"
                    .into(),
            });
        }
        Diagnosis { checks }
    }
}
pub fn apply(game: &Path, out: &cfg::Output) -> io::Result<()> {
    cfg::apply(&cfg::plan(game, out)?)
}
fn needs_restart(game: &Path, start: SystemTime) -> bool {
    [MAIN, GSI, "autoexec.cfg"].iter().any(|f| {
        fs::metadata(game.join("game/csgo/cfg").join(f))
            .and_then(|m| m.modified())
            .is_ok_and(|time| time > start)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn guard_only_restores_abandoned_hud() {
        let root = std::env::temp_dir().join(format!("guard-hud-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("game/csgo/cfg");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(MAIN), "").unwrap();
        let file = dir.join(HUD);
        let pid = std::process::id();
        for (normal, new_core) in [(true, false), (false, true), (false, false)] {
            fs::write(&file, "dynamic").unwrap();
            arm_hud(&root, &root, 1).unwrap();
            arm_hud(&root, &root, 4).unwrap();
            if normal {
                disarm_hud(&root, pid)
            }
            recover_hud(&root, pid, || new_core);
            assert_eq!(
                fs::read_to_string(&file).unwrap(),
                if normal || new_core {
                    "dynamic"
                } else {
                    "cl_hud_color 4\n"
                }
            );
            assert!(!hud_record(&root, pid).exists());
        }
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_files_retry_independently() {
        let mut s = Settings::default();
        s.general.onboarded = true;
        let root = std::env::temp_dir().join(format!("retry-files-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = root.join("game/csgo/cfg");
        fs::create_dir_all(&dir).unwrap();
        let mut g = Game::new(Some(root.clone()), &s);
        g.repair(&s, 0).unwrap();
        fs::remove_file(dir.join(MAIN)).unwrap();
        fs::create_dir(dir.join(MAIN)).unwrap();
        let mut next = s.clone();
        next.hud.base = 5;
        next.general.gsi_port = 3212;
        g.changed(&s, &next, 0);
        assert!(g.repair(&next, g.repair_at.unwrap()).is_err());
        fs::remove_file(dir.join(HUD)).unwrap();
        fs::create_dir(dir.join(HUD)).unwrap();
        g.color("cl_hud_color 3\n".into(), 2000);
        g.write_color(2000);
        assert!(g.files_failed());
        fs::remove_dir(dir.join(HUD)).unwrap();
        g.write_color(g.hud_at.unwrap());
        assert!(g.files_failed());
        fs::remove_dir(dir.join(MAIN)).unwrap();
        g.repair(&next, g.repair_at.unwrap()).unwrap();
        assert!(!g.files_failed() && g.repair_at.is_none());
        assert_eq!(
            fs::read_to_string(dir.join(HUD)).unwrap(),
            "cl_hud_color 3\n"
        );
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        fs::remove_dir_all(root).unwrap();
        assert!(g.repair(&s, 0).is_err());
        assert!(!g.files_failed());
    }
    #[test]
    fn admin_diagnosis_tracks_process() {
        let s = Settings::default();
        let mut g = Game::new(Some(PathBuf::new()), &s);
        g.probed(
            Some(cfg::RunningGame {
                pid: 1,
                started: None,
                exe: None,
            }),
            None,
            true,
            &s,
        );
        assert!(g.status.game_running);
        assert!(g
            .diagnose(&s, false)
            .checks
            .iter()
            .any(|v| v.id == "admin" && !v.ok));
        g.probed(None, None, false, &s);
        assert!(!g.diagnose(&s, false).checks.iter().any(|v| v.id == "admin"));
    }
    #[test]
    fn restart_ignores_hud_and_other_runtime_writes() {
        let parent = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        let root = parent.join(format!("restart-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let cfg = root.join("game/csgo/cfg");
        fs::create_dir_all(&cfg).unwrap();
        let start = SystemTime::now() - Duration::from_secs(30);
        fs::write(cfg.join(HUD), []).unwrap();
        fs::write(cfg.join("fanpai_magnifier_runtime.cfg"), []).unwrap();
        assert!(!needs_restart(&root, start));
        fs::write(cfg.join(GSI), []).unwrap();
        assert!(needs_restart(&root, start));
        assert!(!needs_restart(
            &root,
            SystemTime::now() + Duration::from_secs(30)
        ));
        assert_eq!(root.parent(), Some(parent.as_path()));
        fs::remove_dir_all(root).unwrap();
    }
}
