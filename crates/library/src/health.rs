use super::*;
use std::io::{Read, Seek, SeekFrom};

pub(super) const MAX_FILE: u64 = 100 * 1024 * 1024;

fn wav(b: &[u8], len: u64) -> bool {
    if !b.starts_with(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
        return false;
    }
    let mut at = 12;
    let mut block = 0;
    while let Some(header) = b.get(at..at + 8) {
        let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        at += 8;
        match &header[..4] {
            b"fmt " => {
                let Some(fmt) = b.get(at..at + size).filter(|f| f.len() >= 16) else {
                    return false;
                };
                let word = |i| u16::from_le_bytes([fmt[i], fmt[i + 1]]) as usize;
                let code = if word(0) == 65534 && size >= 40 {
                    word(24)
                } else {
                    word(0)
                };
                block = word(12);
                if !matches!(code, 1 | 3)
                    || word(2) == 0
                    || fmt[4..8] == [0; 4]
                    || !matches!(word(14), 8 | 16 | 24 | 32 | 64)
                    || block != word(2) * word(14) / 8
                {
                    return false;
                }
            }
            b"data" => {
                return block > 0
                    && size >= block
                    && at as u64 + size as u64 <= len
                    && at + block <= b.len()
            }
            _ => {}
        }
        at += size + size % 2;
    }
    false
}

fn mp3(mut b: &[u8]) -> bool {
    // 只探测开头几个连续的 Layer III 帧。
    for i in 0..3 {
        if i > 0 && (b.is_empty() || b.starts_with(b"TAG")) {
            return true;
        }
        if b.len() < 4 || b[0] != 255 || b[1] & 0xe6 != 0xe2 {
            return false;
        }
        let version = (b[1] >> 3) & 3;
        let index = (b[2] >> 4) as usize;
        let rate = (b[2] >> 2) & 3;
        if version == 1 || rate == 3 || index == 0 || index == 15 {
            return false;
        }
        let hz = [44100, 48000, 32000][rate as usize] >> (3 - version).min(2);
        let bits = if version == 3 {
            [
                0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
            ][index]
        } else {
            [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][index]
        };
        let size =
            if version == 3 { 144000 } else { 72000 } * bits / hz + usize::from((b[2] >> 1) & 1);
        let Some(rest) = b.get(size..) else {
            return false;
        };
        b = rest;
    }
    true
}

fn ogg(mut b: &[u8]) -> bool {
    let mut packets = 0;
    let mut start = true;
    while b.len() >= 27 && b.starts_with(b"OggS\0") {
        let n = b[26] as usize;
        let Some(laces) = b.get(27..27 + n) else {
            return false;
        };
        let mut at = 27 + n;
        for &size in laces {
            let Some(segment) = b.get(at..at + size as usize) else {
                return false;
            };
            // 一个包可能跨页。前三个分别是标识、注释和解码参数。
            if start {
                let valid = match packets {
                    0 => {
                        segment.len() == 30
                            && segment.starts_with(b"\x01vorbis\0\0\0\0")
                            && segment[11] != 0
                            && segment[12..16] != [0; 4]
                            && segment[29] & 1 == 1
                    }
                    1 => segment.starts_with(b"\x03vorbis"),
                    2 => segment.starts_with(b"\x05vorbis"),
                    _ => segment.first().is_some_and(|v| v & 1 == 0),
                };
                if !valid {
                    return false;
                }
            }
            at += size as usize;
            start = size < 255;
            if start {
                packets += 1
            }
            if packets >= 4 {
                return true;
            }
        }
        b = &b[at..];
    }
    false
}

pub(super) fn audio(p: &Path) -> bool {
    let probe = || -> io::Result<bool> {
        let mut file = fs::File::open(p)?;
        let len = file.metadata()?.len();
        if len > MAX_FILE {
            return Ok(false);
        }
        let mut b = Vec::new();
        file.by_ref().take(8192).read_to_end(&mut b)?;
        // 看内容不看后缀：社区里很多 .mp3 其实是 wav，播放时也是按内容认的
        if b.starts_with(b"RIFF") || b.starts_with(b"OggS") {
            if b[0] == b'R' && wav(&b, len) {
                return Ok(true);
            }
            file.take(256 * 1024 - 8192).read_to_end(&mut b)?;
            return Ok(if b[0] == b'R' { wav(&b, len) } else { ogg(&b) });
        }
        // 改了后缀的 FLAC、M4A，播放器也放得出来
        if b.starts_with(b"fLaC") || b.get(4..8) == Some(b"ftyp") {
            return Ok(true);
        }
        if b.starts_with(b"ID3") && b.len() >= 10 {
            let pos = b[6..10]
                .iter()
                .fold(0u64, |v, x| (v << 7) | u64::from(x & 127));
            file.seek(SeekFrom::Start(10 + pos))?;
            b.clear();
            file.take(16384).read_to_end(&mut b)?;
        }
        // 第一帧前面可能垫着一段空白
        Ok((0..b.len().min(8192)).any(|i| b[i] == 255 && mp3(&b[i..])))
    };
    probe().unwrap_or(false)
}

