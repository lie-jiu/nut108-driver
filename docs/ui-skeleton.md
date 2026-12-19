# UI 框架草稿（v0.1）

> 配套 [plan.md](plans/plan.md) 与 [business-logic.md](business-logic.md)。本文只定界面骨架、组件边界和交互契约，不写实现细节。
> 状态：骨架已按实机基线与 3D spike 对齐；与 [plan.md](plans/plan.md) 冲突时以 plan.md 为准（尤其 D15 后台占用、宏容量与索引口径）。
> **口径**：§0–§8 是 v0.1 多页方案的骨架与 2026-11-30 视觉移植记录，§9–§10 是 2026-12-02～12-10 的工作台形态，均保留作历史参考；**当前实现以 §11（2026-12-11 底栏 3 模式改版）为准**，旧 `pages/*` 已于 2026-12-03 删除。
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

### 律动页（M7，历史）

> 历史线框：M7 最初是独立导航页。当前律动已是单页工作台底栏的灯效模式之一（含 21 段实时频谱），
> 入口见 §9.1 / §9.2；旧 `pages/RhythmPage.tsx` 已于 2026-12-03 删除。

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
- 所有写设备动作在 JS 侧先走全局确认框（`useConfirm`），用户确认后才 `invoke` 写命令；**取消时零写命令**由 `tools/ui/ui-smoke.mjs` 自动验证（对着 mock 设备，断言写命令调用次数为 0）。唯一例外是上色层（`apply_paint_layer`，固件 69.2.0+ `0x2F`）：它是所见即所得的编辑图层，点键即涂色、250 ms 防抖后直接下发，不弹确认；真正写 EEPROM 的「写入 147 格」仍走确认框。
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

## 9. 结构演进

单页工作台的形态没变：3D 键盘常驻、不做页面跳转、所有写操作统一走
「本地草稿 → 差异摘要 → 确认 → 进度 → 结果」。变的是外壳，前后三轮；§10 为 2026-12-05～10 形态，**当前结构以 §11 为准**。

| 时间 | 外壳 | 关键变化 |
|---|---|---|
| 2026-12-02 | 顶栏 + 底栏灯效条 + 右侧检查器 | 单页化，选中键面板从右侧滑入，宏是底部抽屉 |
| 2026-12-03 ~ 08 | 顶栏 + 模式导航 + 底部配置坞 | 拆成 8 个一级上下文，宏抽屉并入「宏」上下文，刷机独立成页 |
| 2026-12-09 | 同上 + 统一容器与坞高 | 内容居中容器（`--shell-max: 1360px`）、坞高全上下文统一 `--dock-h: 224px`、改键面板并入配置坞、3D 特写居中 |
| 2026-12-10 | 同上 | 一级上下文增至 9 个，新增「贪吃蛇」（主机侧 AI 全量推流），快捷键 `Ctrl/⌘+1…9` |

2026-12-02 那版目录树里的 `WorkspaceBar` / `LightingBar` / `KeyInspector` / `MacroDrawer`
已经全部消失（检查器并入 `features/remap/DockRemap.tsx`，抽屉并入对应上下文），
源码里不要再按旧名字找文件。

仍然成立的交互约定：

- **上下文互斥**：配置坞只渲染当前上下文的一份配置，切上下文整块卸载，不置灰、不残留；
  离开律动前先确认停止（`useModeSwitch()`），老固件（< 69.2.0）进上色前先关实时预览。
- **灯效参数**：效果 / 亮度 / 速度 / 颜色在「灯效」上下文，只有动态效果才显示速度项；
  设备当前效果不在官方 16 项里时，下拉里补一项「设备效果 N」。
- **律动**：启停、暂停、回环设备、帧率与频谱塑形都在「律动」上下文就地操作；参数只在
  启动律动时读取，运行中改完点「保存并重启」生效。回环设备枚举等切到该上下文才做。
- **贪吃蛇**：主机侧 AI 自动玩，全量 130 灯推流；启动时暂停上色层（`0x2F`），停止后
  用本地草稿重新推回；离开上下文前确认停止（`useModeSwitch()`），与律动/读色互斥。
- **装饰灯**：切档与调亮度在「设备」上下文；这两组灯由外部灯控芯片驱动、不在 130 颗
  逻辑灯里，3D 预览只做本地示意（青/红/绿/蓝/紫/白/关），不写设备、不跟随 RGB 记录。
