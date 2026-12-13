# NUT108 Driver 0.3.3 发布说明

> 0.3.3 把刷机入口收敛成两个动作，固件随包内置，并加上「只认正式版」的版本检测。

## 1. 相对 0.3.2 的变化

| 项 | 说明 |
|---|---|
| 刷机入口重做 | 「设备 → 刷机（DFU）」只剩 **一键更新** 与 **一键还原官方固件**；自定义刷写、整片备份、从备份恢复、复位、读芯片信息收进「高级选项」折叠区 |
| 固件内置 | `firmware/` 内的 `update.bin`（SignalRGB 正式版 **69.2.1**）与 `stock.bin`（原厂）编译期嵌进 `nut108d.exe`，离线可用；`tools/firmware/sync-firmware.mjs` 负责同步与 `--check` 门禁 |
| 误操作拦截 | 一键按钮在未进入 DFU / 固件不可用时置灰**并写明原因**；危险确认框列出目标版本、大小与 SHA-256；自定义刷写 = 解锁开关 + 原样输入「刷写」，备份恢复 = 输入「恢复」 |
| 版本检测 | 连接后比对设备固件与仓库最新版本：第三方固件（`69.x`）偏旧时面板标「可更新到 X」并弹一次提示；**原厂固件不检测**；**只认正式版**（`-rc` 不参与比较也不内置） |
| 状态提示 | DFU 状态每 2.5 s 轮询，进入 bootloader 后按钮自动可用；进度条按「写入 / 还原 / 读备份」分相；刷完显示结果行（含是否回到应用模式） |
| CLI | 新增 `nut108 dfu catalog` 与 `nut108 dfu install <update\|stock> --yes`；无 `--yes` 时在打开 USB 之前就拒绝 |

## 2. 版本锚点

`Cargo.toml`（workspace）、`crates/nut108-app/tauri.conf.json`、`web/package.json` 均为 `0.3.3`。
内置固件版本见 `firmware/manifest.json`（当前 `update=69.2.1`，渠道 `stable`）。

## 3. 产物

| 文件 | 说明 |
|---|---|
| `NUT108-Driver_0.3.3_x64_en-US.msi` | WiX MSI，覆盖安装会升级 |
| `NUT108-Driver_0.3.3_x64-portable.zip` | 便携版（`nut108-app.exe` + `nut108d.exe`，必须同目录） |
| `nut108-app_0.3.3_x64.exe` / `nut108d_0.3.3_x64.exe` | 便携版的两个文件 |

## 4. 验证

| 项 | 结果 |
|---|---|
| Rust | `cargo test --workspace`、`clippy --all-features -D warnings`、`fmt --check` 通过 |
| 前端 | `tsc` / oxlint / vitest 80+ / `vite build` 通过 |
| 冒烟 | `tools/ui/ui-smoke.mjs` 66/66（含 15 条 DFU 断言、固件可更新提示） |
| 固件资产 | `node tools/firmware/sync-firmware.mjs --check` 一致（`update=69.2.1`，正式版） |

## 5. 仍需真机验证

- 用内置固件实际刷一次「一键更新」与「一键还原」，按 `docs/firmware-update.md` §刷完自检
  核对 layer 1 row 2 col 8 是否被重置为 `0x0001`；
- 打包产物里版本检测的真实网络请求（WebView2 走系统代理）。
