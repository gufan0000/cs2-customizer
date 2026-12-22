#![windows_subsystem = "windows"]
//! 开源版的入口。带社区和更新地址的正式版在别的仓库，用自己的 `Parts` 调同一个 `run`。
fn main() {
    fanpai_core::run(Default::default())
}