fn inspect(dir: &Path, depth: u8, issues: &mut Vec<String>) {
    let icons = dir.ends_with("kill_icons") && depth == 0;
    for sub in entries(dir, true) {
        if !valid(name(&sub)) || fs::symlink_metadata(&sub).is_ok_and(|m| link(&m)) {
            continue;
        }
        if depth != 0 {
            if !dir.ends_with("round_sounds") {
                let w = Weapon::by_id(id(name(&sub)));
                if w.is_none_or(|w| {
                    dir.ends_with("gun_sounds") && !w.is_gun()
                        || dir.ends_with("grenade_sounds") && w.class != model::WeaponClass::Grenade
                }) {
                    issues.push(format!("{} [unknown_weapon]", sub.display()));
                }
            }
            inspect(&sub, 0, issues);
            continue;
        }
        let paths = entries(&sub, false);
        let present = if icons {
            super::icons(&sub)
        } else if dir.ends_with("flash_images") {
            paths.iter().any(|p| has(p, FLASH_IMG))
        } else {
            paths.iter().any(|p| has(p, AUDIO))
        };
        if !present {
            issues.push(format!("{} [empty]", sub.display()))
        }
        for p in paths {
            inspect_file(&p, issues);
            if icons
                && level(&stem(&p).to_lowercase())
                && has(&p, &["json", "png"])
                && (!p.with_extension("json").is_file()
                    || !p.with_extension("png").is_file()
                    || has(&p, &["json"]) && atlas::info(&p).is_err())
            {
                issues.push(format!("{} [atlas_mismatch]", p.display()))
            }
        }
        if icons {
            for d in entries(&sub, true) {
                if level(name(&d)) {
                    for p in entries(&d, false) {
                        inspect_file(&p, issues)
                    }
                }
            }
        }
    }
    for p in entries(dir, false) {
        inspect_file(&p, issues)
    }
}

fn inspect_file(p: &Path, issues: &mut Vec<String>) {
    if fs::symlink_metadata(p).is_ok_and(|m| m.len() > MAX_FILE) {
        issues.push(format!("{} [>100 MiB]", p.display()))
    } else if has(p, AUDIO) && !audio(p) {
        issues.push(format!("{} [bad_audio]", p.display()))
    }
}

pub fn check(roots: &[PathBuf]) -> Vec<String> {
    let mut issues = vec![];
    for root in roots {
        for key in [
            "flash_audio",
            "flash_images",
            "kill_icons",
            "audio/kill_sounds",
            "audio/kill_voices",
            "audio/c4_sounds",
            "audio/health_warning",
            "audio/death",
        ] {
            inspect(&root.join(key), 0, &mut issues)
        }
        for key in [
            "gun_sounds",
            "weapon_kill_sounds",
            "weapon_kill_voices",
            "switch_weapons",
            "reload_sounds",
            "grenade_sounds",
            "round_sounds",
        ] {
            inspect(&root.join("audio").join(key), 1, &mut issues)
        }
    }
    issues
}

#[test]
fn audio_goes_by_content() {
    let root = std::env::temp_dir().join(format!("library-audio-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    wav.extend(44100u32.to_le_bytes());
    wav.extend(88200u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data\x08\0\0\0\0\0\0\0\0\0\0\0");
    // 44.1 kHz、128 kbps 的一帧是 417 字节
    let mut frame = vec![0u8; 417];
    frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0]);
    let mut mp3 = vec![0u8; 300];
    for _ in 0..4 {
        mp3.extend(&frame)
    }
    for (name, data, good) in [
        ("wav.mp3", &wav[..], true),
        ("pad.mp3", &mp3[..], true),
        ("junk.mp3", &[7u8; 4000][..], false),
        ("short.wav", b"RIFF", false),
    ] {
        let p = root.join(name);
        fs::write(&p, data).unwrap();
        assert_eq!(audio(&p), good, "{name}")
    }
    fs::remove_dir_all(root).unwrap()
}
