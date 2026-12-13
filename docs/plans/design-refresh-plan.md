# NUT108 工作台视觉改造 · 实施计划

> **已被取代（2026-12-05）**：本文记录的是「单页工作台 + 底部灯效栏 + Mantine」时代的视觉改造。
> 工作台 2.0（顶栏 + 模式导航 + 3D 舞台 + 底部配置坞，Tailwind v4 + Radix）已按
> `docs/plans/ui-rebuild-plan.md` 全面重构，本文只作为历史记录与 token 沿革参考，
> 其中的组件路径、类名与 Mantine 相关结论不再适用。现状见 `docs/ui-skeleton.md` §10。
>
> 本文把 `docs/plans/design-refresh-brief.md` 的「要求」翻译成「实现路径 + 任务拆分 + 验收」，
> 并按 **ui-ux-pro-max skill** 的设计智能做第二轮校准。
>
> **优先级：ui-ux-pro-max skill > brief > 本文既有结论。**
> skill 的检索结果是建议而非命令；当它与 brief 的硬件事实例外冲突时，按 skill 自身的
> `style-match` / `color-not-decorative-only` 规则裁定，并在第 9 章透明记录取舍。
>
> 状态：阶段 0 拍板已完成；阶段 1/2/3/5 已于 2026-12-03 落地，执行记录与偏差见第 10 章。
> 行号基于改写前的工作树（`web/src`），改动后以符号名为准重新定位。

---

## 0. 拍板结论与 skill 校准变更

### 0.1 拍板结论

| 项 | 结论 | 对计划的影响 |
|---|---|---|
| 主题范围 | **两套暗色**：石墨冷光（默认）、琥珀终端 | 阶段 4「白纸」本轮跳过；霓虹夜进 backlog |
| 旧蜜桃配色 | **弃用，不保留** | 20 处硬编码全部清除，不留兼容主题 |
| backlog | **全部做**（P0-1 / P0-2 / P1-5 / P1-6 / 入场 / 触控） | 阶段 5 全部纳入本轮 |
| 交付方式 | 只出计划 | 本文即本轮交付物 |

主题 token 基准值（brief 2.2，已按 WCAG 公式实测，两套正文均 ≥4.5:1）：

| 主题 | `--bg` | `--surface` | `--text` | `--accent` | `--selection` | 实测 `--text/surface` |
|---|---|---|---|---|---|---|
| 石墨冷光（默认） | `#101216` | `#1a1e24` | `#eef1f5` | `#5eead4` | `#99f6e4` | 14.77:1 |
| 琥珀终端 | `#100c08` | `#1c150e` | `#f5e6c8` | `#ffb347` | `#ffd08a` | 14.65:1 |

### 0.2 相对上一版的 skill 校准变更（重要）

| # | 上一版 | 校准后 | skill 依据 |
|---|---|---|---|
| 1 | 优先级「brief 为准」 | **skill > brief** | 用户本轮指令 |
| 2 | 展示字 Space Grotesk + 正文 IBM Plex Sans | **Fira Code（展示/数值）+ Fira Sans（正文）** | typography 库命中「Dashboard Data」配对，且现有 CSS 已声明 Fira Sans 未加载，迁移成本最低 |
| 3 | 字阶 11/12/13/14/16/20/26，下限 11px | **12/13/14/16/18/20/24/32；正文 ≥12px，11px 仅留给 eyebrow** | 优先表：`Text < 12px body` 是反模式；font-scale 12 14 16 18 24 32 |
| 4 | 触控目标全局 44×44px | **桌面 ≥24×24 CSS px（WCAG 2.2 AA）；<700px ≥44×44px 且间距 ≥8px** | quick-ref：`web-target-size` 24px + 文档化例外；44×44 是移动端规则 |
| 5 | 未覆盖 | **新增：live-preview-badge 可访问播报** | `contextual-live-badge-updates`：单个 role=status + aria-atomic，完整语句，不裸数字 |
| 6 | 未覆盖 | **新增：`✦` / `⌨` 符号图标改 SVG** | `no-emoji-icons` + `icon-style-consistent`；项目已有 GearIcon 体系 |
| 7 | 未覆盖 | **新增：装饰性 backdrop-blur 收敛** | `blur-purpose`：blur 用于「背景可 dismiss」，不做常驻装饰 |
| 8 | 未覆盖 | **新增：z-index / spacing / motion 三层 token 尺度** | `z-index-management` / `spacing-scale` / `motion-consistency` |
| 9 | 入场序列只写「错峰」 | **30–50ms stagger、exit 为 enter 的 60–70%、仅 transform/opacity、可打断、不阻塞输入** | `stagger-sequence` / `exit-faster-than-enter` / `transform-performance` / `no-blocking-animation` |
| 10 | 未覆盖 | **新增：focus 3:1 状态对比度 + focus-not-obscured 验收** | `focus-appearance` / `focus-not-obscured`（WCAG 2.2 AA） |
| 11 | 未覆盖 | **新增：3D 纹理切换必须 dispose；灯条 `toneMapped=false` 保留** | threejs stack：Critical 级 dispose 规则；硬件事实例外 |

