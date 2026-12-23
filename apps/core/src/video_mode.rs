use super::*;
use std::path::Path;

fn exclusive(text: &str) -> Option<bool> {
    let value = |key: &str| {
        let (_, rest) = text.split_once(key)?;
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        Some(
            rest.trim_start()
                .strip_prefix('"')?
                .split_once('"')?
                .0
                .trim(),
        )
    };
    let full = value("\"setting.fullscreen\"")?;
    let borderless = value("\"setting.nowindowborder\"")?;
    Some(full == "1" && borderless != "1")
}

#[derive(Default)]
struct Modes(BTreeMap<PathBuf, ((SystemTime, u64), Option<bool>)>);
impl Modes {
    fn poll(&mut self, root: &Path) -> bool {
        let mut readings = BTreeMap::new();
        for account in fs::read_dir(root.join("userdata"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = account.path().join("730/local/cfg/cs2_video.txt");
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let Ok(time) = meta.modified() else { continue };
            let stamp = (time, meta.len());
            let mode = match self.0.get(&path) {
                Some((saved, value)) if stamp == *saved => *value,
                _ => {
                    let Ok(data) = fs::read(&path) else { continue };
                    exclusive(&String::from_utf8_lossy(&data))
                }
            };
            readings.insert(path, (stamp, mode));
        }
        self.0 = readings;
        let mut known = self.0.values().filter_map(|(_, v)| *v);
        known.next() == Some(true) && known.all(|x| x)
    }
}

pub fn start(status: &mut Status, bus: &Bus, test: bool) {
    let mode = env::var("FANPAI_CS2_DISPLAY_MODE").unwrap_or_default();
    if !mode.trim().is_empty() {
        status.exclusive_fullscreen = mode.trim().eq_ignore_ascii_case("exclusive");
        return;
    }
    if test {
        return;
    }
    let bus = bus.clone();
    thread::spawn(move || {
        let Some(root) = cfg::steam_roots()
            .into_iter()
            .find(|r| r.join("userdata").is_dir())
        else {
            return;
        };
        let mut cache = Modes::default();
        let mut last = false;
        loop {
            let value = cache.poll(&root);
            if value != last {
                if bus.send(Msg::Exclusive(value)).is_err() {
                    break;
                }
                last = value;
            }
            thread::sleep(Duration::from_secs(5));
        }
    });
}

#[test]
fn agrees_across_readable_accounts_and_reuses_stamp() {
    let root = env::temp_dir().join(format!("fanpai-video-{}", std::process::id()));
    let file = |id: u8| {
        let dir = root.join(format!("userdata/{id}/730/local/cfg"));
        fs::create_dir_all(&dir).unwrap();
        dir.join("cs2_video.txt")
    };
    let mut cache = Modes::default();
    let a = file(1);
    let b = file(2);
    let mode = |v| format!("\"setting.fullscreen\" \"1\"\n\"setting.nowindowborder\"\t\"{v}\"");
    fs::write(&a, mode(0)).unwrap();
    fs::write(&b, "missing").unwrap();
    assert!(cache.poll(&root));
    cache.0.get_mut(&a).unwrap().1 = Some(false);
    assert!(!cache.poll(&root));
    fs::write(&a, format!("{} ", mode(0))).unwrap();
    assert!(cache.poll(&root));
    fs::write(&b, mode(1)).unwrap();
    assert!(!cache.poll(&root));
    fs::remove_dir_all(root).unwrap();
}