- **连接状态（固件 69.1.0+）**：顶栏一个胶囊显示 `已连接 · USB 有线 · 充电中` 这类组合，
  2 s 轮询一次、失败静默；USB 有线不显示电量（无线模块不在线，固件值是初值 100）。
  产品名、VID:PID、固件版本收在同旁的 ⓘ 弹层里，不再常显。
- **读取灯色（固件 69.1.0+）**：`0x2D` 读 130 颗当前实际颜色，在「设备」上下文渲染成
  只读色条；不写设备、不进方案。律动推流中按钮禁用——15 包查询会把推流拉出明显空档。
- **宏**：槽位、动作编辑器、编码说明都在「宏」上下文；写入按设备实读容量校验。
- **设置**：右侧抽屉，四个分区（通用 / 开机自启 / 关于 / 许可），方案管理在「方案」上下文。

## 10. 2026-12-05 工作台 2.0（历史形态；2026-12-11 后已被 §11 取代）

> 本节记录 2026-12-05～10 的 9 上下文 / ModeRail 形态。2026-12-11 的 `61c2695` 已删除 ModeRail 与独立 DFU 页，现行结构见 §11；下文中的组件树与快捷键仅作历史对照。

在原 UI 重构计划指导下重写（计划已清理，见 [plans/README.md](plans/README.md)）：UI 库从 Mantine 换成 **Tailwind v4 + Radix UI**，
布局从「底栏承载一切」换成「顶栏 + 模式导航 + 3D 舞台 + 底部配置坞」。§9 描述的单页工作台
（底栏模式 tab、装饰灯/灯色 Popover、宏抽屉、设置里的方案区）已全部下线。

### 10.1 结构

```
AppShell
├── TopBar        品牌 · 设备胶囊 · 3D/2D · 连接/断开 · 设置入口（48px）
├── ModeRail      改键 / 灯效 / 上色 / 律动 / 贪吃蛇 / 宏 / 方案 / 设备 / 刷机（48px，9 个一级上下文）
├── main
│   ├── Stage     3D 常驻（懒加载 + WebGL 失败回退 2D）+ 启动提示 / 实时预览徽章 / 操作提示
│   ├── Dock      当前上下文配置（固定 224px，内容垂直居中）+ 右侧动作区（唯一主 CTA）
│   │             └── 改键四列：编辑层 / 选中键特写 / 键码库 / 应用本层
│   └── DfuPage   「刷机」上下文专用页：顶掉 Stage + Dock，左侧教程 + 右侧操作面板
├── SettingsDrawer  通用 / 开机自启 / 关于 / 许可（方案管理已移出）
├── ConfirmDialog   写设备确认 + WriteWarning
└── ToastHost       停在配置坞之上（`--toast-offset` 由 Dock 高度驱动）
```

目录：`src/ui/`（Radix 基础组件）、`src/layout/`（外壳）、`src/features/<上下文>/`（各上下文配置）、
`src/styles/tokens.css` + `app.css`（token 与 Tailwind 入口）、`src/components/`（仅键盘画布与写前提示）。

### 10.2 交互约定

- **上下文互斥**：配置坞只渲染当前上下文的一份配置，切上下文整块卸载，不置灰、不残留。
- **动态 15 项**不再铺成 tab，改用效果下拉；「装饰灯 / 灯色」从 Popover 改为「设备」上下文常驻面板，
  不再遮挡键盘。
- **上色层常驻**：`usePaintLayerSync()` 挂在 AppShell 上，动态灯效/律动下也保持锁定键颜色；
  预览只叠「固件确认过」的内容（`applied`），失败不替真机说谎。上色页的点选/删除交互见 §10.5。
- **切上下文守卫**：`useModeSwitch()` 在离开律动时先确认停止；老固件（< 69.2.0）进上色前关实时预览。
- **改键草稿**独立 store（`features/remap/remapDraft.ts`），不落盘；层选择、「选中键特写」、键码库
  （搜索 + 分类下拉）与「应用本层」都在配置坞，舞台上不再挂右侧检查器浮层。
- **DFU（刷机）独立页**（2026-12-08 从「设备」上下文拆出）：`mode === "dfu"` 时 `AppShell` 用
  `DfuPage` 顶掉 `Stage` + `Dock`：**左列是文字教程**（⓪ 前置备份 + ①~④ 步骤），
  **右列是操作面板** `DfuPanel`（一键更新 / 一键还原 / 高级选项，`xl` 下 sticky）。
  教程写清四件事：进 DFU 的 `Fn + 右 Shift + Esc`（热键，**不用拔线/断电**）、
  **Windows 认不出 `342D:DFA0` 是正常的**（无 HID 接口、无标准 DFU 描述符，需 Zadig 绑 WinUSB）、
  退出与断电恢复、刷完自检（键位 diff + layer 1 row 2 col 8）。危险操作仍需解锁 + 二次确认；
  命令由 `crates/nut108-app/src/bridge.rs` 转发到 `nut108d`（`dfu_status/info/backup/flash/restore/install/reset` 等，进度事件 `dfu://progress`）；`crates/nut108-app/src/dfu.rs` 已在双进程改造中删除。此段为历史形态，现行入口见 §11。
