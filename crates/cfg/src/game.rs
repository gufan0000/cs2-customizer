use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub fn is_game_dir(p: &Path) -> bool {
    p.join("game/csgo").is_dir()
}

#[derive(Debug, Clone)]
pub struct RunningGame {
    pub pid: u32,
    pub started: Option<SystemTime>,
    pub exe: Option<PathBuf>,
}

// 只执行固定查询，不把路径或设置拼入命令。
#[cfg(windows)]
fn query(script: &str) -> Option<String> {
    use std::{os::windows::process::CommandExt, process::Command};
    let shell = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let out = Command::new(shell)
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); {script}"),
        ])
        .output()
        .ok()?;
    String::from_utf8(out.stdout).ok()
}
#[cfg(not(windows))]
fn query(_: &str) -> Option<String> {
    None
}

pub fn running_game() -> Option<RunningGame> {
    let result = query(
        r#"Get-Process -Name cs2 -ErrorAction SilentlyContinue | Select-Object -First 1 | ForEach-Object { $_.Id; try { $_.StartTime.ToFileTimeUtc() } catch { 0 }; $_.Path }"#,
    )?;
    parse_game(&result)
}

fn parse_game(result: &str) -> Option<RunningGame> {
    let mut lines = result.lines();
    let pid = lines.next()?.parse().ok()?;
    let started = lines.next().and_then(|line| {
        let ticks = line.parse::<u64>().ok()?.checked_sub(116444736000000000)?;
        SystemTime::UNIX_EPOCH.checked_add(Duration::from_nanos(ticks.checked_mul(100)?))
    });
    Some(RunningGame {
        pid,
        started,
        exe: lines.next().filter(|s| !s.is_empty()).map(Into::into),
    })
}

fn pairs(path: &Path) -> Vec<(String, String)> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut tokens = text.split('"').skip(1).step_by(2).peekable();
    let mut pairs = vec![];
    while let Some(key) = tokens.next() {
        if let Some(&value) = tokens.peek() {
            if key.eq_ignore_ascii_case("path")
                || key.eq_ignore_ascii_case("installdir")
                || key.parse::<u32>().is_ok()
            {
                pairs.push((key.to_ascii_lowercase(), value.replace(r"\\", r"\")));
            }
        }
    }
    pairs
}
fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![root.to_owned()];
    for rel in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
        for (key, value) in pairs(&root.join(rel)) {
            let path = PathBuf::from(value);
            if key != "installdir" && path.is_absolute() && !libs.contains(&path) {
                libs.push(path)
            }
        }
    }
    libs
}
fn games(roots: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut found = vec![];
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        for library in libraries(&root) {
            let apps = library.join("steamapps");
            let manifest = pairs(&apps.join("appmanifest_730.acf"));
            let names = manifest
                .iter()
                .filter(|(k, _)| k == "installdir")
                .map(|(_, v)| v.as_str())
                .chain(["Counter-Strike Global Offensive", "Counter-Strike 2"]);
            for name in names {
                if name.is_empty() || name.contains(['/', '\\', ':']) || matches!(name, "." | "..")
                {
                    continue;
                }
                let game = apps.join("common").join(name);
                if !is_game_dir(&game) {
                    continue;
                }
                // 注册表和 VDF 可能用不同的大小写、分隔符或目录链接指向同一个库。
                let real = game.canonicalize().unwrap_or_else(|_| game.clone());
                if seen.insert(real.as_os_str().to_ascii_lowercase()) {
                    found.push(game)
                }
            }
        }
    }
    found
}
pub fn find_games() -> Vec<PathBuf> {
    games(steam_roots())
}
pub fn steam_roots() -> Vec<PathBuf> {
    let registry=query(r#"foreach ($path in 'HKCU:\Software\Valve\Steam','HKLM:\Software\WOW6432Node\Valve\Steam','HKLM:\Software\Valve\Steam') { $item=Get-ItemProperty -LiteralPath $path -ErrorAction SilentlyContinue; $item.SteamPath; $item.InstallPath }"#).unwrap_or_default();
    registry
        .lines()
        .map(PathBuf::from)
        .chain(
            ["SteamPath", "SteamRoot"]
                .into_iter()
                .filter_map(std::env::var_os)
                .map(PathBuf::from),
        )
        .filter(|p| p.is_absolute())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricted_process_is_running() {
        let g = parse_game("42\r\n0\r\n").unwrap();
        assert_eq!(g.pid, 42);
        assert!(g.started.is_none() && g.exe.is_none());
        assert!(parse_game("1\n116444736000000000\nC:\\cs2.exe")
            .unwrap()
            .started
            .is_some());
    }
    #[test]
    #[ignore = "本机只读查询"]
    fn local_discovery() {
        let installs = find_games();
        let running = running_game();
        println!(
            "installations={}, process={}",
            installs.len(),
            running.is_some()
        );
        assert!(installs.iter().all(|p| is_game_dir(p)));
        if let Some(game) = running {
            assert!(
                game.pid > 0
                    && game.exe.is_none_or(|p| p.is_absolute())
                    && game.started.is_none_or(|t| t <= SystemTime::now())
            );
        }
    }
    #[test]
    fn vdf_and_manifest() {
        let root = std::env::temp_dir().join(format!("cfg-steam-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let lib = root.join("library 2");
        let dest = lib.join("steamapps/common/改名");
        fs::create_dir_all(dest.join("game/csgo")).unwrap();
        fs::create_dir(root.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                r#""libraryfolders" {{ "1" {{ "path" "{}" }} }}"#,
                lib.display().to_string().replace('\\', r"\\")
            ),
        )
        .unwrap();
        fs::write(
            lib.join("steamapps/appmanifest_730.acf"),
            r#""installdir" "改名""#,
        )
        .unwrap();
        assert_eq!(games([root.clone(), lib.join(".")]), vec![dest]);
        fs::remove_dir_all(root).unwrap();
    }
}
