# UI 框架草稿（v0.1）

> 配套 [plan.md](plan.md) 与 [business-logic.md](business-logic.md)。本文只定界面骨架、组件边界和交互契约，不写实现细节。
> 状态：骨架已按实机基线与 3D spike 对齐；与 [plan.md](plan.md) 冲突时以 plan.md 为准（尤其 D15 后台占用、宏容量与索引口径）。
>
> 配套图稿：[改键页线框 HTML](mockups/keymap.html)（浏览器直接打开）

## 0. 一句话结论

单窗口 + 左侧导航 + 右侧工作区。**3D 键盘只出现在改键页和灯效页**，宏/配置/设备页用纯 DOM。所有写操作复用同一套交互模式：`本地草稿 → 差异摘要 → 确认 → 进度 → 结果`。

## 1. 窗口与整体布局

| 区域 | 尺寸 | 内容 |
|---|---|---|
| 标题栏 | 48px | 产品名、设备连接状态、断连、设置入口 |
| 左侧导航 | 180px | 四模块导航 + 设备摘要卡（协议/固件/连接） |
| 工作区 | 自适应 | 随页面切换，最小宽度 900px |
| 状态栏 | 32px | 就绪/写入中/失败阶段，协议与固件版本 |
| 窗口 | 最小 1100×720，默认 1280×800 | Tauri 2，单实例；关闭窗口默认隐藏到托盘，托盘「退出」才结束进程 |

不采用多窗口：Profile 导入、EEPROM 重置等用模态框，避免窗口管理复杂度。

## 2. 页面线框

### 改键页

```text
┌──────────────────────────────────────────────────────────┐
│ NUT108   [● 已连接 E554]                    [断连] [设置] │ 48
├──────────┬───────────────────────────────────────────────┤
│ 改键  ◀  │ 层 [1][2][3][4][5]          [导出] [重置层]   │
│ 灯效     │ ┌───────────────────────────────────────────┐ │
│ 宏       │ │                                           │ │
│ 配置     │ │        3D 键盘（主画布）                  │ │
│          │ │                                           │ │
│ 设备信息 │ └───────────────────────────────────────────┘ │
│ VIA 12   │ 选中 K(5,12)  键码 [ KC_A            ▼ ]     │
│ FW 1.0.0 │ 分类 [字母][数字][层][宏][自定义]  [搜索…]   │
├──────────┴───────────────────────────────────────────────┤
│ 就绪 · 协议 12 · 固件 1.0.0                              │ 32
└──────────────────────────────────────────────────────────┘
```

要点：层切换在画布上方而非侧栏；键码搜索框始终可用，**不依赖 3D 拾取命中**；3D 只负责选中与视觉反馈。

### 灯效页

```text
├──────────┬───────────────────────────────────────────────┤
│ 改键     │ 效果 [波浪 ▼]  亮度 [════│────] 60%           │
│ 灯效  ◀  │ 速度 [══│──────] 30%   颜色 [■ HS 取色]       │
│ 宏       │ ┌───────────────────────────────────────────┐ │
│ 配置     │ │      3D 键盘（HS 预览，共用布局）         │ │
│          │ └───────────────────────────────────────────┘ │
│          │ 通道 3（唯一可写） [备份 0/1/2]              │
│          │ [框选][渐变][取色][清空]                     │
│          │                     [ 应用并保存 ]  ← 写 EEPROM │
```

要点：滑条拖动只改预览，**松手才写设备**；“应用并保存”必须显示通道和格数，并提示 EEPROM 磨损。0/1/2 只可查看或备份，不出现编辑、保存按钮。

### 律动页（M7）

```text
├──────────┬───────────────────────────────────────────────┤
│ 律动  ◀  │ [开关] [暂停/继续] [停止]    compact · 30 fps │
│          │ ┌───────────────────────────────────────────┐ │
│          │ │  ▁▂▄▆█▆▄▂▁ … 21 段电平（0–255）         │ │
│          │ └───────────────────────────────────────────┘ │
│          │ 回环设备 [跟随默认 ▼]   fps [════│──] 30      │
│          │ gain/desat/tilt/floor/peak  五条滑条          │
│          │ 开机自启 [ ]  启动模式 [普通 ▼]   [保存]      │
│          │ [状态] 29.6 fps · 148 包/s · 累计帧/包        │
```

