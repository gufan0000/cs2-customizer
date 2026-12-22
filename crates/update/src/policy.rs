use super::{http::Target, Info, Step, Why};
use serde_json::Value;

fn text(v: &Value, limit: usize) -> Option<&str> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= limit)
}

pub fn valid(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn version(v: &Value) -> Option<&str> {
    text(v, 32).filter(|s| valid(s))
}

fn numbers(s: &str) -> Vec<u128> {
    // 标签里的构建号不能让同一版本反复提示更新。
    let core = s
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .split(|c: char| c.is_ascii_alphabetic() || c == '-')
        .next()
        .unwrap_or_default();
    let mut parts: Vec<_> = core
        .split(['.', '_'])
        .filter_map(|n| n.parse().ok())
        .collect();
    while parts.last() == Some(&0) {
        parts.pop();
    }
    parts
}

fn lines(v: &Value) -> Vec<String> {
    let values = v
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(std::slice::from_ref(v));
    values
        .iter()
        .filter_map(|v| text(v, 32768))
        .flat_map(str::lines)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 2048)
        .take(18)
        .map(String::from)
        .collect()
}

#[derive(Clone, PartialEq)]
pub struct Package {
    pub url: String,
    pub hash: String,
}

pub fn parse(root: &Value, backup: bool, current: &str) -> Result<(Info, Option<Package>), Why> {
    let d = &root["data"];
    if !d.is_object() {
        return Err(Why::Server);
    }
    let r = if backup {
        &d["current_release"]
    } else {
        &Value::Null
    };
    let now = numbers(current);
    let newer = version(&d["latest_version"])
        .or_else(|| version(&r["version"]))
        .filter(|s| numbers(s) > now);
    let mandatory = d["mandatory"]
        .as_bool()
        .or_else(|| r["mandatory"].as_bool())
        .unwrap_or(false);
    let must = d["disabled_versions"]
        .as_array()
        .is_some_and(|a| a.iter().filter_map(version).any(|s| numbers(s) == now))
        || version(&d["min_supported_version"]).is_some_and(|s| numbers(s) > now)
        || mandatory && newer.is_some();
    let mut notes = lines(&d["announcement_lines"]);
    if notes.is_empty() {
        notes = lines(if backup {
            &r["changelog_lines"]
        } else {
            &d["changelog_lines"]
        });
    }
    if backup && notes.is_empty() {
        notes = lines(&d["changelog"]);
    }
    if newer.is_some() && notes.is_empty() {
        let v = if backup { &r["notes"] } else { &d["notes"] };
        if v.is_string() {
            notes = lines(v);
        }
    }

    let links = d["download_links"]
        .as_array()
        .filter(|v| !v.is_empty())
        .or_else(|| r["download_links"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| {
            text(&v["label"], 256)?;
            let url = text(&v["url"], 4096)?;
            Target::parse(url).ok()?;
            Some((url, &v["sha256"]))
        });
    let page = text(&d["download_url"], 4096)
        .or_else(|| links.clone().next().map(|p| p.0))
        .filter(|s| Target::parse(s).is_ok());
    let package = page.and_then(|url| {
        newer?;
        if !Target::parse(url).ok()?.is_exe() {
            return None;
        }
        let (_, v) = links.into_iter().find(|p| p.0 == url)?;
        let hash =
            text(v, 64).filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        Some(Package {
            url: url.into(),
            hash: hash.to_ascii_lowercase(),
        })
    });
    Ok((
        Info {
            version: newer.map(String::from),
            notes,
            must,
            can_get: package.is_some(),
            page: page.map(String::from),
            step: if newer.is_some() {
                Step::Ready
            } else {
                Step::Idle
            },
        },
        package,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn comparison() {
        for v in ["v2.1", "2.1.0", "2.1-rc.9", "2.1beta2", "2.1.0_dev7"] {
            assert_eq!(numbers(v), numbers("2.1"))
        }
        assert!(numbers("2.10") > numbers("2.9.9"));
        assert!(!valid(&"1".repeat(33)));
        for d in [
            json!({"disabled_versions":[false,"v2.1.0"]}),
            json!({"min_supported_version":"2.2"}),
        ] {
            let (i, _) = parse(&json!({"data":d}), false, "2.1-dev").unwrap();
            assert!(i.must && i.version.is_none());
        }
    }
    #[test]
    fn mapping() {
        let url = "https://example.org/x.EXE?x=1";
        let mut v = json!({"data":{"mandatory":false,"latest_version":12,"announcement_lines":true,
            "current_release":{"version":"3","mandatory":true,"changelog_lines":[" a\nb ",12,"x\n".repeat(30)],
            "download_links":[{"label":"x","url":url,"sha256":"AB".repeat(32)}]}}});
        let (i, p) = parse(&v, true, "2").unwrap();
        assert_eq!(i.notes.len(), 18);
        assert_eq!(&i.notes[..2], ["a", "b"]);
        assert!(!i.must && i.can_get);
        assert_eq!(p.unwrap().hash, "ab".repeat(32));
        v["data"]["mandatory"] = json!("false");
        v["data"]["download_url"] = json!("https://example.org/y.exe");
        let (i, _) = parse(&v, true, "2").unwrap();
        assert!(i.must && !i.can_get);
        assert!(!parse(&v, true, "3").unwrap().0.must);
    }
}
