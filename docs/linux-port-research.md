# Linux 适配调研

> 调研对象：nut108-driver v0.3.3（commit 见仓库当前 HEAD）
> 结论日期：2026-12-08
> 结论性质：**静态代码审计 + 生态方案比选**。本机无 Rust 工具链与键盘硬件，
> 所有"实测"结论需在真机上复验，复验清单见 §6。

---

## 0. 一句话结论

**可行，且比多数 Windows-only 的 HID 工具更划算。** 项目已经有三条关键分层意外地"天生跨平台"：

1. `nut108-core` 纯协议/类型，零 I/O；
2. `nut108-runtime` 的 HID 抽象只有 `open / write / read` 三个方法，`hidapi` 本身跨三平台；
3. 文件租约、IPC、数据目录**已经写好 `cfg(unix)` 分支**（当初是为了让 CI 能跑测试）。

真正的工作量集中在四处：**音频采集（WASAPI 独占）**、**托盘（tao/tray-icon 独占）**、
**打包链路里的 `.exe` 硬编码**、**设备权限（udev 规则）**。

估算：**核心功能（改键/灯效/上色/方案/实时预览/DFU）约 6–8 人天**；
补齐**律动 + 托盘 + 打包分发 + CI** 再 **6–8 人天**。
不含真机验证被阻塞的时间。

---

## 1. 现状盘点

### 1.1 分层与平台耦合分布

```
┌───────────────────────────────────────────────────────────┐
│ nut108-app   界面（Tauri + React）   ← 打包层耦合 Windows   │
├───────────────────────────────────────────────────────────┤
│ nut108-ipc   命名管道 RPC            ← 已有 Unix socket 分支│
├───────────────────────────────────────────────────────────┤
│ nut108-daemon 常驻                   ← 托盘/自启/信号 重度耦合│
│   ├─ nut108-runtime  HID + actor     ← hidapi，跨平台       │
│   ├─ nut108-audio    WASAPI 回环      ← 100% Windows 独占    │
│   └─ nut108-dfu      nusb 刷机        ← 跨平台，只差 udev    │
└───────────────────────────────────────────────────────────┘
```

全仓 `cfg(windows)` / `cfg(unix)` 共 **46 处**，但多数集中在 5 个文件里；
协议层（`nut108-core`）与状态机（`actor` / `session` / `apply`）**一行平台代码都没有**。
这是本仓库能低成本移植的根本原因。

### 1.2 平台耦合点全清单

| # | 位置 | 现状 | 适配难度 |
|---|---|---|---|
| 1 | `crates/nut108-runtime/src/hid.rs:58` | hidapi 写 33 字节（`0x00` + 32 负载） | **零改动**（见 §2.1） |
| 2 | `crates/nut108-runtime/src/devices.rs:42` | 按 `usage_page == 0xFF60` 过滤 | 零改动，但**权限不足会静默过滤掉**（见 §2.2） |
| 3 | `crates/nut108-runtime/src/lease.rs` | `std::fs::File::try_lock` | **零改动**（Rust 1.89+ std 自带跨平台锁） |
| 4 | `crates/nut108-runtime/src/connect.rs:55` | `data_dir()` 已实现 `$XDG_DATA_HOME/nut108` | **零改动** |
| 5 | `crates/nut108-ipc/src/transport.rs:50` | Windows 管道 / Unix socket 双分支 | 路径要改（§2.4） |
| 6 | `crates/nut108-ipc/src/server.rs:98` | Unix 分支已实现"探活 → 删残留 → bind" | 零改动 |
| 7 | `crates/nut108-dfu/src/transport.rs:88` | `nusb` 打开 `342D:DFA0` | 零代码改动，只差 **udev 规则** |
| 8 | `crates/nut108-audio/src/wasapi.rs` | 整模块 `#[cfg(windows)]` | **最大工作量**（§2.5） |
| 9 | `crates/nut108-daemon/src/tray.rs` | tao 消息循环 + tray-icon | **必须换实现**（§2.6） |
| 10 | `crates/nut108-daemon/src/autostart.rs` | HKCU `Run` 项 | 换成 XDG `.desktop`（§2.7） |
| 11 | `crates/nut108-daemon/src/main.rs:205` | `park_forever()`，无信号处理 | **会导致灯效卡住**（§2.8） |
| 12 | `crates/nut108-app/build.rs:48` | 硬编码 `nut108d.exe` ×4 | 阻断 Linux 构建（§2.9） |
| 13 | `crates/nut108-app/src/daemon.rs:26` | `const DAEMON_EXE = "nut108d.exe"` | 小改 |
| 14 | `crates/nut108-app/tauri.conf.json:31` | `targets: ["msi","nsis"]` | 加 `deb`/`rpm`/`appimage` |
| 15 | `crates/nut108-app/Cargo.toml` | `tauri-plugin-dialog` 关了默认 feature | **必须开 `xdg-portal`**，否则运行期没对话框后端 |
| 16 | `web/src/features/settings/SettingsDrawer.tsx:256,329` | 文案写死 "Windows 登录" / `HKCU\...\Run` | 文案按平台切 |
| 17 | `.github/workflows/ci.yml` | `runs-on: windows-latest` | 加 Linux job |

