<div align="center">
  <img src="crates/nut108-app/icons/icon.png" alt="NUT108 Driver" width="128" height="128" />

  <h1>NUT108 Driver</h1>

  <p><strong>WEIKAV / LEKU NUT108 三模机械键盘的原生主机驱动</strong></p>
  <p>改键 · 宏 · 灯效 · 逐键上色 · 音乐律动 · 配置方案 · 整机备份与刷机</p>

  <p>
    <a href="https://github.com/lie-jiu/nut108-driver/actions/workflows/ci.yml"><img src="https://github.com/lie-jiu/nut108-driver/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/lie-jiu/nut108-driver/releases"><img src="https://img.shields.io/github/v/release/lie-jiu/nut108-driver?include_prereleases&amp;display_name=tag" alt="最新版本" /></a>
    <a href="https://github.com/lie-jiu/nut108-driver/releases"><img src="https://img.shields.io/github/downloads/lie-jiu/nut108-driver/total" alt="下载量" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="许可证" /></a>
  </p>

  <p>
    <a href="#快速开始">快速开始</a> · <a href="#功能概览">功能</a> · <a href="#固件版本要求">固件</a> · <a href="#命令行">命令行</a> · <a href="#文档">文档</a>
  </p>
</div>

---

## 为什么需要它

NUT108 本身就是 QMK + VIA。基础配置可以用 VIA 网页完成，但**逐键上色走 `rgb_record` EEPROM 写入**，做动画既慢又会磨损 flash；音乐律动、读当前灯色、整机备份这类能力官方驱动完全没有。

本项目是主机侧的一体化驱动：**基础配置不再依赖 VIA 网页，同时保持 VIA 协议兼容**。Rust 独占 HID、协议和设备状态机，Tauri + React 提供 3D 键盘常驻的单页工作台；写设备前统一弹窗、自动备份、单事务分阶段读回。

> [!NOTE]
> 当前版本 **v0.4.1**。GUI 和 CLI 已在 **Windows + USB 有线** 完整验证；2.4G 支持连接与灯色回读（1 Hz），**蓝牙模式没有 raw HID 通道，驱动无法连接**。各功能验证状态、未验项与坑清单见 [会话交接](docs/HANDOFF.md)。

## 功能概览

| 能力 | 说明 | 固件要求 |
|---|---|---|
| 5 层改键 | 109 键矩阵读写、层比对、宏 16 条 / 1380 B | 原厂即可 |
| 灯效 | 效果 / 亮度 / 速度 / 颜色，支持读取回显 | 原厂即可 |
| 逐键上色 | 147 格 RGB 记录 0（固件渲染实际读取的记录） | 原厂即可 |
| 休眠与配置方案 | 方案存本机，应用时键位 → 宏 → 灯效 → RGB → 休眠单事务写入、逐阶段读回 | 原厂即可 |
| 音乐律动 | 系统回环 → 2048 FFT → 21 段频谱，compact 30 fps / full 10 fps | 69.0.2+ |
| 贪吃蛇灯效 | 主机侧 AI 在 109 键图上自动玩；全量 130 灯推流，默认 4 fps（上限 10）；启动时暂停上色层，停止后自动恢复 | SignalRGB 固件 |
| 方向键装饰灯 | 「⊐」导光条切档 / 加亮度（外部芯片无读回，不能选第 N 档） | 69.0.3+ |
| 实时灯色预览 | `0x2D` 回读 130 颗逻辑灯（USB 实测 30 fps）+ 键下光晕 / 前灯条 | 69.1.0+ |
| 连接状态与电量 | `0x2E`；USB 不显示电量（无线模块不在线），蓝牙不可连 | 69.1.0+ |
| 整机备份与刷机 | WB32 私有 DFU：**一键更新 / 一键还原官方固件**（内置固件）、整片备份、SHA-256 校验、逐页读回、自定义刷写与恢复 | 需 Zadig 绑定 WinUSB |

配置方案是**主机侧数据**，不是固件槽位：最多存 10 个，可导入官方 `keycode-profile.json`（按「仅键位」降级处理）。方案应用前自动备份，失败停在当前阶段、不自动回滚。

## 快速开始

### 1. 安装