- **统一对齐（2026-12-09）**：顶栏 / 模式导航 / 配置坞 / 刷机页共用一个居中容器
  `--shell-max: 1360px`（`mx-auto` + `--gutter-x`，外壳背景仍满幅）；`--shell-inset` 是内容真实左边界，
  舞台浮层与 Toast 对齐它。容器不能照抄刷机页早先的 1180 —— 上色上下文那一排（四列 + 动作列）
  实测要 1260px，再窄就换行。
- **坞高统一（2026-12-09）**：`--dock-h: 224px` 对 8 个上下文一致，画布高度不再随上下文变化，
  3D 键盘也就不存在缩放（实测各页包围盒一致）。内容在坞内垂直居中（`self-center` + `my-auto`），
  动作列用 `sticky bottom-0` 兜住窄窗口下的溢出。律动用 `Field dense` + 读数行 `leading-tight`
  压到 196px，设备把长说明收进 ⓘ。
- **导航状态**：`workspace.dirtyModes`（由 `lib/useDirtyMarker.ts` 注册）驱动模式导航上的脏点与
  「未保存 N 项」；`Ctrl/⌘ + 1…8` 切上下文（认 `event.code`，AZERTY 上 Ctrl+1 拿到的是 `&`；
  输入框内与模态框开着时不抢键）。登记时第三个参数决定「卸载要不要清」——**草稿活过卸载**的
  上下文（改键 `remapDraft`、上色 `rgbDraft` 都在 store 里）必须传 `true`，否则一切走脏点就没了，
  正好丢掉这个特性存在的意义；组件局部草稿（灯效 / 律动 / 宏）传 `false`，卸载顺手清掉。
- **顶栏**：设备状态与连接方式合并成一个胶囊（`device-state` / `device-status-badge` 两个测试钩子
  都在）；产品名 / VID:PID / 固件进 ⓘ 弹层（`ui/Popover.tsx`）；固件更新是顶栏 chip，点进刷机页，
  不再弹 Toast。
- **持久化**：`localStorage["nut108.workspace.v2"]`（`mode` + `effect` + 上色层），自动从 v1 的
  `lightingMode` 迁移；URL 覆盖 `?theme=` `?view=` `?ctx=` `?mode=<n>` `?effects=`（不写回偏好）。

### 10.3 视觉与无障碍

- token 仍由 `lib/theme.ts` 单一来源，落盘到 `styles/tokens.css`（`theme.test.ts` 逐条核对 + WCAG）。
- 新增表面层级 `--surface-0`（舞台）到 `panel-3`（弹层）、三级阴影 `--elev-1..3`、舞台聚光与网格底纹；
  强调色只给主 CTA / 选中 / 焦点 / live。
- 焦点环统一 `focus-visible` 2px accent + 2px offset；图标按钮必须有 `aria-label`；
  装饰图标 `aria-hidden`；`prefers-reduced-motion` 与应用内「减少动效」双开关。

### 10.4 验收

```bash
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build
cargo clippy -p nut108-app --features tauri --all-targets

# 冒烟（历史口径 73 项；断言数以当前脚本输出为准，安全断言：写前确认 + 取消零写）
cd web && pnpm dev &
chrome --headless=new --disable-gpu --remote-debugging-port=9224 about:blank &
node tools/ui/ui-smoke.mjs 9224 .workbuddy

# 四视口截图 + 横向溢出
node tools/ui/ui-shot.mjs 1440x900 out/1440.png "http://localhost:1420/?view=2d"
node tools/ui/ui-shot.mjs 1024x768 out/1024.png "http://localhost:1420/?view=2d"
node tools/ui/ui-shot.mjs 375x820  out/375.png  "http://localhost:1420/?view=2d"
```

### 10.5 上色页交互（2026-12-06）

- **选中不做视觉变化**：上色上下文不再复用改键的选中抬起/高亮。`KeyboardStage.showSelection`
  为 `false` 时只把选中态从画布渲染层隐藏，`selectedKey` 数据仍保留（方向键导航、底部键位
  说明照常），点键帽的反馈就是颜色本身。