---

## 1. 执行顺序与阶段出口

**按依赖排，不按编号排。** 阶段 0 → 1 → 2 → 3 串行；阶段 5 内部可并行。

| 阶段 | 内容 | 前置 | 出口条件 |
|---|---|---|---|
| 0 · 拍板 | 已完成 | — | 结论 + skill 校准写入本文 |
| 1 · 地基 | 字体 + 字号 + token 骨架（颜色/间距/z-index/动效）+ 无障碍基线 | 0 | 断网字体正常；无 <12px 正文；token 可运行时切换 |
| 2 · 主题主体 | 两套暗色、切换入口、持久化、3D 场景跟随 | 1 | 全界面走查无旧色；对比度达标；重启保持 |
| 3 · 键盘与选中 | 灯条主次 + 选中态（结构 + 主题色） | 2 | 2D/3D 选中可辨且与 RGB 区分 |
| 4 · 明色主题 | 白纸 | — | **本轮跳过** |
| 5 · 打磨 | 底栏、纹理、入场、触控、图标、blur、live badge | 3 | 各自验收通过 |

每阶段出口未达成不得进入下一阶段。阶段 1 内字体与字号可并行，token 骨架先行。

---

## 2. 全局不变量

### 2.1 不参与主题化的颜色（brief 1.3，硬件事实）

| 元素 | 代码落点 | 约束 |
|---|---|---|
| 方向键装饰灯默认青色 | `store/workspace.ts:78` `#3ad9ef` | 保留字面量，不接 `var(--accent)` |
| 前灯条真实 RGB 回读值 | `App.tsx:54-66` `anchorColorsOf()`；`via-keyboard.tsx:1154` `toneMapped={false}` | 已连设备映射不动；`toneMapped=false` 保持真值 |
| 逐键涂色 RGB 草稿 | `workspace.ts` `rgbDraft` / `paintColor` | 数据通道与 UI 主题完全隔离 |
| 设备连接状态色 | 搜索 `connected` / `connecting` / `writing` | 用语义色 token，不接 accent，且**不只靠颜色表达** |

**实施要求**：阶段 2 替换蜜桃色时逐处核对上表，禁止全局正则盲替换；在四处代码旁加注释「硬件事实 / 不随主题变化」。

### 2.2 skill P0/P1 硬约束（贯穿所有阶段）

| 规则 | 落地要求 |
|---|---|
| `color-contrast` | 正文 ≥4.5:1，大字/控件 ≥3:1；两套主题**分别**实测，不互相推断 |
| `focus-states` / `focus-appearance` | 2–4px 焦点环、≥3:1 状态对比度；不得 `outline:none` 无替代；现有 `:focus-visible`（`styles.css:106-109`）保留并校验 |
| `focus-not-obscured` | 顶栏 z40、抽屉 z100/160、Toast z160 不得遮住键盘焦点；见 T1.3 z-index 尺度 |
| `keyboard-nav` | Tab 顺序与视觉顺序一致；所有动作可无指针完成；无键盘陷阱 |
| `color-not-only` | 选中、状态、错误均需结构/文字冗余信号 |
| `no-emoji-icons` / `icon-style-consistent` | 图标统一 SVG，风格一致；装饰图标 `aria-hidden`，独立图标有可访问名 |
| `state-transition` / `motion-consistency` | hover/active/expanded 平滑过渡，统一动效 token |
| `transform-performance` | 入场与状态动画只用 transform / opacity |
| `prefers-reduced-motion` | 现有全局降级 `styles.css:2133-2141` 覆盖所有新动画 |
| `content-jumping` | 徽章出现/消失不推动内容（当前为 absolute，保持） |
| `font-loading` | `font-display: swap`；只 preload 关键字体，避免 FOIT/CLS |

---

## 3. 阶段 1 · 地基

### T1.0 字体资源本地化（前置）

