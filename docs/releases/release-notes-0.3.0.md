# NUT108 Driver 0.3.0 发布说明（构建记录）

> 本文件只记录**本机这次构建**的产物、校验和与已知限制。版本从 0.1.0 跳到 0.3.0：
> v0.2（音乐律动）与 v0.3（DFU 刷机）已按 `plan.md` 落地，合并进同一个安装包。

## 1. 版本与环境

| 项 | 值 |
|---|---|
| 版本 | 0.3.0（`Cargo.toml` workspace + `tauri.conf.json` + `web/package.json` 同步） |
| 构建日期 | 2026-12-02 |
| 工具链 | Rust 1.100.1（stable MSVC x86_64）、Node 22.22.2、pnpm 11.25.0、tauri-cli 2.13.0 |
| 构建命令 | `cd crates/nut108-app && node ../../web/node_modules/@tauri-apps/cli/tauri.js build --bundles msi --ci` |
| 构建结果 | 退出码 0；`Finished 1 bundle at: ...NUT108 Driver_0.3.0_x64_en-US.msi (5.72 MiB)` |

## 2. 产物

| 文件 | 大小 | SHA256 |
|---|---|---|
| `NUT108 Driver_0.3.0_x64_en-US.msi` | 5,996,544 B（5.72 MiB） | `25f56f8925bf493b1c69b0ace6ddd360459b0cb5d4349d538eab5d503927b48d` |
| `nut108-app_0.3.0_x64.exe`（便携） | 15,024,128 B（14.33 MiB） | `e5300ceb9506e0513a0e1aa951c77e724e68a9bee831034d8add307189054396` |
| `SHA256SUMS.txt` | — | 上面两行 |

本地产物目录：`release/0.3.0/`（`.gitignore` 已忽略 `release/`，不进仓库）。
原始路径：MSI 在 `target/release/bundle/msi/`，便携 exe 在 `target/release/`。

> MSI 每次重新打包 SHA256 会变（WiX 写入时间戳），以本文件记录的这一版为准；重打后请同步更新。

## 3. MSI 属性

从 `target/release/wix/x64/main.wxs` 读到：

- `Name="NUT108 Driver"`，`Version="0.3.0"`，`Manufacturer="lie-jiu"`
- `UpgradeCode="937b71b5-2cb6-5aef-a360-f05971b7892f"` —— **与 0.1.0 相同**，装过旧版的机器会正常升级覆盖，不会并存
- `InstallScope="perMachine"` → 安装到 Program Files，需要管理员权限
- 语言 `en-US`（WiX 默认语言包；中文界面需另加 `zh-CN`）
- 快捷方式：桌面 + 开始菜单
- 可执行文件是 Windows GUI 子系统（PE `Subsystem=2` 已核），双击不弹 cmd 窗口

卸载：设置 → 应用 → NUT108 Driver。用户方案在 `%LOCALAPPDATA%\nut108\profiles`，卸载不删（换机/重装可保留）。

## 4. 功能范围（0.3.0）

相对 0.1.0 新增：

- **音乐律动（v0.2）**：系统回环采集、2048 点 FFT、21 段分析；compact 3 包推流 + `0x2A` 帧提交 + `0x2B` 频段电平（键区从下往上亮）；单页工作台底栏 `rhythm` 模式，1 s 状态事件；release 实机 60 s = 29.6 fps / 148 包/s、零队列丢帧
- **单页工作台（v0.3）**：3D 键盘常驻，改键 / 灯效 / 宏 / 方案 / 设置为叠层，不再是多页导航；关窗隐藏到托盘，托盘「退出」才结束
- **DFU 刷机（v0.3，仅 CLI）**：`nut108 dfu status|info|backup|flash|restore|reset|keyboot|restore-esc`；WB32 私有协议（vendor class + bulk），`nusb` 传输 + 官方命令层移植；真机走通「备份 256 KiB → 刷写 → 重枚举 → 整片恢复 → keymap diff 0 差异」
- **方向键装饰灯 `0x2C`**：灯效页可切档 / 加亮度（固件 69.0.3+）

0.1.0 已有并保留：5 层改键、宏、灯效、逐键上色（只写记录 0）、休眠、配置方案、单实例与托盘。

**不在 0.3.0 首版（2026-12-02 构建）里**（2026-12-03 重打已补入，见 §7）：

