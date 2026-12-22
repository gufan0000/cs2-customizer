//! 一个 Store 由核心独占。修订号只在这次打开期间有效。
mod files;
mod legacy;
mod replace;
pub use files::{export_kit, export_xchr, import_kit, import_xchr, FileError};
pub use replace::replace_style;
mod normalize;
mod store;

pub use legacy::{import_kits, import_legacy};
pub use normalize::normalize;
use std::{env, path::PathBuf};
pub use store::{write_file, Opened, SetError, Store};

fn directory(key: &str, name: &str) -> PathBuf {
    env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join(name)
        })
}
/// `name` 是 `%LOCALAPPDATA%` 下的文件夹，开源版和正式版各用各的
pub fn data_dir(name: &str) -> PathBuf {
    directory("FANPAI_DATA_DIR", name)
}
pub fn legacy_dir(name: &str) -> Option<PathBuf> {
    let dir = directory("FANPAI_CONFIG_DIR", name);
    dir.join("config.json").is_file().then_some(dir)
}