- **目标**：四套本地字体，构建后零外部请求。
- **配对**（skill「Dashboard Data」命中 + 现有栈迁移最小）：
  - 展示字 / 数值：`@fontsource/fira-code` — 品牌标识、数值读数、区块标题。
  - 正文字（拉丁）：`@fontsource/fira-sans` — 界面主体；现有 `styles.css:11` 已声明但未加载，本次补齐。
  - 正文字（中文）：`@fontsource/noto-sans-sc` — `unicode-range` 分片，只引常用字重。
    > 2026-12-06 更新：已改为按静态文案生成子集（10.5 MB → 172 KB，400/500 两档，缺字回退
    > `Microsoft YaHei UI`），`@fontsource/noto-sans-sc` 依赖已移除，见 [fonts.md](../fonts.md)。
  - 等宽数字：`@fontsource/fira-code` 复用，不新增第四套。
- **做法**：`pnpm add` 后 import CSS；用 `@font-face` 显式声明 `font-display: swap`；只 preload Fira Sans 常用字重。
- **验收**：断网 `pnpm build` + `pnpm preview` 字体正常；无外部字体请求；回退栈写在 `font-family` 末尾（`system-ui, sans-serif`）。

### T1.1 字体系统

- **落点**：`styles.css:8-17`、`:97`（`code`）、`:598`（`.ki-code`）、`App.tsx:28-29`（Mantine `fontFamily`）。
- **要点**：展示字与正文字配对；中文正文 `line-height 1.7`、`letter-spacing 0.02em`（brief）；数据密集区 `font-variant-numeric: tabular-nums`；Mantine 与 CSS 同源，避免两套字体栈。

### T1.2 字号层级（47 处上调）

- **落点**：`styles.css` <12px 共 47 处——8px×1（L446）、8.5×2（L730/1360）、9×11（L254/527/687/1225/1283/1532/1596/1621/1759/1786/1907）、9.5×6（L658/832/853/934/1093/1734）、10×15（L573/599/681/718/816/873/1014/1296/1336/1458/1680/1705/1712/1800/1882）、10.5×12（L301/314/327/543/610/897/987/1048/1103/1829/1914/1930）。
- **字阶**（skill font-scale + brief 11px 底线）：`--fs-1: 12px` / `--fs-2: 13px` / `--fs-3: 14px`（桌面正文基准）/ `--fs-4: 16px`（<700px 正文基准，避免 iOS 自动缩放）/ `--fs-5: 18px` / `--fs-6: 20px` / `--fs-7: 24px` / `--fs-8: 32px`。
- **冲突裁定**：brief「不得小于 11px」与 skill「body <12px 反模式」→ **正文/控件 ≥12px**；11px 仅保留给全大写 eyebrow，且须 `letter-spacing ≥ 0.14em`（brief 1.3 第 4 条）。
- **验收**：`grep -nE 'font-size:\s*(8|8\.5|9|9\.5|10|10\.5)px' web/src/styles.css` 无结果；1440px 屏中文标签无需凑近可读。

### T1.3 token 骨架（颜色 + 三层尺度）

- **落点**：`styles.css:8-53`，新增 `web/src/lib/theme.ts`（纯 TS，便于单测）。
- **颜色层**：保留 `--bg/--panel/--line/--text/--accent/--selection`，补 `--selection-soft`、`--bar-idle-stops`、`--case-*`、`--light-*`、`--success/--warning/--error`（语义色独立于 accent）。
- **z-index 尺度**（skill）：现散落 1/3/4/18/22/24/25/30/40/60/100/160 → 收敛为 `--z-base:0` / `--z-key:3` / `--z-hint:18` / `--z-bar:30` / `--z-topbar:40` / `--z-drawer:100` / `--z-dialog:140` / `--z-toast:160`；保证焦点控件不被上层遮挡。
- **spacing 尺度**（skill 4/8 rhythm）：`--sp-1:4px` … `--sp-6:48px`，关键容器 padding/gap 从 token 取值。
- **motion 尺度**（skill）：`--dur-fast:120ms`（hover/press）/ `--dur-base:220ms`（状态切换）/ `--dur-enter:320ms` / `--dur-exit:200ms`（≈60–70%），统一 easing。
- **验收**：`theme.ts` 单测覆盖两套 token 完整性、对比度计算、非法主题回退。

### T1.4 无障碍基线审计（skill 新增）

- **落点**：`App.tsx:279-284` live badge、`styles.css:106-109` focus、各抽屉/弹层。
- **做法**：
  - `live-preview-badge` 加 `role="status" aria-atomic="true"`，措辞保持完整语句（「实时灯效 · 固件回读 · 30 fps」）；fps 高频变化**不逐帧播报**，仅在 active/source 切换时播报一次，避免与 `boot-pill`（`role=status`）、Toast（`role=status`）形成竞争 live region。
  - 主界面补一个 sr-only `<h1>`（品牌名），与 `SettingsDrawer.tsx:320` 的 h1 形成合理层级，不改视觉。
  - 全量检查 Tab 顺序、aria-label 覆盖、焦点环对比度。