到 [Releases](https://github.com/lie-jiu/nut108-driver/releases) 下载：

- **MSI 安装包**（推荐）：`NUT108 Driver_<版本>_x64_en-US.msi`，覆盖安装会升级
- **便携版**：`NUT108-Driver_<版本>_x64-portable.zip`，解压到任意目录即用，配置写在程序目录。
  包里是**两个** exe（`nut108-app.exe` 界面 + `nut108d.exe` 常驻服务），**必须放在同一目录**——
  界面找不到 `nut108d.exe` 会直接报「找不到后台服务程序」

下载后用同批次的 `SHA256SUMS.txt` 校验（`sha256sum -c SHA256SUMS.txt`）。GUI 依赖 WebView2 Runtime，Windows 11 已内置，Windows 10 可能需要单独安装。

CLI 不随 MSI 提供，从源码构建：`cargo build --release -p nut108-cli`。

**Linux（0.4.0 起提供 `.deb` / `.rpm` / `.AppImage`）**：目前从源码构建，

```bash
cargo build --release -p nut108-daemon -p nut108-app --features tauri,custom-protocol
# 二进制在 target/release/：nut108-app 与 nut108d 必须放在同一目录
```

装 `.deb` / `.rpm` 时 udev 规则随包安装、`postinst` 会自动
`udevadm control --reload && udevadm trigger`，**不需要手工配权限**。
源码运行或 AppImage 需要自己装一次规则（AppImage 写不了 `/usr/lib`）：

```bash
sudo install -m 644 packaging/linux/70-nut108.rules /usr/lib/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
```

规则用 `TAG+="uaccess"`（绑定当前活动桌面会话），**不要在 ssh 里验证**——
uaccess 只对 seat 上的登录会话生效。想让常驻进程跟着桌面会话上下线，可以改用
systemd 用户单元：`install -Dm644 packaging/linux/nut108d.service ~/.config/systemd/user/`
然后 `systemctl --user enable --now nut108d`（与界面里的「开机自启」二选一）。

**托盘**：`nut108d` 用 StatusNotifierItem（KDE / freedesktop 规范）注册图标，
KDE、Xfce、Cinnamon、MATE 等原生支持；**GNOME 需要装 AppIndicator 扩展**才显示。
左键开窗口，右键菜单里的「退出」会停律动、发 `0x26` 交还灯效后再释放设备。
托盘不显示（无桌面会话、扩展没装）时守护进程照常工作，退出用
`nut108d --stop` 或 `systemctl --user stop nut108d`。

### 2. 连接键盘

1. **USB 有线接键盘**；2.4G 也可以，但回读只有 1 Hz
2. **先备份键位**：`nut108 keymap dump --out keymap-backup.json`
3. **关闭 VIA / SignalRGB 网页**：WebHID 占用无法自动检测，两边同写会互相覆盖。CLI 写命令会在执行前向 stderr 提示，GUI 每个写动作弹窗确认，取消则零写命令
4. 启动程序；顶栏连接徽章显示 `USB 有线` 或 `2.4G · <电量>%` 即连通

> [!WARNING]
> **关窗只退出界面进程**（2026-12-06 双进程改造后）：设备会话、音乐律动与配置都在
> `nut108d.exe`（Linux 为 `nut108d`）里继续，托盘也归它。要彻底释放设备（做 DFU、跑 CLI）
> 必须从托盘菜单点「退出」；Linux 上没有托盘图标时用 `nut108d --stop`。
>
> GUI 和 CLI 不能同时操作设备，做 DFU 前先退出守护进程。

### 3. 使用

GUI 是单页工作台：**顶栏**（连接状态 / 3D·2D / 宏浮层 / 设置抽屉）+ **3D 键盘常驻** + **底部配置坞**。底栏用折叠式选择器切换 3 个模式（`灯效 / 律动 / 贪吃蛇`，快捷键 `Ctrl/⌘+1…3`）；选中键后从舞台右侧的综合检查器改键与上色，宏是顶栏浮层，方案、设备与刷机放在设置抽屉的对应分区（刷机在「刷机」分区，内嵌 `DfuPage`）。WebGL 不可用或上下文丢失会自动回退 2D。未连接时也能用打包布局预览。

CLI 示例：

```bash
nut108 probe                              # 握手：协议版本、固件、层数、宏容量、能力位
nut108 keymap dump --out keymap.json      # 备份 5 层键位
nut108 status                             # 连接方式 / 电量 / 接管状态
nut108 light set --effect 2 --brightness 180 --save
nut108 rgb fill --hue 200 --sat 255 --save # 逐键上色（记录 0）
nut108 snake --seconds 30                 # 主机侧贪吃蛇，AI 自动玩
nut108 profile save "日常工作"             # 保存当前整机配置为本机方案
nut108 profile apply "日常工作" --dry-run  # 先预演，确认后去掉 --dry-run
```

所有命令加 `--help` 看完整参数；需要写设备的子命令都有 `--dry-run` 或二次确认。

## 固件版本要求

改键、宏、灯效、逐键上色、休眠与方案**直接用原厂固件即可**。音乐律动、贪吃蛇灯效与扩展状态需要刷 [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) 固件；能力位由 `probe` 自动识别，老固件对应功能在 GUI 中置灰并提示升级。
贪吃蛇走全量 130 灯推流（固件 v0.1.0+）；启动时会清空 `0x2F` 上色层，GUI 停止后会用本地草稿重新推回。

**不需要自己去仓库下 bin**：界面「设备 → 刷机（DFU）」的 **一键更新** 把内置的最新固件写进去，**一键还原官方固件** 刷回原厂。两份固件随程序发布，离线可用；来源与同步方式见 [固件更新](docs/firmware-update.md)。

连上键盘后还会比对版本：第三方固件（`69.x.y`）旧于仓库最新**正式版**时提示「可更新到 X」；原厂固件不检测（厂商没有公开版本号）。rc 包只用于刷机验证，不参与版本比较也不内置。检测失败只影响提示，不影响刷机。

| 版本 | 新增命令 | 对应功能 |
|---|---|---|
| 69.0.2 | `0x2A` 帧提交 / `0x2B` 频段电平 | 音乐律动 compact 模式；老固件回退全量推流 |
| 69.0.3 | `0x2C` 装饰灯脉冲 | 方向键装饰灯 |
| 69.1.0 | `0x2D` 读色 / `0x2E` 设备状态 | 实时灯色预览、连接徽章与电量 |
| 69.2.0 | `0x2F` 上色层 | 动态灯效之上锁定单键颜色 |

固件刷写见 [固件更新（一键流程）](docs/firmware-update.md)、[固件仓库的刷机文档](https://github.com/lie-jiu/nut108-signalrgb/blob/main/docs/flashing.md)，本项目的 DFU 实现与真机验收见 [docs/baseline/m8-dfu.md](docs/baseline/m8-dfu.md)。刷机前**务必备份键位**，并检查刷后 layer 1 row 2 col 8 是否被重置为 `0x0001`。

## 命令行

```bash
# 只读 / 诊断
nut108 probe [--json]
nut108 status [--json]                       # 连接方式、电量、固件接管状态（69.1.0+）
nut108 colors [--start N --count N] [--json] # 读取 130 颗逻辑灯当前颜色（69.1.0+）
nut108 watch [--interval-ms 500]             # 长驻监视拔插与自动重连
nut108 raw "08 00 03 00 00 00"               # 发任意帧，不做校验

# 读写设备
nut108 keymap dump --out <file> | apply <file> [--layer N] [--dry-run] [--force] | diff <file>
nut108 macro dump [--out <file>] [--raw] | apply <file> [--dry-run] | reset --yes
nut108 light status | set [--effect] [--brightness] [--speed] [--hue] [--sat] [--save]
nut108 light arrow mode | arrow brightness   # 装饰灯（69.0.3+）
nut108 rgb dump [--record 0..3] [--out] [--non-black] | set --row --col --hue --sat [--save] | fill --hue --sat --save
nut108 sleep get | set <minutes>

# 配置方案（本机，不写固件槽位）
nut108 profile list | show <方案> | save "<名字>" | apply <方案> [--dry-run]
nut108 profile rename <方案> "<新名>" | copy <方案> "<新名>" | delete <方案> --yes
nut108 profile export <方案> <文件> | import <文件> | restore <备份> [--dry-run] | backups

# 音频、灯效与刷机
nut108 rhythm [--seconds N] [--device 名称] [--fps 30] [--peak 0.3] [--full]  # compact 上限 30 fps；--full 上限 10 fps，Ctrl-C 交还灯效
nut108 snake [--fps 4] [--hue 100] [--sat 255] [--seconds N] [--seed N]  # 主机侧贪吃蛇；全量模式上限 10 fps
nut108 dfu status | info | backup | flash <镜像> --yes | restore <备份> --yes | reset | keyboot | restore-esc
nut108 dfu catalog                      # 内置固件清单（一键更新 / 一键还原用的那两份）
nut108 dfu install update --yes         # 一键更新（SignalRGB 固件）
nut108 dfu install stock --yes          # 一键还原官方固件
```

`--portable` 是全局参数：方案、锁和备份都写到程序目录，目录不可写时直接报错。备份格式为 `nut108.keymap/1`、`nut108.macros/1`、`nut108.rgb/1`、`nut108.profile/1`。

> [!IMPORTANT]
> 刷机属于高风险操作：WB32 bootloader 是**私有协议**（vendor class + bulk 端点），标准 DFU 栈不适用；需先用 Zadig 绑定 WinUSB。`dfu flash` / `dfu restore` / `dfu install` 必须显式传 `--yes`。**先整片备份，再刷写**；读保护自动解锁未实现（它会触发整片擦除）。

## 仓库结构

| 路径 | 内容 |
|---|---|
| `crates/nut108-core` | 协议常量、强类型索引（147 / 230 / 130 / 109 / 21）、布局校验、键位 / 宏 / RGB codec、错误分类 |
| `crates/nut108-runtime` | actor 单命令写事务、握手与能力协商、hidapi 传输、文件租约、抓包旁路、方案存取与分阶段应用 |
| `crates/nut108-cli` | `nut108` 命令行：诊断、读写、方案、律动、DFU |
| `crates/nut108-dfu` | WB32 私有 DFU（ `nusb` ）、SHA-256 镜像校验、整片备份、页擦写与读回 |
| `crates/nut108-audio` | WASAPI 回环、rubato 重采样、2048 FFT、21 段频谱算法与离线 fixture |
| `crates/nut108-app` | 界面进程：Tauri 2 窗口 + 到后台服务的 IPC 桥（命令代理、事件转发）。**不含设备逻辑**，关窗即退出 |
| `crates/nut108-ipc` | 双进程 IPC：Windows 命名管道 / Linux `$XDG_RUNTIME_DIR` Unix socket 上的带版本 RPC、事件通道与二进制灯色帧 |
| `crates/nut108-daemon` | `nut108d` 守护进程：常驻、无 WebView2，持有设备会话/镜像缓存/托盘与配置（P1a 读路径已落地） |
| `web/` | React 19 + R3F 9 + Tailwind v4 + Radix UI 单页工作台；配色单一来源 `src/lib/theme.ts` |
| `tools/` | 开发期脚本，按用途分四个子目录：`ui/` 前端冒烟与 CDP 截图、`gen/` 派生数据生成、`research/` 抓包取证、`firmware/` 内置固件同步 |
| `fixtures/` | 布局映射、原始帧（JSONL）、音频向量与派生样本 |
| `firmware/` | 内置固件（`update.bin` / `stock.bin` + 清单），由 `tools/firmware/sync-firmware.mjs` 从固件仓库同步，编译期内嵌进 `nut108d` |
| `packaging/` | Linux 打包物料：udev 规则、`postinst` 与 systemd 用户单元 |
| `docs/` | 活文档在根（交接、设计、业务逻辑、界面、字体、刷机、验证手册）；`baseline/` 协议与真机验收、`plans/` 只留决策记录与已清理计划的索引 |

## 文档

完整索引见 [docs/README.md](docs/README.md)。

| 文档 | 用途 |
|---|---|
| [会话交接](docs/HANDOFF.md) | **现状入口**：已验 / 未验、真机事实、门禁命令、坑清单 |
| [设计说明](docs/design.md) · [实施计划](docs/plans/plan.md) | 能力矩阵、协议边界、crate 选型与里程碑 |
| [业务逻辑](docs/business-logic.md) | 写事务、actor、索引映射、方案应用与错误语义 |
| [界面骨架](docs/ui-skeleton.md) | 单页工作台结构与交互约定（§9 为当前形态） |
| [官方驱动基线](docs/baseline/official-web-driver.md) | 官方命令矩阵、灯效表、宏编码与错误文案 |
| [真机实测](docs/baseline/m1b-results.md) | 逐项验证结论与未决项 |
| [索引推导](docs/baseline/layout-derivation.md) · [trace 格式](docs/baseline/trace-format.md) | 147 / 230 / 130 / 109 / 21 的来历与抓包对拍 |
| [DFU 刷机](docs/baseline/m8-dfu.md) · [固件更新](docs/firmware-update.md) · [验证手册](docs/verification-runbook.md) | 私有协议、一键更新 / 还原、备份 / 刷写 / 回滚与真机验收流程 |
| [CI 加固说明](docs/ci-hardening.md) | 工作流权限 / 并发 / 超时 / SHA 固定，以及 audit、CodeQL、Dependabot 三条旁路 |
| [Linux 复验记录](docs/baseline/linux-verification.md) · [S0 探针结果](docs/baseline/linux-s0-results.md) | S0–S6 逐条真机证据（udev / `XDG_RUNTIME_DIR` / `parec`）与 hidraw 33 字节写前提验证 |
| [已清理的计划索引](docs/plans/README.md) | 双进程、Linux 移植、UI 重构、视觉改造、性能、CI 发布：主题、结论落点与 git 取回方式 |

计划执行完即清理，`docs/plans/` 只留决策记录 `plan.md`；**发布内容不进仓库**，只写在 GitHub Release。

## 开发

前置：Rust 1.94+（MSRV，Windows 推荐 MSVC 链接器）、Node.js 26+、pnpm 12.30+。`Cargo.lock` 与 `pnpm-lock.yaml` 均已提交。

```bash
# 门禁
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p nut108-app --features tauri          # bridge / daemon / forward 只在 tauri feature 下编译
cargo clippy -p nut108-app --features tauri --all-targets
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build
```

开发 GUI 时 debug 构建加载 `http://localhost:1420`（dev server），但编译期需要 `web/dist` 存在：

```bash
cd web && pnpm build && pnpm dev &
cargo build -p nut108-daemon                    # 界面会自己拉起同目录的 nut108d.exe
cargo run -p nut108-app --features tauri
```

界面进程不连设备：它只连 `\\.\pipe\nut108-<session>-<user>`。守护进程没在跑时，
界面会在同目录找 `nut108d.exe` 并拉起（`NUT108D` 环境变量可指向别处）。

打可双击的 release 包**必须带 `custom-protocol`**，否则仍会去连 dev server：

```bash
cd web && pnpm build
cargo build --release -p nut108-daemon          # 必须先有它，见下
cargo build --release -p nut108-app --features tauri,custom-protocol
# 验证：CDP 里 location.href === "http://tauri.localhost/"
```

`tauri.conf.json` 的 `beforeBuildCommand` 现在是 `cargo build --release -p nut108-daemon`：
它**只**构建守护进程，不碰前端。前端仍要自己先 `pnpm --dir web build`，否则嵌进 exe 的
仍是上一次的 `web/dist`——体积和界面都按旧产物算。

**为什么必须先构建守护进程**：`bundle.externalBin` 在 **build script 阶段**就把
`nut108d.exe` 复制进 `target/<profile>/`（`tauri-build` 的 `copy_binaries`），所以文件
必须在 `cargo build` 开始前就存在。`crates/nut108-app/build.rs` 负责从
`target/<profile>/nut108d.exe` 摆到 `binaries/nut108d-<triple>.exe`；两者都没有时会直接
报错并提示先跑 `cargo build -p nut108-daemon`。`binaries/` 是生成物，已 gitignore——
**不要**提交它，一份陈旧的守护进程会让打出来的包静默带旧版本。

tag 推送（`v*`）会触发 CI 三段门禁并自动产出 MSI + 便携 zip + `SHA256SUMS.txt` 预发行版。**版本更新内容只写在 GitHub Release 正文里**（由 CI 从 tag 与源码版本生成），仓库不再存 `release-notes` 文档，历史版本看各 Release 页面。

从旧版升级时，指向 `nut108-app.exe` 的开机自启项会在首次启动发布版守护进程时自动改写为 `nut108d.exe`（`autostart::migrate`，幂等）。

## 相关仓库

| 仓库 | 内容 |
|---|---|
| [nut108-via](https://github.com/lie-jiu/nut108-via) | VIA 键盘定义：109 键 row/col + 坐标 + 灯效菜单 + 21 个自定义键码 |
| [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) | QMK 固件补丁 `0x21`–`0x2F` 与预编译固件（含原厂回滚包）；音乐律动、装饰灯、读色与状态依赖它 |

## 致谢

- [the-via/app](https://github.com/the-via/app) @ `75a7275` — GUI 外观与 3D 键盘几何 / 材质 / GLB 资产来源，许可与获取方式见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
- [QMK Firmware](https://github.com/qmk/qmk_firmware)、[bhctsntrk/nut65-signalrgb](https://github.com/bhctsntrk/nut65-signalrgb) — 固件基线与流式灯效补丁结构
- [SRGBmods/qmk-plugins](https://github.com/SRGBmods/qmk-plugins)、[Polyhaze/qmk2srgb](https://github.com/Polyhaze/qmk2srgb) — SignalRGB 协议参考
- [WestberryTech/wb32-dfu-updater](https://github.com/WestberryTech/wb32-dfu-updater) — DFU 私有命令层移植来源（Apache-2.0）

## 许可

本仓库主机代码采用 **GPL-3.0-or-later**，Copyright © 2026 lie-jiu。[nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) 固件衍生自 QMK，为 GPL-2.0，作为独立作品分发；若未来与主机代码捆绑发布，需单独审查组合分发许可。第三方资产清单见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
