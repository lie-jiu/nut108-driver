# 开发指南

面向在本仓库改代码、跑门禁和发版的人。第一次上手先读 [HANDOFF.md](HANDOFF.md) 的现状块与 [design.md](design.md) / [business-logic.md](business-logic.md)，本文只讲环境、命令和构建细节。

## 前置

- Rust 1.94+（MSRV），Windows 推荐 MSVC 链接器
- Node.js 26+、pnpm 12.30+
- `Cargo.lock` 与 `web/pnpm-lock.yaml` 均已提交，不要随手删

## 门禁

提交前与 CI 跑的是同一组命令：

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p nut108-app --features tauri          # bridge / daemon / forward 只在 tauri feature 下编译
cargo clippy -p nut108-app --features tauri --all-targets
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build
```

UI 冒烟（mock 设备，74 个 `check()`）与截图脚本在 `tools/ui/`，用法见 `tools/ui/ui-smoke.mjs`、`tools/ui/ui-shot.mjs` 文件头。

## 开发 GUI

debug 构建加载 `http://localhost:1420`（Vite dev server），但**编译期仍然需要 `web/dist` 存在**：

```bash
cd web && pnpm build && pnpm dev &
cargo build -p nut108-daemon                    # 界面会自己拉起同目录的 nut108d.exe
cargo run -p nut108-app --features tauri
```

界面进程不连设备：它只连 `\\.\pipe\nut108-<session>-<user>`。守护进程没在跑时，界面会在同目录找 `nut108d.exe` 并拉起（`NUT108D` 环境变量可指向别处）。

## 发布构建

打可双击的 release 包**必须带 `custom-protocol`**，否则仍会去连 dev server：

```bash
cd web && pnpm build
cargo build --release -p nut108-daemon          # 必须先有它，见下
cargo build --release -p nut108-app --features tauri,custom-protocol
# 验证：CDP 里 location.href === "http://tauri.localhost/"
```

`tauri.conf.json` 的 `beforeBuildCommand` 是 `cargo build --release -p nut108-daemon`：它**只**构建守护进程，不碰前端。前端仍要自己先 `pnpm --dir web build`，否则嵌进 exe 的仍是上一次的 `web/dist`——体积和界面都按旧产物算。

**为什么必须先构建守护进程**：`bundle.externalBin` 在 **build script 阶段**就把 `nut108d.exe` 复制进 `target/<profile>/`（`tauri-build` 的 `copy_binaries`），所以文件必须在 `cargo build` 开始前就存在。`crates/nut108-app/build.rs` 负责从 `target/<profile>/nut108d.exe` 摆到 `binaries/nut108d-<triple>.exe`；两者都没有时会直接报错并提示先跑 `cargo build -p nut108-daemon`。`binaries/` 是生成物，已 gitignore——**不要**提交它，一份陈旧的守护进程会让打出来的包静默带旧版本。

## CI 与发布

- tag 推送（`v*`）触发 CI 三段门禁并自动产出 MSI + 便携 zip + Linux 包 + `SHA256SUMS.txt` 预发行版。
- **发行资产名不带版本号**：Tauri 本地产物仍带版本号，CI 在收集阶段统一改成固定名（工作流顶层 `env` 的 `*_ASSET`），这样 `releases/latest/download/<文件名>` 才是稳定直链。扩展或改名时，**workflow、README 的快速下载徽章、`.github` 收产物断言三处必须同步**。
- `nut108-app.exe` / `nut108d.exe` **不再单独作为 Release 资产发布**，只打进便携版 zip（两个 exe 必须同目录）。发布文件列表里不要加回 `*.exe`。

| 资产 | 说明 |
|---|---|
| `NUT108-Driver_x64_en-US.msi` | Windows 安装版（覆盖安装即升级） |
| `NUT108-Driver_x64-portable.zip` | Windows 便携版（内含 `nut108-app.exe` + `nut108d.exe`） |
| `NUT108-Driver_amd64.deb` | Debian/Ubuntu |
| `NUT108-Driver_x86_64.rpm` | Fedora |
| `NUT108-Driver_amd64.AppImage` | Linux 免安装 |
| `SHA256SUMS.txt` | 覆盖以上全部资产 |

- **快速下载**：Release 正文由 CI 生成 shields.io 徽章直链，指向当前 tag 的 `releases/download/<tag>/<文件名>`；README 的下载区用 `releases/latest/download/<文件名>` 徽章，始终指向最新正式版。
- **版本更新内容只写在 GitHub Release 正文里**（由 CI 从 tag 与源码版本生成），仓库不存 `release-notes` 文档，历史版本看各 Release 页面。
- 现在发布包未做 Windows 代码签名，首次运行可能触发 SmartScreen 提示；`SHA256SUMS.txt` 用于文件级校验。
- Linux 打包走 `.github/workflows/ci.yml` 的 `release-linux`，除 tag 外也接受 `workflow_dispatch`（只出包、不发布）；产物进 artifact，不单独发 Release。
- CI 加固说明（权限 / 并发 / 超时 / SHA 固定，以及 audit、CodeQL、Dependabot 旁路）见 [ci-hardening.md](ci-hardening.md)。

## 升级兼容

从旧版升级时，指向 `nut108-app.exe` 的开机自启项会在首次启动发布版守护进程时自动改写为 `nut108d.exe`（`autostart::migrate`，幂等）。

## 相关文档

- [HANDOFF.md](HANDOFF.md)：现状、未验项、真机事实与坑清单
- [design.md](design.md)：能力矩阵、协议边界、crate 选型与不做的理由
- [business-logic.md](business-logic.md)：写事务、actor、索引映射、方案应用与错误语义
- [firmware-update.md](firmware-update.md)：内置固件来源、同步与一键更新 / 还原
- [CONTRIBUTING.md](../CONTRIBUTING.md) · [SECURITY.md](../SECURITY.md)