---

## 2. 逐模块分析

### 2.1 HID 传输：预期零改动（最高风险点，必须实测）

`hid.rs` 送的是 **33 字节 = `0x00` + 32 字节负载**，首字节当 report id。

- **Windows**：HID 栈把缓冲区首字节当 report id —— 这是当初加前缀的原因（注释里有实测记录）。
- **Linux hidraw**：`hid_hw_raw_request(dev, buf[0], buf, count, ...)` 同样把 `buf[0]` 当报告号，
  `count` 含这个字节。所以 `33 = 1 (report 0) + 32` 是正确形态。
- **读**：hidraw 对**无编号报告**返回 32 字节（不带前缀），对**有编号报告**返回 33 字节。
  `hid.rs` 的 `read()` 已经两种情况都处理了（`read == REPORT_SIZE + 1` 才剥首字节）。

> **判断**：协议层不需要改。但这是整个适配的**单点否决项** —— 若 WB32 固件的 output report
> 被内核判定为 32 字节而拒绝 33 字节写，`write()` 会返回 `EINVAL`。
> **§6 验证清单第 1 条**必须先跑通，再动手写其他代码。

顺带一个可以顺手做的改进：`hidapi` 2.6 的默认 feature 是 `linux-static-hidraw`（静态编 C 源码），
**不需要 `libudev-dev`**。若切换成 `linux-native` 才需要。当前依赖写法不用动。

### 2.2 设备枚举与权限：需要 udev 规则 + 错误文案

`enumerate_nut108()` 按 `VID/PID/usage_page` 三重过滤。Linux 下有两个坑：

1. **权限**：`/dev/hidraw*` 默认 `root:root 0600`。没有 udev 规则时无法打开。
2. **更糟的是失败方式**：usage page 需要解析 HID 报告描述符，解析不到时 hidapi 返回 `0`，
   于是这条设备被**过滤掉**，最终报"未找到 NUT108"而不是"没有权限"。用户会去怀疑没插好。

必须提供的 udev 规则（`/usr/lib/udev/rules.d/70-nut108.rules`）：

```udev
# 应用模式（键盘正常工作时）：raw HID 接口
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="342d", ATTRS{idProduct}=="e554", TAG+="uaccess", MODE="0660"
# DFU 模式（bootloader）
SUBSYSTEM=="usb", ATTRS{idVendor}=="342d", ATTRS{idProduct}=="dfa0", TAG+="uaccess", MODE="0660"
```

> **好消息（2026-12-08 核实）**：`342D:DFA0` **已经写在 QMK 官方 udev 规则里**
> （`qmk/qmk_udev` 的 `50-qmk.rules`，注释就是 `# WB32 DFU`）。也就是说，凡是装过
> `qmk_udev` 的机器，DFU 模式开箱即用。我们自带的规则与它幂等，重复无害。
> 详见 §8.2。

`TAG+="uaccess"` 交给 systemd-logind 授权给"当前活动会话用户"——比 `MODE="0666"` 安全，
比加 `plugdev` 组省事，是桌面发行版的标准做法。

**代码改动**：在 `devices.rs` 增加一个"降级枚举"——按 VID/PID 列出全部接口，
若发现设备但 `open()` 返回 `PermissionDenied`，返回专门的错误码 + 提示装 udev 规则。
这条改动在 Windows 上也能改善诊断，建议无条件做。

### 2.3 文件租约：零改动

`lease.rs` 用 `std::fs::File::try_lock()`（Rust 1.89 起 std 自带）。
Linux 下落到 `flock(2)`，语义与 Windows `LockFileEx` 一致，进程崩溃自动释放。
`device-busy` 错误码链路不用改。

> 唯一提醒：`flock` 是**按 inode** 的，`$XDG_DATA_HOME` 若放在 NFS/网络盘上会失效。
> 不是桌面场景的问题，不处理。