- **验收**：仅键盘可完成「连接 → 改键 → 写灯效 → 打开设置 → 关闭」全流程；焦点全程可见且不被遮挡；屏幕阅读器只播报一次状态切换。

---

## 4. 阶段 2 · 主题主体（P1-4）

### T2.1 主题状态与持久化

- **落点**：`store/workspace.ts`：`UiPreferences`（L9-22）加 `themeId: "graphite" | "amber"`；`defaultPreferences()`（L50-87）默认 `"graphite"`；`WorkspaceStore`（L108-133）加 `setThemeId`；持久化白名单（L219-228）加 `themeId`；`resetPreferences()`（L204-212）随之恢复默认。
- **要点**：沿用 `nut108.workspace`（L28），不新建 key；非法值回退默认。
- **验收**：切换 → 关闭 → 重开保持；写入非法值回退。

### T2.2 CSS 变量覆盖 + 首屏无闪烁

- **落点**：`styles.css:8-53` 后新增 `[data-theme="amber"] { ... }`；`main.tsx` 在 `createRoot` 前同步设置 `document.documentElement.dataset.theme`。
- **要点**：`App.tsx` 用 `useEffect` 监听 `themeId` 同步 `data-theme`；两套均 `color-scheme: dark`。
- **验收**：首屏无蜜桃闪色；顶栏、画布、检查器、灯效栏、宏/设置抽屉、弹层、Toast、输入框、滑条、开关、表格、标签全部跟随。

### T2.3 Mantine 主题跟随

- **落点**：`App.tsx:26-47` 静态 `createTheme`、`:243` `MantineProvider`。
- **做法**：改为按 `themeId` 生成的两套（或函数 + token 入参），`primaryColor` 10 阶从 `theme.ts` 的 accent 派生；删除 L26「VIA 暖色系 / 蜜桃色」注释。
- **验收**：Mantine Switch / Slider / Button / Table 选中行与自定义 CSS 一致。

### T2.4 蜜桃硬编码清除（20 处）

- **落点**：TSX `App.tsx:36`；CSS `styles.css:36/38/71/233/238/470/696/740/769/912/1219/1346/1511/1605/1611/1748/1854/1863/2003/2028`。
- **做法**：逐处改 `var(--accent)` / `var(--accent-soft)`；逐处核对 2.1 不变量。
- **验收**：`grep -rniE 'efb4a8|239,\s*180,\s*168|c47c6d' web/src` 无结果。

### T2.5 主题选择入口

- **落点**：`SettingsDrawer.tsx` 通用分区 L357-422，插在 L406 之后、L407 `<Divider>` 之前，复用 `Row`（L81-99）。
- **做法**：`SegmentedControl` 两套主题，每套带 4 色小色卡做视觉预览；绑 `themeId` → `setThemeId`。无需新增分区。
- **验收**：切换即时生效且有预览；reduced-motion 下瞬时切换。

### T2.6 3D 场景跟随主题 + 资源生命周期

- **落点**：`via-keyboard.tsx` 灯光 L1471-1485、外壳材质 L1135-1140 / L1146 / L1173；纹理 dispose L290 / L860 / L910 / L1065-1072 / L1110-1113。
- **做法**：灯光冷暖/强度、外壳 `color` / `specular` 从 `theme.ts` 的 `--case-*` / `--light-*` 派生；石墨冷光偏冷、琥珀终端偏暖；保持 `meshPhongMaterial` 体系。
- **skill 硬约束**：主题切换若重建 `CanvasTexture`，必须 `dispose()`（Critical 级，Three.js 不自动释放 GPU 资源）；灯条 `toneMapped={false}` 保留（硬件事实）；不要关闭 ColorManagement 或用已移除的 `outputEncoding`。
- **验收**：两套主题下材质层次可读；反复切换主题后显存不持续增长（切换 20 次观察）。

### T2.7 装饰性 blur 收敛（skill 新增）

- **落点**：`styles.css:167/184/201/216/771`（常驻元素 blur）、`:417/501/1260/1493`（抽屉/弹层 blur）。
- **做法**：按 `blur-purpose`，抽屉/弹层/模态遮罩保留 blur 表达「背景可 dismiss」；常驻顶栏、boot-pill、hint bar、live badge、灯效栏的装饰性 blur 改为不透明度更高的纯背景，保证文字对比度与性能。
- **验收**：两套主题下所有常驻面板文字 ≥4.5:1；blur 只出现在可关闭浮层。

