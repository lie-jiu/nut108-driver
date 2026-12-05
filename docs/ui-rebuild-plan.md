# NUT108 工作台 UI 全面重构计划（Tailwind v4 + Radix）

## 1. 摘要

把现有「单页工作台 + 底部灯效栏」的 UI 全面重写为「顶栏 + 模式导航 + 3D 舞台 + 底部配置坞」的新架构，解决三类已确认问题：底栏过密挤压 3D 舞台、视觉层级扁平且整体过暗、设置抽屉与低频功能（含 DFU）缺少正式入口。

已拍板（用户确认）：

| 决策 | 结论 |
|---|---|
| 重构尺度 | 全面重构，可推翻现有组件与样式 |
| UI 库 / 样式 | 弃用 Mantine 9，改用 **Tailwind CSS v4 + Radix UI** 自建组件层 |
| 布局范式 | 键盘是长方形 → **控件上下分布**（顶部导航、底部配置坞），窗口均衡 |
| 视觉方向 | 保留石墨 / 琥珀两套暗色，**拉高表面层级与对比**，强调色只给主 CTA / 选中 / 焦点 |
| 回归门禁 | 允许同步重写 `tools/ui-smoke.mjs`，但「写设备前确认、取消零写」等安全断言必须保留 |

不改动的边界：Rust 协议与既有 Tauri 命令契约（仅**新增** DFU 命令）、`fixtures/`、`web/public/models`、3D 键盘几何/材质实现、`api/client.ts` + `api/mock.ts` 的调用与计数契约、字体本地打包。

阶段划分：阶段 0 脚手架 → 1 外壳与导航 → 2 灯效/上色/律动 → 3 改键 → 4 宏/方案 → 5 设置瘦身 + 设备(DFU) → 6 视觉与无障碍打磨 → 7 验收与文档。共 8 个阶段，每阶段结束必须 `pnpm typecheck && pnpm lint && pnpm test && pnpm build` 全绿。

---

## 2. 现状分析（问题 → 证据 → 影响）

