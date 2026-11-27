# 实施计划（Rust）

> 定案时间：2026-11-28。语言选型经过一轮对比后定为 **Rust**，本文只讲"怎么落地"，选型论证见 [design.md](design.md) 与第 1 节摘要。

## 0. 一句话结论

用 Rust 重写主机侧，产出一个 **8–12 MB 的单文件可执行程序**，同时提供 CLI 和窗口界面；协议、灯表、DSP 参数全部从已验证的 Python 原型平移，行为要能逐字节对拍。

## 1. 为什么是 Rust（三条硬理由）

| 理由 | 具体到本项目 |
|---|---|
| **回环采集有成熟 crate** | `flexaudio`（MIT）已经统一了 Windows 的 WASAPI loopback 与 per-process 采集；退路是 `wasapi` crate 直接对 COM 写，约 80 行 |
| **HID 直通无中间层** | `hidapi` crate 直接开 `VID 0x342D / PID 0xE554` 的 `0xFF60` 接口，32 字节定长收发，和 Python 版时序一致 |
| **发布形态最干净** | 单文件、无运行时、启动 < 100 ms；不需要打包 Python 解释器，也不需要拖 150 MB 的 Electron |

不选 C# 的理由：单文件需要 70 MB（self-contained）或要求用户装 .NET 运行时，且 WPF 的界面代码无法复用已有的 HTML。
不选 Go 的理由：`Wails` 的 WebView2 与 HID 组合需要额外验证，收益不如 Rust 明确。
不选"继续 Python"的理由：能跑，但 PyInstaller/Nuitka 的产物在杀软白名单和启动速度上都吃亏，且无法复用为库。

## 2. 依赖清单

| 用途 | crate | 版本 | 许可 | 备注 |
|---|---|---|---|---|
| HID 收发 | `hidapi` | 0.6 | MIT | 内置 C 源码，用 `cc` 编译，Windows 无需 libusb |
| 系统音频回环 | `flexaudio` | 0.2 | MIT | 首选；不稳则退 `wasapi` |
| 备选回环 | `wasapi` | 0.19 | MIT | 直接 `IAudioClient` + `AUDCLNT_STREAMFLAGS_LOOPBACK` |
| FFT | `realfft` | 3.5 | MIT/Apache-2.0 | 包装 `rustfft`，实数输入 2048 点 |
| CLI | `clap` | 4 | MIT/Apache-2.0 | derive 风格 |
| 配置/状态 | `serde` + `serde_json` | 1 | MIT/Apache-2.0 | `state.json` 与键位备份 |
| 错误 | `thiserror` | 2 | MIT/Apache-2.0 | 协议层错误分类 |
| 日志 | `tracing` + `tracing-subscriber` | 0.1 / 0.3 | MIT | `RUST_LOG=debug` |
| 窗口 + 托盘 | `tauri` | 2 | MIT/Apache-2.0 | 复用已有 HTML，WebView2 |
| 单实例 | `tauri-plugin-single-instance` | 2 | MIT/Apache-2.0 | 二次启动唤起主窗口 |

MSRV：**1.85**（`flexaudio` 要求），edition 2024。

## 3. 仓库结构

```
nut108-driver/
  Cargo.toml              工作区
  crates/
    nut108-core/          HID 设备 + srgb/via 协议 + 灯表常量（无 IO 依赖，可单测）
    nut108-audio/         回环采集 + FFT + 21 段分析 + 配色
    nut108-cli/           bin：probe / solid / rainbow / wave / audio / off / keymap
    nut108-app/           Tauri 壳（M4 起）
  web/                    UI 资源（M4 起，从 prototypes/python/web 演进）
  prototypes/python/      已验证的 Python 原型，仅作算法参考，不再发版
  docs/
```

分层原则：`nut108-core` 不认识音频，`nut108-audio` 不认识 HID。两者只通过 `[u8; 21]` 的频段能量数组交接，这样 DSP 可以完全离线跑测试。

## 4. 里程碑

### M0 · 工作区与构建（半天）

- `cargo` 工作区四件套，`rustfmt.toml`、`clippy.toml`
- GitHub Actions：`windows-latest` 跑 `fmt --check` / `clippy -D warnings` / `test` / `build --release`
- **验收**：CI 绿；`cargo run -p nut108-cli -- probe` 在插着键盘的机器上返回 `protocol 1.0.6 / leds 130 / firmware_type 2`

### M1 · 协议层 `nut108-core`（1 天）

- `Device::open()`：枚举 HID，按 `usage_page == 0xFF60 && usage == 0x61` 挑接口；写 33 字节（`0x00` + 32）、读 32 字节
- `Srgb`：`0x21` 版本 / `0x22` 协议 / `0x23` 唯一 ID / `0x24` 推流 / `0x25`·`0x26` 开关 / `0x27` 灯数 / `0x28` 固件类型 / `0x29` compact
- `Via`：`0x04`/`0x05` 键位读写、`0x0D` 缓冲区大小、5 层 × 7×21 矩阵
- 常量表：`LED_MAP[130]`、`KEY_ANCHOR[109]`、`SIDE_START = 109`、`SIDE_END = 130`
- **验收**：包编码单测逐字节对拍 Python 版；实机 `probe` 与 `set_compact` 返回一致

