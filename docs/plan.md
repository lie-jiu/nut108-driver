# 实施计划（Rust）

> 更新：2026-11-28。方向修正：**先移植官方普通驱动，再叠加音乐律动**；许可采用 **GPL-3.0**，GUI 使用 **Tauri 2 + React + React Three Fiber** 实现 VIA 风格 3D 键盘。
>
> 当前状态：**计划阶段，M0 尚未开始**。仓库内只有文档和 Python 骨架，没有 Cargo 工作区、Rust 源码、测试或 CI。
>
> 文档优先级：本文件 > 官方 Web Driver 的功能/交互基线 > 固定 commit 的固件协议与参考实现 > [design.md](design.md) 中的早期方案。若冲突，以本文件为准并同步修订 design.md。

## 0. 一句话结论

先做一个能替代官方 Web Driver 日常使用的 **NUT108 基础驱动**：连接、改键、宏、灯效、逐键上色、休眠和配置方案都要有；做到功能与交互对标后，再增加音频律动和刷机。

- v0.1：官方基础驱动原生版，四个主模块——改键、灯效、宏、配置/其他；改键与灯效使用 VIA 风格 3D 键盘。
- GUI：Tauri 2 + React + TypeScript + React Three Fiber；Rust 负责 HID、协议、设备 actor 和配置安全，JavaScript 不直接访问 HID。
- v0.2：音乐律动，复用已有设备 actor 和灯效状态机。
- v0.3：DFU 刷写/回滚、开机自启与固件扩展。
- 在 M1 实机 spike 完成前，不承诺具体工期。

## 1. 产品目标与版本范围

### 1.1 v0.1 目标

1. 用户不再需要打开浏览器和 VIA 才能完成日常配置。
2. 官方 Web Driver 的改键、灯效、宏、配置方案都有原生实现。
3. 所有写操作可读回验证，破坏性操作有备份和二次确认。
4. CLI 与 GUI 共用同一协议、状态机和错误语义。
5. 保持 VIA 协议兼容；VIA 仍可作为高级配置工具，但不是基础流程的外部依赖。

### 1.2 非目标

