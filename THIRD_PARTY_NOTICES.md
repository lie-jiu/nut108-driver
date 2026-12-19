# 第三方许可与来源声明

本仓库整体按 **GPL-3.0-or-later** 分发（见 `LICENSE`）。下面列出构建产物中包含的
第三方组件、来源与许可，以及「只参考、未复制」的部分。

分发时必须随包附上本文件与 `LICENSE`；复用 GPL 代码/资产时还需提供对应源码获取方式
（Release 页面固定提供与该 tag 对应的源码归档）。

## 1. 数据与协议的来源

| 对象 | 来源 | 许可 | 用法 |
|---|---|---|---|
| VIA 键盘定义 `nut108-via-v3.json` | [lie-jiu/nut108-via](https://github.com/lie-jiu/nut108-via) @ `6925aee` | GPL-3.0-or-later | 派生键位坐标与矩阵单元 → `fixtures/layout/nut108-layout.json` |
| 固件协议与灯映射 | [lie-jiu/nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) @ `710da0d5`（2026-12-01；旧基线 `2d28bf8` 的派生数据已保留），文件头声明 `GPL-2.0-or-later` | GPL-2.0-or-later（与 GPL-3.0 兼容） | 协议常量、`signalrgb_led_map` / `signalrgb_key_anchor` / 物理灯布局的派生数据；新基线增加 `0x2A`/`0x2B` 命令定义 |
| 官方 Web Driver 行为事实 | <https://weikavnut108.hsgaming.cn/> | 未声明授权 | **只记录事实**（命令号、字节布局、文案语义），不复制代码或资源；见 `docs/baseline/` |
| WB32 DFU 命令协议 | [WestberryTech/wb32-dfu-updater](https://github.com/WestberryTech/wb32-dfu-updater) @ `656f6a5`（`src_common/dfufwdevice.c`、`dfufw.c`、`config.h`） | Apache-2.0 | `crates/nut108-dfu` 按官方实现的帧布局、状态码与页刷写流程**重写为 Rust**（非逐行翻译）；保留 Apache-2.0 归属与许可声明 |

`fixtures/layout/nut108-layout.json` 是从上述两份定义**派生**出来的索引映射表，
不是原文件拷贝；生成脚本 `tools/gen/gen_layout_fixture.py` 一并提交，可复核。

### 随包内置的固件二进制

`firmware/` 下的两份 `.bin` 由 `tools/firmware/sync-firmware.mjs` 从 `nut108-signalrgb` 同步，
编译期 `include_bytes!` 嵌进 `nut108d.exe`，供界面「一键更新 / 一键还原官方固件」使用
（细节见 `firmware/README.md`）：

| 文件 | 来源 | 许可 | 说明 |
|---|---|---|---|
| `firmware/update.bin` | `nut108-signalrgb` 构建产物 | GPL-2.0-or-later（衍生自 QMK） | 随本仓库源码可得，满足 GPL 源码提供要求 |
| `firmware/stock.bin` | 自购设备读回的厂商固件 | 闭源，版权归 WEIKAV / LEKU | **不是**开源许可下的分发；只为持有同型号设备的人保留回滚路径，请勿商用或再次分发。厂商从未公开发布该 bin |

如果分发场景不接受闭源固件，可在打包前删除 `firmware/stock.bin` 并把
`firmware/manifest.json` 里的 `stock` 条目移除 —— 此时界面只保留「一键更新」，
还原按钮会显示「程序里没有内置原厂固件」，自定义刷写与备份恢复仍然可用。

## 2. Rust 依赖

| crate | 许可 | 用途 |
|---|---|---|
| `serde` / `serde_json` | MIT OR Apache-2.0 | 序列化、fixture 解析 |
| `thiserror` | MIT OR Apache-2.0 | 错误类型 |
| `clap` | MIT OR Apache-2.0 | CLI 参数 |

已使用：`hidapi` 2.6（MIT）、`tauri` 2.13（MIT OR Apache-2.0，仅 `tauri` feature）。
跨进程文件租约使用 Rust 1.89+ 标准库 `File::try_lock`，未引入第三方锁库。

M6 音频链路（2026-12-01 引入）：

| crate | 版本 | 许可 | 用途 |
|---|---:|---|---|
| `wasapi` | 0.28 | MIT | Windows 系统输出回环；采集逻辑参考上游 `examples/loopback.rs` / `record.rs`（未复制代码，按其 API 重写） |
| `rubato` | 5.1 | MIT | 非 48 kHz 混音格式重采样（`Async::new_poly`，固定输出块） |
| `realfft` | 3.5 | MIT OR Apache-2.0 | 2048 点实数 FFT |
| `ctrlc` | 3.5 | MIT OR Apache-2.0 | CLI Ctrl-C 退出时交还固件灯效 |

M8 DFU（2026-12-02 引入）：

| crate | 版本 | 许可 | 用途 |
|---|---:|---|---|
| `nusb` | 0.2.9 | Apache-2.0 OR MIT | 纯 Rust USB 传输（WinUSB / usbfs / IOKit），不引入 libusb 运行时 |
| `sha2` | 0.11.2 | Apache-2.0 OR MIT | 固件与备份的 SHA-256 校验 |

Linux 托盘（2026-12-09 引入）：

| crate | 版本 | 许可 | 用途 |
|---|---:|---|---|
| `ksni` | 0.3.8 | Unlicense | StatusNotifierItem + DBusMenu 的纯 Rust 实现：在会话 D-Bus 上注册托盘图标与菜单。**不依赖 GTK / libappindicator**，守护进程在无图形会话时也能启动 |
| `zbus` | 5.19 | MIT | `ksni` 的 D-Bus 传输（传递依赖），走 Unix socket，不引入 libdbus C 库 |

曾在计划中列出、**实际未引入**的依赖（登记以免误读为已使用）：
`atomicwrites`（MIT）、`directories`（MIT OR Apache-2.0）、`tracing`（MIT）、
`ts-rs`（MIT）、`insta` / `proptest`（Apache-2.0 / MIT）。前端类型目前手写在
`web/src/api/types.ts`，与 Rust serde 输出靠 code review 对齐（见 `docs/plans/plan.md` §12）。
其中 `tracing` 自 2026-12-09 起会作为 `zbus` 的传递依赖出现在构建图里，但本仓库代码
**不直接使用**它（日志仍是自己的 `diag`）。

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
| `@fontsource/fira-sans` / `@fontsource/fira-code` | OFL-1.1（拉丁切片，随包分发 `dist/assets/fira-*`） |
| Noto Sans SC 子集（`web/src/fonts/noto-sans-sc-subset-*.woff2`） | OFL-1.1。由 [google/fonts](https://github.com/google/fonts) 的 `ofl/notosanssc/NotoSansSC[wght].ttf` 用 `web/scripts/subset_font.py` 裁剪（字符清单见 `web/src/fonts/static-glyphs.json`，当前 783 字符），见 `docs/fonts.md`；原字体版权归 Google，保留 OFL 署名要求 |

## 4. 移植的 GPL 代码与资产（已复制）

| 对象 | 来源 | 许可 | 位置 / 用法 |
|---|---|---|---|
| 3D 键帽与外壳渲染 | [the-via/app](https://github.com/the-via/app) @ `75a7275` | GPL-3.0 | `web/src/components/keyboard3d/via-keyboard.tsx`：移植 `three-fiber/{case,key-group,unit-key/keycap,update-uv-maps}.tsx` 的几何、材质、UV 与 CanvasTexture 键帽算法；去掉 Redux/路由/WebHID 接线，外壳按真机三视图改为银色铝 + 前脸灯条 |
| 键帽 GLB 模型 | 同上 | GPL-3.0 | `web/public/models/keyboard_components.glb`（原 `assets/models/keyboard_components.glb`） |
| Draco 解码器（`web/public/draco/`） | `three@0.187.0` 自带的 `examples/jsm/libs/draco/gltf/`，上游为 [google/draco](https://github.com/google/draco) | Apache-2.0 | 键帽 GLB 是 Draco 压缩的，解码器必须随包分发；drei 默认去 `gstatic.com` 下载，打包版 CSP 不允许，故改为本地静态资源（`via-keyboard.tsx` 的 `DRACO_PATH`） |
| 配置器视觉基线 | 同上 | GPL-3.0 | `web/src/styles.css` 的配色/字体/面板结构参考 `app.global.css`、`panes/grid.tsx`、`configure-panes/keycode.tsx`、`layer-control.tsx`（`Shell.tsx` 是当时的移植落点，2026-12-03 单页重构时已删除；此处记录的是来源） |

上述文件保留来源与许可注释；发布时会在 Release 页面提供与本项目 tag 对应的完整源码归档，
满足 GPL-3.0 的源码获取要求。

## 5. 只参考、未复制

- 官方 Web Driver 的图标、字体、效果缩略图与打包产物**不属于可复用资产**，未入库。
- `nut65-signalrgb`（固件上游）：只读其协议说明，未复制代码。
- VIA 的键帽配色主题 JSON 未复制；本项目的键帽配色按 NUT108 真机照片取色（`web/src/lib/keycapTheme.ts`）。

## 6. 商标

「WEIKAV」「LEKU」「NUT108」为各自权利人的商标，仅用于说明兼容对象。
本项目与厂商无隶属关系，也未获其背书。
