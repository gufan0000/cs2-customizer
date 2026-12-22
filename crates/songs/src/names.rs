pub fn first(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = ["https://", "http://"]
        .iter()
        .filter_map(|s| lower.find(s))
        .min()?;
    let link = text[start..]
        .split(|c: char| c.is_whitespace() || "<>\"“”【】「」《》（），。！？；、".contains(c))
        .next()?
        .trim_end_matches(['.', ',', '!', ')', ']', ';', '\'']);
    let n = link.find("://")? + 3;
    let end = n + link[n..].find(['/', '?', '#']).unwrap_or(link.len() - n);
    if n == end
        || link.len() > 4096
        || link[..end].contains(['@', '\\'])
        || link.contains(char::is_control)
    {
        return None;
    }
    Some(format!(
        "{}{}",
        link[..end].to_ascii_lowercase(),
        &link[end..]
    ))
}

fn decode(s: &str) -> String {
    let mut bytes = vec![];
    let mut it = s.as_bytes();
    while let Some((&b, rest)) = it.split_first() {
        if b == b'%' && rest.len() >= 2 {
            if let (Some(a), Some(b)) = (
                (rest[0] as char).to_digit(16),
                (rest[1] as char).to_digit(16),
            ) {
                bytes.push((a * 16 + b) as u8);
                it = &rest[2..];
                continue;
            }
        }
        bytes.push(b);
        it = rest;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
fn path(link: &str) -> String {
    decode(
        link.split(['?', '#'])
            .next()
            .unwrap_or_default()
            .rsplit('/')
            .next()
            .unwrap_or_default(),
    )
}
pub fn direct(link: &str) -> bool {
    let path = path(link).to_ascii_lowercase();
    matches!(
        path.rsplit_once('.'),
        Some((_, "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac"))
    )
}
pub fn title(link: &str, header: Option<&str>) -> String {
    let mut name = path(link);
    for part in header.unwrap_or_default().split(';') {
        let Some((key, val)) = part.trim().split_once('=') else {
            continue;
        };
        let val = val.trim().trim_matches('"');
        if key.eq_ignore_ascii_case("filename*") {
            if let Some(raw) = val.splitn(3, '\'').nth(2).filter(|s| !s.is_empty()) {
                name = decode(raw);
                break;
            }
        } else if key.eq_ignore_ascii_case("filename") && !val.is_empty() {
            name = decode(val)
        }
    }
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or_default();
    leaf.rsplit_once('.')
        .map_or(leaf, |(s, _)| s)
        .trim()
        .to_owned()
}

pub fn stem(artist: &str, title: &str) -> String {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
            .take(54)
            .collect::<String>()
            .trim_matches([' ', '.'])
            .to_owned()
    };
    let mut s = [clean(artist), clean(title)]
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" - ");
    let upper = s.to_ascii_uppercase();
    let first = upper.split('.').next().unwrap_or_default().trim_end();
    if matches!(
        first,
        "" | "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        first.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    }) {
        s.insert(0, '_')
    }
    s
}
pub fn format(path: &std::path::Path) -> std::io::Result<Option<&'static str>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let mut head = [0; 16];
    let mut n = f.read(&mut head)?;
    // ID3 也会出现在 AAC 和 FLAC 前面，不能直接算作 MP3。
    if n >= 10 && head.starts_with(b"ID3") && head[6..10].iter().all(|b| *b < 128) {
        let size = head[6..10].iter().fold(0u64, |n, &b| n * 128 + b as u64);
        let footer = if head[3] == 4 && head[5] & 16 != 0 {
            10
        } else {
            0
        };
        f.seek(SeekFrom::Start(10 + size + footer))?;
        n = f.read(&mut head)?;
    }
    Ok(signature(&head[..n]))
}
fn signature(h: &[u8]) -> Option<&'static str> {
    Some(match h {
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => "wav",
        _ if h.starts_with(b"fLaC") => "flac",
        _ if h.starts_with(b"OggS") => "ogg",
        _ if h.get(4..8) == Some(b"ftyp") => "m4a",
        [0xff, b, ..] if b & 0xf6 == 0xf0 => "aac",
        [0xff, b, ..] if b & 0xe6 == 0xe2 => "mp3",
        _ => return None,
    })
}
