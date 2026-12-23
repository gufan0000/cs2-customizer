use super::{is_game_dir, Output, AUTO, GSI, HUD, MAG, MAIN};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug, Clone)]
pub struct Plan {
    pub changes: Vec<Change>,
}
#[derive(Debug, Clone)]
pub struct Change {
    pub path: PathBuf,
    /// 非 UTF-8 单字节流逐字节映射到 U+0000..U+00FF，写回时反向映射。
    pub before: Option<String>,
    pub after: String,
}
#[derive(Debug, Clone)]
pub struct Issue {
    pub path: PathBuf,
    pub message: String,
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}
#[derive(Clone, Copy)]
enum Encoding {
    Utf8,
    Bytes,
    Wide(bool),
}
fn decode(b: &[u8]) -> io::Result<(String, Encoding)> {
    if b.starts_with(&[255, 254]) || b.starts_with(&[254, 255]) {
        let le = b[0] == 255;
        if !b.len().is_multiple_of(2) {
            return Err(invalid("文件编码不完整"));
        }
        let units = b
            .chunks_exact(2)
            .map(|v| {
                if le {
                    u16::from_le_bytes([v[0], v[1]])
                } else {
                    u16::from_be_bytes([v[0], v[1]])
                }
            })
            .collect::<Vec<_>>();
        return Ok((
            String::from_utf16(&units).map_err(|_| invalid("文件编码不完整"))?,
            Encoding::Wide(le),
        ));
    }
    Ok(match std::str::from_utf8(b) {
        Ok(s) => (s.into(), Encoding::Utf8),
        Err(_) => (b.iter().copied().map(char::from).collect(), Encoding::Bytes),
    })
}
fn encode(s: &str, enc: Encoding) -> io::Result<Vec<u8>> {
    match enc {
        Encoding::Utf8 => Ok(s.as_bytes().to_vec()),
        Encoding::Bytes => s
            .chars()
            .map(|c| u8::try_from(c).map_err(|_| invalid("不能保留原编码")))
            .collect(),
        Encoding::Wide(le) => Ok(s
            .encode_utf16()
            .flat_map(|x| if le { x.to_le_bytes() } else { x.to_be_bytes() })
            .collect()),
    }
}
fn read(p: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_file() => fs::read(p).map(Some),
        Ok(_) => Err(invalid("目标不是普通文件")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn writable(p: &Path) -> io::Result<()> {
    if fs::metadata(p)?.permissions().readonly() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} 只读", p.display()),
        ));
    }
    Ok(())
}

