# NUT108 Driver 0.3.2 发布说明

> 0.3.2 是**双进程架构**（`nut108d` 守护进程 + 界面壳）落地后的第一个本地构建版本。
> 架构细节见 [plan-dual-process.md](../plans/plan-dual-process.md) §10–§17。

## 1. 相对 0.3.1 的变化

| 项 | 说明 |
|---|---|
| 双进程拆分 | 设备会话、音乐律动、逐键上色、配置与托盘全部移入常驻的 `nut108d.exe`；界面进程只保留窗口与 IPC 桥，**不再依赖 hidapi / WASAPI / nusb**（编译期断言） |
| 关窗即退出界面 | 关闭主窗口结束界面进程，WebView2 与 3D 显存全部释放；设备与律动留在守护进程继续跑 |
| 托盘退出不再复活 | 新增控制事件 `daemon.quitting`：托盘「退出」/`--stop` 先通知界面一起退出。修复了「点了退出，托盘又出现」——界面原来的 500 ms 重连循环会把刚退掉的守护进程重新拉起 |
| 事件订阅补齐 | 界面连接后显式 `ui.subscribe`。守护进程只向订阅过的连接投递，此前界面收不到设备状态、写进度、律动状态与灯色帧 |
| 关窗后停止空转 | 最后一个界面断开时自动关闭可见性；律动不再组 130 颗镜像帧，`0x2D` 回读线程也不再每 33 ms 读灯 |
| 字体子集化 | 移除完整 Noto Sans SC（460 个分片 / 11.5 MB），改为 693 字形的本地子集（2 个 woff2 / 170 KB）；`dist` 从 15.0 MB 降到 3.6 MB |
| 依赖精简 | 界面进程去掉设备栈；CI 新增前端 dist 与便携 exe 的体积门禁 |

## 2. 版本锚点

`Cargo.toml`（workspace）、`crates/nut108-app/tauri.conf.json`、`web/package.json` 均为 `0.3.2`。

## 3. 产物

本地构建（非 CI）：

| 文件 | 说明 |
|---|---|
| `target/release/bundle/msi/NUT108 Driver_0.3.2_x64_en-US.msi` | WiX MSI，`UpgradeCode` 与 0.3.x 相同，覆盖安装会升级 |
| `target/release/nut108-app.exe` | 界面进程（内嵌 `web/dist`） |
| `target/release/nut108d.exe` | 守护进程，**必须与界面进程同目录** |

便携使用时两个 exe 要放在一起；界面找不到 `nut108d.exe` 会直接报「找不到后台服务程序」。

## 4. 本次真机复核（2026-12-06）

| 项 | 结果 |
|---|---|
| 设备连接 | `ready` · USB · 电量 100% · 充电中 |
| `read_keymap`（强制回读） | 5 层 × 21 列 = 735 个键码 |
| `read_lighting` | `brightness / color / effect / speed` |
| `read_rgb(0)` | 147 格 |
| `read_sleep` | 7 分钟 |
| `read_macros` | 16 条槽位，已用 0 字节，无解析告警 |
| `--stop` | 干净退出，租约释放 |

## 5. 仍需人工验证

- `profile_apply` / `profile_restore` 的真机写事务；
- DFU 的实际刷写与恢复；
- 干净 Windows 安装/卸载、WebView2 依赖、30 分钟律动门禁。

以上按 [verification-runbook.md](../verification-runbook.md) 手动执行。
