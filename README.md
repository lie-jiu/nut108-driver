# nut108-driver

WEIKAV / LEKU **NUT108** 三模机械键盘的主机侧驱动：音乐律动、实时推流、逐键上色、键位备份、固件刷写。

> 状态：**计划阶段**。技术栈已定案 Rust，实施计划见 [docs/plan.md](docs/plan.md)。仓库里的 `prototypes/python/` 是已验证过的原型，只作算法参考。

## 这是什么，不是什么

NUT108 本身就是 QMK + VIA，**配置类功能不需要我们重做**：

| 功能 | 用谁 |
|---|---|
| 键位 / 宏 / 层 / 灯效模式·亮度·速度·颜色 / 自定义键名 | **VIA**（`usevia.app` + [nut108-via](https://github.com/lie-jiu/nut108-via) 的键盘定义） |
| 音乐律动（实时推流） | 本仓库 |
| 持久逐键上色（厂商 `rgb_record` 通道） | 本仓库 |
| 固件刷写 / 回滚 / 键位备份 | 本仓库 |

VIA 没有插件机制、会在同一个 raw HID 端点上和我们抢写、且是 GPL-3.0，所以只做"它做不了的那部分"。

## 相关仓库

| 仓库 | 内容 |
|---|---|
| [nut108-via](https://github.com/lie-jiu/nut108-via) | VIA 键盘定义（109 键 row/col + 坐标 + 灯效菜单 + 21 个自定义键码） |
| [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) | QMK 固件补丁：`0x21`–`0x29` 流式灯效通道 + 预编译固件（含原厂回滚包） |

**必须先刷 [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) 的固件**，原生固件不接受推流。

## 文档

| 文件 | 内容 |
|---|---|
| [docs/design.md](docs/design.md) | 设计方案：现成方案调研、能力矩阵、协议边界、架构 |
| [docs/plan.md](docs/plan.md) | 实施计划：crate 选型、仓库结构、M0–M6 里程碑与验收标准、风险 |
| [prototypes/python/](prototypes/python/) | Python 原型（pywebview + hidapi），律动算法以它为准 |

## 技术栈（定案）

Rust 2024 · MSRV 1.85 · `hidapi` · `flexaudio`（WASAPI 回环）· `realfft` · `tauri` 2

选型理由与备选方案见 [docs/plan.md §1](docs/plan.md)。

## License

MIT。固件部分（[nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb)）衍生自 QMK，为 GPL-2.0。
