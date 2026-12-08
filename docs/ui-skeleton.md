# UI 框架草稿（v0.1）

> 配套 [plan.md](plan.md) 与 [business-logic.md](business-logic.md)。本文只定界面骨架、组件边界和交互契约，不写实现细节。
> 状态：骨架已按实机基线与 3D spike 对齐；与 [plan.md](plan.md) 冲突时以 plan.md 为准（尤其 D15 后台占用、宏容量与索引口径）。
> **口径**：§0–§8 是 v0.1 多页方案的骨架与 2026-11-30 视觉移植记录，保留作历史参考；**当前实现以 §9（2026-12-02 单页工作台）为准**，旧 `pages/*` 已于 2026-12-03 删除。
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
- 所有写设备动作在 JS 侧先走全局确认框（`useConfirm`），用户确认后才 `invoke` 写命令；**取消时零写命令**由 `tools/ui-smoke.mjs` 自动验证（对着 mock 设备，断言写命令调用次数为 0）。唯一例外是上色层（`apply_paint_layer`，固件 69.2.0+ `0x2F`）：它是所见即所得的编辑图层，点键即涂色、250 ms 防抖后直接下发，不弹确认；真正写 EEPROM 的「写入 147 格」仍走确认框。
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

## 9. 2026-12-02 单页工作台重构

启动即渲染 3D 键盘，设备连接与画布解耦；未连接时用构建期打包的 `FALLBACK_LAYOUT`
照常显示模型与灯效预览，顶栏保留「连接键盘」，没有连接向导或阻断弹窗。全部功能叠加在
同一个主视图上，不做页面跳转。旧 `pages/*` 已于 2026-12-03 删除。

### 9.1 结构

```
App
├── WorkspaceBar        品牌 · 设备状态（连接徽章）· 连接/断开 · 设置入口
├── main.workspace
│   ├── KeyboardStage   3D 常驻（懒加载 + WebGL 失败回退 2D）
│   ├── KeyInspector    选中键功能列表（右侧滑入）
│   └── LightingBar     底部常驻灯效栏
├── MacroDrawer         默认折叠为 36px 细栏，展开覆盖灯效栏
├── SettingsDrawer      五个分区：通用 / 配置管理 / 开机自启 / 关于 / 开源说明
├── ConfirmDialog       写设备确认 + WriteWarning（官方页面占用提示，默认折叠）
└── Toast
```

- `store/workspace.ts`（`useWorkspace`）只管本机 UI 偏好、选中键、灯效模式与 RGB 草稿，
  与设备数据的 `store/app.ts` 分离；偏好写 `localStorage["nut108.workspace"]`。
- 灯效统一口径：`LightingModeKey = effect:<n> | "rhythm" | "paint"`；
  `lib/lightingModes.ts` 的 `allLightingModes()` 只供底部灯效栏使用，
  设备当前效果不在官方 16 项里时自动补一项「设备效果 N」。
- 写设备仍全部走 `useConfirm`；官方页面占用提示由 `ConfirmDialog` 统一渲染成可折叠的
  `WriteWarning`（默认一行「写入前请关闭官方网页驱动」，展开才是全文），
  各调用点只写本次改动范围。取消路径零写命令。

### 9.2 交互约定

- **灯效模式互斥**：底栏只渲染当前模式的一份配置。单色常量只有颜色/亮度；
  音乐律动只有音频参数与频谱；单键上色只有画笔与逐键面板；动态效果才显示速度。
  切模式时旧配置整块卸载，不置灰、不残留。
- **律动入口**：底栏「常用」分组的「音乐律动」标签（`rhythm`），不再是导航页或跳转入口。
  `?mode=rhythm` 可直达，模式本身持久化在 `localStorage["nut108.workspace"].lightingMode`；
  回环设备枚举只在切到该模式时触发，避免拖慢首屏 3D。启停/暂停/保存参数与
  21 段频谱都在底栏就地操作；开机自启与启动模式在设置抽屉「开机自启」分区。
- **动态灯效折叠**：底栏「动态」分组默认收起，点分组按钮展开/收起，偏好写
  `nut108.workspace.effectsExpanded`；`?effects=0|1` 可强制折叠状态，便于截图与冒烟。
  当前模式本身是动态效果时，折叠态按钮直接显示该效果名，不会让人找不到当前模式。