- 固件 69.1.0 新增的 `0x2D` 读色 / `0x2E` 设备状态（电量、连接方式）**首版驱动尚未接入**，安装包里没有这些 UI；固件侧已刷机验证通过，接入已随重打补入。
- CLI 的 `nut108.exe` 不在 MSI 里，需单独分发；DFU 刷机目前只有 CLI 入口。
- 2.4G 链路实测可用（`0x2E` 返回 `devs=6/transport=2/md_state=2`，p50 20 ms），但首版驱动还没有连接方式提示（重打已接入）。

## 5. 已知限制

| 项 | 状态 |
|---|---|
| 干净 Windows 11 双击安装/卸载 | **未做**（本机只验证了 MSI 生成与元数据，未实际安装） |
| MSI 安装范围 | perMachine（要管理员）；免管理员安装需改 WiX 模板 |
| MSI 语言 | en-US；中文安装界面待补语言包 |
| 图标 | 仍是占位图（`tools/gen/gen_icons.py` 生成） |
| WebView2 | 依赖系统自带运行时；安装包未内嵌、未检测提示 |
| 代码签名 | 无 Authenticode 签名，SmartScreen 会拦一次 |
| 自动更新 | 未做 |
| 律动 30 分钟连续门禁 | 未验（60 s 短跑通过） |
| 硬件兼容 | 仅 NUT108（`342D:E554`）；固件需 SignalRGB 分支 69.x（`0x21` 判定） |

## 6. 许可与源码