### 2.4 IPC：改 socket 路径与权限

现状：`endpoint()` 在 unix 下落到 `std::env::temp_dir()`，即 `/tmp/nut108-<hash>.sock`。

三个问题：

| 问题 | 影响 | 修法 |
|---|---|---|
| `/tmp` 世界可写 | 他人可预占路径（symlink / DoS）；socket 默认 `0755`，**同机其他用户可连上来改你的键盘** | 改用 `$XDG_RUNTIME_DIR/nut108/ipc.sock`，目录 `0700`，bind 后 `chmod 0600` |
| `systemd-tmpfiles` 会清理 `/tmp` | 长时间运行后 socket 被删，新客户端连不上 | 同上，`XDG_RUNTIME_DIR` 随会话生命周期管理 |
| `SESSIONNAME` 在 Linux 为空 | 名字哈希退化成只区分用户 | 无关紧要，保留即可 |

`server.rs:98` 的 unix 分支（先探活再删残留 socket）逻辑是对的，可以直接沿用，
只需把端点换成 `XDG_RUNTIME_DIR` 并补 `create_dir_all` + 权限设置。

### 2.5 音频采集：唯一需要"写新后端"的模块

**接口是干净的**：`nut108_audio::engine::Capture` 只有四个方法
（`sample_rate` / `channels` / `description` / `read_block`），
`Processor`（单声道化 → rubato 重采样 → 21 段 FFT）**不含任何平台代码**。
所以 Linux 适配 = 在 `nut108-audio/src/` 下加一个 `pipewire.rs` / `pulse.rs`，实现 `Capture` 即可。

方案比选：

| 方案 | 依赖 | 优点 | 缺点 | 结论 |
|---|---|---|---|---|
| **`parec` 子进程** | 运行时需 `pulseaudio-utils`（PipeWire 的 `pipewire-pulse` 兼容层也能用） | 零 build 依赖、零 unsafe、跨 Pulse/PipeWire 一致、20 年稳定 | 一次进程 + 一次管道拷贝；启动失败需判错误文案 | **推荐 v1** |
| `pw-cat --record` | 纯 WirePlumber 环境 | 无 Pulse 依赖 | 参数与 parec 不同、老环境未必有 | v2 兜底 |
| `libpulse-binding` | 编译期 `libpulse-dev` | 原生、低延迟、能收到设备热插拔事件 | FFI + 回调线程，与 `unsafe_code = "forbid"` 的仓库风格冲突（虽是依赖不违规，但维护成本高） | 不建议 |
| `pipewire` crate | `libpipewire-0.3-dev` | 最原生 | 依赖开发头文件、API 不稳 | 不建议 |
| `cpal` | ALSA 直连 | 生态大 | **Linux 上没有 loopback/monitor 能力**，拿不到"系统正在播放什么" | 不适用 |

`parec` 具体用法：

```bash
parec --device="$(pactl get-default-sink).monitor" \
      --format=float32le --rate=48000 --channels=2 --latency-msec=10
```

- `read_block()` 从 stdout 按 `channels * 4 * N` 读定长块即可，注意用**独立线程持续排空**
  （现有 Windows 版就是这么做的，`rhythm.rs` 的队列/丢帧策略可原样复用）。
- **设备枚举**：`pactl list short sources` 过滤 `.monitor`，或用 `pactl get-default-sink`。
  映射到 `RhythmDeviceInfo { id, name, is_default }`。
- **默认输出切换**：Windows 版每 500 ms 比对 `default_render_device_id()`，Linux 侧比对
  `pactl get-default-sink` 的输出；变化时重启 `parec` 并先发一帧全黑（复用现有 `send_blank` 逻辑）。
- **纯静音时不产包**：与 Windows 语义一致（0 包/s 是产品语义），不需要特殊处理。

需要改的 `cfg` 点（都在 `rhythm.rs` 与 `cli/main.rs`）：
`#[cfg(windows)]` 的 `devices()` / `send_blank()` / `rhythm()` 改成
`#[cfg(any(windows, target_os = "linux"))]`，并把 `WasapiLoopback` 换成
`crate::backend::LinuxLoopback`（用 `type Loopback = ...` 的别名做后端选择，
或直接 `#[cfg] use`）。

### 2.6 托盘：必须换实现，或干脆先不做

现状：`tray.rs` 用 `tao` 跑一个纯消息循环 + `tray-icon` 出菜单，**整个模块 `#[cfg(windows)]`**。
`main.rs:139-172` 在非 Windows 分支直接 `park_forever()`，**没有任何退出入口**。

