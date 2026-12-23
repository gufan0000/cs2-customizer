#![windows_subsystem = "windows"]
//! 开源版的入口。带社区和更新地址的正式版在别的仓库，用自己的 `Parts` 调同一个 `run`。
fn main() {
    fanpai_core::run(fanpai_core::Parts {
        links: [
            (
                "source".into(),
                "https://github.com/gufan0000/cs2-customizer".into(),
            ),
            ("cable".into(), "https://vb-audio.com/Cable/".into()),
        ]
        .into(),
        ..Default::default()
    })
}