- **方向键装饰灯**：画布上不放快捷入口；切档与调亮度只在底栏「装饰灯」弹层里操作，
  避免热区遮挡键帽与聚焦视角。这两组灯由 D2 外部灯控芯片驱动、不在 130 颗逻辑灯里，
  3D 预览默认示意青色，可从弹层切到青/红/绿/蓝/紫/白/关（仅本地示意、不写设备），
  不跟随 RGB 记录（否则「填充全部」会让人误以为把装饰灯也上色了）。
- **连接徽章（固件 69.1.0+）**：顶栏按 `0x2E` 显示 `USB 有线` / `2.4G · 78%` /
  `蓝牙（不支持）`，2 s 轮询一次、失败静默；USB 有线不显示电量（无线模块不在线，
  固件值是初值 100），电量只在无线已连接时可信。
- **读取灯色（固件 69.1.0+）**：底栏顶部「灯色」弹层里的「读取灯色」走 `0x2D` 读 130 颗
  当前实际颜色，渲染成只读色条；不写设备、不进 Profile。律动推流中按钮禁用——
  15 包查询会把推流拉出明显空档。
- **选中键**：3D 由 `CameraRig` 每帧跟随 `nut-key-<keyIndex>` 的世界坐标平滑拉近；
  注视点按右侧检查器宽度（358px + 16px 边距）沿屏幕右方向偏移半个面板宽，键帽因此落在
  左侧剩余区域的中心，不会被面板遮住。`autoFocus` 关闭时只打开右侧列表。面板标题直接显示
  当前功能名（去掉 `KC_` 前缀），副标题标注「键位 N · 第 L 层 · 矩阵 M」；「默认键码」行保留
  十六进制值与一键恢复。层标签统一 **0 基**，第 0 层即基础层。
- **宏抽屉**：折叠条始终在最底部；展开时面板从底部升起并盖住灯效栏，灯效栏不卸载、
  状态不变。宏编辑状态与灯效草稿互不影响。
- **设置**：右侧统一抽屉，左侧分区导航 + 右侧就地编辑行；配置管理复用方案、导入导出、
  备份恢复、休眠与重置；开机自启含当前用户 Run 项的权限说明；关于与开源说明含版本、
  作者、致谢、GPL-3.0-or-later、源码地址与使用条款。

### 9.3 验收

`tools/ui-smoke.mjs` 在 mock 设备上跑 **59 项**断言，覆盖：启动自动连接且只读一次数据、
单一主视图、选中键/草稿/确认/零写/读回、灯效互斥与动态折叠、画布无快捷灯效按钮、宏抽屉覆盖关系、
设置五分区、开机自启保存、律动 21 段频谱与启停/暂停（包/s 归零）、断开后主视图不空白、未连接 3D 全景、
读色 130 颗、实时预览徽章（律动镜像 / 固件回读两源）、装饰灯预览色板、确认框官方页面提示。
命令（dev server + headless Chrome + 冒烟；冒烟在仓库根目录执行，`tools/ui-smoke.mjs` 不在 `web/` 下）：

```bash
cd web && pnpm dev &       # vite 监听 1420
"/c/Program Files/Google/Chrome/Application/chrome.exe" --headless=new --disable-gpu \
  --remote-debugging-port=9224 --user-data-dir=<临时目录> --window-size=1440,920 about:blank &
CHROME_PID=$!
node tools/ui-smoke.mjs 9224 .workbuddy    # 59/59
kill $CHROME_PID                           # 按 PID 收尾，别用 taskkill /IM chrome.exe
```

### 9.4 2026-12-03 UI 修整

一轮面向「看得清、读得懂、不误导」的整理，不改协议与业务逻辑。

**显示错误**
- 方案列表时间：`updated_at` 是 UTC，原实现直接删 `T`/`Z` 显示，比北京时间慢 8 小时；
  改为 `toLocaleString("zh-CN")`。
- 层号 0 基 / 1 基混用：层按钮 0–4、确认框「第 layer+1 层」、默认键码「第 0 层」三处不一致，
  统一为 0 基。
