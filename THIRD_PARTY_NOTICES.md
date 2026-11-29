# 第三方许可与来源声明

本仓库整体按 **GPL-3.0-or-later** 分发（见 `LICENSE`）。下面列出构建产物中包含的
第三方组件、来源与许可，以及「只参考、未复制」的部分。

分发时必须随包附上本文件与 `LICENSE`；复用 GPL 代码/资产时还需提供对应源码获取方式
（Release 页面固定提供与该 tag 对应的源码归档）。

## 1. 数据与协议的来源

| 对象 | 来源 | 许可 | 用法 |
|---|---|---|---|
| VIA 键盘定义 `nut108-via-v3.json` | [lie-jiu/nut108-via](https://github.com/lie-jiu/nut108-via) @ `6925aee` | GPL-3.0-or-later | 派生键位坐标与矩阵单元 → `fixtures/layout/nut108-layout.json` |
| 固件协议与灯映射 | [lie-jiu/nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) @ `2d28bf8`，文件头声明 `GPL-2.0-or-later` | GPL-2.0-or-later（与 GPL-3.0 兼容） | 协议常量、`signalrgb_led_map` / `signalrgb_key_anchor` / 物理灯布局的派生数据 |
| 官方 Web Driver 行为事实 | <https://weikavnut108.hsgaming.cn/> | 未声明授权 | **只记录事实**（命令号、字节布局、文案语义），不复制代码或资源；见 `docs/baseline/` |

`fixtures/layout/nut108-layout.json` 是从上述两份定义**派生**出来的索引映射表，
不是原文件拷贝；生成脚本 `scripts/gen_layout_fixture.py` 一并提交，可复核。

## 2. Rust 依赖

| crate | 许可 | 用途 |
|---|---|---|
| `serde` / `serde_json` | MIT OR Apache-2.0 | 序列化、fixture 解析 |
| `thiserror` | MIT OR Apache-2.0 | 错误类型 |
| `clap` | MIT OR Apache-2.0 | CLI 参数 |

已使用：`hidapi` 2.6（MIT）、`tauri` 2.13（MIT OR Apache-2.0，仅 `tauri` feature）。
跨进程文件租约使用 Rust 1.89+ 标准库 `File::try_lock`，未引入第三方锁库。

后续里程碑预计引入（届时逐一登记）：
`atomicwrites`（MIT）、`directories`（MIT OR Apache-2.0）、`tracing`（MIT）、
`ts-rs`（MIT）、`insta` / `proptest`（Apache-2.0 / MIT）、`wasapi`（MIT）、
`rubato`（MIT）、`realfft`（MIT OR Apache-2.0）。

## 3. 前端依赖（`web/`）

| 包 | 许可 |
|---|---|
| `react` / `react-dom` | MIT |
| `three` | MIT |
| `@react-three/fiber` / `@react-three/drei` | MIT |
| `@mantine/core` / `@mantine/hooks` | MIT |
| `zustand` | MIT |
| `vite` / `@vitejs/plugin-react` | MIT |
| `typescript` | Apache-2.0 |

## 4. 只参考、未复制

- [the-via/app](https://github.com/the-via/app) @ `75a7275`（GPL-3.0）：3D 键帽/外壳的几何、
  材质与 UV 算法作为移植参考。**当前仓库没有任何 VIA 代码或 GLB/纹理资产**。
  M4 若移植，必须在 `web/src/components/keyboard3d/` 的文件头标注来源、版权与 GPL-3.0，
  并在发布包附源码获取方式；届时同步更新本文件的「已复制」清单。
- 官方 Web Driver 的图标、字体、效果缩略图与打包产物**不属于可复用资产**，未入库。
- `nut65-signalrgb`（固件上游）：只读其协议说明，未复制代码。

## 5. 商标

「WEIKAV」「LEKU」「NUT108」为各自权利人的商标，仅用于说明兼容对象。
本项目与厂商无隶属关系，也未获其背书。
