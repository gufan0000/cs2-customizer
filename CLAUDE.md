# 帆派助手 3（Rust 版）

CS2 的声音、画面增强工具。常驻核心收 GSI、判定事件、出声出图；设置界面是另一个程序，关窗即退。

## 结构
| 位置 | 管什么 |
|---|---|
| `crates/model` | 全软件共用的类型：武器表、事件、设置、核心与界面的协议。只有数据 |
| `crates/engine` | GSI 接收，判定事件。一件事只在这里判一次，别处只订阅 `GameEvent` |
| `crates/settings` | 设置的读写、快照，旧版设置搬家 |
| `crates/cfg` | 找游戏目录，生成和安装游戏里的 CFG，准心分享码 |
| `crates/library` | 素材：扫描、按武器和连杀挑文件、导入 |
| `crates/audio` | 出声、混音、压低游戏原声 |
| `crates/net`、`crates/songs` | 联网；粘链接下歌。平台解析由正式版传入 |
| `apps/core` | 常驻程序，把上面几块接起来。`lib.rs` 是本体，`main.rs` 只是开源版入口，正式版另有一个 |
| `apps/ui` | 设置界面，Tauri 2 + Vue 3 + TypeScript |

## 规矩
- 类型只在 `crates/model` 改；改完跑 `cargo test -p model`，界面用的 `apps/ui/src/gen/` 会自动更新。
- 判定类代码不自己取时间，由调用方传入毫秒数，这样录像能直接回放。
- 旧版文件夹名、CFG 文件名、alias 名、旧素材的目录和命名是兼容约定，不能改。
- 这是公开仓：不放密钥、服务器地址、SteamID、录像、没有授权的素材。测试数据里的 SteamID 一律用编造的。
- 测试不碰真实环境：不读写 `%LOCALAPPDATA%` 和游戏目录（用临时目录），不出声，不弹窗，不占 3000、3001 端口（用 0 让系统分配），不改别的程序的音量，不注入键鼠。
- 界面里每个选项的名字会在构建时抄给搜索用（`apps/ui/options.ts`），改文案不用另外登记；改完重跑 `npm run fonts`，新字才显示得对。
- 能用标准库和已有依赖就不加新依赖。Windows 接口统一用 `windows` 这个包。
- 注释写原因，不写经过。给用户看的话用中文短句，不带术语。

## 验证
`cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --check`。
进度和待办在 `docs/进度.md`。审查标准在 `REVIEW.md`。