- 宏抽屉硬编码「编辑 16 条宏」，改为 `macros.count`。
- 画布提示还写着「方向键上方的灯点可快速切换灯效」，该热区早已移除，改为指向底栏。
- 灯效栏徽章只显示「设备效果 43」裸数字，改为映射 `LIGHTING_EFFECTS` 的中文名。
- 未连接时顶栏「未连接 · 未连接也可预览 3D 模型」重复。

**可读性**
- `--faint` 从 `#6f6e76` 提到 `#8a8992`：原色在面板底色上仅约 3.3:1，却大量配 8–9.5px 字号；
  现约 4.6:1（AA 正文）。
- 灯效栏小字整体上调 1px；`spectrum-index` 6.5px → 9px。
- `@media (max-height: 700px)` 不再隐藏 `.lb-stats`（律动 fps/包/s 是运行反馈），只隐藏静态说明。

**布局**
- `.lb-effect` 固定 4 列，但单色常亮不渲染速度块 → 第 4 列空置；新增 `.is-three-col` 三列均分，
  并在 1180 / 700 断点回落 2 / 1 列。
- 律动栏 248px 高装不下 4 个滑条（desat 贴底被裁）：`--lighting-h` 提到 288px，
  并把 desat 从「音频响应」移到「频谱塑形」（3+4 分布）。
- 频谱柱加淡色轨道，停止时不再像一条虚线；compact 频谱改为撑满块高。

**颜色控件**
- 色相 / 饱和度 / 亮度滑条原为纯灰轨道，只能盲调；改为色相彩虹、饱和度灰→当前色相、亮度暗→亮。
- **Mantine 9 的坑**：Slider 轨道底色画在 `.mantine-Slider-track::before` 上，
  `styles={{ track: { background } }}` 会被伪元素盖住（computed style 显示渐变、渲染仍是纯色），
  只能写 CSS 覆盖 `::before` 并把 `bar` 设透明。见 `styles.css` 的 `.is-hue` / `.is-sat` / `.is-bright`。

**输入控件**
- Mantine 暗色默认输入框边框 `rgba(255,255,255,0.14)`，在 `#202126` 面板上约 1.3:1，看不出是输入框。
  改为「背景比面板更深 + 0.22 描边」，悬停 0.34，聚焦用 accent + 柔光；禁用态单独降一档。
  下拉面板与开关轨道同步提亮。搜索框原先的局部覆盖（0.08）已删除。

**文案**
- 去掉开发口吻：「切换模式不会残留旧控件」「索引与推流一致（0–129）」「50 ms / 100 ms 脉冲」等。
- 「去白 desat」→「去饱和 desat」（固件 `saturation = 0.97 - 0.70*desat*value`，确实是降饱和）。
- 「恢复默认应用设置」→「重置律动与自启」，避免与律动栏的「恢复默认」混淆。
- 休眠输入加「分钟」后缀；「键 42」统一为「键位 42」，「矩阵」统一为「矩阵槽位」。

**清理**
- 删除 `pages/*`（5 个文件）、`components/Shell.tsx`、`components/PaneShell.tsx`：三者构成
  完整死代码闭环，`App` 不引用，删后 `tsc` 直接通过。
- 新增 `components/WriteWarning.tsx`，把每个确认框重复的整段官方页面提示收成一行可展开。
  冒烟断言读 `textContent`，`<details>` 收起时仍在 DOM，故不受影响（**不要改成 `innerText`**）。

### 9.5 视觉规范（2026-12-03）

界面外观的一次整体规范，不动协议与业务逻辑。改造计划、逐项验收与偏差见
[design-refresh-plan.md](design-refresh-plan.md) §10。

**主题**
- 两套暗色：**石墨冷光**（默认，冷灰铝壳 + 青绿高光）、**琥珀终端**（暖棕底 + 琥珀高光）。
  明色「白纸」本轮没做，token 位置已预留。
- 单一数据源 `web/src/lib/theme.ts`：两套 palette + 对比度/混色/accent 派生。
  `styles.css` 的 `:root`（石墨）与 `[data-theme="amber"]` 必须与它逐条一致，
  `theme.test.ts` 会读 CSS 校验 —— **改色必须两边一起改**，否则单测失败。