Linux 托盘的三条路：

| 方案 | 说明 | 评价 |
|---|---|---|
| A. 不做托盘 | 用 `systemd --user` 托管 + `nut108d stop` / `nut108 stop` 子命令（**命令已存在**：`main.rs` 的 `stop(&args)`） | **推荐 v1**。零成本，符合 Linux 用户习惯，GNOME 原生也不喜欢托盘 |
| B. `ksni` crate | 纯 Rust 实现 StatusNotifierItem（DBus），不拉 GTK | **推荐 v2**。KDE/XFCE 开箱可用；GNOME 需装 AppIndicator 扩展 |
| C. `tray-icon` + libappindicator | 与本项目现有代码同源 | 会把 GTK3 拖进常驻进程（内存 + 依赖），且 `tao` 的消息循环在 Linux 上要靠 GTK 主循环驱动，与 tokio 线程共存更别扭 |

注意：`tray.rs` 里的 `shutdown_and_exit()` 承载了**真正的业务语义**——
停律动 → 补发 `0x26` 交还灯效 → 释放租约。这段逻辑不能被托盘方案绑死，
应抽成 `daemon.shutdown()`，由托盘 / 信号 / `stop` 子命令三方共用。**这是 §2.8 的前置条件。**

### 2.7 开机自启：换成 XDG autostart（简单且更干净）

`autostart.rs` 全部是 `winreg`。Linux 对应物是 `~/.config/autostart/nut108d.desktop`：

```ini
[Desktop Entry]
Type=Application
Name=NUT108 Driver
Exec=/usr/bin/nut108d --autostart
X-GNOME-Autostart-enabled=true
Terminal=false
```

需要同时改的：

- `is_enabled()` 现在是"非 Windows 恒 false"，要改成读 `.desktop` 文件是否存在
  （并按 `Exec=` 里是否含 `--autostart` 判断，与 Windows 版语义对齐）。
- `migrate()`（老条目迁移）在 Linux 上是 no-op，保留空实现即可。
- `service/settings.rs` 的 `daemon_exe()` 拼 `nut108d.exe`，要按平台拼 `nut108d`。
- 前端 `SettingsDrawer.tsx:256` "登录 Windows 后自动启动 NUT108"、
  `:329` 的 `HKCU\Software\...\Run` 说明块、`:334` "仅 Windows 生效"，都要按平台切文案。

顺带：Linux 用户更常见的诉求是 **systemd user unit**（开机无人登录也能起，且能 `Restart=on-failure`）：

```ini
# ~/.config/systemd/user/nut108d.service
[Unit]
Description=NUT108 keyboard driver daemon
After=graphical-session.target

[Service]
ExecStart=/usr/bin/nut108d
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
```

建议**两者都提供**：`.desktop` 走 GUI 开关（与 Windows 功能对齐），systemd 走文档/包脚本。

### 2.8 进程生命周期：当前实现会在 Linux 上留下"亮着的键盘"

`main.rs` 非 Windows 分支是 `park_forever()`（`thread::park()` 死循环）。

- 没有托盘 → 用户只能用 `kill`。
- **没有信号处理 → `systemctl --user stop` 发 SIGTERM，默认动作立即终止进程**，
  结果是：律动线程没 join、`0x26` 没发、键盘停在最后一帧 LED 上、租约随进程死亡释放但设备状态是脏的。
  这正是 `HANDOFF.md` 里说"点了退出键盘还在闪是最难解释的那种 bug"的 Linux 版本。

修法：

1. 抽 `Daemon::shutdown()`（含停律动 → `send_blank`/`0x26` → 关监听 → 放租约，3 s 看门狗）。
2. 在 `spawn_runtime` 的 tokio 里 `tokio::signal::unix::signal(SignalKind::terminate()/interrupt())`，
   收到就调 `shutdown()` 后退出。
3. `park_forever()` 改成 `park_forever_until_shutdown()`。
   `tokio` 需要加 `signal` feature（当前 `nut108-daemon` 的 tokio features 是
   `["rt-multi-thread","net","io-util","sync","time","macros"]`，**缺 `signal`**）。

### 2.9 打包链路：`.exe` 硬编码是唯一"构建直接失败"的点