**阶段 2 出口**：逐套全界面走查无旧配色；正文 ≥4.5:1、控件 ≥3:1；重启保持；2.1 表元素颜色未变；切换 20 次无明显资源泄漏。

---

## 5. 阶段 3 · 键盘主次与选中高亮（P0-3）

### T3.1 未连接时前灯条去彩虹

- **落点**：`via-keyboard.tsx:368-375` fallback `stops` 七色彩虹；链路 `makeLightBarTexture` L403-415 → `BAR_SEGMENT_BOUNDS/WIDTHS` L421-429 → `anchorColors.slice()` L1061。
- **做法**：未连接（`colors.length === 0`）改 `--bar-idle-stops` 低饱和克制色阶（2–3 个相邻低饱和色或中性灰阶）；保留四段分段与 `toneMapped={false}`；连接后真实 RGB 路径不动。
- **验收**：未连接截图第一视觉落点是键盘本体；连接后彩色是设备状态且不压过本体。

### T3.2 键盘本体体积感与材质

- **落点**：`via-keyboard.tsx:1122-1180`、L335-353、L1154-1165。
- **做法**：用外壳高光、内胆暗部、接触阴影（L1179）、键帽明暗关系强化金属+立体键帽；键帽默认色保持中性（`lib/keycapTheme.ts:20-24` 的 `NEUTRAL` 不变）。
- **验收**：静止视图可读出材质层次，不是平涂灰色。

### T3.3 2D 选中态

- **落点**：`Keyboard2D.tsx:52-60`、`styles.css:465-471`（蜜桃光晕 L470）。
- **做法**：
  - **结构信号优先**：键帽 `transform: translateY(-2px) scale(1.04)` + 更重描边/轮廓；不依赖颜色成立。
  - **色彩信号跟随主题**：L470 改 `var(--selection)` / `var(--selection-soft)`；`--accent` 不再承担选中语义。
  - 选中环画在键帽外缘，不与键面 RGB 同区域叠加；`cursor: pointer` 保持。

### T3.4 3D 选中态

- **落点**：`via-keyboard.tsx:301-312`、L335-353、L877-913。
- **做法**：保留并强化抬升（结构信号）；`emissive` 从固定 `#c0c0c0` 改 `--selection` 派生色；必要时用 `makeKeyGlowTexture` 白色径向 + `instanceColor` 加主题色轮廓。当前无蜜桃残留，勿引入。

### T3.5 选中态与数据可读性验收

- 逐套主题跑 2D / 3D 选中截图；选中键立刻可辨且与周围灯效色区分。
- 选中态背景/前景对比度 ≥3:1；`color-not-only` 成立（去掉颜色仍能识别选中）。
- `via-keyboard.tsx:574` 的 `title` tooltip 仅为 hover 提供 RGB 值 → 补键盘可达的等效途径（`tooltip-keyboard`）。
- 2.1 表四元素颜色切换主题后不变。

**阶段 3 出口**：上述截图、对比度、键盘可达性全部通过。

---

## 6. 阶段 4 · 明色主题（本轮跳过）

白纸未纳入本轮拍板，3D 灯光单独适配工作量最大，需等阶段 3 的材质/灯光结论定型后再排期。token 骨架在 T1.3 预留，不写值。

---

## 7. 阶段 5 · 打磨（可并行）

### T5.1 底栏卡片差异化（P1-5）

- **落点**：`LightingBar.tsx:591-692`（调节 L595-633 / 选择 L635-671 / 提交 L673-692）；CSS `styles.css:944-1095`。
- **做法**：打破等栅格——调节窄、选择居中、提交更宽且更重表面（更亮背景 + 描边 + 阴影 + 大圆角）；差异靠结构/描边/留白不只靠颜色；每屏**唯一主 CTA**（`primary-action`），提交块即主 CTA。
- **验收**：不看文字能分清提交/调节；二套主题下主次一致。

### T5.2 纹理层（P1-6）

- **落点**：`styles.css:69-74`，新增 `body::before`。
- **做法**：3–5% 低强度静态纹理（极淡网格或颗粒），SVG data URI 或 `background-image`；`pointer-events: none`、`position: fixed`、低于内容 z-index；两套主题都不脏底；零网络请求、零重绘。
- **验收**：开关前后质感提升而可读性无损失。

### T5.3 入场序列（skill 细化）

- **落点**：`styles.css` 现有 `@keyframes` L2089-2131 后新增，应用到 `.wb`（L207）→ `.stage-zone`（L148）→ `.lighting-bar`（L769 区域）。
- **做法**：3 组错峰，每组间隔 **30–50ms**；`transform`/`opacity` only；enter ≈320ms、exit ≈200ms（60–70%）；用户点击立即跳到终态（interruptible）；动画期间不阻塞输入；reduced-motion 下瞬时完成。
- **验收**：首屏一次入场不打断操作；快速点击不被动画吞掉；降级动效下瞬时。

