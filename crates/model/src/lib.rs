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