- v0.1 不做音乐律动、音频采集和 FFT。
- v0.1 不做 DFU 刷写/回滚。
- 本仓库采用 GPL-3.0，可在遵守 GPL 的前提下参考或复用 [VIA App](https://github.com/the-via/app) 的代码与资产；第三方品牌、图片和字体仍需单独核对授权。
- 不在 v0.1 承诺 2.4G、蓝牙、macOS 或 Linux。
- 不把“进程返回成功”当作设备写入成功；关键操作必须读回。

### 1.3 版本范围

| 版本 | 内容 |
|---|---|
| **v0.1 基础驱动** | Windows 11 x64、USB 有线；连接与设备信息；5 层改键；宏编辑；灯效模式/亮度/速度/颜色；4 通道逐键静态上色；休眠；配置方案导入导出；VIA 风格 3D 键盘；托盘与单实例 |
| **v0.2 音乐律动** | 系统输出回环、2048 点 FFT、21 段分析、compact 推流、律动页 |
| **v0.3 维护功能** | WB32 DFU 刷写/回滚、开机自启、固件读色/连接方式/电量扩展 |

## 2. 官方功能对标矩阵

官方入口：[Softwares & Firmwares](https://weikav.com/waikv-software/) → [NUT108 Online Driver](https://weikavnut108.hsgaming.cn/)。以下矩阵来自官方页面与其公开前端资源的只读分析；M0 会保存功能清单和交互记录。本仓库为 GPL-3.0，复用 [VIA App](https://github.com/the-via/app) 的 GPL 代码或资产时必须保留其许可与版权声明。

| 模块 | 官方已有能力 | v0.1 原生验收 |
|---|---|---|
| 连接 | WebHID 选择/连接设备，显示产品名，监听拔插 | hidapi 枚举、连接、断开重连、设备信息；错误提示明确 |
| 改键 | 层切换、键码分类、拖放/指定键码、自定义键码、配置方案 | 5 层 7×21 键位读取/写入；3D 键盘选中/赋值；写后读回；支持 QMK 常用键码与宏/层键 |
| 宏 | 宏列表、按键动作、延迟、导入/导出、写入宏缓冲 | 宏 count/buffer 查询；动作编辑；官方字节格式对拍；写后读回 |
| 灯效 | 官方效果列表、亮度、速度、颜色、逐键颜色、保存 | 效果/亮度/速度/颜色读写；3D 键盘逐键 HS 预览与编辑；4 通道保存与读回 |
| 休眠 | 读取/设置休眠时间 | 读写 custom channel 0 / value 1，并显示当前值 |
| 配置方案 | 3 个默认方案，自定义方案最多 10 个，重命名/复制/删除/导入/导出/应用 | 原生 ProfileStore；JSON 兼容官方导出格式；应用前校验并写后读回 |
| 其他 | 版本信息、EEPROM 重置、厂商 `0x21` 开关 | 显示真实版本；重置需备份+确认；`0x21` 行为实测后命名 |

重要事实：

- 官方“配置方案”保存在浏览器 `localStorage`，不是固件里的 10 套配置；原生版改存 `%APPDATA%`。
- 官方网页暴露了 `jumpToBootloader()` 方法，但没有证据表明网页有完整刷机流程；DFU 不列入 v0.1。
- 官方灯效列表来自按 VID/PID 加载的 JSON；v0.1 必须固定数据版本，不能把当前看到的 20 个效果名硬编码后就永久不再维护。

## 3. 固定参考基线

### 3.1 官方驱动

- 官方软件页：<https://weikav.com/waikv-software/>
- 官方 Web Driver：<https://weikavnut108.hsgaming.cn/>
- 3D 交互参考：[the-via/app](https://github.com/the-via/app) @ `75a7275fd4e13b20f6d646583c5b6cbac8a9e92d`，GPL-3.0。
- VIA 3D 技术基线：React 18、Vite、Three.js、`@react-three/fiber`、`@react-three/drei`、`@react-spring/three`；键帽文字/颜色使用 CanvasTexture，外壳与键帽来自 GLB/几何体。
- 分析日期：2026-11-28
- M0 记录：页面 build ID、四个主模块、控件清单、配置 JSON 结构、宏 JSON 结构、错误文案分类、3D 交互与性能参数。
- 记录行为与协议；本仓库为 GPL-3.0，可复用 GPL 兼容的 VIA 代码/资产，但必须保留版权与许可声明，第三方品牌素材另行核对。

### 3.2 固件与主机脚本

- 固件仓库：`lie-jiu/nut108-signalrgb`
- 基准 commit：`2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb`
- 流式协议：[docs/protocol.md](https://github.com/lie-jiu/nut108-signalrgb/blob/2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb/docs/protocol.md)
- 律动参考：[tools/nut108_stream.py](https://github.com/lie-jiu/nut108-signalrgb/blob/2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb/tools/nut108_stream.py)
- 逐键上色：[tools/nut108_rgb.py](https://github.com/lie-jiu/nut108-signalrgb/blob/2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb/tools/nut108_rgb.py)
- 键位导出：[tools/nut108_via_dump.py](https://github.com/lie-jiu/nut108-signalrgb/blob/2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb/tools/nut108_via_dump.py)
- 刷机参考：[tools/nut108_flash.py](https://github.com/lie-jiu/nut108-signalrgb/blob/2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb/tools/nut108_flash.py)

M4 前再固定 `nut108-via` 的 commit、布局 JSON 与 keycode 表版本。当前 `prototypes/python/` 只是历史骨架，不是完整协议真相来源。

## 4. 决策与工程默认

| ID | 决策 | 结论 |
|---|---|---|
| D1 | 首发方向 | **已确认：先做官方基础驱动，音频律动后置** |
| D2 | 连接方式 | **已确认：v0.1 仅 USB 有线**；2.4G/蓝牙后续实测 |
| D3 | 最低系统 | 工程默认：v0.1 Windows 11 x64；Windows 10 22H2 复测后再加入 |
| D4 | 配置位置 | 工程默认：`%APPDATA%\nut108-driver`；显式 `--portable` 时放程序目录 |
| D5 | EEPROM 重置 | 工程默认：默认隐藏；进入前强制备份、输入确认、写后全量校验 |
| D6 | 音频回退 | v0.2 再定：无 compact 时每次询问，非交互默认中止 |
| D7 | DFU | v0.3 单独里程碑；调用官方 `wb32-dfu-updater_cli`，不自动下载未知固件 |
| D8 | 项目许可 | **已确认：GPL-3.0**；复用 VIA 代码/资产保留许可与版权声明 |
| D9 | GUI 与 3D | **已确认：Tauri 2 + React + TypeScript + R3F**；Rust 独占 HID/runtime，3D 只负责展示与交互 |

## 5. 架构与仓库结构

### 5.1 依赖

| 用途 | crate | 计划版本 | 说明 |
|---|---|---|---|
| HID 收发 | `hidapi` | 0.6 | Windows 内置 C 源码；transport 放 runtime |
| 系统音频回环 | `flexaudio` | 0.2 | v0.2 使用；M0 只做编译 spike |
| 备选回环 | `wasapi` | 0.19 | 同一 capture trait 隔离 |
| FFT | `realfft` | 3.5 | v0.2 使用 |
| CLI | `clap` | 4 | 设备诊断与脚本化基线 |
| 配置/状态 | `serde` + `serde_json` | 1 | ProfileStore、备份、schema version |
| 错误 | `thiserror` | 2 | 协议、设备、配置、音频分类 |
| 日志 | `tracing` + `tracing-subscriber` | 0.1 / 0.3 | 默认 info，debug 可诊断 |
| 窗口 + 托盘 | `tauri` | 2 | WebView2；不捆绑 Python/Electron |
| 单实例 | `tauri-plugin-single-instance` | 2 | 二次启动唤起主窗口 |

MSRV 1.85、edition 2024。便携 exe 目标 **≤25 MB（含 React 与 3D 资源）**，M5 实测记录；不捆绑语言运行时，但依赖系统 WebView2。

### 5.2 前端与 3D 技术栈

| 用途 | 选型 | 说明 |
|---|---|---|
| 前端框架 | React 18 + TypeScript + Vite | 与 VIA App 技术基线一致，便于复用交互经验 |
| DOM 组件 | Mantine | 表单、弹窗、标签页、通知；3D 键盘单独实现 |
| 3D 渲染 | Three.js + `@react-three/fiber` | WebGL 场景、键帽、拾取、灯光 |
| 3D 工具 | `@react-three/drei` | PresentationControls、RoundedBox、Html、加载与相机工具 |
| 3D 动效 | `@react-spring/three` | 悬浮、按压、选中与页面切换 |
| 前端状态 | Zustand | 只存 UI 草稿与视图状态；设备真相以 Rust runtime 事件为准 |
| 前后端桥接 | Tauri commands / events | 使用 serde 类型；JS 不直接调用 hidapi 或读写 HID |
| 构建工具 | Node.js + pnpm | 仅开发/构建需要，不随安装包分发 |

3D 首版优先使用 `RoundedBox + CanvasTexture Atlas`，不依赖外部 GLB；若复用 VIA 的 GLB 或组件，按 GPL-3.0 保留声明并记录来源。

### 5.3 仓库结构

```text
nut108-driver/
  Cargo.toml
  rust-toolchain.toml
  rustfmt.toml
  clippy.toml
  crates/
    nut108-core/        VIA/SRGB 协议、键码表、宏 codec、灯表、错误、transport trait
    nut108-audio/       v0.2：capture、FFT、21 段分析、配色
    nut108-runtime/     hidapi 适配、设备 actor、ProfileStore、共享状态
    nut108-cli/         probe / keymap / macro / light / rgb / sleep / profile
    nut108-app/         Tauri commands/events、托盘、单实例
  web/                 React + TypeScript + Vite
    src/features/       keymap / lighting / macro / profiles
    src/components/     keyboard3d / controls / dialogs
    src/lib/            tauri bindings、UI store、layout types
  fixtures/
    via/                键位、宏、灯效、RGB record 逐字节样本
    profiles/           官方配置方案 JSON 样本
    audio/              v0.2 固定 PCM 与期望输出
  prototypes/python/   历史骨架；不再扩展
  THIRD_PARTY_NOTICES  VIA/前端/3D 依赖与资产来源
  docs/
```

### 5.4 核心类型

- `Keymap { layers, rows, cols, keycodes: Vec<u16> }`
- `MacroBuffer { count, capacity, bytes }`
- `LightingState { effect, brightness, speed, color }`
- `RgbRecord { channel, cells: [HsColor; 147] }`，HS 而非 RGB
- `Profile { id, name, keymap, macros, lighting, rgb_record, sleep_timeout }`
- `KeyLayout { keys: Vec<KeyLayoutItem>, width, height }`，供 3D 与 2D 共用
- `KeyVisual { keycode, label, hs_color, selected }`，3D 只消费展示数据
- `DeviceInfo { path, product_name, vid, pid, protocol, firmware_version }`

### 5.5 线程所有权与状态

```text
CLI / React → Tauri command → 设备 actor → hidapi → 键盘
设备 actor  → Tauri event   → React store → DOM / R3F 3D
```

- 只有一个 actor 能读写 HID；React 与 3D 场景不直接访问 `hidapi`。
- Rust 下发 `KeyLayout` / `KeyVisual` / `DeviceInfo`；前端只回传选中键、层、草稿和用户命令。
- 控制命令串行；停止、断连、模式切换优先。
- `Servicing` 状态用于改键、宏、RGB record、EEPROM 重置等独占操作。
- v0.2 音频帧使用容量 1 的 latest-wins 通道，不加入 v0.1 关键路径。

状态：`Disconnected → Connecting → Ready ↔ Servicing`；断连回 `Disconnected`，指数退避重连；破坏性写不自动重放。

## 6. v0.1 协议契约

### 6.1 传输

| 项 | 值 |
|---|---|
| USB ID | `342D:E554` |
| 接口 | usage page `0xFF60`，usage `0x61` |
| 报告 | 32 字节，无 report ID |
| 主机写 | 33 字节：`0x00 + 32` 负载，不足补零 |
| 主机读 | 32 字节 |
| 查询超时 | 初值 300–400ms，按官方行为校准 |
| 响应 | 严格 32 字节，`response[0]` 匹配请求命令 |

VIA `0xFF` 为 unhandled，`0xFE` 为 error，均不能当作成功。只读查询最多重试 2 次；键位、宏、RGB record 写不盲目重试，必须读回。

### 6.2 命令表

| 命令 | 用途 | v0.1 用途 |
|---|---|---|
| `0x01` | VIA 协议版本 | 握手 |
| `0x02` / `0x03` | keyboard value 读写 | 固件版本等设备信息 |
| `0x04` / `0x05` | 单键 keycode 读写 | 慢速兼容与写后校验 |
| `0x07` / `0x08` | custom set/get | 灯效、RGB record、休眠 |
| `0x09` | custom save | 保存灯效/RGB record |
| `0x0A` | EEPROM reset | 高风险，默认隐藏 |
| `0x0B` | bootloader jump | 本固件未确认可用，v0.1 不调用 |
| `0x0C`–`0x0F` | macro count/size/get/set | 宏编辑 |
| `0x10` | macro reset | 宏写入前清空 |
| `0x11` | layer count | 读取实际层数 |
| `0x12` / `0x13` | keymap buffer 读写 | protocol ≥8 的快速整层读写 |
| `0x21` | 厂商 conflict get/set | 官方 Other 设置，实测后命名 |

### 6.3 改键

- 矩阵 7×21，实际层数通过 `0x11` 读取，最大按 5 层设计。
- protocol ≥8：`0x12/0x13` 缓冲区每包最多 28 字节，即 14 个 keycode。
- 偏移：`layer * rows * cols * 2 + key_index * 2`，keycode 大端。
- protocol 7：退回 `0x04/0x05` 单键读写。
- 首版支持官方常用键码分类、层键、宏键和 `CUSTOM(n)`；键码解析器需要 golden vectors。
- 每次应用整层后读回并 diff；单个键拖放也读回该键。

### 6.4 宏

- `0x0C` 获取数量，`0x0D` 获取 16 位缓冲容量。
- `0x0E` 按偏移读取，`0x0F` 按最多 28 字节块写入。
- 官方编辑器支持 keydown/keyup/delay 与宏 JSON 导入导出。
- 官方宏字节编码含版本差异，M2 必须从固定样本提取 codec 并逐字节对拍，不能凭 VIA 文档猜。
- 写入流程：读取容量 → `0x10` reset → 分块 `0x0F` → 写结束符 → 读回 diff。

### 6.5 灯效与逐键上色

**标准灯效**

- custom channel 3：value 1 亮度、2 效果、3 速度、4 颜色。
- 保存：`0x09, channel=3`。
- 效果列表来自固定版本 JSON；UI 显示官方名称与效果编号。

**RGB record**

- custom channel 0：value 2 通道、3 单键 HS、4 批量 HS buffer。
- 4 个通道，每通道 7×21 = 147 个矩阵位置。
- 每位置 2 字节，EEPROM 顺序 `[S, H]`；`0x0000` 黑，`0x0101` 白。
- 偏移：`(channel * 147 + row * 21 + col) * 2`。
- 批量包最多 26 字节，即 13 个连续位置。
- 保存：`[0x07, 0x00, 0x02, 0x00]`。
- 默认只操作通道 3，避免覆盖原厂 0/1/2 图案；切换通道需明确提示。
- 写后读取 HS 并 diff；V 由全局亮度决定，UI 必须说明这一限制。

**休眠**

- `[0x08, 0x00, 0x01]` 读取，`[0x07, 0x00, 0x01, value]` 写入。
- 保存行为按官方实现确认，不擅自假定。

### 6.6 配置方案

- 官方默认 3 套，自定义最多 10 套；原生版保留相同数量语义。
- Profile 是主机侧数据结构，不是固件槽位。
- 导入/导出 JSON 必须带 `format`、`version`、设备身份和时间。
- 应用 Profile 的顺序：停流 → 校验 → 备份当前 → 写键位 → 写宏 → 写灯效/RGB → 写休眠 → 全量读回。
- 任一失败不更新“当前方案”指针，保留备份与首个失败位置。

## 7. 各模块实施细节

### 7.1 改键

- 布局数据来自 `nut108-via`，固定 commit。
- 21 个 `h: 0.5` 的侧灯伪键不当真键渲染。
- UI 以 3D 键盘为主画布，支持层切换、悬停/选中、键码搜索/分类、拖放或点选赋值、重置层；保留 2D 精确编辑模式。
- CLI 提供 `keymap dump/apply/diff/reset-layer`，便于自动化和刷机前备份。

### 7.2 宏

- 宏动作模型：`KeyDown` / `KeyUp` / `Delay` / `Text`（若官方编码支持）。
- 编辑器支持新增、删除、排序、延迟、录制、导入/导出。
- 文本输入先确认官方编码；不支持的能力明确隐藏，不伪造。
- CLI 提供 `macro dump/apply`，应用前显示容量与将覆盖的宏数量。

### 7.3 灯效

- 效果卡片列表 + 亮度/速度/颜色控件。
- 滑条拖动时只预览，松开后写设备并保存，避免高频 EEPROM 写。
- 当前效果、亮度、速度、颜色均从设备读取，不只看本地缓存。

### 7.4 逐键上色

- 使用真实键盘布局渲染 3D 键帽与 7×21 2D 编辑格子，两者共享同一 HS 草稿。
- 支持单键、框选、行/列、渐变、取色、清空；3D 负责预览，精确批量编辑保留 2D 模式。
- 编辑是本地草稿；“应用并保存”才写 EEPROM。
- 写前显示通道、写入位置数和磨损提示；写后读回。

### 7.5 配置方案

- 列表、重命名、复制、删除、导入、导出、应用。
- 默认方案不可删除，数量上限 10。
- 应用前展示差异摘要；当前方案与设备实际状态不一致时显示“未应用/有修改”。

### 7.6 其他

- 设备页显示产品名、VID/PID、VIA 协议、固件版本、连接状态。
- EEPROM 重置默认隐藏，入口需备份、二次确认和恢复指引。
- 厂商 `0x21` 开关先做协议 spike，确认含义后再决定是否进入 UI。

### 7.7 3D 键盘与 GUI

**使用范围**

- 改键页：3D 键盘作为主画布，支持层切换、悬停、选中、点选/拖放赋值。
- 灯效页：同一个 3D 键盘显示 HS 颜色预览，支持单键取色与框选提示。
- 宏页、配置页、设备信息保留 DOM 控件，不把所有交互塞进 WebGL。

**布局与数据**

- Rust 从固定版本的 `nut108-via` 布局生成 `KeyLayout`，包含 x/y、宽高、旋转、矩阵坐标与逻辑灯索引。
- 21 个侧灯伪键过滤出真实键位；3D 与 2D 共用同一份布局，避免两套坐标漂移。
- 前端只发送 `layer / selected_key / draft`，由 Tauri command 进入 runtime；写设备成功后再更新真实状态。

**渲染与性能**

- R3F 场景懒加载，先显示 DOM 骨架；首版使用 `RoundedBox + CanvasTexture Atlas`，不依赖外部 GLB。
- 键帽几何按尺寸分桶复用；文字与颜色绘制到图集，避免 109 个键帽各建一张 512×512 纹理。
- DPR 上限 1.5，阴影贴图 1024；空闲时 `frameloop="demand"`，交互动画使用 100–150ms spring。
- M4 记录首帧时间、交互帧率、内存与空闲 CPU；目标为交互 60fps、空闲 CPU <1%、内存 <150MB，不达标先降 DPR/阴影，不删功能。

**交互与可访问性**

- 3D 负责视觉拾取；精确赋值同时提供键码搜索和点选列表，避免拖放在 3D 中难以命中。
- WebGL 不可用或性能不足时自动切换 2D 键盘，不阻塞改键和灯效功能。
- 所有 3D 选中状态都有对应 DOM 标签与键盘焦点路径。

**GPL 复用**

- 复用 VIA App 的组件、GLB 或纹理时，在 `THIRD_PARTY_NOTICES` 记录来源、版权和 GPL-3.0；发布包附对应源码获取方式。
- 不复用来源不明的品牌图片、字体或模型。

## 8. v0.2 音频律动（后置）

基础驱动稳定后再实施，不占用 v0.1 关键路径。

### 8.1 固定算法

以固定 commit 的 `eff_audio()` 为唯一基准：

- 48kHz f32 双声道输出回环，混单声道取均值。
- 块长 **2048**，对称 Hann 窗，幅度按窗 RMS 归一化。
- 55Hz–16kHz 对数 21 段，段内频谱幅度 RMS。
- `FLOOR_DB=-78`，85 分位参考电平，attack 0.42，fall 0.60dB/帧。
- 三点平滑、凹陷填补、`max(v, prev*0.68)` 时间平滑。
- 固定位置色相、`desat` 控制饱和度、静音阈值 0.005。
- fixture 必须包含固定 PCM、21 段期望值和 RGB 期望值；数值容差 `0.01 + 2%`，RGB 每通道 ≤1。

### 8.2 推流

- compact：21 灯、3 包/帧，默认 30fps = 90 包/s。
- full：130 灯、15 包/帧，安全上限 10fps = 150 包/s。
- 工程预算 160 包/s；禁止 full 30fps。
- `0x24` 无成功响应，错误帧异步返回，必须由 actor 统一读取。
- 无 compact 时每次询问；非交互默认中止，只有显式参数允许 full 10fps。
- 暂停保持最后一帧；停止/退出发送 `0x26` 交还固件。

## 9. 数据与安全

### 9.1 状态与 ProfileStore

路径：`%APPDATA%\nut108-driver\`；`--portable` 时使用程序目录。

- `state.json` 保存窗口状态、当前 Profile、设备偏好，带 schema version。
- Profile 与备份使用独立文件，原子写入。
- 不存密钥；损坏 JSON 不覆盖原文件，保留 `.broken` 供诊断。
- 导入文件先校验格式、版本、矩阵、层数和设备身份。

### 9.2 备份

- 键位备份包含 5×7×21 全部槽位、协议/固件版本、可用唯一 ID 和 SHA256。
- 恢复写全部槽位，包括 0；旧脚本跳过 0 的问题必须修正。
- 宏、灯效、RGB record 也应纳入整机 Profile 备份。
- 刷机前备份为 v0.3 强制步骤。

### 9.3 破坏性操作

- EEPROM 重置、批量 RGB 写入、整层恢复、宏覆盖都必须有确认与读回。
- 写失败保留原状态备份，不宣称成功。
- 应用新 Profile 前自动备份当前状态。

## 10. 里程碑与验收

### M0 · 官方基线快照与工作区

**交付**

- 官方四模块功能清单、交互记录、配置/宏 JSON 样本、VIA 3D 技术记录。
- Cargo 工作区、toolchain/格式/lint、Windows CI。
- `hidapi` / Tauri / `flexaudio` 最小编译 spike。
- React/Vite/Tauri shell 与 R3F 单键盘 spike，验证 WebGL、懒加载和按需渲染。
- GPL-3.0、VIA 复用来源与第三方许可记录模板。
- 修正 Python 原型导入或明确标注不可运行。

**验收**

- 干净环境按文档构建，Rust 与前端 CI 全绿。
- 无硬件时协议测试使用 fake transport；3D spike 使用固定布局数据。
- R3F 场景可懒加载、按需渲染，WebGL 失败能退回 2D 骨架。
- 官方功能矩阵每项标为“已实现/计划实现/不移植”，不留下模糊项。

### M1 · VIA transport 与设备模型

**交付**

- VIA 握手、设备信息、命令队列、错误分类。
- `HidTransport` fake 与脚本化响应测试。
- USB 有线实机 spike，确认 protocol 12、5 层、宏容量、RGB record 通道。

**验收**

- 32 字节收发、错命令、短帧、超时、unhandled/error 测试通过。
- 实机 `probe` 返回正确 VID/PID、协议、层数、宏数量。
- 拔插回 `Disconnected`，不崩溃。

### M2 · 改键与宏

**交付**

- keymap buffer codec、慢速回退、键码解析器。
- `KeyLayout` / `KeyVisual` DTO 与固定布局 fixture，供 3D 和 2D 共用。
- macro count/size/read/write/reset codec。
- CLI `keymap` / `macro` 子命令。
- 官方样本 golden vectors。

**验收**

- 整层读取→修改→写回→diff = 0，包含零键码。
- 宏写入后读回字节完全一致。
- 键码别名、层键、宏键、自定义键码对拍通过。

### M3 · 灯效、RGB record 与休眠

**交付**

- 标准灯效读写与保存。
- 4 通道 HS 逐键模型、13 格连续分包、读回。
- 休眠读写。
- CLI `light` / `rgb` / `sleep`。

**验收**

- 效果、亮度、速度、颜色写后读回一致。
- 通道 3 全 147 格写入/读回一致，边界与连续块测试通过。
- 不写通道 0/1/2；磨损提示与保存确认生效。

### M4 · ProfileStore 与 Tauri 四模块

**交付**

- 改键、灯效、宏、配置/其他四个主页面。
- VIA 风格 3D 键盘：层切换、悬停/选中、键码预览、HS 上色、spring 动效、2D 回退。
- Profile 重命名/复制/删除/导入/导出/应用。
- 设备信息、托盘、单实例、状态记忆。
- 空状态、错误态、断连、确认框、危险操作文案。

**验收**

- 官方四模块功能清单逐项通过。
- 3D 键盘可准确选中全部真实键位；层切换、键码预览、HS 上色与 2D 状态一致。
- WebGL 失败或低性能时自动退回 2D，功能不丢失。
- Profile 应用后全量读回；失败保留备份。
- GUI 所有动作走 runtime，不绕过 actor；JS 不直接访问 HID。
- 1080p 与 125% 缩放可用，键盘焦点与标签完整。
- 记录 3D 首帧、交互帧率、内存与空闲 CPU；达到 7.7 的性能目标或记录降级方案。

### M5 · v0.1 打包发布

**交付**

- 便携 exe、MSI、SHA256、发布说明。
- WebView2 检测与安装提示。
- GPL-3.0 文本、第三方许可清单、VIA 复用声明与对应源码获取方式。

**验收**

- 干净 Windows 11 双击可用，无需开发工具链。
- DOM 外壳可交互目标 <1.5s；3D 场景懒加载，不阻塞连接与配置。
- 安装/升级/便携/卸载验证。
- 记录 exe/MSI 体积，目标 exe ≤25MB；超限先分析资源与依赖，不删 GPL/许可文件。
- 发布包不含源码、密钥、调试日志或未声明固件。

### M6 · v0.2 音频引擎与推流

**交付**

- capture trait、FFT、21 段算法、fixture。
- compact/full 推流、带宽限制、错误帧处理。

**验收**

- 音频 fixture 全部通过。
- compact 30fps 连续 30 分钟稳定；full 不超过 10fps。
- 音频设备拔出/切换有明确错误，不卡 UI。

### M7 · v0.2 律动页

**交付**

- 回环设备、gain/desat/fps、启停、21 段电平、包/s 统计。
- 暂停/停止/退出语义。

**验收**

- 所有控件与 CLI 行为一致。
- 暂停保持、停止恢复；断连不自动续播。

### M8 · v0.3 刷机与固件扩展

**交付**

- DFU 状态检测、固件哈希校验、备份/恢复、回滚。
- 可选 `0x2A` 读色、`0x2B` 连接方式、电量调研。

**验收**

- 备份→DFU→刷写→重枚举→恢复→diff 全通过。
- 超时/失败不丢失 Esc 原键值；原厂回滚实测。
- 未确认协议不显示为可用功能。

## 11. 测试策略

### 11.1 自动化

- **VIA codec**：单键/缓冲 keymap、宏、custom channel、RGB record、休眠、错误码。
- **fake transport**：超时、短帧、错命令、过期响应、断连、占用。
- **keycode parser**：官方别名、QMK 键、层键、宏键、自定义键。
- **ProfileStore**：默认值、schema 迁移、损坏 JSON、数量上限、导入校验。
- **前端逻辑**：Tauri command/event mock、Profile 应用顺序、差异摘要、危险操作状态。
- **3D 布局**：真实键位数量、坐标/尺寸/旋转、伪键过滤、选中索引与 2D 一致。
- **3D 回退**：WebGL 上下文丢失、资源加载失败、低性能自动切 2D。

### 11.2 实机矩阵

| 维度 | 必测 |
|---|---|
| 系统 | Windows 11 x64；Windows 10 仅在加入支持后 |
| 连接 | USB 有线；2.4G/蓝牙明确提示不支持 |
| 固件 | 原厂、SignalRGB 1.0.0；确认基础功能不依赖流式补丁 |
| 改键 | 5 层全量、零键码、自定义键、宏键 |
| 宏 | 空、最大容量、超容量、延迟、导入导出 |
| 灯效 | 每个官方效果、亮度/速度/颜色、保存后重启 |
| RGB | 4 通道边界、通道 3 全量、连续 13 格分包、读回 |
| 休眠 | 读值、设置、保存、重启 |
| 3D GUI | 全部键位拾取、层切换、HS 预览、2D 回退、首帧/帧率/内存/空闲 CPU |
| 竞争 | VIA 打开时写入、关闭 VIA 后重试 |
| 稳定性 | 反复拔插 20 次；连续配置操作 30 分钟 |

硬件不进 CI；实机结果记录驱动 commit、固件 commit、连接方式与差异。

## 12. CI 与发布

- PR：Windows Rust `fmt` / `clippy -D warnings` / `test` / release build；前端 `lint` / `typecheck` / `test` / `vite build`。
- tag：构建便携 exe + MSI，生成 SHA256，上传 Release。
- v0.1 Release 必须包含：官方功能对标结果、支持固件、WebView2 要求、已知问题。
- 随包附 GPL-3.0 文本与第三方许可清单；复用 VIA 代码/资产时保留其版权和许可声明，并提供对应源码获取方式。
- 代码签名不是首版阻塞项；未签名时说明 SmartScreen 提示。

## 13. 风险与对策

| 风险 | 影响 | 对策 |
|---|---|---|
| 官方前端行为未完整记录 | 移植遗漏 | M0 建功能矩阵，逐项验收 |
| 宏编码只靠猜测 | 写坏宏缓冲 | 固定样本逐字节对拍，读回验证 |
| 效果列表/键码表版本漂移 | UI 与固件不一致 | 固定 JSON commit，版本写入 Profile |
| RGB record 写 EEPROM | 磨损 | 本地草稿，应用才写，确认+读回 |
| Profile 应用中途失败 | 设备状态半新半旧 | 先备份，分阶段读回，保留当前 Profile 指针 |
| EEPROM 重置 | 配置丢失 | 默认隐藏，强制备份与二次确认 |
| VIA 抢 HID | 写失败/错包 | 不承诺独占；错误分类并提示关闭 VIA |
| WebHID 与 hidapi 行为差异 | 官方能连、原生不能连 | M1 对同包逐字节对拍 |
| 3D 纹理/ draw call 过多 | 内存高、交互掉帧 | 纹理图集、几何分桶复用、按需渲染、DPR/阴影降级 |
| 3D 拾取不准 | 改错键 | 射线拾取 + 2D 精确模式 + 选中状态一致测试 |
| GPL 复用遗漏声明 | 分发不合规 | `THIRD_PARTY_NOTICES`、随包许可证、对应源码获取方式 |
| 音频范围膨胀 | 基础驱动延期 | v0.2 单独门禁，不进入 v0.1 验收 |
| DFU 失败 | 键盘暂不可用 | v0.3 独立里程碑、独立实机验收 |

## 14. 执行顺序与完成定义

**立即执行顺序**

1. 完成 M0 官方基线快照与工作区。
2. M1 先打通 VIA transport 和设备信息。
3. M2 改键/宏 → M3 灯效/RGB/休眠 → M4 Profile 与四模块 GUI。
4. v0.1 发布后，再开始音频 fixture 与回环 spike。
5. DFU 必须等键位/宏/Profile 备份稳定后再做。

**v0.1 完成定义**

- 官方改键、灯效、宏、配置/其他四模块逐项通过。
- 3D 键盘覆盖全部真实键位，层切换、选中、键码与 HS 预览和 2D 状态一致；WebGL 失败可回退。
- 5 层键位与宏写后读回一致。
- 4 通道 RGB record 模型与通道 3 全量写回通过。
- Profile 导入/导出/应用与失败回滚通过。
- 干净 Windows 11 可安装并双击运行。
- GPL-3.0、第三方许可与 VIA 复用声明齐全，提供对应源码获取方式。
- 所有破坏性操作有备份、确认和读回；未确认协议不显示为可用。