| 位置 | 问题 | 修法 |
|---|---|---|
| `nut108-app/build.rs:48,50` | `profile_dir.join("nut108d.exe")`、`format!("nut108d-{target}.exe")` | 用 `std::env::consts::EXE_SUFFIX` |
| `nut108-app/src/daemon.rs:26` | `const DAEMON_EXE: &str = "nut108d.exe"` | `concat!("nut108d", env!("EXE_SUFFIX"))` 或运行时拼接 |
| `nut108-daemon/src/tray.rs:161` | 已用 `cfg!(windows)` 分流 —— 其实是**对的** | 不动 |
| `nut108-daemon/src/autostart.rs:35` | `DAEMON_EXE = "nut108d.exe"` | 同上 |
| `tauri.conf.json:31` | `targets: ["msi","nsis"]` | 追加 `"deb","rpm","appimage"` |
| `nut108-app/Cargo.toml` | `tauri-plugin-dialog` 的 `default-features = false` | **必须**改成 `features = ["xdg-portal"]`（`HANDOFF.md:453` 已预判） |

`HANDOFF.md` 里已经写明：`tauri-plugin-dialog` 默认的 `gtk3` 会让 `rfd` 拉 `gtk-sys 0.18`，
与 tauri 2.13 的 `gtk 0.19` 在 `links = "gtk-3"` 上冲突。所以 Linux 上**只能**走 `xdg-portal`
（需要桌面有 `xdg-desktop-portal`，GNOME/KDE 都自带）。

系统构建依赖（Debian/Ubuntu 侧，仅构建机需要）：

```
libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev \
build-essential curl wget file libssl-dev libxdo-dev patchelf
```

运行期依赖：`webkit2gtk-4.1`（或 `libwebkit2gtk-4.1-0`）+ `xdg-desktop-portal`，
AppImage 会打包进去，deb 走 `Depends`。

### 2.10 前端

只需三处：

1. 自启开关文案（§2.7）。
2. `rhythm_devices` 在 Linux 未实现前会返回 `audio` 错误，UI 已有"置灰 + 提示"路径，可复用；
   实现后自动恢复。
3. `files.ts` 走 `@tauri-apps/plugin-dialog`，后端换成 `xdg-portal` 后**前端代码零改动**。

3D 键盘在 WebKitGTK（WebView2 的 Linux 对应物）上是最大不确定项：WebGL 可用性依赖
发行版编译选项，Wayland 下偶有 `webglcontextlost`。好消息是项目本来就有 **2D 回退**，
`HANDOFF.md` 也记录了上下文丢失的判定坑，功能不会因此不可用，最差是观感降级。

### 2.11 DFU：Linux 上反而更简单

- `nusb` 是纯 Rust 实现，Linux 下直接走 `usbfs`（`/dev/bus/usb/...`），不需要任何驱动绑定。
- Windows 上的 **Zadig / WinUSB** 整个概念在 Linux 不存在——**"一键刷机失败要先装 Zadig"
  这个最大的用户门槛直接消失**。只需 §2.2 里的那条 `dfa0` udev 规则。
- 需要改的是文案：`transport.rs:88` 的错误信息里写着"请确认已用 Zadig 把该设备绑到 WinUSB"，
  Linux 下应换成"确认已安装 udev 规则 / 当前用户有设备访问权限"。

---

## 3. 工作分解

### P0 —— 能编译、能连键盘、能改键（**6–8 人天**）

| 任务 | 人天 |
|---|---|
| udev 规则 + `devices.rs` 降级枚举与权限错误分类 | 1 |
| `build.rs` / `DAEMON_EXE` / `autostart::DAEMON_EXE` 去 `.exe` | 0.5 |
| IPC 端点迁到 `$XDG_RUNTIME_DIR`，目录 0700 + socket 0600 | 0.5 |
| `tauri-plugin-dialog` 开 `xdg-portal`，跑通 `cargo build --features tauri,custom-protocol` | 1 |
| WebKitGTK 环境打通（WebGL/2D 回退验证） | 1 |
| XDG autostart 实现 + `is_enabled()` 读 `.desktop` | 1 |
| 前端自启文案按平台切 | 0.5 |
| **真机验证：hidraw 33 字节写、5 层键位、灯效、RGB、实时预览、方案应用** | 1.5–2.5 |

### P1 —— 能常驻、能退出、能打包（**3–4 人天**）

| 任务 | 人天 |
|---|---|
| 抽 `Daemon::shutdown()`，三处调用点统一 | 1 |
| SIGTERM/SIGINT → 优雅退出（tokio `signal` feature） | 0.5 |
| deb / rpm / AppImage 打包，desktop 文件、图标、`Depends` | 1.5 |
| systemd user unit 模板 + 文档 | 0.5 |
| CI 加 Linux job（fmt/clippy/test + `cargo check --features tauri`） | 1 |