要点：暂停保持最后一帧且包/s 归零，停止才发 `0x26` 交还固件；设置只写主机侧 `settings.json` 与 Windows Run 项，不写 EEPROM。

### 宏页

```text
├──────────┬───────────────────────────────────────────────┤
│ 宏    ◀  │ 宏列表 [1][2][3]…  [+ 新增]  16 条 / 1380 B   │
│          │ ┌───────────────────────────────────────────┐ │
│          │ │ #1  [KC_A ↓][延迟 50ms][KC_A ↑] [×]      │ │
│          │ │ #2  [+ 添加动作 ▼]                       │ │
│          │ └───────────────────────────────────────────┘ │
│          │ [录制][导入][导出]           [写入键盘]       │
```

要点：动作列表用 DOM 行编辑，不做 3D；写入前显示"将覆盖 N 个宏"。

### 配置/其他页

```text
├──────────┬───────────────────────────────────────────────┤
│ 配置  ◀  │ 方案 [出厂 ▼]  [重命名][复制][删除][导入][导出]│
│          │ 休眠 [60 s ▼]     厂商 0x21 [只读/待确认]     │
│          │ 版本 VIA 12 · FW 1.0.0 · VID 342D · PID E554  │
│          │ ⚠ EEPROM 重置（默认折叠，展开需备份+二次确认）│
```

要点：0x21 与 SignalRGB 的 `GET_QMK_VERSION` 冲突，未识别固件类型时不显示写控件。

## 3. 组件树

```text
App
├── Titlebar                 设备状态 / 连接控制 / 设置
├── NavRail                  四模块导航 + DeviceSummaryCard
├── Workspace
│   ├── KeymapPage
│   │   ├── LayerTabs
│   │   ├── KeyboardStage            懒加载边界
│   │   │   ├── Keyboard3D           R3F 9，demand 渲染
│   │   │   └── Keyboard2D           WebGL 失败/低性能回退
│   │   └── KeycodePicker            分类 + 搜索，独立于 3D
│   ├── LightingPage          控件 + KeyboardStage（HS 模式）
│   ├── MacroPage             纯 DOM
│   └── ProfilesPage          纯 DOM
├── StatusBar                 写入阶段与错误摘要
└── Overlays
    ├── ConfirmDialog         危险操作，必须带备份信息
    ├── WriteProgress         stage + 进度
    └── ErrorNotice           用户可动作的错误提示
```

## 4. 状态边界

| 状态 | 位置 | 说明 |
|---|---|---|
| `selectedLayer` / `selectedKey` | Zustand | 纯 UI 选择 |
| `keyDraft` / `lightingDraft` / `rgbDraft` | Zustand | 未应用的本地草稿 |
| `keymap` / `lighting` / `rgbRecord` | Rust 快照 + 事件推送 | **设备真相，前端只读** |
| `deviceState` | Rust 快照 + 事件推送 | `Disconnected / Connecting / Ready / Servicing` |
| `integrity` | Rust 快照 + 事件推送 | `clean / dirty`；部分写入或读回失败后禁止继续写 |
| `revision` | Rust 快照 + 事件推送 | 单调递增；前端丢弃旧 revision，避免初始化竞态 |
| `writeStage` | Rust 事件推送 | `backup / write / verify / persist` |
| `profileList` | Rust 快照 + 事件推送 | 主机侧 ProfileStore |

前端永不自行推导设备状态；启动或重连先取快照再订阅事件。收到 `write-failed` 后才把草稿标记为“未应用”，并根据 `may_have_partially_written` / `device_updated` 决定提示。

## 5. 交互契约

**Tauri commands（JS → Rust）**：`get_bootstrap`（启动一次拿全：快照、109 键布局、方案列表、键码目录）/ `get_snapshot` / `connect_device` / `disconnect_device` / `read_keymap` / `apply_layer` / `read_lighting` / `apply_lighting` / `read_rgb` / `apply_rgb` / `read_macros` / `write_macros` / `read_sleep` / `write_sleep` / `profile_list|show|save|rename|duplicate|delete|export|import|apply|restore`。权威列表是 `crates/nut108-app/src/lib.rs` 的 `generate_handler!`。命令只传意图与草稿，**不传原始 HID 字节**。

