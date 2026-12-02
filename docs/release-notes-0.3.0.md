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

**不在 0.3.0 里**：

- 固件 69.1.0 新增的 `0x2D` 读色 / `0x2E` 设备状态（电量、连接方式）**驱动侧尚未接入**，安装包里没有这些 UI。固件侧已刷机验证通过，接入排在下一版。
- CLI 的 `nut108.exe` 不在 MSI 里，需单独分发；DFU 刷机目前只有 CLI 入口。
- 2.4G 链路实测可用（`0x2E` 返回 `devs=6/transport=2/md_state=2`，p50 20 ms），但驱动还没有连接方式提示。

## 5. 已知限制

| 项 | 状态 |
|---|---|
| 干净 Windows 11 双击安装/卸载 | **未做**（本机只验证了 MSI 生成与元数据，未实际安装） |
| MSI 安装范围 | perMachine（要管理员）；免管理员安装需改 WiX 模板 |
| MSI 语言 | en-US；中文安装界面待补语言包 |
| 图标 | 仍是占位图（`scripts/gen_icons.py` 生成） |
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