### P2 —— 律动与托盘（**5–6 人天，可与 P0 并行**）

| 任务 | 人天 |
|---|---|
| `parec` 后端实现 `Capture` + 独立排空线程 | 1.5 |
| `pactl` 设备枚举 / 默认输出跟随 / 重开流 | 1.5 |
| `rhythm.rs` / `cli/main.rs` 的 `cfg` 开关放开 | 0.5 |
| 真机调参（40 ms 级延迟、丢帧策略、fps 稳定性） | 1–1.5 |
| `ksni` 托盘（可选，不做则 0） | 1.5 |

### P3 —— 分发质量（**2–3 人天**）

AppImage 的 udev 规则安装引导、首次启动权限自检与内嵌指引、
`README` / `docs/` 增补 Linux 章节、release 流程。

**总计：约 16–21 人天**（不做托盘、不做 AppImage 则 ~12–15）。

---

## 4. 风险清单

| 风险 | 概率 | 影响 | 缓解 |
|---|---|---|---|
| **hidraw 拒绝 33 字节写** | 低 | **致命**（整个写路径不可用） | §6 第 1 条，一天内可证伪 |
| 权限失败被误报成"设备未找到" | 高 | 高（首装必踩，用户流失点） | `devices.rs` 降级枚举 + 明确文案 + 打包时提示 |
| WebKitGTK WebGL 不可用 | 中 | 中（3D 降级 2D） | 已有回退；文档说明 |
| 托盘缺失导致"关不掉"的错觉 | 中 | 中 | systemd unit + `nut108d stop` + 文档 |
| SIGTERM 未处理导致键盘卡帧 | **高（必然发生）** | 中高 | §2.8，必须做 |
| 2.4G 接收器在 Linux 下的 HID 形态未知 | 中 | 低（USB 有线是主场景） | §6 第 4 条实测；不支持就在 UI 标注 |
| `pactl` 在纯 PipeWire 环境缺失 | 中 | 低（律动不可用） | 先探测 `parec`/`pw-cat`，都缺则 `audio` 错误码提示装包 |
| tauri 2.x 在 Linux 需要开 `x11`/`wayland` feature | 中 | 中（构建/启动失败） | 构建时确认；两个都开最省心 |
| `unsafe_code = "forbid"` 与新依赖冲突 | 低 | 低 | `parec` 方案不引入 FFI，规避 |

---

## 5. 决策建议

**建议做，但按"P0 先证伪、再投入"的节奏。**

理由：

1. 机械键盘改键工具的用户群与 Linux 桌面高度重叠（VIA/QMK 生态本来就是 Linux 友好的），
   NUT108 官方驱动只有 Windows，Linux 侧是**真空**。
2. 本项目的技术债已经替我们付掉了：协议层、状态机、租约、CI 的 `cfg(unix)` 分支都在。
3. Linux 侧反而少了 Zadig 这道门槛，**"DFU 一键刷机"体验会优于 Windows**。

**明确不建议的方向：**

- 不要为了"跨平台一致性"把音频换成 `cpal`：Linux 上取不到系统回环，会把律动功能做没。
- 不要为了托盘把 GTK3 拖进 `nut108d`：常驻进程的内存/依赖代价不划算，`ksni` 或不做都更好。
- 不要把 udev 规则做成 `MODE="0666"`：`TAG+="uaccess"` 已经够用且不动系统安全基线。

---

## 6. 真机验证清单（按顺序执行，前一条不过就不要往下做）

1. **裸 hidapi 写**：写个 30 行的例子，`hidraw` 打开 `0xFF60` 接口，写 `[0x00, 0x01, ...]`
   共 33 字节，看是否回协议版本。**这是全案的 go/no-go。**
2. **权限矩阵**：无 udev 规则 / 有 `uaccess` / 拔插后重插，三种情况下
   `enumerate_nut108()` 的返回值与错误类型。
3. **读时序**：`0x2D` 130 颗灯 30 fps 回读能否稳定（Windows 实测 30 fps，Linux 关注是否有节流）。
4. **2.4G 接收器**：插 dongle，看 `lsusb` 与 hidraw 节点形态，是否与有线同 VID/PID。
5. **DFU**：进 bootloader 后 `lsusb` 是否出现 `342d:dfa0`、`nusb` 能否 claim interface 0、
   整片备份 SHA-256 是否与 Windows 结果一致。