### T5.4 触控目标（skill 修正）

- **落点**：全界面交互元素；`styles.css` 响应式区 L2146-2200。
- **做法**：桌面 ≥24×24 CSS px（WCAG 2.2 AA），密集工具栏可用「文档化例外」保留更小视觉尺寸但扩大命中区；<700px 断点所有交互元素 ≥44×44px 且相邻间距 ≥8px；鼠标精度不作为移动端的理由。
- **验收**：<700px 逐元素量测命中区 ≥44×44px、间距 ≥8px；桌面无 <24×24 且未记录例外的控件。

### T5.5 符号图标统一（skill 新增）

- **落点**：`LightingBar.tsx:349` 的 `✦`、`MacroDrawer.tsx:330` 的 `⌨`（Unicode 符号当图标）。
- **做法**：替换为项目现有 SVG 图标体系（同 `WorkspaceBar.tsx:154` 的 `GearIcon`）；保持 `aria-hidden` 与视觉尺寸一致；同层图标统一 stroke width。
- **验收**：`grep -rn '[✦⌨]' web/src` 无结果；图标风格一致。

---

## 8. 全量验收

### 8.1 命令

在 `C:/Users/liejiu/Documents/GitHub/nut108-driver/web` 下：

```bash
pnpm typecheck   # tsc -b --noEmit
pnpm lint        # oxlint src
pnpm test        # vitest run（现有 5 个测试文件）
pnpm build       # tsc -b && vite build
```

- 新增单测 `web/src/lib/theme.test.ts`：token 完整性、对比度、非法主题回退；vitest 环境 `node`，DOM 断言走纯函数。
- `web/dist` 被 `.gitignore:30` 忽略，不入库。

### 8.2 skill 交付前检查（web 适配版）

| 类别 | 检查 |
|---|---|
| 视觉 | 无 emoji/符号当图标；图标同风格同 stroke；语义 token 无 ad-hoc hex；pressed 不改布局边界 |
| 交互 | 所有可点元素有 pressed/hover 反馈且 150–300ms；disabled 语义清晰；Tab 顺序=视觉顺序；快捷键可达拖拽操作 |
| 明暗 | 两套主题正文分别 ≥4.5:1；分割线/交互态两套都可辨；抽屉遮罩按真实背景测过对比 |
| 布局 | 375/768/1024/1440 无横向滚动；固定栏不遮内容；4/8 间距节奏；无文字裁切 |
| 无障碍 | 装饰图标 aria-hidden；图标控件有可访问名；颜色非唯一信号；reduced-motion + 最大字号不破版；焦点不被遮挡 |

### 8.3 截图清单

未连接默认视图、两套主题各一张 2D 选中 + 一张 3D 选中、连接后灯条、底栏三块、700px 以下断点、抽屉打开时焦点态。

---

## 9. 风险、取舍与回退

### 9.1 skill 检索结果的采纳/弃用裁定

| skill 结果 | 裁定 | 理由 |
|---|---|---|
| 风格「Glassmorphism」 | **弃用** | skill 自身 `style-match` 要求匹配产品类型；brief 定位「工业实用 · 克制」+ 3D 键盘质感，玻璃风冲突；只采纳其暗色 tech、状态色、焦点/reduced-motion 检查表 |
| 模式「Real-Time / Operations Landing」 | **部分采纳** | 当前是单页工具不是 landing；采纳其「live 状态需真实数据源、可暂停/降频、reduced-motion 静态快照」，弃用 hero/CTA 结构 |
| 色板 `#0F172A` 等 | **弃用** | brief 已拍板两套 hex，且实测正文 14.77:1 / 14.65:1 均达标 |
| 动效「Scroll Reveal」 | **弃用** | 工作台无滚动叙事；改为 brief 要求的首屏 3 组错峰入场，按 skill 动效规则细化 |
| 字体 Fira Code / Fira Sans | **采纳** | 命中 technical dashboard 配对，且与现有 font-family 声明一致 |

### 9.2 风险

| 风险 | 缓解 |
|---|---|
| Noto Sans SC 体积大 | `@fontsource` unicode-range 分片 + 只引常用字重 |
| 两套主题对比度退化 | T1.3 脚本逐 token 算 WCAG 比值写单测；琥珀 `--accent-ink` 用 `#100c08` 重算 |
| 3D 选中与 RGB 混淆 | 结构信号优先 + 选中环在键帽外缘，不靠颜色单独区分 |
| 硬编码误伤硬件事实 | 逐处核对 2.1，禁止全局正则替换 |
| Mantine 与 CSS 双源漂移 | 颜色单一来源 `theme.ts`，Mantine 从 token 派生 |
| blur 收敛改变观感 | 只改常驻装饰层，抽屉/弹层保留；两套主题截图复验 |

