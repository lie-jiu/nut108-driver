# NUT108 完整驱动 — 设计方案

> 目标：不是"音乐律动小工具"，而是 **NUT108 的一体化驱动**：先对标[官方 NUT108 Web Driver](https://weikavnut108.hsgaming.cn/)，完成连接、改键、宏、灯效、逐键上色、休眠和配置方案，再叠加音乐律动、刷机与托盘常驻。
>
> 本文是设计稿，先定边界与顺序，再动手。

## 0. 结论摘要

| 问题 | 结论 |
|---|---|
| 有现成驱动能直接用吗 | **没有**。唯一形态接近的 DMLit 只适配 VEGA108，且它自己的适配电图明确写着"QMK/VIA 键盘别用 DMLit" |
| 要逆向私有协议吗 | **不用**。NUT108 是 QMK + VIA（协议 12），键位和灯效参数都有标准命令，比 DMLit 那套厂商私有协议省事得多 |
| 需要改固件吗 | **大部分不用**。灯效模式/亮度/速度/颜色、改键、逐键上色、休眠时间全部走现成通道；只有"实时读色""电量""连接方式"需要加命令（设计初稿口径；`0x2D`/`0x2E` 已在固件 69.1.0 落地并接入驱动，见 `baseline/m8-firmware-ext.md`） |
| 外壳怎么做 | **Rust + Tauri 2（WebView2）+ React + React Three Fiber**，3D 键盘使用 Three.js；便携 exe 目标 ≤25 MB。详见 [plan.md](plans/plan.md) |
| 和 VIA 什么关系 | **基础配置自己做，但保持 VIA 协议兼容**；VIA 定义提供布局/键码，并保留为高级配置与排障工具 |
| 工作量重心 | v0.1 在 **官方功能对标 + 写后读回 + Profile 状态管理**；音频与刷机后置 |

## 0.1 技术栈定案（2026-11-29）

定为 **Rust 核心 + Web 前端**：`hidapi` 2.6 + `wasapi` 0.28（Windows WASAPI 回环）/ `pulse.rs`（Linux `parec`）+ `rubato` 5.1（重采样）+ `realfft` 3.5 + `tauri` 2.13；GUI 现行是 React 19.3 + TypeScript 7 + **Tailwind v4 + Radix UI** + React Three Fiber 9.8（Mantine 9.8 是 2026-12-05 前的历史选型，已替换），Rust 独占设备逻辑，便携 exe 目标 ≤25 MB。v0.3 的 DFU 用 `nusb` 0.2.9 做 USB 传输，WB32 私有命令层按官方 Apache-2.0 工具移植（标准 DFU 栈不适用，见 plan.md D7 / baseline/m8-dfu.md）。

工具链以 **Rust 1.94 / edition 2024** 为最低版本（tauri-plugin-dialog 2.9 / tauri-plugin-fs 2.8 要求 Rust 1.94；开发用 stable 1.100+），`Cargo.lock` 与 `pnpm-lock.yaml` 都必须提交。前端现行组合为 React 19.3 + R3F 9.8 + Drei 10.7 + Three 0.187 + Tailwind v4 + Radix UI + Vite 8 + TS 7（Mantine 9.8 已下线）；VIA 的 React 18/R3F 8 只作移植参考，不再作为版本基线。

各路回环方案都查过，结论是**每门语言都有轮子，不该由它决定选型**：

| 语言 | 回环 | HID | 判语 |
|---|---|---|---|
| Rust | `wasapi`（MIT，系统回环）+ `rubato`（重采样） | `hidapi` | **选定**：体积最小、无运行时；`flexaudio` 只留 feature spike |
| C# | `NAudio.WasapiLoopbackCapture` | `HidSharp` | 回环最省事，但单文件 70 MB 或需装 .NET |
| Go | `gen2brain/malgo` → `malgo.Loopback` | — | 可用，GUI 生态偏弱 |
| Electron/TS | `setDisplayMediaRequestHandler(audio:'loopback')` | WebHID | 可行但 150 MB |
| Python | `PyAudioWPatch`（比现用的 `soundcard` 稳） | `hidapi` | 现状，产物形态吃亏 |

详细 crate 清单、里程碑与风险见 [plan.md](plans/plan.md)。早期 Python 原型已删除（不可运行、已被 Rust 取代），其中仍然有用的协议与律动参数事实记在 [docs/README.md](README.md#已删除的历史代码python-原型)；完整协议与算法基准以 plan 中固定的官方页面和固件 commit 为准。

## 1. 先看轮子

| 项目 | 语言 / 形态 | 能不能用 | 值得借鉴的 |
|---|---|---|---|
| [MoChaPF/DMLit](https://github.com/MoChaPF/DMLit) | Python + pywebview，MIT | **不能直接用**：协议层是 VEGA108 逆向出来的 `0xAA` 私有帧，且适配指南第 1 节写着 QMK/VIA 键盘不适用 | 整体形态：`app.py`(HID+状态) + `index.html`(界面) + `layout.json`(键位)；托盘常驻、最小化自动暂停、`state.json` 记忆、PyInstaller 打包（`collect_data_files('webview')`，否则 `window.pywebview.api` 是空对象） |
| [CalcProgrammer1/KeyboardVisualizer](https://github.com/CalcProgrammer1/KeyboardVisualizer) | C++/Qt，607★ | 不能：只驱动 OpenRGB 支持的设备，我们的自定义固件不在设备库里 | 频谱柱渲染、多设备抽象 |
| [zzeneg/qmk-hid-host](https://github.com/zzeneg/qmk-hid-host) | Rust，78★ | 不相关：只做时间/音量/媒体/天气，**没有灯效** | Rust + egui 的托盘形态 |
| [pk-vishnu/lazersync](https://github.com/pk-vishnu/lazersync) | Python，5★，WIP | 思路相同但功能更浅：只发"每段亮几行"，无 GUI、无配色、无 delta | 验证了 Python + FFT + raw HID 这条路可行 |
| [kolbenhans/audio-visualizer-gui](https://github.com/kolbenhans/audio-visualizer-gui) | Rust/egui | 不能：走 VIA/Vial 的 `key_colors` 模块，音频靠 Linux 的 `pactl/parec`，Windows 无采集 | 功能分组方式（音频 / 壁纸取色 / 屏幕取色） |
| [lie-jiu/nut108-via](https://github.com/lie-jiu/nut108-via) | JSON | **直接用**：109 键的 `row,col` + `x/y/w/h` + 键码表 + 自定义键码，正是界面需要的键位数据 | 键位页的数据源，不用手画 |
| SignalRGB + qmk2srgb | 商业软件 | 不能：不认识我们的 `0x29` compact / `0x2A` 帧提交 / `0x2B` 电平扩展。旧「200 包/s 带宽墙」已由 2026-11-30 实测推翻（1000 包/s 零丢包），不作为拒绝理由 | — |

一句话：**外壳可以照着 DMLit 做，协议层反而是我们自己最熟的部分。**

## 2. 为什么 NUT108 比 DMLit 好做

DMLit 给 VEGA108 做适配，要在厂商网页驱动里注入钩子抓 HID 包，再猜 `0xAA + cmd + len + addr` 的字段含义。NUT108 不需要：

| 需求 | 通道 | 状态 |
|---|---|---|
| 读/写全部层的键位 | VIA `id_dynamic_keymap_get_keycode = 0x04` / `set = 0x05` | 已验证非零键位可导出/回写；新实现必须覆盖 5×147 全部槽位（含零键码）并 diff=0 |
| 灯效模式 / 亮度 / 速度 / 颜色 | VIA custom channel `0x07`，`channel = 3`（rgb_matrix），`value_id` 1/2/3/4 | 固件里现成（`quantum/via.c: via_qmk_rgb_matrix_command`） |
| 逐键上色（持久） | 厂商 `rgb_record` 模块 + VIA custom channel（`id_rgbrec_channel / data / buffer`） | 固件里现成，`nut108_rgb.py` 已在用 |
| 休眠时间 | VIA custom channel `id_sleep_timeout = 0x01` | 固件里现成 |
| 音乐律动 / 任意逐灯动画 | 我们自己的 `0x21–0x2B`（含 compact / 帧提交 / 频段电平） | 已实现（固件 69.0.2） |
| 实时读色 / 电量 / 连接方式 | 无标准通道 | **需加固件命令**：方案与线格式见 [baseline/m8-firmware-ext.md](baseline/m8-firmware-ext.md)，`0x2D`/`0x2E` 已在固件 69.1.0 落地并接入驱动 |

## 3. 能力矩阵（DMLit 功能 → NUT108 实现）

| DMLit 功能 | NUT108 怎么做 | 要改固件 |
|---|---|---|
| 固件灯效 19 种 | QMK `rgb_matrix` 自带 30+ 种（另加我们的 `SIGNALRGB`），VIA channel 3 / value 2 设模式 | 否 |
| 亮度、速度、颜色 | VIA channel 3 / value 1、3、4 | 否 |
| 方向 | VIA 通道**不暴露** `rgb_matrix_config.flags` | 是（加命令）或不做 |
| 音乐律动（柱状/火山/彩虹波/脉冲） | 已有 `audio` 引擎，21 段 + compact；多形态只是渲染函数不同 | 否 |
| 单键改色（持久） | `rgb_record` 走 EEPROM | 否 |
| 单键改色（临时/动画） | RAM 流式 `0x24`，30 fps | 否 |
| 单键改键 | VIA 0x04/0x05，整层写 | 否 |
| 宏 | QMK `0x0C–0x0F`（macro count / buffer size / get / set） | 否，但需先确认 EEPROM 剩余空间 |
| 休眠时间 | VIA custom channel `id_sleep_timeout` | 否 |
| 实时读色（预览当前灯色） | QMK 没有读回命令，但 `rgb_matrix_ws2812_array` 是全局符号 | 是：`0x2D` 按 130 逻辑灯读，直接复用该缓冲，**零新增 RAM**；已随 69.1.0 落地（CLI `colors` / GUI 只读色条） |
| 电量 | `module.h` 导出 `md_getp_bat()`（0–100）与 `md_inquire_bat()`；模块经 `MD_REV_CMD_BATVOL(0x5C)` 回报 | **可做**：`0x2E` 返回电量。注意接管期 `housekeeping_task_user` 被短路，查询里必须自己补 `INQVOL` |
| 有线 / 2.4G 识别 | `wireless_get_current_devs()` + `get_transport()` + `md_getp_state()` | 是：`0x2E` 一次返回 `devs`/`transport`/`md_state`；蓝牙无 raw HID 通道，UI 按不支持处理 |
| 状态记忆 / 托盘 / 自启 | 纯主机侧 | 否 |
| 固件升级 | WB32 私有 DFU（vendor class + bulk），`nusb` 传输 + 命令层移植；需 WinUSB 驱动（见 baseline/m8-dfu.md） | 否 |

> 结论：**先做"不用改固件"的 80%**，固件命令留到最后一批，避免协议和 UI 同时动。

## 4. 架构

```
crates/
  nut108-core/     VIA 协议（0x01–0x13、custom channel）+ srgb 协议（0x21–0x2F）+ 索引映射与灯表常量
  nut108-runtime/  hidapi 适配、专用 actor 线程、设备租约、ProfileStore、快照/事件
  nut108-audio/    Windows WASAPI / Linux parec 回环采集 + FFT + 21 段分析 + 配色（不认识 HID）
  nut108-cli/      probe / keymap / macro / light / rgb / sleep / status / colors / raw / watch / profile / rhythm / snake / dfu
  nut108-ipc/      双进程 RPC / 事件 / 灯色帧（Windows 命名管道，Linux Unix socket）
  nut108-daemon/   nut108d：设备会话、托盘、单实例、配置与音频线程
  nut108-app/      Tauri 2 界面壳：只做 commands/events 到 IPC 的转发，不含设备逻辑
  nut108-wininput/ Windows 物理键取数（贪吃蛇放苹果）
web/               React 19 + TypeScript 7 + Vite 8 + Tailwind v4 + Radix UI + R3F 9 3D 键盘
```

关键约束：

- **所有 raw HID 请求串行化**，由单一设备 actor 持有句柄；`hidapi` 是阻塞 API，actor 跑在专用 OS 线程，不用 async 假装可取消。
- CLI 与 GUI 都通过 `nut108-runtime` 的 RuntimeClient 发请求；**CLI 不经过 Tauri**，JS 不直接访问 HID。
- 写事务（备份→写入→读回→提交）是 actor 的单条命令；`Servicing` 期间不处理普通命令，所有出口都保证离开该状态。
- Rust 下发 `KeyLayout` / `KeyVisual`，3D 与 2D 共用布局；前端只回传选中键、层和草稿。
- 改键、宏、灯效、RGB record 都进入 `Servicing` 独占状态，关键写入后读回。
- v0.1 四记录 RGB 可读，只有固件渲染用的记录 0 可写（1/2/3 只读）；147 个矩阵槽位、130 颗逻辑灯、109 个键帽使用不同类型隔离。
- GUI 与 CLI 通过 `std::fs` 独占文件锁（必要时命名互斥量）竞争设备租约；未持有者返回 `DeviceBusy`，不允许并发收发 HID。
- v0.2 单页工作台无页面跳转，切出律动模式不自动停律动；要交还固件灯效需用户手动停止（或托盘退出/断开连接时自动停止并发 `0x26`）。
- 降低后台占用（plan.md D15/D16）：关窗只退出界面进程，设备会话与律动留在 `nut108d` 继续（托盘归守护进程）；用户显式开启开机自启且 `startup_mode=rhythm` 时启动即律动；静音/暂停/断连即停 WASAPI 采集与推流，窗口最小化可继续，只有托盘「退出」才结束并发 `0x26` 交还固件。
- **CLI 与 GUI 共用同一个 runtime**；CLI 的每个子命令都对应 GUI 的一个动作，保证两条路行为一致。

## 5. 页面

v0.1 对标官方 Web Driver 的四个主模块，不再把配置类页面全部交给 VIA：

| 页 | 内容 | 版本 |
|---|---|---|
| 改键 | VIA 风格 3D 键盘、层切换、键码分类、拖放/点选赋值、自定义键码、2D 精确模式 | v0.1 |
| 灯效 | 官方效果列表、亮度/速度/颜色、3D 逐键 HS 预览与编辑、保存 | v0.1 |
| 宏 | 宏动作、延迟、录制、导入/导出、写入 | v0.1 |
| 配置/其他 | 配置方案、设备版本、休眠、EEPROM 重置、厂商 `0x21` 只读识别 | v0.1 |
| 律动 | 回环设备、gain/desat/fps、21 段电平、包/s 统计（单页重构后为底栏 `rhythm` 模式，不再是独立页） | v0.2 |

配置方案是主机侧数据，不冒充固件槽位；原生版存 `%APPDATA%`，支持官方 JSON 导入导出，并绑定 VID/PID、矩阵、层数和固件类型。Profile 应用失败停在首个阶段并保留备份，由用户手动恢复，不自动回滚。所有写操作都走同一 runtime，并在关键操作后读回。

3D 首版优先移植 VIA 的键帽/外壳几何与 UV（只搬渲染层，Redux 接线重写；见 plan.md §5.2），或自写 `RoundedBox + CanvasTexture Atlas`；109 键合并几何/InstancedMesh，懒加载并按需渲染，WebGL 失败时退回 2D；复用 VIA App 的 GPL 代码或资产必须保留版权与许可声明。

## 6. 里程碑

已重排为 Rust 阶段的 **M0–M8**（M1 拆为 fake 与实机两段），含官方功能对标、协议、写后读回、Profile 与发布验收 —— 见 [plan.md §10](plans/plan.md)。

一句话顺序：**官方基线快照 → VIA 协议 → 改键/宏 → 灯效/RGB/休眠 → 四模块 GUI → v0.1 发布 → 音频律动 → 刷机与固件扩展**。

## 7. 风险

1. **EEPROM 磨损**：`rgb_record` 是持久写，每次上色都在写 flash。v0.1 的 3D 预览只改本地草稿，没有“仅本次推流”的持久通道；“应用并保存”写记录 0 前必须二次确认并显示格数。
2. **HID 被占用**：VIA 或另一个驱动/CLI 进程占用设备时写入会失败。v0.1 用 `std::fs` 独占文件锁（必要时命名互斥量）保证单进程访问，未取得租约直接返回 `DeviceBusy`，提示关闭占用者，不并发重试。
3. **电量/无线通道（初稿风险，已关闭）**：`md_*` 无线模块的电源管理命令当时没有文档；2026-12-02 已确认 `0x2E` 可返回电量/连接方式，蓝牙无 raw HID、USB 有线电量不可信，见 `baseline/m8-firmware-ext.md`。
4. **方向参数**：QMK VIA 通道不暴露 effect flags，要做只能加命令，收益低，先不做。
5. **工具链与打包**：Rust 最低 1.94（tauri-plugin-dialog 2.9 / tauri-plugin-fs 2.8 要求），CI 同时验证 1.94 与 stable；前端固定 React 19/R3F 9 兼容组并提交锁文件。Tauri 需 WebView2 运行时（Win10 1803+ 普遍自带），缺失时引导安装；`hidapi` 默认走 C 编译链，CI 用 `windows-latest` 自带 MSVC；`windows-native` 可去 C 链，但 #189 未修，暂不默认。回环首选 `wasapi`，`flexaudio` 只做 spike，用 trait 隔离。
6. **键位与灯索引**：`nut108-via-v3.json` 第 6 行有 21 个 `h: 0.5` 伪键（侧灯条占位），渲染时不能当真键；同时 RGB record 是 147 个矩阵槽位、流式是 130 颗逻辑灯、键帽是 109 个。三套索引必须用类型隔离，映射表随 fixture 测试。
7. **协议命令号冲突**：`0x21` 在 SignalRGB 固件是 `GET_QMK_VERSION`，在官方 Other 页是厂商设置。v0.1 只做只读识别，按 `firmware_kind` 分流，确认前不提供写入口。

## 8. 不做的事

- 不 fork DMLit 代码库（协议层 100% 不同，fork 后同步上游成本高于收益）；只参考结构与交互，MIT 允许，注明来源。
- 不做纯浏览器版驱动：浏览器里 `getDisplayMedia` 要用户每次手点共享屏幕，体验倒退。Electron 虽能静默回环（`audio:'loopback'`），但 150 MB 的体积换不来什么，Rust 壳更划算。
- 不无限复刻 VIA 的高级功能；v0.1 只对标官方 Web Driver 的日常配置范围，额外高级设置仍可使用 VIA。