6. **方案应用**：单事务「键位→宏→灯效→RGB→休眠」全流程读回一致。
7. **律动**：`parec` 采集 60 s，`采集样本/s` 是否接近 96k（48 kHz 双声道），fps 是否 29.5+。
8. **退出干净性**：`systemctl --user stop nut108d` 后键盘是否停在最后一帧（当前**会**，改完后不应）。
9. **两进程互斥**：GUI 持有租约时 CLI 是否报 `device-busy`。
10. **打包产物**：`dpkg -i` 安装后能否启动、udev 规则是否随包安装、AppImage 能否直接跑。

---

## 7. 附：需要新增/修改的文件清单

**新增**

```
packaging/linux/70-nut108.rules              udev 规则
packaging/linux/nut108d.service              systemd user unit
packaging/linux/nut108.desktop               应用菜单项
crates/nut108-audio/src/pipewire.rs          parec 后端（实现 Capture）
```

**修改**

```
crates/nut108-runtime/src/devices.rs         降级枚举 + 权限错误分类
crates/nut108-ipc/src/transport.rs           XDG_RUNTIME_DIR 端点
crates/nut108-ipc/src/server.rs              socket 权限
crates/nut108-daemon/src/main.rs             信号处理、shutdown 抽取
crates/nut108-daemon/src/tray.rs             shutdown 逻辑外移
crates/nut108-daemon/src/autostart.rs        XDG .desktop 实现
crates/nut108-daemon/src/service/rhythm.rs   cfg 放开 + 后端切换
crates/nut108-daemon/src/service/settings.rs daemon_exe 去 .exe
crates/nut108-daemon/Cargo.toml              tokio + signal
crates/nut108-cli/src/main.rs                rhythm cfg 放开
crates/nut108-app/build.rs                   EXE_SUFFIX
crates/nut108-app/src/daemon.rs              DAEMON_EXE
crates/nut108-app/Cargo.toml                 dialog xdg-portal
crates/nut108-app/tauri.conf.json            bundle targets + linux 段
web/src/features/settings/SettingsDrawer.tsx 平台文案
.github/workflows/ci.yml                     Linux job
docs/HANDOFF.md                              Linux 章节
```

---

## 8. 现成轮子调研（GitHub，2026-12-08）

结论先行：**协议层不用找轮子（我们已经更好），找的是"音频采集 / udev / 托盘"三件事**。
其中前两件已经有可直接抄的成熟实现。

### 8.1 `kolbenhans/audio-visualizer-gui` —— 本项目的 Linux 镜像（**最有价值**）

Rust + `hidapi` + `egui`，做的是 VIA/Vial 键盘的逐键 RGB + 音频律动，**只支持 Linux**。
`docs/design.md:44` 当初否掉它的理由是"Windows 无采集"——现在反过来，它正好是我们的 Linux 答案。

| 我们需要的 | 它的实现位置 | 可复用程度 |
|---|---|---|
| `parec` 子进程采集 | `src/audio.rs::AudioBands::start` | **直接抄** |
| 默认 sink 的 monitor 源 | `src/audio.rs::default_monitor_source` | **直接抄** |
| 源设备枚举 | `src/audio.rs::list_audio_sources` | **直接抄** |
| hidraw udev 规则 | `packaging/70-audio-visualizer-gui-hidraw.rules` | **直接抄** |

直接抄得到的三个细节（自己踩要花时间）：

```
parec -d <source> --format=s16le --rate=48000 --channels=2 --latency-msec=20
```

1. **默认源靠 `pactl info` 的 `Default Sink:` 拼 `.monitor`**，不是 `pactl get-default-sink`（后者在
   老版本 PulseAudio 上才有差异，前者兼容性更好）。
2. **Fedora 装了 PipeWire 但没装 `pactl`**（`pulseaudio-utils` 是独立包，不像 Debian 会被
   `pipewire-pulse` 自动拉进来）。所以错误分支必须区分 "pactl 不存在" 与 "pactl 跑了但没源"，
   否则用户看到空列表完全无从下手。这条在我们的错误码里要单独给。
3. 采集线程与 FFT 分离、`Drop` 里 `child.kill() + wait()` 防僵尸——与现有 `rhythm.rs` 的结构一致，
   可以直接对齐。

**注意**：它的 `AudioBands` 是"阻塞读 → 算完再给"的简单模型，没有我们现在的丢帧策略与
`0x26` 交还逻辑。抄采集，不抄调度。

### 8.2 `qmk/qmk_udev` —— 官方 udev 规则，**已含我们的 DFU VID/PID**

`50-qmk.rules` 里有一行：