> 提交按仓库约定：Conventional Commits + 中文描述，不加 AI Co-Authored 尾注。

---

## 10. 执行记录（2026-12-03 落地）

阶段 0→3 与阶段 5 全部完成，阶段 4（白纸）按拍板跳过。以下只记录**与计划的差异**和验收证据，
逐条任务的做法以第 3–7 章为准。

落地后又按实测反馈补了一轮：灯效栏从「固定高度 + 栏内滚动」改成「内容自适应高度」（见 §10.2 第 9 条），
并新增 `tools/ui/ui-shot.mjs` 用于指定视口截图与横向溢出检查。

### 10.1 落地清单

| 阶段 | 关键文件 | 结果 |
|---|---|---|
| 1 · 地基 | `main.tsx`（字体 import）、`styles.css:8-260`、`lib/theme.ts`、`lib/theme.test.ts`、`components/icons.tsx` | 4 族字体本地化；字阶 12/13/14/16/18/20/24/32；颜色/字号/间距/z 轴/动效五层 token；56 处 <12px 字号上调 |
| 2 · 主题 | `store/workspace.ts`、`App.tsx`、`SettingsDrawer.tsx`、`keyboard3d/via-keyboard.tsx` | 两套暗色 + 持久化 + 首屏无闪 + Mantine 跟随 + 3D 外壳/灯光跟随；20 处蜜桃硬编码清零 |
| 3 · 键盘 | `Keyboard2D.tsx`(CSS)、`via-keyboard.tsx`、`KeyboardStage.tsx` | 未连接灯条改主题色阶；2D 选中抬升+外环；3D 选中抬升为主、微光为辅；画布方向键导航 |
| 5 · 打磨 | `styles.css`、`LightingBar.tsx`、`MacroDrawer.tsx` | 底栏非等栅格 + 单一主 CTA；纹理层；错峰入场；24/44px 命中区；`✦`/`⌨` 换 SVG；常驻 blur 清零 |

### 10.2 相对计划的偏差（均已复验）

| # | 计划 | 实际 | 原因 |
|---|---|---|---|
| 1 | 只 preload Fira Sans 常用字重 | **未做 preload** | Vite 产物文件名带哈希，CSS 级 `@font-face` 无法稳定预加载；`fontsource` 自带 `font-display: swap`，已足够避免 FOIT |
| 2 | 纹理层用 `body::before` | 并入 `body` 背景层 | 少一个 DOM 节点、不引入 z-index 竞争、固定背景不重绘，效果等价 |
| 3 | z 轴收敛为 8 个槽位 | 收敛为 13 个具名槽位 | 保留现有层级语义（工具栏 22 / 检查器 24 / 卡片 25 / 宏 60），只是全部具名；表头吸顶的 `z-index: 1` 属局部层，单独加注不并入全局 |
| 4 | 语义色放进主题 | `--success/--warning/--error/--live` 为**全局常量** | §2.1 要求设备状态色不随主题变化；换主题时「已连接=绿」的直觉不能失效 |
| 5 | 章节未提窄屏底栏 | ≤1180px 收起调节块静态说明；≤700px 模式条改横向滚动、栏高 `min(56vh, 420px)` | 两列栅格下说明文字换行会把唯一主 CTA 顶出可视区；375px 下 44px 命中区会把底栏吃光 |
| 6 | 3D 选中 `emissive` 0.5 | 抬升 1.6→2.4、`emissive` 0.5→0.16 | 原强度把整颗键帽糊成主题色，键帽字符读不出来；结构信号（抬升）足够成立 |
| 7 | T3.5 只补 tooltip 键盘可达 | 新增画布方向键导航 | 3D 键帽是 WebGL 网格，DOM 里没有控件，只补 tooltip 仍然选不到键；`KeyboardStage` 现在 `tabIndex=0` + 方向键按几何邻接移动选中 |
| 8 | — | 新增 `?theme=amber` URL 覆盖 | 截图与排障需要在不改偏好、不点 UI 的前提下强制主题 |
| 9 | 灯效栏固定高 `--lighting-h`（288 / 252 / 300px），超出即栏内滚动 | 改为**内容自适应**：栏 `flex: 0 0 auto` + `max-height: min(58vh, 520px)`，`.workspace` 变 flex 列、画布 `flex: 1` 自动让位 | 固定高度下内容一超就得在栏内滚动，配置区可视面积被压到看不全；现在按内容长高，只有极端窄屏才触到上限并滚动 |
| 10 | 未提窄屏顶栏 | ≤700px 收起「USB 有线 · 充电中」状态徽章 | 375 宽下品牌 + 徽章 + 操作按钮挤不下会把设置按钮推出屏幕；连接状态由「连接键盘 / 断开」按钮文字承担 |