### M2 · 音频引擎 `nut108-audio`（1–2 天，本阶段最难）

移植已调好的算法，**参数一个都不能改**：

| 步骤 | 参数 |
|---|---|
| 采样 | 默认输出回环，f32 / 48 kHz / 2 ch，混单声道，1024 帧/块 |
| 窗 + FFT | Hann，2048 点（23.4 Hz/bin） |
| 分频段 | 55 Hz – 16 kHz，对数 21 段，取段内峰值 |
| 参考电平 | 每帧 21 段取 **85 分位**，慢速跟随（`REF_FALL = 0.60`） |
| 归一化 | `v = (rms_db - (ref - 20*gain)) / (20*gain)`，`ATTACK = 0.42` |
| 空间平滑 | `0.25 / 0.5 / 0.25` 三点 |
| 凹陷填补 | `v = max(v, min(roll(v,1), roll(v,-1)) * 0.9)` |
| 时间平滑 | `smoothed = max(v, smoothed * 0.68)` |
| 配色 | 位置固定色相 `hue = 0.62 * k/20`；`s = 0.97 - 0.70*desat*v`；`val = 0.06 + 0.94 * v^0.8` |
| 底色 | `v < 0.005` 直接给 `(0,0,0)` |

- **验收**：把 Python 版对一段固定合成信号输出的 21 段数列存成 fixture，Rust 侧同输入跑出的结果逐帧比较，误差 < 2%

### M3 · CLI 对齐（1 天）

- 子命令：`probe` / `solid` / `rainbow` / `wave` / `audio` / `off` / `keymap dump` / `keymap restore` / `flash`（可选，调外部 DFU 工具）
- 参数：`--fps`、`--gain`、`--desat`、`--device`、`--json`
- **验收**：列一份 parity 清单，每项标注"与 Python 版输出一致 / 有意改变"

### M4 · Tauri 壳（2–3 天）

- 两页：**律动**（设备选择、gain/desat 滑条、启停、实时电平条）、**设备**（握手信息、键位备份/恢复、固件版本）
- 托盘：暂停/恢复、显示主窗口、退出；最小化时自动暂停推流
- 单实例；`state.json` 记住上次回环设备与滑条位置
- **验收**：双击启动到可交互 < 1.5 s；托盘暂停后灯效保持当前帧不闪黑

### M5 · 打包与发布（1 天）

- `cargo tauri build` 出 MSI + 便携 exe；Actions 出产物上传 Release
- 版本号与固件版本对齐（固件 v0.1.0 ↔ 驱动 v0.1.0）
- **验收**：干净 Windows 11 上双击可用，无 WebView2 时给出明确安装提示

### M6 · 可选：固件侧补命令

| 命令 | 用途 | 优先级 |
|---|---|---|
| `0x2A` 读回当前帧 | 界面显示真实灯色、诊断 | 中 |
| `0x2B` 连接方式 | 有线 / 2.4G / 蓝牙状态 | 中（固件已有 `wireless_get_current_devs()`） |
| 电量 | 需要摸 `md_*` 无线模块，无文档 | 低，做不了就从界面撤掉 |

## 5. 风险与对策

| 风险 | 影响 | 对策 |
|---|---|---|
| `flexaudio` 太新（2026 年才发布） | 回环在部分声卡上失败 | 预留 `wasapi` 手写后端，用 trait 隔离，切换只改一个模块 |
| `hidapi` 需要 C 编译链 | 无 MSVC 时编不过 | 文档写清 `rustup` + MSVC Build Tools；CI 用 `windows-latest` |
| raw HID 并发写 | 律动与改键交错导致错包/断灯 | 全进程一把 `Mutex<Device>`，所有请求串行化，写前检查帧边界 |
| 与 VIA 抢同一个 HID 端点 | 两边同时写会互相破坏 | 律动运行时禁用配置页并提示"先暂停"；不做双写 |
| DSP 移植漂移 | 观感与 Python 版不一致 | fixture 对拍（M2 验收项） |
| Tauri 首启依赖 WebView2 | 部分精简系统缺运行时 | 检测并引导安装，或提供 `eframe` 备用前端 |

## 6. 与 VIA 的边界（硬约束）

配置类功能**一律不进我们的界面**，交给 `usevia.app` + [nut108-via](https://github.com/lie-jiu/nut108-via) 的 VIA 定义（键位、宏、层、灯效模式/亮度/速度/颜色、自定义键名都已经支持）。

我们自己只做 VIA 做不到的三件事：

1. **实时推流**（`0x24` / `0x29`）—— VIA 没有音频，也不知道 compact 协议
2. **持久逐键上色**（厂商 `rgb_record` 通道）—— VIA 只有单个 `color` 控件，没有画布
3. **固件刷写 / 回滚 / 键位备份** —— VIA 完全不管 DFU

这条约束写进代码评审清单，避免以后又往 UI 里堆配置控件。

## 7. 时间盘

| 阶段 | 内容 | 累计 |
|---|---|---|
| M0–M1 | 工作区 + 协议层 | 1.5 天 |
| M2 | 音频引擎（含对拍） | 3 天 |
| M3 | CLI 对齐 | 4 天 |
| M4–M5 | 界面 + 打包 | 7–8 天 |

到 M3 就有一个能替代现有 Python 脚本的 CLI；到 M5 有可分发的安装包。