```udev
# WB32 DFU
SUBSYSTEMS=="usb", ATTRS{idVendor}=="342d", ATTRS{idProduct}=="dfa0", ENV{ID_QMK}="1"
...
ENV{ID_QMK}=="1", TAG+="uaccess"
```

两个结论：

1. **装过 QMK 规则的用户，NUT108 的 DFU 模式开箱可用**——这解释了为什么 QMK 生态的
   WB32 板子刷机在 Linux 上从没听说过权限问题。
2. 但它识别**应用模式**的方式是 `IMPORT{program}="qmk_id %S%p"`，去查 HID 描述符找
   usage page `0xFF60`。这需要用户装 `qmk` 的 Python 包（`qmk_hid`）。**我们不能依赖它**。

所以自带的规则要**自包含**：按 `342d:e554` 直接匹配 hidraw（不查描述符），
同时把 `342d:dfa0` 那条也抄进去（与官方规则幂等，重复安装无害）。

顺带一个设计确认：QMK 官方也用 `TAG+="uaccess"` 而不是 `MODE="0666"`，与 §2.2 的建议一致。

### 8.3 `capture-system-or-process-audio` —— 可能统一双平台的 crate（**值得评估，别急着换**）

Rust 实现，`#![forbid(unsafe_code)]`，`MIT OR Apache-2.0`。同一套 API 覆盖
WASAPI / PipeWire / PulseAudio / CoreAudio。对我们特别对口的三点：

| 特性 | 为什么对我们重要 |
|---|---|
| Linux 侧运行时 `dlopen` `libpipewire-0.3.so.0` / `libpulse.so.0`，**零编译期链接** | 打包不用加 `build-depends`；也不违反仓库的 `unsafe_code = "forbid"` |
| `silence_on_idle` 合成静音帧 | 正对 `HANDOFF.md` 记录的"静音桌面回环可能完全不产包" |
| `DefaultDeviceMode::Follow` 自动跟随默认输出切换 | 正对 `HANDOFF.md` 记录的"切换默认输出后旧回环流不跟过去、前灯残留" |

**但**：仓库 2026-11-21 才建，目前 5 star、单作者。作者的 `PyAudioWPatch` 有 140k/月下载量，
可信度不低，但"新库 + 1.0 之前"的组合不该拿去替换一条**已经在真机上验证过 30 fps** 的 WASAPI 路径。

建议的用法：**只在 Linux 侧引入它**（或先 `parec`，两者接口对 `Capture` trait 都能包），
Windows 侧一行不动。若将来它稳定了，再考虑统一——那属于 v0.5 的重构，不属于适配。

### 8.4 托盘：`iovxw/ksni` 优于 `JakeStanger/system-tray`

| 方案 | star | 形态 | 适配我们 |
|---|---|---|---|
| **`iovxw/ksni`** | 170 | 同步、纯 Rust、`org.kde.StatusNotifierItem` + dbusmenu，无 GTK 无 tokio 绑定 | **推荐**。我们的 daemon 主线程现在是 `park_forever()`，换成 `ksni::TrayService::spawn` 后反而更简单 |
| `JakeStanger/system-tray` | 33 | async / zbus | 也行，但会把 tokio 运行时绑进托盘生命周期，与现有"tokio 线程 + 主线程休假"的结构拧着 |
| `tauri-apps/plugins-workspace` 的 `tray-icon` | — | GTK / libappindicator | 会把 GTK3 拖进常驻进程，见 §2.6 |

### 8.5 明确不要用的

| 项目 | 为什么不用 |
|---|---|
| `periphery-rs` / `mikkurogue/viar` / `kolbenhans/keyprint` / `Sys64k/viactl` | 都是 VIA 协议的**读写层**。我们的 `nut108-core` 已经比它们完整（rgb_record、`0x2D`/`0x2E` 扩展、WB32 DFU），引入只会多一层抽象 |
| OpenRGB | C++、面向数千种 RGB 设备。只需要它 udev 规则的**分组思路**，不需要代码 |
| `cpal` | Linux 无回环能力（它自己的对比表也承认），会把律动做没 |
| `s0d3s/capture-system-or-process-audio` 的 Python/C++ 绑定 | 我们只用 Rust crate，其他语言的 SDK 与我们无关 |

### 8.6 没找到的（确认是真空）

搜 `weikav` / `nut108` / `leku` 无任何键盘驱动项目。NUT108 在 Linux 上没有第三方实现，
要么自己写，要么继续用 VIA 网页版（但就失去了逐键上色、音乐律动、整机备份）。
这反过来是 §5 立项理由的实证。
