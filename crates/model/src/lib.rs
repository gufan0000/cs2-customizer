//! 全软件共用的类型。只有数据，没有行为：后端各块和界面都照这里说话。
//! 改了这里要重新生成界面用的类型：`cargo test -p model`（写到 apps/ui/src/gen/）。
pub mod event;
pub mod proto;
pub mod settings;
pub mod weapon;

pub use event::*;
pub use proto::*;
pub use settings::*;
pub use weapon::*;

/// 「恢复默认」在界面里做，默认值只在这边定，生成一份给界面用
#[cfg(test)]
#[test]
fn export_defaults() {
    let v = serde_json::json!({ "settings": Settings::default(), "hudRule": HudRule::default() });
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/ui/src/gen");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        format!("{dir}/defaults.json"),
        serde_json::to_string_pretty(&v).unwrap() + "\n",
    )
    .unwrap();
}