### 10.3 验收证据

```bash
cd web
pnpm typecheck   # tsc -b --noEmit，0 error
pnpm lint        # oxlint src，0 warning / 0 error
pnpm test        # vitest 6 文件 33 用例全过（新增 theme.test.ts 11 例）
pnpm build       # 通过；dist 字体资源约 17 MB（Noto Sans SC 120 分片 × 400/500 两档，woff+woff2 各一份）

# 截图 + 横向溢出检查（需页面带 --remote-debugging-port 跑着）
node tools/ui/ui-shot.mjs 1440x900 out/1440.png "http://127.0.0.1:5178/?theme=amber"
node tools/ui/ui-shot.mjs 375x820  out/375.png
```

| 检查 | 结果 |
|---|---|
| `grep -nE 'font-size:[ ]*(8\|8\.5\|9\|9\.5\|10\|10\.5)px' web/src/styles.css` | 无结果 |
| `grep -rniE 'efb4a8\|239, ?180, ?168\|c47c6d' web/src` | 无结果 |
| `grep -rn '[✦⌨]' web/src` | 无结果 |
| `grep -rn 'fonts.googleapis\|gstatic' web/src web/index.html` | 无结果（仅 Draco 解码器注释提到 gstatic 作为反例） |
| 对比度（`theme.test.ts` 逐 token 计算） | 石墨、琥珀两套：`text/text2/muted/faint` 在 `panel` 与 `panel-2` 上均 ≥4.5:1（最低 5.07:1）；`accent/selection` ≥3:1；`accentInk` on `accent` 11.45:1 / 10.24:1 |
| CSS ↔ `theme.ts` 一致性 | 单测逐条核对 `:root` 与 `[data-theme="amber"]` 的 22 个颜色 token + 3 段 idle 灯条色 |
| 断点 | 1440 / 1024×768 / 768×900 / 375×820 截图走查：无横向滚动，底栏主 CTA 在四个断点均可见，窄屏内滚动只在栏内 |
| 主题持久化 | 切换 → 刷新 → 保持；非法存值回退默认（store 与 `themeOf` 双层兜底） |

### 10.4 仍未覆盖

- 阶段 4「白纸」明色主题：token 骨架已预留，未写值。
- 3D 上下文反复切换的显存曲线：只确认纹理在 `useMemo` 依赖变化时走既有 `dispose()`，未做 20 次循环的量化观测。
- 真实设备（非 mock）下的主题切换：浏览器预览走 mock，3D 材质路径已验证，RGB 回读通道未接真机复验。
- 「动态 15 项」展开时灯效栏会临时长高（1024×768 下 359px，约占视口 47%），未做选中后自动折叠；若后续觉得占地，可在选完模式时收起列表。

### 10.5 文件清单

| 文件 | 职责 |
|---|---|
| `web/src/lib/theme.ts` | 两套 palette、对比度/混色工具、Mantine 10 阶派生、CSS 变量名映射 |
| `web/src/lib/theme.test.ts` | token 完整性、WCAG 对比度、`styles.css` ↔ `theme.ts` 一致性、非法值回退 |
| `web/src/styles.css` | 五层 token、`[data-theme="amber"]` 覆盖、组件样式、断点规则 |
| `web/src/main.tsx` | 字体引入；挂载前写 `data-theme`（首屏无闪） |
| `web/src/store/workspace.ts` | `themeId` + 持久化、`readStoredTheme()`、`?theme=` 覆盖 |
| `web/src/App.tsx` | 按主题生成 Mantine theme、live 徽章播报、sr-only h1 |
| `web/src/components/icons.tsx` | Spark / Keyboard 描边图标 |
| `web/src/components/SettingsDrawer.tsx` | 主题选择行（4 色卡预览） |
| `web/src/components/KeyboardStage.tsx` | 画布方向键导航、焦点环 |
| `web/src/components/keyboard3d/via-keyboard.tsx` | 外壳/灯光/选中色/未连接灯条跟随主题 |
| `web/src/components/LightingBar.tsx`、`MacroDrawer.tsx` | 符号图标换 SVG、主 CTA 结构 |
| `tools/ui/ui-shot.mjs` | 指定视口截图（CDP 设备模拟）+ 横向溢出检查 |