| # | 问题 | 证据 | 影响 |
|---|---|---|---|
| 1 | 底栏同时承载 5 类职责：20 个模式 tab、当前模式配置卡片、设备状态 Badge、2 个 Popover、主 CTA | [LightingBar.tsx](file:///c:/Users/liejiu/Documents/GitHub/nut108-driver/web/src/components/LightingBar.tsx#L537-L780)（head 区）、`L784-L1090`（body 区）；截图 `.workbuddy/smoke2/smoke-3d.png` | 1024×768 下底栏约占视口 47%（[design-refresh-plan.md](file:///c:/Users/liejiu/Documents/GitHub/nut108-driver/docs/design-refresh-plan.md#L392)），键盘可视面积被压缩 |
| 2 | 当前模式被重复表达：左侧 eyebrow「灯效 / 音乐律动」+ 高亮 tab | `LightingBar.tsx:539-L570` | 视觉噪声，模式语义模糊 |
| 3 | 装饰灯 / 灯色用 Popover 弹出，遮挡键盘右翼 | `LightingBar.tsx:619`（装饰灯）、`L682`（灯色，width 330）；截图 `.workbuddy/smoke2/smoke-device-colors.png` | 主视觉被浮层盖住，且浮层无锚点指向 |
| 4 | 视觉层级扁平：所有卡片同底色 + 细描边，主/次按钮区分弱，整体过暗 | `styles.css` 的 `.lb-block` / `.lighting-bar` 区块；截图 `smoke-dynamic.png` | 缺少焦点与品牌感，「应用并保存」不够突出 |
| 5 | Toast 与抽屉页脚 / 底栏 CTA 区域重叠 | 截图 `.workbuddy/smoke2/smoke-settings.png`（Toast 压住页脚） | 反馈遮挡操作区 |
| 6 | 组件巨石化 | `LightingBar.tsx` 45KB、`SettingsDrawer.tsx` 39KB、`store/app.ts` 30KB、`styles.css` 53KB | 改动风险高、难以并行 |
| 7 | 设置抽屉内容密度不均：方案管理挤在抽屉里，底部大片空白 | `SettingsDrawer.tsx:32`（SECTIONS）、`L458-L723`（profiles 区）；截图 `smoke-settings.png` | 高频的方案管理与低频的许可说明混在同一容器 |
| 8 | DFU 刷机无 GUI 入口 | [README.md](file:///c:/Users/liejiu/Documents/GitHub/nut108-driver/README.md#L65)；`crates/nut108-app/src` 无任何 `dfu` 符号；`nut108-dfu` 未被 app 依赖（[Cargo.toml](file:///c:/Users/liejiu/Documents/GitHub/nut108-driver/crates/nut108-app/Cargo.toml#L11-L33)） | 用户必须回 CLI 才能刷机/备份 |
| 9 | Mantine 定制受限：Slider 轨道渐变被 `::before` 盖住、输入框边框对比仅 1.3:1 | `LightingBar.tsx:31-L34` 注释；[ui-skeleton.md](file:///c:/Users/liejiu/Documents/GitHub/nut108-driver/docs/ui-skeleton.md#L348-L355) | 每个控件都要写覆盖 hack，样式不可控 |
| 10 | 相机 framing 余量 1.22，键盘只占舞台中段，上下大片空白 | [via-keyboard.tsx](file:///c:/Users/liejiu/Documents/GitHub/nut108-driver/web/src/components/keyboard3d/via-keyboard.tsx#L1355-L1368) | 舞台空洞，窗口不均衡 |

---

## 3. 目标设计

### 3.1 布局（上下均衡，键盘横向占满）

```
┌──────────────────────────────────────────────────────────────────────┐
│ TopBar 48px   品牌 │ 设备胶囊(连接方式·电量·固件) │ 3D/2D │ 连接/断开 │ ⚙ │  ← 保留 4 个全局动作
├──────────────────────────────────────────────────────────────────────┤
│ ModeRail 44px  改键 · 灯效 · 上色 · 律动 · 宏 · 方案 · 设备            │  ← 7 个一级上下文
├──────────────────────────────────────────────────────────────────────┤
│                                                                      │
│              3D 舞台（flex-1，键盘横向占满，相机按舞台尺寸 fit）          │
│                                                                      │
├──────────────────────────────────────────────────────────────────────┤
│ Dock ≤34vh    [当前上下文配置：横排控件组]        草稿摘要 │ 次要 │ 主 CTA │  ← 每屏唯一主 CTA
└──────────────────────────────────────────────────────────────────────┘
```

尺寸与约束：

- TopBar 固定 48px；ModeRail 固定 44px（每项命中区 ≥ 44×36）；Dock `flex: 0 0 auto`，`min-height: 168px`，`max-height: 34vh`，超出在 Dock 内部滚动（不再出现「栏内滚动把配置压到看不全」的旧问题，因为控件改为横排）。
- 舞台 `flex: 1`，键盘横向占满：相机 framing 余量 `1.22 → 1.08`（`via-keyboard.tsx:1362`），保持「宽高取大者」策略；改完必须用 `tools/ui-shot.mjs` 在 1440×900 / 1280×800 / 1024×768 三个视口截图确认键盘四边不被裁切。
- 右侧按键检查器仅在「改键」上下文且选中键时滑出（临时上下文，不常驻），宽度 358px → 320px，同步调整 `INSPECTOR_RESERVED_PX` 与相机偏移。
- Toast 统一停靠右下角但**位于 Dock 之上、Dock 右侧留出 320px 安全区**（`bottom: calc(dockHeight + 16px)`），不再压住页脚与 CTA。

### 3.2 信息架构（7 个一级上下文）

| 上下文 | Dock 内容 | 主 CTA | 迁移来源 |
|---|---|---|---|
| 改键 | 层选择（0–4）+ 草稿摘要（N 处待写入）+ 丢弃草稿 | 应用本层 | `KeyInspector.tsx` 的层/草稿/应用逻辑；功能列表留在右侧面板 |
| 灯效 | 效果选择（Radix Select：单色常亮 / 单色呼吸 / 动态 15 项 / 设备效果 N）+ 亮度 / 速度 / 色相 / 饱和度横排 | 应用并保存 | `LightingBar.tsx` effect 分支（`L784-L890`） |
| 上色 | 画笔（色相/饱和度）+ 上色层开关 + 快捷颜色 + 记录读写（记录 0 读/写、写入 147 键）+ 清除 | 应用上色层 | `LightingBar.tsx` paint 分支（`L1013+`） |
| 律动 | 实时状态 + 21 段频谱（固定 240px 宽）+ 启停/暂停 + 回环设备 + gain/tilt/floor/peak/desat/fps | 保存参数并重启 | `LightingBar.tsx` rhythm 分支（`L892-L1011`）+ `RhythmLivePanel` |
| 宏 | 槽位列表 + 动作编辑器 + 提示 | 写入宏 | `MacroDrawer.tsx`（不再是底部抽屉） |
| 方案 | 方案列表 + 保存 / 应用 / 导入导出 / 备份恢复 | 应用方案 | `SettingsDrawer.tsx` profiles 区（`L458-L723`） |
| 设备 | 设备信息 + 休眠 + 灯色只读预览（读取灯色 / 实时预览开关 / 预览增益）+ 装饰灯档位与亮度 + **DFU（状态 / 芯片信息 / 整片备份 / 刷写 / 恢复 / 复位）** | 按操作变化（刷写为危险按钮） | 装饰灯与灯色 Popover（`LightingBar.tsx:619-L780`）+ 新增 DFU |

要点：

- 装饰灯 / 灯色从 Popover 改为「设备」上下文内的常驻面板 → **彻底消除遮挡键盘的浮层**。
- 动态 15 项不再铺成 20 个 tab，改用 Select → ModeRail 与 Dock 密度同时下降。
- 灯效互斥口径不变：同一时刻只有一个上下文在写灯效；切上下文时沿用现有「停止律动 / 关闭实时预览」确认逻辑（`LightingBar.tsx:439-L469`）。

### 3.3 视觉系统（拉高表面层级与对比）

新增表面/描边/阴影 token（写入 `tokens.css`，颜色仍由 `lib/theme.ts` 单一来源）：

| token | 用途 | 石墨取值方向 |
|---|---|---|
| `--surface-0` | 舞台底（最暗） | 现有 `--bg` 再压一档 |
| `--surface-1` | Dock / 面板底 | 现有 `--panel` |
| `--surface-2` | 控件底（输入框、滑条槽、卡片） | 现有 `--panel-2` |
| `--surface-3` | 悬停 / 激活 / 弹层底 | 现有 `--panel-3` |
| `--stroke` / `--stroke-strong` | 1px 描边（0.10 / 0.20 alpha） | 比现有 `--line` 提高一档 |
| `--shadow-1/2/3` | 卡片 / 浮层 / 模态三级阴影 | 现有单一 `--shadow` 拆三级 |
| `--focus-ring` | 焦点环（accent 2px + 2px offset） | 统一替换散落 focus 样式 |

规则（写进 `src/styles/app.css` 的 `@layer components`）：

- 强调色 `--accent` 只用于：主 CTA 实心底、选中态、焦点环、live 指示。次要按钮一律 ghost + `--stroke-strong`；危险操作（刷写 / 清除 / 重置）用 `--error`。
- 舞台背景：径向聚光（中心 `--surface-0` 提亮 6%）+ 1px 细网格底纹（alpha ≤ 0.04），让键盘成为唯一视觉焦点；`prefers-reduced-motion` 下底纹静态。
- 卡片层级靠「底色差 + 阴影」而非仅描边；Dock 内控件组之间用 16px 间距与 1px 分隔线，不再每块都套卡片。
- 沿用现有字号（12/13/14/16/18/20/24/32）与 4/8 间距节奏，避免回归；数值统一 `tabular-nums`。
- 两套主题 palette 字段扩展（新增 surface/stroke/shadow/focus），`theme.test.ts` 继续锁「CSS ↔ theme.ts 逐条一致 + WCAG 对比度」。

### 3.4 技术栈与目录

依赖变更（版本已核验：`@tailwindcss/vite@4.3.5` peer 支持 `vite ^8`；`radix-ui@1.8.2` peer 支持 React 19）：

| 动作 | 包 |
|---|---|
| 移除 | `@mantine/core`、`@mantine/hooks` |
| 新增 | `tailwindcss@4.3.5`、`@tailwindcss/vite@4.3.5`、`radix-ui@1.8.2` |
| 保留 | react 19.3.1、zustand 5.1.0、@react-three/fiber 9.8.2、@react-three/drei 10.7.9、three 0.187.0、@tauri-apps/api、字体包、vitest、oxlint、typescript |

目录结构（`web/src/`）：

```
src/
├── main.tsx                  字体 import + 挂载前写 data-theme（不变）
├── App.tsx                   只做 Providers + AppShell（< 200 行）
├── styles/
│   ├── tokens.css            :root / [data-theme="amber"] 全部 CSS 变量（theme.ts 的落盘表）
│   └── app.css               @import "tailwindcss"; @theme inline 映射; @layer components 语义类
├── ui/                       基于 radix-ui 的自建组件
│   ├── Button.tsx  IconButton.tsx  Badge.tsx  Card.tsx  Field.tsx
│   ├── Slider.tsx  HueSlider.tsx  NumberInput.tsx  SearchInput.tsx
│   ├── Select.tsx  Switch.tsx  Tabs.tsx  Collapsible.tsx  ScrollArea.tsx
│   ├── Dialog.tsx  Drawer.tsx  Tooltip.tsx  Toast.tsx  ConfirmDialog.tsx
│   └── icons.tsx             描边 SVG 图标集（替代 components/icons.tsx）
├── layout/
│   ├── AppShell.tsx  TopBar.tsx  ModeRail.tsx  Stage.tsx  Dock.tsx  ToastHost.tsx
├── features/
│   ├── remap/    KeyInspector.tsx  DockRemap.tsx
│   ├── lighting/ DockLighting.tsx  EffectSelect.tsx  LightPreview.tsx
│   ├── paint/    DockPaint.tsx  PaintSwatches.tsx
│   ├── rhythm/   DockRhythm.tsx  Spectrum.tsx  RhythmLivePanel.tsx
│   ├── macros/   DockMacros.tsx  MacroEditor.tsx
│   ├── profiles/ DockProfiles.tsx
│   ├── device/   DockDevice.tsx  DeviceColors.tsx  ArrowLight.tsx  DfuPanel.tsx
│   └── settings/ SettingsDrawer.tsx（通用 / 开机自启 / 关于 / 许可）
├── keyboard3d/                via-keyboard.tsx（保留，相机参数调整）
├── components/                仅保留 Keyboard2D.tsx / KeyboardStage.tsx / PageBoundary.tsx / WriteWarning.tsx
├── lib/  store/  api/         保持（lib/theme.ts 扩展字段，store 增加 mode 与 dfu action）
```

删除：`web/src/styles.css`（53KB）、`components/LightingBar.tsx`、`components/MacroDrawer.tsx`、`components/KeyInspector.tsx`、`components/SettingsDrawer.tsx`、`components/ConfirmDialog.tsx`、`components/Toast.tsx`、`components/Spectrum.tsx`、`components/WorkspaceBar.tsx`、`components/icons.tsx`（内容迁入 `ui/` 与 `features/`）。

Tailwind v4 接入：`vite.config.ts` 增加 `tailwindcss()` 插件；`app.css` 用 `@theme inline { --color-surface-1: var(--surface-1); … }` 把语义 token 暴露成工具类（`bg-surface-1`、`border-stroke`、`shadow-2`），组件内不写裸 hex。

Radix 使用要点（消除旧 hack）：

- `Slider`：自控轨道渲染 → 色相彩虹 / 饱和度 / 亮度渐变直接画在 track 上，不再需要 `.mantine-Slider-track::before` 覆盖。
- `Select`：效果选择、记录选择、回环设备、启动模式。
- `Dialog`：确认框、设置抽屉（侧滑变体）、DFU 危险确认。
- `Switch` / `Tooltip` / `Collapsible` / `ScrollArea` / `Tabs`（ModeRail）。
- 所有交互组件保留 `data-testid`（新命名见 §7）。

### 3.5 状态与持久化

- `store/workspace.ts` 新增 `mode: "remap" | "lighting" | "paint" | "rhythm" | "macros" | "profiles" | "device"`，作为一级上下文；原 `lightingMode`（`effect:<n> | rhythm | paint`）保留为「灯效/上色/律动」内部的二级选择，并在切换时双向同步。
- 持久化 key 升版为 `nut108.workspace.v2`；读取时从 `nut108.workspace` 迁移（`lightingMode: "paint" → mode: "paint"`、`"rhythm" → mode: "rhythm"`、其余 → `lighting`），非法值回退默认。
- URL 覆盖参数保留 `?theme=` `?view=` `?effects=`，新增 `?ctx=<mode>`（截图/冒烟用，不写回偏好）。
- `store/app.ts`：命令调用、确认流程、`busy`/`lastError`/`toast` 语义不变；新增 DFU 相关 action（`dfuStatus/dfuInfo/dfuBackup/dfuFlash/dfuRestore/dfuReset`）与进度订阅。

---

## 4. 分阶段实施

### 阶段 0 · 脚手架与基线

**做什么**

1. `web/package.json`：移除 Mantine，新增 Tailwind / Radix；`vite.config.ts` 加 `tailwindcss()`。
2. 新建 `src/styles/tokens.css`（从 `theme.ts` 落盘，含新增 surface/stroke/shadow/focus token）与 `src/styles/app.css`；`lib/theme.ts` 扩展 palette 字段与 `CSS_TOKEN_MAP`。
3. `lib/theme.test.ts` 改为读 `src/styles/tokens.css`（替换原 `styles.css` 路径），保留「逐条一致 + 对比度 ≥4.5:1 / 控件 ≥3:1」断言。
4. 建 `src/ui/` 全部基础组件（Button/IconButton/Badge/Card/Field/Slider/HueSlider/NumberInput/SearchInput/Select/Switch/Tabs/Collapsible/ScrollArea/Dialog/Drawer/Tooltip/Toast/ConfirmDialog + icons）。
5. 记录基线截图：`tools/ui-shot.mjs` 跑 1440×900 / 1280×800 / 1024×768 / 375×820，存入 `.workbuddy/ui-rebuild/baseline/`。

**出口**：`pnpm typecheck && lint && test && build` 全绿；`src/ui/` 有独立 vitest 冒烟（Slider 键盘操作、Dialog 焦点陷阱、Select 选中回显）。

### 阶段 1 · 外壳与导航

**做什么**

1. `layout/AppShell.tsx` + `TopBar.tsx` + `ModeRail.tsx` + `Stage.tsx` + `Dock.tsx` + `ToastHost.tsx`；`App.tsx` 精简到 Providers + AppShell。
2. `ModeRail` 用 Radix Tabs，7 个上下文；`workspace.ts` 加 `mode` 与 v2 持久化迁移。
3. 相机 framing 余量 `1.22 → 1.08`（`via-keyboard.tsx:1362`）；检查器宽度 358 → 320 并同步 `INSPECTOR_RESERVED_PX`。
4. Toast 定位改为「Dock 之上 + 右侧安全区」。
5. 未迁移的上下文先渲染占位（明确标注 TODO，不得留空白）。

**出口**：新外壳可运行，3D/2D 切换、连接/断开、设置入口、Toast 位置达标；四视口截图无横向溢出、键盘不被裁切。

### 阶段 2 · 灯效 / 上色 / 律动（最高优先级）

**做什么**

1. `features/lighting/DockLighting.tsx`：效果 Select + 亮度/速度/色相/饱和度横排；主 CTA「应用并保存」+ 次要「丢弃草稿」；保留「固件量化亮度 ±4 容差」「速度只对动态效果有效」等现有提示文案。
2. `features/paint/DockPaint.tsx`：画笔、快捷颜色、上色层开关、记录读写、清除；保留「动态灯效/律动不会改掉这些键」的说明与 `paintLayer` 逻辑（`lib/paintLayer.ts` 不改）。
3. `features/rhythm/DockRhythm.tsx`：迁移 `RhythmLivePanel`（唯一订阅完整 `rhythm` 的组件，10 Hz 不拖累整栏）+ 21 段频谱 + 启停/暂停 + 参数；`Spectrum.tsx` 迁入 `features/rhythm/`。
4. `features/device/` 接管装饰灯与灯色（阶段 5 完成 DFU 部分，本阶段先落地灯色/装饰灯面板，删除两个 Popover）。
5. 删除 `components/LightingBar.tsx`。

**出口**：灯效互斥、上色层不被动态灯效覆盖、律动启停/暂停与包/s 归零、读色 130 颗、实时预览徽章——全部在新冒烟里通过。

### 阶段 3 · 改键

**做什么**

1. `features/remap/KeyInspector.tsx`（右侧面板，320px）：当前功能、默认键码（十六进制 + 恢复默认）、编辑层、功能列表 + 搜索、应用。
2. `features/remap/DockRemap.tsx`：层选择 + 草稿摘要 + 丢弃 + 主 CTA「应用本层」。
3. 保留画布方向键导航（`KeyboardStage.tsx`）、选中抬升与标记环、涂色模式不弹面板的既有约定。

**出口**：选中键 → 赋值 → 草稿计数 → 确认框（含官方网页驱动提示与改动范围）→ 取消零写 → 确认后写 1 次 → 读回一致提示，全链路通过。

### 阶段 4 · 宏 / 方案

**做什么**

1. `features/macros/`：从底部抽屉改为「宏」上下文；槽位列表 + 动作编辑器 + 键码选择（复用 `KeycodePicker` 逻辑，注意键码目录重复 `raw` 值的历史坑）；Dock 超出时用 Collapsible 分组，不再覆盖灯效栏。
2. `features/profiles/`：方案列表、保存/重命名/复制/删除、导入导出（走 `tauri-plugin-dialog`）、应用（分阶段进度）、恢复；从设置抽屉移出。

**出口**：宏写入、方案应用的分阶段进度与失败停在该阶段的语义不变；设置抽屉中不再有方案区。

### 阶段 5 · 设置瘦身 + 设备（DFU）

**做什么**

1. `features/settings/SettingsDrawer.tsx`：仅保留 通用（主题 / 视图 / 动效 / 提示 / 重置偏好）、开机自启、关于（版本、作者、致谢、源码）、许可（GPL-3.0-or-later、使用条款）。版本号从 TopBar 移入「关于」。
2. `features/device/DockDevice.tsx`：设备信息、休眠、灯色只读预览、实时预览开关与增益、装饰灯档位/亮度。
3. **DFU（新增 Rust + GUI）**
   - `crates/nut108-app/Cargo.toml` 增加 `nut108-dfu = { path = "../nut108-dfu" }`（并入 `tauri` feature）。
   - `crates/nut108-app/src/commands.rs` 新增命令：`dfu_status`（`app_present()` + `list_dfu_devices()`）、`dfu_info`（`Wb32Dfu` + `ChipInfo`）、`dfu_backup`（`backup::capture` + `backup::save`，带 `app.emit("dfu://progress")`）、`dfu_flash`（`flash::flash_image`，`FlashOptions` + `FlashProgress` 事件）、`dfu_restore`、`dfu_reset`；错误统一走现有 `ApiResult`。
   - 参考实现：`crates/nut108-cli/src/dfu.rs`（`status/info/backup_flash/flash_image/restore/reset_only/keyboot`，`L89-L400`），命令语义与安全提示保持一致。
   - `features/device/DfuPanel.tsx`：模式引导（设备需进 bootloader、Zadig 绑 WinUSB）、状态/芯片信息、整片备份（选路径）、刷写（选固件 + SHA-256 校验 + 进度条 + 二次危险确认）、恢复、复位。
   - `store/app.ts` 增加对应 action；`api/mock.ts` 增加 mock 分支（浏览器预览可走通流程，不接真机）。
   - 真机验收前**不得**默认启用刷写入口：面板需显式「我已进入 DFU 模式」勾选才解锁危险操作。

**出口**：`cargo test -p nut108-app --features tauri` 与 `cargo clippy -p nut108-app --features tauri --all-targets` 全绿；离线 mock 下 DFU 流程可走通；真机 DFU 验收另列（见 §7）。

### 阶段 6 · 视觉与无障碍打磨

**做什么**

1. 落地 §3.3 全部 token 与语义类；舞台聚光 + 网格底纹；三级阴影；焦点环统一。
2. 无障碍复核：正文 ≥4.5:1、控件 ≥3:1（`theme.test.ts` 锁住）、ModeRail 项 ≥44×36、主 CTA ≥40px 高、图标按钮 `aria-label`、装饰图标 `aria-hidden`、Dialog 焦点陷阱与 Esc、live region 播报（保留 `LivePreviewBadge` 的 sr-only 播报设计）、`prefers-reduced-motion` 与应用内「减少动效」双开关。
3. 动效：入场错峰 ≤3 组、exit ≈ enter 的 60–70%、只动 transform/opacity。

**出口**：四视口截图走查；键盘可完成「选上下文 → 调参 → 应用」主链路；无横向溢出。

### 阶段 7 · 验收与文档

**做什么**

1. 重写 `tools/ui-smoke.mjs`（新 `data-testid` 命名 + 新 DOM 结构），保留并扩展安全断言（见 §7）。
2. `tools/ui-shot.mjs` 保持，纳入四视口截图与横向溢出检查。
3. 文档：`docs/ui-skeleton.md` 新增 §10「工作台 2.0」（结构、上下文、交互契约、验收）；`docs/design-refresh-plan.md` 顶部标注「已被 ui-rebuild-plan 取代」；`README.md` 更新技术栈（去 Mantine，加 Tailwind/Radix）、仓库结构与 DFU GUI 入口说明。

---

## 5. 不变量（任何阶段不得破坏）

1. **写设备前必须弹确认框，取消路径零写命令**（`store/app.ts` 的 `useConfirm` + `api/mock.ts` 的 `window.__nut108Mock.calls` 计数）。
2. 确认框必须写明「关闭官方网页驱动 / WebHID 占用 / 互相覆盖」风险与本次改动范围（`WriteWarning` 文案保留）。
3. 灯效互斥口径、律动启停与暂停语义、上色层不被动态灯效/律动覆盖（`lib/paintLayer.ts` 逻辑不动）。
4. Tauri 命令名与 `api/client.ts` 契约不变（仅新增 `dfu_*`）；`listen` 事件名不变（新增 `dfu://progress`）。
5. 3D 失败回退 2D、画布方向键导航、reduced-motion、字体本地打包零外部请求。
6. 颜色单一来源 `lib/theme.ts` + CSS 落盘一致性单测；设备状态语义色（success/warning/error/live）不随主题变化。
7. 未连接时不阻断：仍用 `FALLBACK_LAYOUT` 渲染模型。

---

## 6. 决策记录与范围外

已拍板：全面重构；Tailwind v4 + Radix；上下布局（顶部导航 + 底部配置坞）；拉高表面层级与对比；允许同步改冒烟脚本。

本轮**不做**（避免范围膨胀）：

- 明色主题（token 位置预留）。
- 键帽默认字符：`KeyLayout` 无默认键码（[types.ts](file:///c:/Users/liejiu/Documents/GitHub/nut108-driver/web/src/api/types.ts#L118-L132)，`fixtures/layout/nut108-layout.json` 亦无），需从固件仓库 keymap 生成新 fixture，属独立任务。
- 3D 材质/几何重做、3D 性能优化。
- 移动端/触屏适配（桌面 Tauri 应用）。

---

## 7. 验证

### 命令门禁（每阶段必跑）

```bash
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p nut108-app --features tauri
cargo clippy -p nut108-app --features tauri --all-targets
```

### 冒烟（重写后）

```bash
cd web && pnpm dev &
"/c/Program Files/Google/Chrome/Application/chrome.exe" --headless=new --disable-gpu \
  --remote-debugging-port=9224 --user-data-dir=<临时目录> --window-size=1440,920 about:blank &
node tools/ui-smoke.mjs 9224 .workbuddy
```

必须覆盖（沿用旧 59 项语义，按新结构重写）：

| 分组 | 断言要点 |
|---|---|
| 启动 | 自动连接、只读一次设备数据、连接方式胶囊、单一主视图、无旧侧栏 |
| 导航 | 7 个上下文可切换、切换后 Dock 内容互斥且无残留控件 |
| 改键 | 选中键 → 草稿计数 → 确认框（含风险与改动范围）→ **取消零写** → 确认写 1 次 → 读回一致 |
| 灯效 | 效果 Select 切换、单色无速度项、动态 15 项可选、设备效果 N 可回写、应用并保存 |
| 上色 | 画笔/快捷颜色/记录读写、上色层开关、动态灯效不改已上色键 |
| 律动 | 21 段频谱、启停、暂停后包/s 归零、参数保存 |
| 宏 | 槽位与动作编辑、写入宏、键码目录重复 raw 不崩（回归历史坑） |
| 方案 | 保存/应用（分阶段进度）/导入导出/恢复 |
| 设备 | 读色 130 颗、实时预览开关与徽章、装饰灯档位、休眠、DFU 面板引导与危险操作解锁 |
| 设置 | 四个分区、主题切换与持久化、开机自启保存 |
| 断开 | 断开后主视图不空白、未连接 3D 全景可预览 |

### 截图与溢出

```bash
node tools/ui-shot.mjs 1440x900 .workbuddy/ui-rebuild/1440.png
node tools/ui-shot.mjs 1280x800 .workbuddy/ui-rebuild/1280.png
node tools/ui-shot.mjs 1024x768 .workbuddy/ui-rebuild/1024.png
node tools/ui-shot.mjs 375x820  .workbuddy/ui-rebuild/375.png   # 窄视口用 CDP 设备模拟
```

判据：无横向滚动；键盘四边不被裁切；Dock 主 CTA 在四个视口均可见；Toast 不压 CTA。

### 真机验收（阶段 5 之后）

- 改键 / 灯效 / 逐键上色 / 宏 / 方案应用 五条写入路径（沿用 M4 口径）。
- 律动 60 s 帧率与包/s、暂停保持、停止交还固件。
- DFU：备份 256 KiB → 刷写 → 重枚举 → 整片恢复 → keymap diff 0 差异（沿用 M8 口径）。

---

## 8. 风险与回退

| 风险 | 缓解 |
|---|---|
| Tailwind v4 与 Vite 8 / TS 7 兼容 | 已核验 `@tailwindcss/vite@4.3.5` peer 含 `vite ^8`；若构建异常，退回 `@tailwindcss/postcss` |
| Radix 与 React 19 StrictMode 行为差异 | 已核验 `radix-ui@1.8.2` peer 含 React 19；阶段 0 先写 ui 组件单测 |
| 一次性替换 UI 库导致长时间不可用 | 按 feature 逐个迁移（阶段 2→5），每阶段可 build、可跑冒烟子集；旧组件文件保留到对应阶段结束才删 |
| 冒烟脚本与 DOM 同步改造漏项 | 阶段 1 先落 `data-testid` 命名表；冒烟按分组重写，安全断言（取消零写）单独成组且不允许删减 |
| 相机余量收紧后键盘被裁 | 阶段 1 单独验收，四视口截图；异常则回退到 1.15 |
| DFU GUI 引入高风险写操作 | 危险操作需显式勾选 + 二次确认 + SHA-256 校验；默认不解锁；真机验收前仅 mock |
| `nut108-app` 引入 `nut108-dfu` 增大体积 / 编译冲突 | 仅在 `tauri` feature 下引入；`cargo clippy -p nut108-app --features tauri` 单独门禁 |
| 主题 token 迁移导致对比度回归 | `theme.test.ts` 继续逐 token 计算 WCAG 并锁阈值 |

回退策略：每个阶段单独提交；出现阻断问题时 `git revert` 该阶段提交即可回到上一阶段可运行状态（不跨阶段混改）。