// 只解析顶层指令，不能把 echo 或 alias 引号内的 exec 当成已加载。
fn commands(s: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for line in s.trim_start_matches('\u{feff}').split(['\r', '\n']) {
        let mut quoted = false;
        let mut start = 0;
        let mut emit = |cmd: &str| {
            let mut tokens = cmd.split_ascii_whitespace().map(|x| x.trim_matches('"'));
            if let (Some(op), Some(arg)) = (tokens.next(), tokens.next()) {
                if op.eq_ignore_ascii_case("exec") || op.eq_ignore_ascii_case("alias") {
                    let tail = cmd
                        .trim_start()
                        .split_once(char::is_whitespace)
                        .map_or("", |(_, x)| x.trim_start());
                    let name = tail
                        .strip_prefix('"')
                        .and_then(|t| t.split_once('"'))
                        .map_or(arg, |(x, _)| x);
                    out.push((op.to_ascii_lowercase(), name.into()));
                }
            }
        };
        for (i, c) in line.char_indices() {
            if c == '"' {
                quoted = !quoted
            }
            if !quoted && c == '/' && line[i..].starts_with("//") {
                emit(&line[start..i]);
                start = line.len();
                break;
            }
            if !quoted && c == ';' {
                emit(&line[start..i]);
                start = i + 1
            }
        }
        emit(&line[start..]);
    }
    out
}
fn ours(arg: &str) -> bool {
    arg.eq_ignore_ascii_case(MAIN.trim_end_matches(".cfg")) || arg.eq_ignore_ascii_case(MAIN)
}
const ORDERED: &str = "FANPAI-AUTOEXEC-ORDERED";
fn legacy(arg: &str) -> bool {
    arg.eq_ignore_ascii_case("cs2customizer") || arg.eq_ignore_ascii_case("cs2customizer.cfg")
}
// 只移动独立的 exec；同一行里还有别的命令时，只取走我们那个片段。
fn reorder(old: &str) -> Option<String> {
    if legacy(MAIN) || old.contains(ORDERED) {
        return None;
    }
    let body = old.trim_start_matches('\u{feff}');
    let mut offset = old.len() - body.len();
    let mut mine = None;
    let mut after = None;
    while offset < old.len() {
        let tail = &old[offset..];
        let n = tail.find(['\r', '\n']).unwrap_or(tail.len());
        let line = &tail[..n];
        let end = offset
            + n
            + if tail[n..].starts_with("\r\n") {
                2
            } else {
                usize::from(n < tail.len())
            };
        let mut quoted = false;
        let mut start = 0;
        for (i, c) in line.char_indices().chain([(n, '\n')]) {
            if c == '"' {
                quoted = !quoted
            }
            let comment = c == '/' && line[i..].starts_with("//");
            if i < n && (quoted || c != ';' && !comment) {
                continue;
            }
            let cmd = &line[start..i];
            for (op, arg) in commands(cmd) {
                if op != "exec" {
                    continue;
                }
                if ours(&arg) {
                    after = None;
                    mine = if start == 0 && c != ';' {
                        Some((offset..end, line, &tail[n..end - offset]))
                    } else {
                        let range = if c == ';' {
                            offset + start..offset + i + 1
                        } else {
                            offset + start - 1..offset + i
                        };
                        Some((range, cmd, ""))
                    };
                } else if legacy(&arg) {
                    after = Some(end)
                }
            }
            if comment {
                break;
            }
            start = i + 1;
        }
        offset = end;
    }
    let (range, text, ending) = mine?;
    let at = after?;
    let mut out = old[..at].to_owned();
    out.replace_range(range, "");
    let nl = if !ending.is_empty() {
        ending
    } else if old.contains("\r\n") {
        "\r\n"
    } else if old.contains('\r') {
        "\r"
    } else {
        "\n"
    };
    let terminated = out.ends_with(['\r', '\n']);
    if !terminated {
        out.push_str(nl)
    }
    out.push_str("// [FANPAI-AUTOEXEC-ORDERED]");
    out.push_str(nl);
    out.push_str(text);
    if terminated {
        out.push_str(nl)
    }
    out.push_str(&old[at..]);
    Some(out)
}
fn autoexec(old: &str, line: &str) -> String {
    if commands(old)
        .iter()
        .any(|(op, arg)| op == "exec" && ours(arg))
    {
        return reorder(old).unwrap_or_else(|| old.into());
    }
    let nl = if old.contains("\r\n") {
        "\r\n"
    } else if old.contains('\r') && !old.contains('\n') {
        "\r"
    } else {
        "\n"
    };
    let empty = old.trim_start_matches('\u{feff}').is_empty();
    let terminated = old.ends_with(['\r', '\n']);
    let mut result = old.to_owned();
    if !empty && !terminated {
        result.push_str(nl)
    }
    result.push_str(line.trim_end_matches(['\r', '\n']));
    if empty || terminated {
        result.push_str(nl)
    }
    result
}
fn aliases(s: &str) -> HashSet<String> {
    commands(s)
        .into_iter()
        .filter(|(op, _)| op == "alias")
        .map(|(_, x)| x.to_ascii_lowercase())
        .collect()
}
fn retain_removed(old: &str, text: &str) -> String {
    // 纯编译器不知道上次有多少个预设。仅保留数字编号，绝不拷贝命令体。
    let mut result = text.to_owned();
    let mut removed = aliases(old)
        .difference(&aliases(text))
        .cloned()
        .collect::<Vec<_>>();
    removed.sort();
    for name in removed {
        let Some(suffix) = name.strip_prefix("viewmodel_") else {
            continue;
        };
        let id = suffix.strip_prefix("cycle_").unwrap_or(suffix);
        if !id.is_empty() && id.len() <= 10 && id.bytes().all(|b| b.is_ascii_digit()) {
            result.push_str(&format!("alias {name} \"\"\n"))
        }
    }
    result
}
fn change(dir: &Path, file: &super::CfgFile) -> io::Result<Option<Change>> {
    if !matches!(file.name, AUTO | MAIN | HUD | MAG | GSI) {
        return Err(invalid("未知配置文件"));
    }
    let path = dir.join(file.name);
    let before = read(&path)?.map(|b| decode(&b).map(|v| v.0)).transpose()?;
    let old = before.as_deref().unwrap_or_default();
    let after = match file.name {
        AUTO => autoexec(old, &file.text),
        MAIN => retain_removed(old, &file.text),
        _ => file.text.clone(),
    };
    if before.as_ref() == Some(&after) {
        return Ok(None);
    }
    if before.is_some() {
        writable(&path)?
    }
    Ok(Some(Change {
        path,
        before,
        after,
    }))
}
fn directory(game: &Path) -> io::Result<PathBuf> {
    if !is_game_dir(game) {
        return Err(invalid("缺少 game/csgo"));
    }
    let dir = game.join("game/csgo/cfg");
    let root = game.canonicalize()?;
    if !game.join("game/csgo").canonicalize()?.starts_with(&root)
        || (dir.try_exists()? && !dir.canonicalize()?.starts_with(&root))
    {
        return Err(invalid("配置目录越界"));
    }
    Ok(dir)
}
pub fn plan(game: &Path, out: &Output) -> io::Result<Plan> {
    let dir = directory(game)?;
    let changes = out
        .files
        .iter()
        .filter_map(|f| change(&dir, f).transpose())
        .collect::<io::Result<_>>()?;
    Ok(Plan { changes })
}