- 入口：设置 → 通用 → 界面主题（4 色小卡预览）；偏好存
  `localStorage["nut108.workspace"].themeId`，非法值回退 `graphite`。
  `main.tsx` 在 React 挂载前写 `document.documentElement.dataset.theme`，首屏不闪。
  `?theme=amber` 强制主题，只用于截图/排障，不写回偏好。
- 不随主题变化（硬件事实，见 plan §2.1）：`--success/--warning/--error/--live`
  这些设备状态语义色、方向键装饰灯默认青色、键帽中性灰。

**token 分层**（都定义在 `:root`，琥珀块只覆盖颜色段）

| 层 | 变量 | 约定 |
|---|---|---|
| 颜色 | `--bg/--panel/--text/--accent/--selection/--case-*/--light-*/--bar-idle-*` | 选中语义（`--selection`）独立于品牌色（`--accent`） |
| 字号 | `--fs-1..8` = 12/13/14/16/18/20/24/32，`--fs-eyebrow` = 11 | 正文 ≥12px；11px 只给全大写 eyebrow，字距 ≥0.14em |
| 间距 | `--sp-1..6` = 4/8/12/16/24/48 | 4/8 节奏 |
| z 轴 | `--z-key/hint/toolbar/inspector/chip/bar/topbar/macro/drawer/dialog/toast` | 焦点控件不得被上层遮挡 |
| 动效 | `--dur-fast/base/enter/exit` + `--ease-out/standard` | exit ≈ enter 的 60–70%，只动 transform/opacity |

**字体**
- 本地打包（`@fontsource`），构建后零外部字体请求：Fira Sans（正文拉丁）、
  Fira Code（品牌 / 数值 / 等宽）、Noto Sans SC（中文，unicode-range 分片，400/500 两档）。
- 数值统一 `font-variant-numeric: tabular-nums`；中文正文 `line-height 1.6`。

**布局**
- 底栏高度**按内容自适应**：`.lighting-bar` 回到正常流（`flex: 0 0 auto`），
  上限 `max-height: min(58vh, 520px)`，`.stage-zone` 用 `flex: 1` 自动让位；
  只有超过上限才在 `.lb-body` 里滚动。改之前是固定 `--lighting-h` + 栏内滚动，
  内容一多就看不清配置。
- 底栏三块非等栅格：调节窄、选择居中、提交块最宽最重，是每屏唯一主 CTA；
  ≤1180 两列时提交块拉通整行，≤700 单列 + 模式条独占一行横向滑动、顶栏收起状态徽章。
- 常驻元素不用 `backdrop-filter`；blur 只留给可关闭浮层（按键检查器 / 宏抽屉 / 设置遮罩）。

**可访问性**
- 正文 ≥4.5:1、控件 ≥3:1，两套主题分别实测（最低 5.07:1），由 `theme.test.ts` 计算锁住。
- 选中态先靠结构成立：2D 抬升 + 外环，3D 抬升 2.4 + 微光（发光过强会盖掉键帽字符）。
- 画布可聚焦，方向键按几何邻接移动选中键 —— 3D 键帽是 WebGL 网格，DOM 里没有对应控件。
- 图标统一描边 SVG（`components/icons.tsx`），装饰图标 `aria-hidden`；不再用字符当图标。

**验收**

```bash
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build

# 截图（先让页面带调试端口跑起来，例如
#   chrome --headless=new --remote-debugging-port=9223 http://127.0.0.1:5178/）
node tools/ui-shot.mjs 1440x900 out/1440.png
node tools/ui-shot.mjs 375x820  out/375.png            # 真·窄视口，CDP 设备模拟
```

> Windows 上 Chrome 窗口最小宽度约 500，`--window-size=375` 会按 500 布局再裁图，
> 看着像「按钮被裁 / 横向溢出」。窄视口一律用 `tools/ui-shot.mjs`（CDP 设备模拟）。

---

## 10. 2026-12-05 工作台 2.0（全面重构）

