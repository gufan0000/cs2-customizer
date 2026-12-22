//! 先审查整个目录及本地头，再逐项限量解压。所有路径都从原始字节解码后检查。
use super::*;
use std::{
    collections::HashSet,
    io::{BufReader, Read, Write},
};
use zip::{result::ZipError, CompressionMethod, ZipArchive};

const MB: u64 = 1024 * 1024;
fn within_limits(len: u64, total: u64, compressed: u64) -> bool {
    len <= 100 * MB && total <= 500 * MB && len <= compressed.saturating_mul(500)
}
fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "ZIP 路径、大小、格式或校验值异常",
    )
}
fn encrypted() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "ZIP 已加密或需要密码，请先解压成文件夹再拖进来",
    )
}
fn zip_error(e: ZipError) -> io::Error {
    match e {
        ZipError::InvalidPassword => encrypted(),
        ZipError::UnsupportedArchive(reason)
            if ["password", "encrypt", "aes"]
                .iter()
                .any(|s| reason.to_ascii_lowercase().contains(s)) =>
        {
            encrypted()
        }
        ZipError::Io(e) => e,
        _ => bad(),
    }
}
fn decode(raw: &[u8], utf8: bool) -> io::Result<String> {
    if raw.len() > 4096 {
        return Err(bad());
    }
    let text = match std::str::from_utf8(raw) {
        Ok(s) => std::borrow::Cow::Borrowed(s),
        Err(_) if utf8 => return Err(bad()),
        Err(_) => encoding_rs::GBK
            .decode_without_bom_handling_and_without_replacement(raw)
            .ok_or_else(bad)?,
    };
    Ok(text.replace('\\', "/"))
}

pub(super) fn extract(src: &Path, dest: &Path) -> io::Result<Vec<PathBuf>> {
    let mut zip = ZipArchive::new(BufReader::new(fs::File::open(src)?)).map_err(zip_error)?;
    if zip.len() > 5000 || zip.has_duplicate_names() {
        return Err(bad());
    }
    let mut seen = HashSet::new();
    let mut total = 0u64;
    let mut members = vec![];
    for i in 0..zip.len() {
        let m = zip.by_index_data(i).map_err(zip_error)?;
        let flags = m.flags().as_u16();
        if m.encrypted() || flags & 0x2041 != 0 {
            return Err(encrypted());
        }
        let attr = m.external_attributes();
        total = total.checked_add(m.size()).ok_or_else(bad)?;
        if m.is_symlink()
            || !matches!(attr >> 28, 0 | 4 | 8)
            || attr & 0x400 != 0
            || !matches!(
                m.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
            || !within_limits(m.size(), total, m.compressed_size())
        {
            return Err(bad());
        }
        let s = decode(m.name_raw(), flags & 0x800 != 0)?;
        let rel = s.strip_suffix('/').unwrap_or(&s);
        if rel.split('/').count() > 64
            || !rel.split('/').all(install::safe)
            || !seen.insert(rel.to_lowercase())
        {
            return Err(bad());
        }
        if s.ends_with('/') || m.is_dir() {
            if m.size() != 0 {
                return Err(bad());
            }
        } else {
            members.push((i, PathBuf::from(rel), m.size()))
        }
    }
    zip.validate_header_consistency().map_err(zip_error)?;
    let mut skipped = vec![];
    for (index, relative, size) in members {
        let mut entry = zip.by_index(index).map_err(zip_error)?;
        let mut out: Box<dyn Write> = if install::allowed(&relative) {
            let target = dest.join(&relative);
            fs::create_dir_all(target.parent().unwrap())?;
            Box::new(fs::File::create_new(target)?)
        } else {
            skipped.push(relative);
            Box::new(io::sink())
        };
        // 读到 EOF 触发 CRC 检查。超过声明的字节只探测，不写到磁盘。
        if io::copy(&mut entry.by_ref().take(size), &mut out)? != size || entry.read(&mut [0])? != 0
        {
            return Err(bad());
        }
    }
    Ok(skipped)
}

#[test]
fn size_limits() {
    assert!(within_limits(100 * MB, 500 * MB, 100 * MB));
    assert!(!within_limits(100 * MB + 1, 101 * MB, 100 * MB));
    assert!(!within_limits(1, 500 * MB + 1, 1));
    assert!(!within_limits(501, 501, 1));
}