fn atomic(path: &Path, data: &[u8], new: bool) -> io::Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_file_name(format!(
        ".fanpai-{}-{}.tmp",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = fs::File::create_new(&tmp)?;
    let result = (|| {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        if new {
            // 同目录硬链接只在目标不存在时成立，避免覆盖并发创建的文件。
            // exFAT 没有硬链接（游戏装在移动硬盘上），这时确认没有同名文件再改名。
            if let Err(e) = fs::hard_link(&tmp, path) {
                if path.try_exists()? {
                    return Err(e);
                }
                fs::rename(&tmp, path)?;
            }
        } else {
            writable(path)?;
            fs::rename(&tmp, path)?;
        }
        Ok(())
    })();
    if new || result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
struct Written<'a> {
    path: &'a Path,
    old: Option<Vec<u8>>,
    new: Vec<u8>,
}
impl Written<'_> {
    fn undo(&self) -> io::Result<()> {
        if fs::read(self.path)? != self.new {
            return Err(invalid("回退时文件已变化"));
        }
        if let Some(b) = &self.old {
            atomic(self.path, b, false)
        } else {
            fs::remove_file(self.path)
        }
    }
}
fn install(c: &Change) -> io::Result<Written<'_>> {
    let p = &c.path;
    let dir = p.parent().ok_or_else(|| invalid("缺少目录"))?;
    // 预览到执行之间，目录可能被移动或换成了指向别处的链接。
    let game = dir
        .ancestors()
        .nth(3)
        .ok_or_else(|| invalid("缺少游戏目录"))?;
    if directory(game)? != dir {
        return Err(invalid("配置目录不匹配"));
    }
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("缺少文件名"))?;
    if !matches!(name, AUTO | MAIN | HUD | MAG | GSI) {
        return Err(invalid("未知配置文件"));
    }
    let old = read(p)?;
    let (before, encoding) = decode(old.as_deref().unwrap_or_default())?;
    if old.as_ref().map(|_| &before) != c.before.as_ref() {
        return Err(invalid("预览后文件已变化"));
    }
    if old.is_some() {
        writable(p)?
    }
    let new = if name == AUTO {
        if c.after != autoexec(&before, "exec fanpai.cfg") {
            return Err(invalid("启动配置预览不匹配"));
        }
        if let Some(bytes) = &old {
            let backup = dir.join("autoexec.cfg.fanpai_bak");
            match fs::symlink_metadata(&backup) {
                Ok(m) if m.is_file() => {}
                Ok(_) => return Err(invalid("备份路径异常")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => atomic(&backup, bytes, true)?,
                Err(e) => return Err(e),
            }
        }
        encode(&c.after, encoding)?
    } else {
        c.after.as_bytes().to_vec()
    };
    fs::create_dir_all(dir)?;
    atomic(p, &new, old.is_none())?;
    Ok(Written { path: p, old, new })
}
pub fn apply(plan: &Plan) -> io::Result<()> {
    let mut done = vec![];
    for c in &plan.changes {
        match install(c) {
            Ok(w) => done.push(w),
            Err(e) => {
                let mut detail = format!("{}: {e}", c.path.display());
                for w in done.iter().rev() {
                    if let Err(err) = w.undo() {
                        detail.push_str(&format!("；回退 {} 失败 {err}", w.path.display()))
                    }
                }
                return Err(io::Error::new(e.kind(), detail));
            }
        }
    }
    Ok(())
}

