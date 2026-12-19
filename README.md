<div align="center">
  <img src="crates/nut108-app/icons/icon.png" alt="NUT108 Driver" width="128" height="128" />

  <h1>NUT108 Driver</h1>

  <p><strong>WEIKAV / LEKU NUT108 三模机械键盘的原生主机驱动</strong></p>
  <p>改键 · 宏 · 灯效 · 逐键上色 · 音乐律动 · 配置方案 · 整机备份与刷机</p>

  <p>
    <a href="https://github.com/lie-jiu/nut108-driver/actions/workflows/ci.yml"><img src="https://github.com/lie-jiu/nut108-driver/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/lie-jiu/nut108-driver/releases"><img src="https://img.shields.io/github/v/release/lie-jiu/nut108-driver?include_prereleases&amp;display_name=tag" alt="最新版本" /></a>
    <a href="https://github.com/lie-jiu/nut108-driver/releases"><img src="https://img.shields.io/github/downloads/lie-jiu/nut108-driver/total" alt="下载量" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20%C2%B7%20Linux-0078D4" alt="Windows 10 / 11 与 Linux" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="许可证" /></a>
  </p>

  <p>
    <a href="#为什么需要它">为什么</a> · <a href="#与替代方案对比">对比</a> · <a href="#功能">功能</a> · <a href="#下载与安装">下载</a> · <a href="#快速开始">快速开始</a> · <a href="#固件版本要求">固件</a> · <a href="#命令行">命令行</a> · <a href="#已知限制与常见问题">限制 / FAQ</a> · <a href="#开发">开发</a>
  </p>
</div>

<p align="center">
  <img src="docs/images/hero.jpg" alt="NUT108 键盘工作台：3D 键盘、灯效参数底栏与右上角的实时灯效回读（31 fps）" />
  <br>
  <sub>灯效上下文：3D 键盘实例、底栏参数与右上角的固件回读实时灯效（31 fps）</sub>
</p>

> [!NOTE]
> **验证范围**：GUI 与 CLI 已在 **Windows + USB 有线**完整验证；2.4G 支持连接与灯色回读（约 1 Hz）；**蓝牙模式没有 raw HID 通道，驱动无法连接**。逐项验证状态、未验项与坑清单见[会话交接](docs/HANDOFF.md)。

## 为什么需要它

NUT108 本身就是 QMK + VIA。基础配置可以用 VIA 网页完成，但**逐键上色走 `rgb_record` EEPROM 写入**，做动画既慢又会磨损 flash；音乐律动、读当前灯色、整机备份这类能力官方驱动完全没有。

本项目是主机侧的一体化驱动：**基础配置不再依赖 VIA 网页，同时保持 VIA 协议兼容**。Rust 独占 HID、协议和设备状态机，Tauri + React 提供 3D 键盘常驻的单页工作台；写设备前统一弹窗、自动备份、单事务分阶段读回。

- **不依赖浏览器。** 改键、宏、灯效、上色、方案都在本机桌面程序里完成，离线可用。
- **写设备有底。** 每个写动作先弹窗确认，方案应用前自动备份，失败停在当前阶段并给出读回结果。
- **一个程序管到底。** 系统音频律动、实时灯色预览、整机备份、内置固件的一键更新 / 一键还原都在同一处。
- **日常不用再找 bin、找工具。** 最新 SignalRGB 固件与原厂固件随程序发布，刷机页直接选。

## 与替代方案对比

| 能力 | NUT108 Driver | VIA 网页 + 官方 WebHID 驱动 |
|---|---|---|
| 日常配置 | 原生桌面应用，离线可用 | 需浏览器与在线页面 |
| 逐键上色 | RAM 上色层（RGB 记录 0），固件渲染直接读取 | `rgb_record` 写 EEPROM，做动画慢且磨损 flash |
| 音乐律动 | 系统回环 → 2048 FFT → 21 段频谱，compact 30 fps | 无 |
| 实时灯色预览 | `0x2D` 回读 130 颗逻辑灯，USB 实测 30 fps | 无 |
| 备份与还原 | 本机方案（最多 10 个，应用前自动备份）+ 整片备份、校验、刷写与恢复 | 无 |
| 固件更新 | 内置最新 SignalRGB 与原厂固件，一键更新 / 一键还原 | 需自行寻找固件与刷机工具 |