- 以 **GPL-3.0-or-later** 发布，全文见仓库 `LICENSE`。
- 移植了 [the-via/app](https://github.com/the-via/app) @ `75a7275`（GPL-3.0）的 3D 渲染代码与键帽 GLB 资产，清单见 `THIRD_PARTY_NOTICES.md`。
- 对应源码：本仓库 0.3.0 版本提交（构建时 HEAD 即对应 commit）。
- 便携版目录不附带源码；分发时请同时提供对应 commit 的源码归档。

## 7. 2026-12-03 重打

| 项 | 值 |
|---|---|
| 构建日期 | 2026-12-03 |
| 构建命令 | 同上（`tauri build --bundles msi --ci`，版本号未改，仍为 0.3.0） |
| `NUT108 Driver_0.3.0_x64_en-US.msi` | 18,161,664 B（17.32 MiB）；SHA256 `e08353eb3650c1f49fcf149814b9e655012e1057cee6dd4c842b95e0dfa5e842` |
| `nut108-app_0.3.0_x64.exe`（便携） | 27,293,184 B（26.03 MiB）；SHA256 `9b7f336a7e62a3a2c0d010c68af89f75b2bde932498d837dfb1cf1e55052418d` |
| 本地产物目录 | `release/0.3.0-2026-12-03/`（上一版 `release/0.3.0/` 保留作对照） |

相对 2026-12-02 的首版，这次打包进了之后落地的改动：`0x2D` 读色 / `0x2E` 设备状态（连接徽章、只读灯色预览）、实时灯效预览、双主题与本地字体、单页工作台视觉修整。字体（Noto Sans SC 子集 + Fira）在 `web/dist` 里占 11.48 MiB，导致 MSI 从 5.72 MiB 增至 17.32 MiB、便携 exe 从 14.33 MiB 增至 26.03 MiB。

版本号仍是 0.3.0；若作为正式版本对外发布，建议先升版本号再重打，避免与首版 0.3.0 混淆。

## 8. 2026-12-04 重打（当时 HEAD `316bc62`）

| 项 | 值 |
|---|---|
| 构建日期 | 2026-12-04 |
| 源码 | `v0.3.0` tag 指向的 `316bc62`（律动中/实时预览开着时切灯效先弹窗确认，涂色模式不拉镜头、不出检查器，断连清状态） |
| 构建命令 | `node ../../web/node_modules/@tauri-apps/cli/tauri.js build --bundles msi --ci -f tauri,custom-protocol --config '{"build":{"beforeBuildCommand":""}}'`（在 `crates/nut108-app` 下执行；本机 `pnpm` shim 坏，前端先用本地 `.bin/tsc` + `.bin/vite` 重建） |
| `NUT108 Driver_0.3.0_x64_en-US.msi` | 18,145,280 B（17.30 MiB）；SHA256 `4428d0164a1c958c602e9867d73cae0e2480248c7fdf6cd0c395a64fc6592e70` |
| `nut108-app_0.3.0_x64.exe`（便携） | 26,791,936 B（25.54 MiB）；SHA256 `4a326d3a28cdb115c912c1f9b269b4bfa80a46f5b45cbd0ef26ef21861af9eb8` |
| 本地产物目录 | `release/0.3.0-2026-12-04/`（前两版保留作对照） |

MSI 元数据与上版一致：`Name="NUT108 Driver"`、`Version="0.3.0"`、`UpgradeCode=937b71b5-2cb6-5aef-a360-f05971b7892f`、`InstallScope=perMachine`，因此覆盖安装会升级而不是并存。WiX 每次打包含时间戳，SHA256 必然与上一版不同。

## 9. 2026-12-05 修复（已随 §10 重打包）

| 修复 | 说明 |
|---|---|
| 关闭实时预览不再卡窗口 | 回读线程在 2.4G 的 1 s 睡眠里看不到停止标志；改为 50 ms 分段睡眠，并在读帧后、发帧前再查一次标志，避免停止后补一帧把画布重新点亮。停止命令不再 join 线程，改 detach |
| 切灯效不再误关预览 | 只有进入「单键上色」时才确认并关闭实时预览；切其他固件灯效保持预览与帧色不变 |
| Esc 光晕闪色 | 原先逐帧借「最亮键」颜色，灯效一动就跟着跳（锁定态最亮的是绿色指示键，表现为「UI 里 Esc 一直闪绿、真机没闪」）；改为按固件镜像关系读逻辑灯 0（`~` 键），2D/3D 同口径 |

门禁：`cargo fmt --check`、`cargo test -p nut108-app --features tauri`、`cargo clippy -p nut108-app --features tauri --all-targets`、前端 `tsc --noEmit` / `oxlint` / `vitest`（35 项）/ `vite build`、mock + headless CDP 探针帧验证、`tools/ui/ui-smoke.mjs` 59/59 均通过。**这些修复已在 §10 的 2026-12-05 重打包里**；`release/0.3.0-2026-12-04/` 的旧包（已清理）不含它们。

## 10. 2026-12-05 重打（当前 HEAD `77fb42b`）

| 项 | 值 |
|---|---|
| 构建日期 | 2026-12-05 |
| 源码 | `77fb42b`（关闭预览不卡 UI、切灯效仅在涂色时关预览、Esc 预览按固件镜像跟随 0 号灯，以及本文件 §7–§9 的文档） |
| 构建命令 | 先在 `web/` 跑 `./node_modules/.bin/vite build` 并 `touch crates/nut108-app/src/main.rs`，再在 `crates/nut108-app` 下执行 `node ../../web/node_modules/@tauri-apps/cli/tauri.js build --bundles msi --ci -f tauri,custom-protocol --config '{"build":{"beforeBuildCommand":""}}'` |
| `NUT108 Driver_0.3.0_x64_en-US.msi` | 18,145,280 B（17.30 MiB）；SHA256 `e5ca2fafb7213ea625c32d43ab67f225133f5f685d12b7b3bce635aa26948be2` |
| `nut108-app_0.3.0_x64.exe`（便携） | 26,792,448 B（25.54 MiB）；SHA256 `aa2b300a4e8b300b45ed6bb95df40693bc0418f9cbc82952efbfc3f8a4018538` |
| 本地产物目录 | `release/0.3.0-2026-12-05/`（含 `SHA256SUMS.txt`，`sha256sum -c` 两项均 OK） |

内嵌校验：便携 exe 里能搜到本次 `web/dist` 的资源名 `index-CybGWoyo.js` / `index-DATzaLYA.css`，确认不是只开 `tauri` feature 的 13 MB 白屏版。版本号仍是 0.3.0，未改 MSI 的 `UpgradeCode`，覆盖安装仍会升级。

**旧包清理（2026-12-05）**：`release/` 下的 `0.1.0`、`0.1.0-2026-12-01`、`0.3.0`、`0.3.0-2026-12-03`、`0.3.0-2026-12-04`、`0.3.0-2026-12-05`（仅便携 exe 的旧副本）及 `m6` 已全部删除；`target/release/bundle/msi/` 里两份旧 MSI 也已清除。上面 §7–§9 的记录只作历史溯源，对应文件不再在本地保留。