- **切颜色只改画笔**：快捷颜色、色相/饱和度滑杆只更新画笔，不会自动涂到当前选中的键；
  涂色由「点键帽」显式触发。
- **删除色**：快捷颜色行末尾是红斜杠色块。选中后画笔区显示「删除色」，点一颗键解除一颗的
  上色层锁定（草稿颜色保留）；再点任意颜色或拖动滑杆即退出删除色。原「涂到选中键 /
  解锁选中键」两个按钮已移除。
- **图层语义**：上色层开启时只有锁定键按草稿色点亮；未锁定键、清空图层后的键不再显示
  记录 0 的残留颜色（例如出厂预置的绿色 WASD），交回真机基础灯效。清空图层后模型全灭。
- **未锁定键不标记**：`markOf` 只标记「已锁定且草稿与记录不同」的键，未锁定键不会再因为
  记录 0 的残留颜色出现灰色差异。
- **连接提示**：实时预览/律动推流期间后端快照是 `servicing`，底部提示按「已连接」处理，
  不再误报「未连接」。
- **前灯条上色**：上色上下文里 3D 前脸灯条与 2D 灯条都按 21 个锚点（矩阵 126–146）
  可点，点哪格锁哪格，删除色同样逐格解除。固件 `0x2F` 覆盖逻辑灯 109–129；固件
  69.2.1+ 会在厂商侧灯效果 `hs_rgblight_increase()` 之后补写锚点并镜像 99 颗从灯，
  锁定格在动态灯效/律动以及 `Fn+Back` 切换侧灯模式时都保持；未锁定格继续跟随
  固件侧灯效果。

## 11. 2026-12-11 现行结构：底栏 3 模式 + 舞台检查器 + 设置抽屉

> 对应提交 `61c2695 feat(ui): 底栏折叠模式选择器、舞台综合检查器与设置分区迁移`。
> 代码基准：`web/src/store/workspace.ts`、`web/src/layout/AppShell.tsx`、`web/src/layout/Dock.tsx`、
> `web/src/features/inspector/StageInspector.tsx`、`web/src/features/settings/SettingsDrawer.tsx`。

### 11.1 结构

```
AppShell
├── TopBar        品牌 · 设备胶囊 · 3D/2D · 连接/断开 · 宏浮层入口 · 设置入口
├── main
│   ├── Stage     3D 常驻（懒加载 + WebGL 回退 2D）+ 综合检查器浮层（改键 / 上色）
│   └── Dock      折叠式模式选择器（默认只占一行）+ 当前模式配置区
├── SettingsDrawer  通用 / 自启 / 方案 / 设备 / 刷机 / 关于 / 许可
├── MacroPanel   顶栏唤起的宏浮层（不再是底栏上下文）
├── WriteWarningDialog / ConfirmDialog / ToastHost
```

一级上下文只有 **3 个**（`WORKSPACE_MODES`）：`lighting`、`rhythm`、`snake`；快捷键
`Ctrl/⌘ + 1…3`（认 `event.code`，输入框与模态框内不抢键）。旧值 `remap / paint /
profiles / device / dfu / macros` 由 `LEGACY_MODE_MAP` 折算到 `lighting`，不再作为导航模式。

### 11.2 与 §10 的实质差异

- **删掉 `ModeRail.tsx`**：9 个一级上下文改为底栏折叠选择器；源码里不要再找
  `web/src/layout/ModeRail.tsx` 或 `features/remap/DockRemap.tsx`。
- **刷机不再独立成页**：`DfuPage.tsx` 仍存在，但只在设置抽屉的 `flash` 分区以
  `<DfuPage embedded />` 渲染；入口是顶栏设置 → 「刷机」，不是顶栏模式导航。
- **方案 / 设备 / 刷机 / 关于 / 许可**全部迁入设置抽屉；**宏**改为 `MacroPanel` 浮层。
- **改键与上色**不再各自占一个上下文：选中键后由舞台右侧 `StageInspector` 承载，
  上色画笔仍在底栏常驻（`usePaintLayerSync()` 挂在外壳上）。
- Tauri 命令仍由 `crates/nut108-app/src/bridge.rs` 转发，`generate_handler!` 为权威清单
  （当前 58 个）；`crates/nut108-app/src/dfu.rs` 已不存在。

§10.2 的交互约定（上下文互斥、切模式守卫、上色层语义、前灯条 21 锚点）在现行 3 模式中
继续成立；变化只在入口位置与模式数量。
