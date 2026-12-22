use super::{
    http::Client,
    policy::Package,
    Why::{self, Checksum, Disk},
};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::Win32::Security::Cryptography::*;

pub const INSTALLER: &str = "fanpai-setup.exe";
const PART: &str = "fanpai-setup.exe.part";

pub fn prepare(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    // 不沿目录联接清理别处的文件。
    if fs::symlink_metadata(dir)?.file_attributes() & 0x400 != 0 {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    for name in [PART, INSTALLER, "policy.json.part"] {
        match fs::remove_file(dir.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => (),
        }
    }
    Ok(())
}

struct Hash(BCRYPT_HASH_HANDLE);
impl Hash {
    fn new() -> Result<Self, Why> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }
            .ok()
            .map_err(|_| Checksum)?;
        Ok(Self(h))
    }
    fn add(&self, data: &[u8]) -> Result<(), Why> {
        unsafe { BCryptHashData(self.0, data, 0) }
            .ok()
            .map_err(|_| Checksum)
    }
    fn verify(self, expected: &str) -> Result<(), Why> {
        let mut bytes = [0u8; 32];
        unsafe { BCryptFinishHash(self.0, &mut bytes, 0) }
            .ok()
            .map_err(|_| Checksum)?;
        let actual: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        if actual == expected {
            Ok(())
        } else {
            Err(Checksum)
        }
    }
}
impl Drop for Hash {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}

const MAX: u64 = 800 * 1024 * 1024;
pub fn verify(
    dir: &Path,
    expected: &str,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<PathBuf, Why> {
    let path = dir.join(INSTALLER);
    let meta = fs::symlink_metadata(&path).map_err(|_| Disk)?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > MAX {
        return Err(Disk);
    }
    let mut file = File::open(&path).map_err(|_| Disk)?.take(MAX + 1);
    let mut buf = [0; 65536];
    let hash = Hash::new()?;
    loop {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Disk);
        }
        let n = file.read(&mut buf).map_err(|_| Disk)?;
        if n == 0 {
            break;
        }
        hash.add(&buf[..n])?;
    }
    if file.limit() == 0 {
        return Err(Disk);
    }
    hash.verify(expected)?;
    Ok(path)
}

pub fn replace(
    dir: &Path,
    temp: &str,
    name: &str,
    write: impl FnOnce(&mut File) -> Result<(), Why>,
) -> Result<(), Why> {
    let part = dir.join(temp);
    let mut file = File::create_new(&part).map_err(|_| Disk)?;
    let result = write(&mut file).and_then(|_| file.sync_all().map_err(|_| Disk));
    drop(file);
    let result = result.and_then(|_| fs::rename(&part, dir.join(name)).map_err(|_| Disk));
    if result.is_err() {
        let _ = fs::remove_file(part);
    }
    result
}

pub fn download(
    dir: &Path,
    client: &Client,
    p: &Package,
    mut progress: impl FnMut(u8),
) -> Result<(), Why> {
    replace(dir, PART, INSTALLER, |file| {
        let hash = Hash::new()?;
        let mut count = 0;
        let mut last = 0;
        client.get(&p.url, MAX, false, |data, total| {
            file.write_all(data).map_err(|_| Disk)?;
            hash.add(data)?;
            count += data.len() as u64;
            if let Some(n) = total {
                let percent = (count * 100 / n).min(99) as u8;
                if percent > last {
                    last = percent;
                    progress(percent)
                }
            }
            Ok(())
        })?;
        if count == 0 {
            return Err(Checksum);
        }
        hash.verify(&p.hash)
    })?;
    progress(100);
    Ok(())
}