struct Scan<'a> {
    dir: &'a Path,
    owned: HashSet<String>,
    loaded: bool,
    issues: Vec<Issue>,
    remaining: usize,
}
impl Scan<'_> {
    fn visit(&mut self, p: &Path, depth: u8) {
        if depth > 16 || self.remaining == 0 {
            return;
        }
        self.remaining -= 1;
        let Ok(Some(bytes)) = read(p) else { return };
        let Ok((s, _)) = decode(&bytes) else { return };
        for (op, arg) in commands(&s) {
            if op == "alias" {
                if self.loaded && self.owned.contains(&arg.to_ascii_lowercase()) {
                    self.issues.push(Issue {
                        path: p.into(),
                        message: format!("后加载的别名覆盖了 {arg}"),
                    })
                }
            } else if ours(&arg) {
                self.loaded = true
            } else if !arg.contains(':')
                && Path::new(&arg)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                let mut path = self.dir.join(&arg);
                if !arg.to_ascii_lowercase().ends_with(".cfg") {
                    path.set_extension("cfg");
                }
                if let Ok(real) = path.canonicalize() {
                    if real.starts_with(self.dir) && real.is_file() {
                        self.visit(&real, depth + 1)
                    }
                }
            }
        }
    }
}
pub fn inspect(game: &Path, out: &Output) -> Vec<Issue> {
    let dir = match directory(game) {
        Ok(d) => d,
        Err(e) => {
            return vec![Issue {
                path: game.into(),
                message: e.to_string(),
            }]
        }
    };
    let mut issues = vec![];
    for file in &out.files {
        let message = match change(&dir, file) {
            Ok(None) => continue,
            Ok(Some(c)) if c.before.is_none() => "文件缺失".into(),
            Ok(Some(_)) if file.name == AUTO => "缺少 exec fanpai.cfg".into(),
            Ok(Some(_)) => "内容与预期不符".into(),
            Err(e) => e.to_string(),
        };
        issues.push(Issue {
            path: dir.join(file.name),
            message,
        });
    }
    if let (Ok(root), Some(main)) = (
        dir.canonicalize(),
        out.files.iter().find(|f| f.name == MAIN),
    ) {
        let mut scan = Scan {
            dir: &root,
            owned: aliases(&main.text),
            loaded: false,
            issues,
            remaining: 128,
        };
        scan.visit(&root.join(AUTO), 0);
        issues = scan.issues;
    }
    issues
}