VIA 协议保持兼容：日常配置不再需要打开网页，高级设置仍可用 VIA 网页完成。逐项能力对应的固件要求见[固件版本要求](#固件版本要求)。

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>5 层 · 109 键</h3>键位矩阵读写与层比对<br><sub>宏 16 条 / 1380 B</sub></td>
    <td align="center" width="25%"><h3>130 灯 · 30 fps</h3>逻辑灯实时颜色回读<br><sub>USB 实测</sub></td>
    <td align="center" width="25%"><h3>21 段</h3>2048 FFT 频谱分析<br><sub>compact 30 fps / full 10 fps</sub></td>
    <td align="center" width="25%"><h3>10 个</h3>本机配置方案<br><sub>导入导出 · 自动备份</sub></td>
  </tr>
</table>

## 功能

<table>
  <tr>
    <td width="50%" valign="top"><b>改键与宏</b><br>109 键矩阵 × 5 层读写、层间比对；宏 16 条 / 1380 B，支持导出、导入、重置与 <code>--dry-run</code> 预演。</td>
    <td width="50%" valign="top"><b>灯效与逐键上色</b><br>效果 / 亮度 / 速度 / 颜色读写回显；147 格 RGB 记录 0 逐键上色，固件渲染实际读取这一层。</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><b>音乐律动</b><br>系统音频回环 → 重采样 → 2048 FFT → 21 段频谱；compact 模式 30 fps、full 模式 10 fps，可暂停、停止并交还灯效。</td>
    <td width="50%" valign="top"><b>贪吃蛇灯效</b><br>主机侧 AI 在 109 键图上自动玩，全量 130 灯推流，默认 4 fps（上限 10）；启动时暂停上色层，停止后自动恢复。</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><b>实时灯效预览</b><br><code>0x2D</code> 回读 130 颗逻辑灯（USB 实测 30 fps），驱动键下光晕与前灯条；WebGL 不可用时自动回退 2D。</td>
    <td width="50%" valign="top"><b>连接状态与电量</b><br><code>0x2E</code> 读取连接方式与电量；顶栏徽章显示 <code>USB 有线</code> 或 <code>2.4G · 电量</code>（USB 不显示电量）。</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><b>配置方案</b><br>方案存本机，应用时按 键位 → 宏 → 灯效 → RGB → 休眠 单事务写入、逐阶段读回；应用前自动备份，最多 10 个。</td>
    <td width="50%" valign="top"><b>整机备份与刷机</b><br>WB32 私有 DFU：整片备份、SHA-256 校验、逐页读回；内置固件支持一键更新与一键还原官方固件。</td>
  </tr>
</table>

### 完整能力表

| 能力 | 说明 | 固件要求 |
|---|---|---|
| 5 层改键 | 109 键矩阵读写、层比对、宏 16 条 / 1380 B | 原厂即可 |
| 灯效 | 效果 / 亮度 / 速度 / 颜色，支持读取回显 | 原厂即可 |
| 逐键上色 | 147 格 RGB 记录 0（固件渲染实际读取的记录） | 原厂即可 |
| 休眠与配置方案 | 方案存本机，应用时单事务写入、逐阶段读回 | 原厂即可 |
| 音乐律动 | 系统回环 → 2048 FFT → 21 段频谱，compact 30 fps / full 10 fps | 69.0.2+ |
| 贪吃蛇灯效 | 主机侧 AI 在 109 键图上自动玩；全量 130 灯推流，默认 4 fps（上限 10）；启动时暂停上色层，停止后自动恢复 | SignalRGB 固件 |
| 方向键装饰灯 | 「⊐」导光条切档 / 加亮度（外部芯片无读回，不能选第 N 档） | 69.0.3+ |
| 实时灯色预览 | `0x2D` 回读 130 颗逻辑灯（USB 实测 30 fps）+ 键下光晕 / 前灯条 | 69.1.0+ |
| 连接状态与电量 | `0x2E`；USB 不显示电量（无线模块不在线），蓝牙不可连 | 69.1.0+ |
| 整机备份与刷机 | WB32 私有 DFU：**一键更新 / 一键还原官方固件**（内置固件）、整片备份、SHA-256 校验、逐页读回、自定义刷写与恢复 | 需 Zadig 绑定 WinUSB |

配置方案是**主机侧数据**，不是固件槽位：最多存 10 个，可导入官方 `keycode-profile.json`（按「仅键位」降级处理）。方案应用前自动备份，失败停在当前阶段、不自动回滚。

## 下载与安装

**快速下载**（始终指向最新正式版；资产文件名不带版本号）：

<p>
  <a href="https://github.com/lie-jiu/nut108-driver/releases/latest/download/NUT108-Driver_x64_en-US.msi"><img src="https://img.shields.io/badge/MSI-x64-2d7d9a?logo=windows" alt="下载 Windows 安装版（MSI，x64）"></a>
  <a href="https://github.com/lie-jiu/nut108-driver/releases/latest/download/NUT108-Driver_x64-portable.zip"><img src="https://img.shields.io/badge/Portable-x64-67b7d1?logo=windows" alt="下载 Windows 便携版（zip，x64）"></a>
  <a href="https://github.com/lie-jiu/nut108-driver/releases/latest/download/NUT108-Driver_amd64.deb"><img src="https://img.shields.io/badge/DebPackage-x64-FF9966?logo=debian" alt="下载 Debian/Ubuntu 安装包（x64）"></a>
  <a href="https://github.com/lie-jiu/nut108-driver/releases/latest/download/NUT108-Driver_x86_64.rpm"><img src="https://img.shields.io/badge/RpmPackage-x64-F1B42F?logo=redhat" alt="下载 Fedora 安装包（x64）"></a>
  <a href="https://github.com/lie-jiu/nut108-driver/releases/latest/download/NUT108-Driver_amd64.AppImage"><img src="https://img.shields.io/badge/AppImage-x64-f84e29?logo=linux" alt="下载 AppImage（x64）"></a>
  <a href="https://github.com/lie-jiu/nut108-driver/releases/latest/download/SHA256SUMS.txt"><img src="https://img.shields.io/badge/SHA256-verify-555555" alt="下载 SHA256 校验清单"></a>
</p>

> [!IMPORTANT]
> 只从本仓库的 [GitHub Releases](https://github.com/lie-jiu/nut108-driver/releases/latest) 获取发布包；第三方下载站或转载页的文件不保证与官方一致。每个版本附 `SHA256SUMS.txt`，下载后在同目录运行 `sha256sum -c SHA256SUMS.txt` 校验（Windows 可在 Git Bash / WSL 里运行，或对单个文件用 `certutil -hashfile <文件> SHA256` 对照）。

| 方式 | 文件 | 说明 |
|---|---|---|
| **安装版**（推荐） | `NUT108-Driver_x64_en-US.msi` | 覆盖安装即升级；界面与守护进程一起安装 |
| **便携版**（只发布 zip） | `NUT108-Driver_x64-portable.zip` | 解压到任意目录即用，配置写在程序目录；包内是**两个** exe（`nut108-app.exe` 界面 + `nut108d.exe` 常驻服务），**必须放在同一目录**——界面找不到 `nut108d.exe` 会直接报「找不到后台服务程序」 |
| 校验文件 | `SHA256SUMS.txt` | 覆盖 Windows 与 Linux 发布资产 |
| Linux（0.4.0 起） | `NUT108-Driver_amd64.deb` / `NUT108-Driver_x86_64.rpm` / `NUT108-Driver_amd64.AppImage` | 由 CI 的 `release-linux` 产出；下面「Linux」一节有源码构建与 udev 说明 |

**资产名不带版本号**：上面的 `releases/latest/download/<文件名>` 会一直指向最新正式版；预发行版从对应 tag 的 Release 下载（正文里也有该 tag 的快速下载链接）。`nut108-app.exe` / `nut108d.exe` 不再单独作为发布资产，只放在便携版 zip 里（或使用 MSI 安装版）。

GUI 依赖 WebView2 Runtime：Windows 11 已内置，Windows 10 可能需要单独安装。当前发布包未做 Windows 代码签名，首次运行 SmartScreen 可能提示；请先核对 `SHA256SUMS.txt`。CLI 不随 MSI 提供，从源码构建：`cargo build --release -p nut108-cli`。

### Linux

从源码构建：

```bash
cargo build --release -p nut108-daemon -p nut108-app --features tauri,custom-protocol
# 二进制在 target/release/：nut108-app 与 nut108d 必须放在同一目录
```

装 `.deb` / `.rpm` 时 udev 规则随包安装、`postinst` 会自动 `udevadm control --reload && udevadm trigger`，**不需要手工配权限**。

源码运行或 AppImage（写不了 `/usr/lib`）需要自己装一次规则：

```bash
sudo install -m 644 packaging/linux/70-nut108.rules /usr/lib/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
```

规则用 `TAG+="uaccess"`（绑定当前活动桌面会话），**不要在 ssh 里验证**——uaccess 只对 seat 上的登录会话生效。想让常驻进程跟着桌面会话上下线，可以改用 systemd 用户单元：`install -Dm644 packaging/linux/nut108d.service ~/.config/systemd/user/`，然后 `systemctl --user enable --now nut108d`（与界面里的「开机自启」二选一）。

**托盘**：`nut108d` 用 StatusNotifierItem（KDE / freedesktop 规范）注册图标，KDE、Xfce、Cinnamon、MATE 等原生支持；**GNOME 需要装 AppIndicator 扩展**才显示。左键开窗口，右键菜单里的「退出」会停律动、发 `0x26` 交还灯效后再释放设备。托盘不显示（无桌面会话、扩展没装）时守护进程照常工作，退出用 `nut108d --stop` 或 `systemctl --user stop nut108d`。

### 内置固件从哪来

`firmware/update.bin`（SignalRGB 自定义固件）与 `firmware/stock.bin`（原厂固件）是 [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) 的同步副本，由 `tools/firmware/sync-firmware.mjs` 拉取并校验后提交，编译期 `include_bytes!` 嵌进 `nut108d`——界面上的「一键更新 / 一键还原」在无网络的机器上也能用。来源、SHA-256 与手工覆盖方式见 [firmware/README.md](firmware/README.md) 与 [固件更新](docs/firmware-update.md)。

## 快速开始

### 1. 连接键盘

1. **USB 有线接键盘**；2.4G 也可以，但回读只有约 1 Hz。
2. **先备份键位**：`nut108 keymap dump --out keymap-backup.json`。
3. **关闭 VIA / SignalRGB 网页**：WebHID 占用无法自动检测，两边同写会互相覆盖。CLI 写命令执行前会向 stderr 提示，GUI 每个写动作弹窗确认，取消则零写命令。
4. 启动程序；顶栏连接徽章显示 `USB 有线` 或 `2.4G · <电量>%` 即连通。

> [!WARNING]
> **关窗只退出界面进程**：设备会话、音乐律动与配置都在 `nut108d.exe`（Linux 为 `nut108d`）里继续，托盘也归它。要彻底释放设备（做 DFU、跑 CLI）必须从托盘菜单点「退出」；Linux 上没有托盘图标时用 `nut108d --stop`。GUI 和 CLI 不能同时操作设备，做 DFU 前先退出守护进程。

### 2. 使用界面

GUI 是单页工作台：**顶栏**（连接状态 / 3D·2D / 宏浮层 / 设置抽屉）+ **3D 键盘常驻** + **底部配置坞**。底栏用折叠式选择器切换 3 个模式（`灯效 / 律动 / 贪吃蛇`，快捷键 <kbd>Ctrl/⌘</kbd>+<kbd>1…3</kbd>）；选中键后从舞台右侧的综合检查器改键与上色，宏是顶栏浮层，方案、设备与刷机放在设置抽屉的对应分区（刷机在「刷机」分区，内嵌 `DfuPage`）。WebGL 不可用或上下文丢失会自动回退 2D。未连接时也能用打包布局预览。

### 3. CLI 示例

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

**不需要自己去仓库下 bin**：界面「设备 → 刷机（DFU）」的**一键更新**把内置的最新固件写进去，**一键还原官方固件**刷回原厂。两份固件随程序发布，离线可用；来源与同步方式见 [固件更新](docs/firmware-update.md)。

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

## 已知限制与常见问题

### 已知限制

- **连接方式**：蓝牙模式没有 raw HID 通道，驱动无法连接；2.4G 可连接，灯色回读约 1 Hz；USB 有线功能最完整。
- **WebHID 占用无法检测**：VIA / SignalRGB 网页与驱动同时操作会互相覆盖，写前请关闭网页。
- **方案只在本机**：配置方案不写固件槽位，最多 10 个；应用失败停在当前阶段、不会自动回滚（应用前会自动备份，可手动 `restore`）。
- **老固件能力置灰**：低于 69.0.2 / 69.0.3 / 69.1.0 / 69.2.0 的固件对应功能不可用，GUI 会提示升级。
- **DFU**：需先用 Zadig 绑定 WinUSB；读保护自动解锁未实现；发布包目前未做代码签名。
- **渲染降级**：WebGL 不可用或上下文丢失时自动回退 2D。

### 不做的事

- **不做纯浏览器版驱动**：系统回环需要每次手选共享屏幕，体验倒退；也不引入 Electron。
- **不提供账号与云同步**：配置、方案与设置只存在本机。
- **不自动回滚失败的写入**：失败停在当前阶段并保留自动备份，由用户决定是否恢复。
- **不复刻 VIA 全部高级功能**：保持 VIA 协议兼容，未覆盖的高级设置仍可用 VIA 网页完成。

### 常见问题

<details>
<summary><b>关了窗口，灯效为什么还在跑？怎么彻底退出？</b></summary>

关窗只退出界面进程；设备会话、律动与配置由 `nut108d` 守护进程持有。要彻底停止并从托盘菜单点「退出」（会先停止律动、发送 `0x26` 交还灯效，再释放设备）；Linux 没有托盘时用 `nut108d --stop` 或 `systemctl --user stop nut108d`。
</details>

<details>
<summary><b>为什么写设备前总要确认、还要我关掉 VIA？</b></summary>

Windows 上无法检测 raw HID 是否被浏览器 WebHID 占用，两边同时写会互相覆盖。GUI 每个写动作都会弹窗确认（取消则零写命令），CLI 写命令会在执行前向 stderr 提示。先关闭 VIA / SignalRGB 网页再写入。
</details>

<details>
<summary><b>蓝牙能连吗？2.4G 呢？</b></summary>

蓝牙模式没有 raw HID 通道，驱动无法连接。2.4G 可以连接并读写，但灯色回读约 1 Hz；完整功能（高频回读、实时预览）请用 USB 有线。
</details>

<details>
<summary><b>需要自己下载固件 bin 吗？</b></summary>

不需要。程序内置最新的 SignalRGB 固件与官方原厂固件，界面「设备 → 刷机」里一键更新 / 一键还原；CLI 可用 `nut108 dfu catalog` 查看内置清单。刷机前仍请先整片备份并备份键位。
</details>

<details>
<summary><b>为什么 SmartScreen 或杀毒软件可能提示？</b></summary>

发布包目前没有 Windows 代码签名，新的未签名 exe 没有信誉记录。请从本仓库 Releases 下载并用 `SHA256SUMS.txt` 校验；也可以从源码自行构建。安全漏洞请按 [SECURITY.md](SECURITY.md) 私下报告。
</details>

<details>
<summary><b>程序会联网或收集数据吗？</b></summary>

不会收集遥测，也没有账号或崩溃上报。唯一的外网请求是检查固件最新正式版（向 GitHub API 读取 `nut108-signalrgb` 的发布列表，结果缓存 30 分钟，失败只影响升级提示）；其余链接只在你主动点击时打开。详见[隐私](#隐私)。
</details>

<details>
<summary><b>Linux 上托盘图标不显示怎么办？</b></summary>

GNOME 需要安装 AppIndicator 扩展才会显示 StatusNotifierItem。托盘不可用时守护进程照常工作，可用 `nut108d --stop` 或 `systemctl --user stop nut108d` 退出；udev 规则生效需要在本地桌面会话里验证，不要用 ssh。
</details>

## 路线图

已发布的变化见 [GitHub Releases](https://github.com/lie-jiu/nut108-driver/releases)，详细状态与未验项见[会话交接](docs/HANDOFF.md)。

- [ ] 收口未验项：律动 30 分钟长跑、音频设备热插拔、登录自启矩阵、老固件真机回退
- [ ] DFU 读保护（`0x1A`）现场复现与处理
- [ ] 2.4G 高刷新回读与蓝牙可行性（当前无 raw HID 通道）
- [ ] 干净 Windows 安装 / 卸载验收与代码签名

## 仓库结构

| 路径 | 内容 |
|---|---|
| `crates/nut108-core` | 协议常量、强类型索引（147 / 230 / 130 / 109 / 21）、布局校验、键位 / 宏 / RGB codec、错误分类 |
| `crates/nut108-runtime` | actor 单命令写事务、握手与能力协商、hidapi 传输、文件租约、抓包旁路、方案存取与分阶段应用 |
| `crates/nut108-cli` | `nut108` 命令行：诊断、读写、方案、律动、DFU |
| `crates/nut108-dfu` | WB32 私有 DFU（`nusb`）、SHA-256 镜像校验、整片备份、页擦写与读回 |
| `crates/nut108-audio` | WASAPI 回环、rubato 重采样、2048 FFT、21 段频谱算法与离线 fixture |
| `crates/nut108-app` | 界面进程：Tauri 2 窗口 + 到后台服务的 IPC 桥（命令代理、事件转发）。**不含设备逻辑**，关窗即退出 |
| `crates/nut108-ipc` | 双进程 IPC：Windows 命名管道 / Linux `$XDG_RUNTIME_DIR` Unix socket 上的带版本 RPC、事件通道与二进制灯色帧 |
| `crates/nut108-daemon` | `nut108d` 守护进程：常驻、无 WebView2，持有设备会话/镜像缓存/托盘与配置（P1a 读路径已落地） |
| `web/` | React 19 + R3F 9 + Tailwind v4 + Radix UI 单页工作台；配色单一来源 `src/lib/theme.ts` |
| `tools/` | 开发期脚本，按用途分四个子目录：`ui/` 前端冒烟与 CDP 截图、`gen/` 派生数据生成、`research/` 抓包取证、`firmware/` 内置固件同步 |
| `fixtures/` | 布局映射、原始帧（JSONL）、音频向量与派生样本 |
| `firmware/` | 内置固件（`update.bin` / `stock.bin` + 清单），由 `tools/firmware/sync-firmware.mjs` 从固件仓库同步，编译期内嵌进 `nut108d` |
| `packaging/` | Linux 打包物料：udev 规则、`postinst` 与 systemd 用户单元 |
| `docs/` | 活文档在根（交接、设计、业务逻辑、界面、字体、刷机、开发、验证手册）；`baseline/` 协议与真机验收、`plans/` 只留决策记录与已清理计划的索引、`images/` README 截图 |

## 文档

完整索引见 [docs/README.md](docs/README.md)。

| 文档 | 用途 |
|---|---|
| [会话交接](docs/HANDOFF.md) | **现状入口**：已验 / 未验、真机事实、门禁命令、坑清单 |
| [设计说明](docs/design.md) · [实施计划](docs/plans/plan.md) | 能力矩阵、协议边界、crate 选型与里程碑 |
| [业务逻辑](docs/business-logic.md) | 写事务、actor、索引映射、方案应用与错误语义 |
| [界面骨架](docs/ui-skeleton.md) | 单页工作台结构与交互约定（§11 为当前形态） |
| [开发指南](docs/development.md) | 门禁、GUI 开发、发布构建与 CI 细节 |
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

开发 GUI、发布构建（`beforeBuildCommand`、`custom-protocol`、`binaries/` 摆放）与 CI 发布流程见 [开发指南](docs/development.md)。参与前请读 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 反馈与贡献

- 问题与建议：[GitHub Issues](https://github.com/lie-jiu/nut108-driver/issues)
- 安全漏洞：按 [SECURITY.md](SECURITY.md) 私下报告，不要公开提 Issue
- 提交代码：见 [CONTRIBUTING.md](CONTRIBUTING.md)

## 隐私

没有遥测、账号、广告或崩溃上报；配置、方案、设置与备份都留在本机。音频采集只在本机做系统回环频谱分析，不录音、不上传。唯一的外网请求是向 GitHub API 查询 `nut108-signalrgb` 的最新正式版固件版本（结果缓存 30 分钟，失败仅不提示升级）；其余外链仅在你主动点击时打开。

## 相关仓库

| 仓库 | 内容 |
|---|---|
| [nut108-via](https://github.com/lie-jiu/nut108-via) | VIA 键盘定义：109 键 row/col + 坐标 + 灯效菜单 + 21 个自定义键码 |
| [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) | QMK 固件补丁 `0x21`–`0x2F` 与预编译固件（含原厂回滚包）；音乐律动、装饰灯、读色与状态依赖它 |

## 致谢

| 项目 | 用途 |
|---|---|
| [the-via/app](https://github.com/the-via/app) @ `75a7275` | GUI 外观与 3D 键盘几何 / 材质 / GLB 资产来源，许可与获取方式见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) |
| [QMK Firmware](https://github.com/qmk/qmk_firmware)、[bhctsntrk/nut65-signalrgb](https://github.com/bhctsntrk/nut65-signalrgb) | 固件基线与流式灯效补丁结构 |
| [SRGBmods/qmk-plugins](https://github.com/SRGBmods/qmk-plugins)、[Polyhaze/qmk2srgb](https://github.com/Polyhaze/qmk2srgb) | SignalRGB 协议参考 |
| [WestberryTech/wb32-dfu-updater](https://github.com/WestberryTech/wb32-dfu-updater) | DFU 私有命令层移植来源（Apache-2.0） |

## 许可

本仓库主机代码采用 **GPL-3.0-or-later**，Copyright © 2026 lie-jiu。[nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) 固件衍生自 QMK，为 GPL-2.0，作为独立作品分发；若未来与主机代码捆绑发布，需单独审查组合分发许可。第三方资产清单见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