按 `.trae/documents/ui-rebuild-plan.md` 重写：UI 库从 Mantine 换成 **Tailwind v4 + Radix UI**，
布局从「底栏承载一切」换成「顶栏 + 模式导航 + 3D 舞台 + 底部配置坞」。§9 描述的单页工作台
（底栏模式 tab、装饰灯/灯色 Popover、宏抽屉、设置里的方案区）已全部下线。

### 10.1 结构

```
AppShell
├── TopBar        品牌 · 设备胶囊 · 3D/2D · 连接/断开 · 设置入口（48px）
├── ModeRail      改键 / 灯效 / 上色 / 律动 / 宏 / 方案 / 设备 / 刷机（44px，8 个一级上下文）
├── main
│   ├── Stage     3D 常驻（懒加载 + WebGL 失败回退 2D）+ 启动提示 / 实时预览徽章 / 操作提示
│   │             └── KeyInspector  仅「改键」上下文且选中键时从右侧滑出（320px）
│   ├── Dock      当前上下文配置（min 168px / max 34vh）+ 右侧动作区（唯一主 CTA）
│   └── DfuPage   「刷机」上下文专用页：顶掉 Stage + Dock，左侧操作面板 + 右侧准备清单
├── SettingsDrawer  通用 / 开机自启 / 关于 / 许可（方案管理已移出）
├── ConfirmDialog   写设备确认 + WriteWarning
└── ToastHost       停在配置坞之上（`--toast-offset` 由 Dock 高度驱动）
```

目录：`src/ui/`（Radix 基础组件）、`src/layout/`（外壳）、`src/features/<上下文>/`（各上下文配置）、
`src/styles/tokens.css` + `app.css`（token 与 Tailwind 入口）、`src/components/`（仅键盘画布、错误边界与写前提示）。

### 10.2 交互约定

- **上下文互斥**：配置坞只渲染当前上下文的一份配置，切上下文整块卸载，不置灰、不残留。
- **动态 15 项**不再铺成 tab，改用效果下拉；「装饰灯 / 灯色」从 Popover 改为「设备」上下文常驻面板，
  不再遮挡键盘。
- **上色层常驻**：`usePaintLayerSync()` 挂在 AppShell 上，动态灯效/律动下也保持锁定键颜色；
  预览只叠「固件确认过」的内容（`applied`），失败不替真机说谎。上色页的点选/删除交互见 §10.5。
- **切上下文守卫**：`useModeSwitch()` 在离开律动时先确认停止；老固件（< 69.2.0）进上色前关实时预览。
- **改键草稿**独立 store（`features/remap/remapDraft.ts`），不落盘；层选择与「应用本层」在配置坞，
  检查器只负责选功能。
- **DFU（刷机）独立页**（2026-12-08 从「设备」上下文拆出）：`mode === "dfu"` 时 `AppShell` 用
  `DfuPage` 顶掉 `Stage` + `Dock`，左列是 `DfuPanel`（一键更新 / 一键还原 / 高级选项），
  右列「准备清单」写清四件事：进 DFU 的 `Fn + 右 Shift + Esc`（热键，**不用拔线/断电**）、
  **Windows 认不出 `342D:DFA0` 是正常的**（无 HID 接口、无标准 DFU 描述符，需 Zadig 绑 WinUSB）、
  退出与断电恢复、刷完自检（键位 diff + layer 1 row 2 col 8）。危险操作仍需解锁 + 二次确认；
  命令在 `crates/nut108-app/src/dfu.rs`（`dfu_status/info/backup/flash/restore/reset`，进度事件 `dfu://progress`）。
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

# 冒烟（56 项；安全断言：写前确认 + 取消零写）
cd web && pnpm dev &
chrome --headless=new --disable-gpu --remote-debugging-port=9224 about:blank &
node tools/ui-smoke.mjs 9224 .workbuddy

# 四视口截图 + 横向溢出
node tools/ui-shot.mjs 1440x900 out/1440.png "http://localhost:1420/?view=2d"
node tools/ui-shot.mjs 1024x768 out/1024.png "http://localhost:1420/?view=2d"
node tools/ui-shot.mjs 375x820  out/375.png  "http://localhost:1420/?view=2d"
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