**Tauri events（Rust → JS）**：`device-state-changed`（快照 + `revision`）/ `keymap-updated` / `lighting-updated` / `rgb-updated` / `write-progress`（`stage` + `status` + `detail`）/ `write-failed`（`stage`、`message`、`may_have_partially_written`、`device_updated`）。

规则：
- 所有写设备动作在 JS 侧先走全局确认框（`useConfirm`），用户确认后才 `invoke` 写命令；**取消时零写命令**由 `tools/ui-smoke.mjs` 自动验证（对着 mock 设备，断言写命令调用次数为 0）。
- 确认框正文必须带官方页面占用说明（`WEBHID_WARNING`）：WebHID 句柄不参与文件租约，两边同写会互相覆盖。
- `write-progress` 必带 `stage`，UI 据此决定能否关闭窗口、是否提示「可能部分写入」。
- `write-failed` / `ApplyOutcome.report` 带 `failed_stage`、`may_have_partially_written`，分别对应「保留现场」「重读」「仅重试落盘」三种动作。
- `Servicing` 期间所有写控件禁用，但断开连接按钮保持可用（高优先级）。
- 设备被其他进程持有时显示 `device-busy`，不进入误导性的「已连接」状态。
- 启动或重连先 `get_bootstrap` 取快照，再订阅事件；`revision` 不大于当前快照的事件直接丢弃。

**M4 实现偏差（已知、有意）**

| 项 | 现状 | 计划 |
|---|---|---|
| 导入 / 导出 / 恢复的文件选择 | Modal 里输入路径（导出预填数据目录） | M5 接 `tauri-plugin-dialog` 原生文件对话框 |
| 3D 键帽键名 | 3D 不画文字；选中信息栏与 2D 视图显示键名 | M5 视觉打磨：纹理图集 + 实例 UV |
| `integrity`（clean/dirty） | 未单独建模，由 `write-failed` 与方案应用的阶段报告表达 | 若 M5 实机出现「失败后仍允许继续写」再加硬门禁 |
| 备份列表 | 没有浏览界面，只提供路径输入恢复 | M5 文件对话框后一并补 |
| 官方三项默认配置 | 不伪造空槽位，初始为空（见 plan.md §6.6） | — |

## 6. 3D 键盘策略

| 项 | 做法 |
|---|---|
| 加载 | 路由进入改键/灯效页时才 `lazy()` 加载 KeyboardStage，先显示 DOM 骨架 |
| 渲染 | `frameloop="demand"`，DPR ≤1.5，阴影 1024，交互 100–150ms spring；reduced-motion 时关闭 spring |
| 性能 | 109 键合并几何/InstancedMesh 或按尺寸分桶，避免 109 个 draw call；Bloom 可选 |
| 移植 | VIA 只复用几何/材质/UV 与交互算法，Redux/路由接线重写，不引入 react-redux |
| 拾取 | 射线拾取选键；精确赋值走键码搜索框，避免 3D 命中困难 |
| 回退 | WebGL 不可用 / 上下文丢失 / 低性能 → Keyboard2D，功能不丢失 |
| 数据 | 只消费 Rust 下发的 `KeyLayout` / `KeyVisual`；21 个侧灯伪键不渲染 |
| 索引 | 使用 `KeyIndex` / `MatrixCellIndex` / `LogicalLedIndex`，不在前端自行换算 147/130/109 |

## 7. 可访问性

- 每个 3D 选中状态都有对应 DOM 标签与键盘焦点路径。
- 危险操作（EEPROM 重置、整层恢复、Profile 应用覆盖）必须二次确认，且确认框显示将影响的范围。
- 通道 0/1/2 不提供编辑入口，因此不需要“切换通道”确认；只读查看不触发写事务。
- 1080p + 125% 缩放下布局不溢出；写操作期间给出明确进度文案而非仅转圈。

## 8. 2026-11-30 视觉移植（进行中）

按 [the-via/app](https://github.com/the-via/app) @ `75a7275` 重做配置器外观，功能契约不变：

- **外壳**：顶部 GlobalMenu（浅灰底 + 设备状态 + 连接控制）；下方是键盘画布 + 三列面板
  （图标栏 56px / 分类栏 150px / 内容区）。原来的 180px 文字侧栏不再使用。
- **改键**：VIA Keycode pane。分类栏是「全部 / 特殊 / 基础 / 扩展 / 层 / 宏 / 自定义」，
  内容区是 62×52 的键帽按钮网格；层切换浮在画布左上角。键码搜索保留在分类栏顶部。
- **灯效**：VIA ControlRow 风格（标签在左、控件在右、46px 行高），分「灯效 / 逐键上色 / 只读记录」。
- **3D**：移植 VIA 的挤出外壳（楔形截面 + 倒角）与 GLB 键帽，外壳按真机三视图改为银色铝，
  前脸补两段式 RGB 导光条；改键页按真机键帽配色（奶白 / 棕 / 深蓝 / 红 / 黄 / 金属空格），
  灯效页仍按设备 RGB 上色。键帽现在绘制键名文字（不再依赖 2D 视图）。
- **布局数据修补**：固件灯表漏掉 Esc（矩阵 `0,0`，physical LED 10 是孤儿灯），
  `store/app.ts` 在布局里补一颗只用于显示/改键的键；`KeymapPage` 的键码查找从
  `keyIndex` 改为 `key.matrixCell`（两者不是同一套索引）。
- **仍未做**：键帽双行字符（主/副 legend）、导光条跟随灯效颜色、1080p + 125% 与
  WebGL 回退的真机复验。

### 8.1 ISO Enter 变体键剔除（2026-11-30）

VIA 的 KLE 定义里有一项 `3,12\n\n\n0,1`：ISO Enter 布局的备用键，展开后落在
`x=22.75, y=3.5`，超出机身 22.5U。fixture 把它当成第 74 颗真键收了进来，
渲染时就在小键盘右边多出一颗孤立的黑键。真机是 ANSI 布局，没有这颗键。

`store/app.ts` 的 `toKeyboardLayout` 在显示层剔除矩阵 cell 75，按实际键位重算
画布尺寸，并给补回的 Esc 用「最大 keyIndex + 1」编号（不能用 `keys.length`，
剔除一颗后正好与末键撞号，React key 与选中都会错乱）。固件/键码表口径不变。
`store/app.test.ts` 锁住这三条。

### 8.2 前脸灯条四段与独立模式（2026-11-30）

真机正视图的前灯条是 **4 段**（3 个黑色断口，约在整宽 23%/46%/70%），不是 2 段。
`components/keyboard3d/via-keyboard.tsx` 按该比例拆成四段独立纹理，段内连续渐变。

**颜色来源**：RGB 记录第 6 行的 21 个锚点（cell 126–146）。固件把 99 颗侧灯从灯
按 `mirror_map` 从这些锚点复制，所以锚点就是灯条的颜色源。灯效页涂色/重读记录 0
会改变 3D 灯条；没有 RGB 数据时（如改键页）退回默认彩虹。

**模式**：前灯有独立模式（含拾音灯），协议侧**没有**主机直接写模式的通道 —— 固件
收到自定义键码后自行切换。`nut108-via-v3.json` 的 21 个 customKeycodes 按声明顺序
落到 `QK_KB_0..20`（0x7E00–0x7E14），含 `MUS_CUT`（拾音）、`MUS_STA`（节奏校准）、
`RL1_MOD`（前灯模式）、`RL1_VAI`（前灯亮度）、`RL_MOD`/`RL_VAI`/`RL_VAD`（侧灯）。
这些键码已加进 Rust `catalog_entries()` 和浏览器 mock，改键页「自定义」分类可选，
由 `lib/keycodes.ts` 的 `VIA_CUSTOM_KEYCODES` 作为两端共享的清单。

拾音灯的主机侧预览依赖 v0.2 的音频推流（`nut108-audio` 目前只有常量），本轮不做。
