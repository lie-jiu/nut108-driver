# nut108-driver

WEIKAV / LEKU **NUT108** 三模机械键盘的主机侧驱动：改键、宏、灯效、逐键上色、配置方案、音乐律动、键位备份与固件刷写。

> 状态：**M0 / M1a / M1b / M2 / M3 / M4 全部完成**，M4 真机 GUI 点击写入 5/5 通过（改键 / 灯效 / 逐键 RGB / 宏 / 方案应用），修复轮三项 P0 真机复核通过。宏页「+ 动作」黑屏已定位并修复（键码目录存在重复 `raw` 值，Mantine `Select` 抛错卸载整棵 React 树），已加单测与页面错误边界，并经用户真机复测宏可用。**M5 已产出 0.1.0 MSI（5.23 MiB）与便携 exe（12.98 MiB），含 SHA256 与发布说明**；干净 Windows 安装/卸载、代码签名、中文安装界面与正式图标仍待办。**M6 音频引擎与 `nut108 rhythm` 已落地**：离线 fixture 通过，release 实机 60 s = 29.6 fps / 148 包/s。**M7 律动功能已落地**：现为单页工作台底栏的灯效模式之一（原独立「律动」页属历史实现，已于 2026-12-03 删除，见 `docs/ui-skeleton.md` §9），含设备选择、gain/desat/tilt/floor/peak/fps、启停/暂停、21 段实时频谱与包/s，设置写入 `settings.json`，支持 Windows 开机自启与启动模式；离线门禁与 UI 冒烟通过。30 分钟门禁、真机状态矩阵与登录自启未验。**M8 DFU 刷机代码完成 + 真机验收通过（2026-12-02）**：`nut108-dfu` + `nut108 dfu` 子命令覆盖状态检测、芯片信息、整片备份、SHA-256 刷写、恢复与复位；离线 30 项测试通过，真机走通「备份 256 KiB → 刷 69.0.3 → 重枚举 → 整片恢复 → keymap diff 0 差异」，官方工具读回哈希一致。注意 WB32 是私有协议，`dfu-core` 不适用，实际用 `nusb` + 官方命令层移植。**固件 69.1.0 的 `0x2D` 读色与 `0x2E` 设备状态已接入驱动**（CLI `status`/`colors`、GUI 连接徽章与只读灯色预览），真机 USB 链路验证通过。提交/推送状态以 `git status` 为准，文档不记录易漂移的哈希。
> 新会话从 [docs/HANDOFF.md](docs/HANDOFF.md) 开始：现状、真机事实、CLI 速查、验收清单与坑清单。
> GUI 外观按 [the-via/app](https://github.com/the-via/app) @ `75a7275` 移植（GPL-3.0，许可与源码说明见 `THIRD_PARTY_NOTICES.md`）：3D 键盘常驻；**2026-12-05 起为「工作台 2.0」**——顶栏 + 7 项模式导航 + 3D 舞台 + 底部配置坞（Tailwind v4 + Radix UI，取代 Mantine），前脸灯条 4 段按 RGB 锚点上色。结构与交互约定见 `docs/ui-skeleton.md` §10。
> 视觉规范：两套暗色主题（石墨冷光默认 / 琥珀终端）、Fira + Noto Sans SC 本地字体、颜色/字号/间距/z 轴/动效五层 token，配色单一来源 `web/src/lib/theme.ts`（落盘 `web/src/styles/tokens.css`，单测逐条核对 + WCAG）；配置坞高度按内容自适应。历史改造记录见 `docs/design-refresh-plan.md`（已被工作台 2.0 取代）。
>
> 已有产物：官方基线与协议事实（`docs/baseline/`）、原始帧与布局/宏/RGB fixture（`fixtures/`）、Cargo 工作区 5 个 crate、Tauri 2 桌面应用（单页工作台：3D 常驻 + 改键 / 灯效 / 宏 / 方案 / 设置叠层，React 19 + R3F 9，`web/`）、CI 与许可模板。真机已打通 `probe`、`keymap`、`macro`、`light`、`rgb`、`sleep`、`raw`、`watch`、`profile` 全部 CLI；GUI 已在真机上验证只读路径与五个写入场景。Rust 测试在 MSVC 与 GNU、stable 与 1.92 四组全绿；前端 typecheck / lint / test / build 通过。

## 本地构建

```bash
# Rust（Windows：需要 MSVC 链接器；无 MSVC 时用 GNU 目标，见 docs/plan.md §14.2）
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# commands.rs 整模块由 #[cfg(feature = "tauri")] 门控，上面的 workspace 命令不编译它：
cargo test -p nut108-app --features tauri
cargo clippy -p nut108-app --features tauri --all-targets

# 前端
cd web && pnpm install && pnpm typecheck && pnpm lint && pnpm test && pnpm build

# 桌面应用（Windows：需要 MSVC 链接器与 WebView2）。编译期要 web/dist；debug 窗口加载 dev server
cd web && pnpm build && pnpm dev &
cargo run -p nut108-app --features tauri

# 重新生成布局映射与 trace（输入需从固定 commit 取，见 docs/baseline/sources.md）
python scripts/gen_layout_fixture.py --via nut108-via-v3.json \
  --led nut108_keyboard.json --signalrgb signalrgb.c \
  --out fixtures/layout/nut108-layout.json
python scripts/gen_traces.py
```

## 仓库结构

| 路径 | 内容 |
|---|---|
| `crates/nut108-core` | 协议常量、强类型索引（147/230/130/109/21）、布局校验、键码/键位/宏/RGB codec、错误分类 |
| `crates/nut108-runtime` | actor 单命令写事务、握手/能力、hidapi 传输、文件租约、抓包旁路、ProfileStore、方案的单事务分阶段应用 |
| `crates/nut108-cli` | `nut108 probe/keymap/macro/light/rgb/sleep/status/colors/raw/watch/profile/rhythm/dfu`，`--portable` |
| `crates/nut108-dfu` | v0.3 刷机：WB32 私有 DFU 命令层（`nusb` 传输）、SHA-256 镜像校验、整片备份（bin+json）、页擦写+读回、复位 |
| `crates/nut108-app` | Tauri 桌面应用：命令与事件映射、单实例、托盘、状态记忆（M4） |
| `crates/nut108-audio` | v0.2 音频：WASAPI 回环、rubato 重采样、2048 FFT、21 段第六版算法与 fixture |
| `web/` | React 19 + R3F 9 + Tailwind v4 + Radix UI；工作台 2.0：顶栏 + 模式导航（改键/灯效/上色/律动/宏/方案/设备）+ 3D 常驻舞台（2D 回退）+ 底部配置坞；配色单一来源 `src/lib/theme.ts`（落盘 `src/styles/tokens.css`），字体本地打包 |
| `tools/` | CDP 截图（`cdp-shot.mjs` 按窗口、`ui-shot.mjs` 按指定视口并报横向溢出）与前端交互冒烟（`ui-smoke.mjs`，56 项断言：启动、7 个上下文互斥、改键草稿/确认/零写/读回、灯效、上色、律动启停、宏、方案、设备与 DFU 解锁、设置四分区、断开后不空白） |
| `fixtures/` | 布局映射、原始帧（JSONL）、派生样本 |
| `docs/baseline/` | 官方 Web Driver 事实、来源哈希、trace 格式、索引推导 |
| `scripts/` | fixture 与图标生成脚本（只读上游定义，仅产出派生数据） |

## 这是什么，不是什么

NUT108 本身就是 QMK + VIA；**基础配置由本仓库承载，同时保持 VIA 协议兼容**：

| 功能 | 版本 / 实现 |
|---|---|
| 连接、5 层改键、宏、灯效模式·亮度·速度·颜色 | **本仓库 v0.1**，与 VIA 协议兼容 |
| 逐键上色（厂商 `rgb_record`）：可读 4 通道，v0.1 只写固件渲染用的记录 0 | **本仓库 v0.1** |
| 休眠、配置方案导入导出、设备信息 | **本仓库 v0.1** |
| 音乐律动（实时推流） | **本仓库 v0.2 / M6+M7：`nut108 rhythm` CLI 与单页工作台底栏「音乐律动」模式已可用**（compact 30 fps / full 10 fps；设备选择、gain/desat/tilt/floor/peak/fps 调参、启停/暂停、21 段频谱与包/s 统计；暂停保持、停止交还固件）。原独立「律动」导航页已下线，见 `docs/ui-skeleton.md` §9 |
| 方向键装饰灯（「⊐」导光条 + 方灯）：切下一档 / 加亮度 | **需固件 69.0.3+**（`0x2C` D2 脉冲）。底栏「装饰灯」按钮或 `nut108 light arrow mode\|brightness`；芯片无读回，不能直接选第 N 档 |
| 电量 / 连接方式 / 读当前灯色 | **需固件 69.1.0+**：`0x2E`（电量、USB / 2.4G / 蓝牙与充电标志）与 `0x2D`（130 颗逻辑灯实际颜色）。CLI `nut108 status`、`nut108 colors`；GUI 顶栏连接徽章与底栏「灯色」只读预览。USB 有线不显示电量（无线模块不在线），蓝牙无 raw HID 通道 |
| 固件刷写 / 回滚 / 整机备份 | **本仓库 v0.3（CLI 已落地，2026-12-02 真机验收通过）**：`nut108 dfu status\|info\|backup\|flash\|restore\|reset\|keyboot\|restore-esc`。NUT108 的 bootloader 是 WB32 私有协议（vendor class + bulk 端点），标准 DFU 栈不适用；需先用 Zadig 绑定 WinUSB。**GUI 入口：顶部「设备」上下文里的刷机面板**（状态 / 芯片信息 / 整片备份 / 刷写 / 恢复 / 复位，危险操作需先勾选解锁 + 二次确认；命令在 `crates/nut108-app/src/dfu.rs`），真机 DFU 验收仍以 CLI 口径为准，见 `docs/baseline/m8-dfu.md` |

基础流程不再要求用户打开 VIA；[nut108-via](https://github.com/lie-jiu/nut108-via) 提供布局与键码定义，VIA 仍可作为高级配置和排障工具。两者共用 raw HID，同时打开时以安全失败和明确提示处理。CLI 的所有写入路径（`keymap/macro apply`、`macro reset --yes`、`light/sleep/rgb` 的 set/fill、`profile apply|restore`、任意 `raw` 帧）会在执行前向 stderr 提示关闭官方网页驱动：WebHID 占用无法自动检测，两边同写会互相覆盖。GUI 的每个写设备动作都先弹窗说明同一风险，用户确认后才下发写命令；取消时零写命令（`tools/ui-smoke.mjs` 自动验证）。

配置方案是主机侧数据，不是固件槽位：`nut108 profile save` 把设备当前的键位、宏、灯效、RGB 记录 0 与休眠存成一个方案（上限 10），`profile apply` 在一次写事务里按「键位 → 宏 → 灯效 → RGB → 休眠」逐阶段写入并读回，应用前自动备份，失败停在该阶段、不自动回滚，用 `profile restore` 恢复。官方 `keycode-profile.json` 可直接导入，按「仅键位」降级处理。

## 相关仓库

| 仓库 | 内容 |
|---|---|
| [nut108-via](https://github.com/lie-jiu/nut108-via) | VIA 键盘定义（109 键 row/col + 坐标 + 灯效菜单 + 21 个自定义键码） |
| [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) | QMK 固件补丁：`0x21`–`0x2E` 流式灯效通道（`0x2A` 帧提交 / `0x2B` 频段电平 / `0x2C` 方向键装饰灯脉冲 / `0x2D` 读色 / `0x2E` 设备状态）+ 预编译固件（含原厂回滚包）；已发版 69.1.0-rc1 |

**音乐律动与方向键装饰灯需要先刷 [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb) 固件**：律动建议 69.0.2+（`0x21` 回 `[0x21,69,0,2]`；旧固件可回退全量推流、从颜色亮度反推电平），装饰灯要 69.0.3+（`0x2C`，否则该分区按能力位置灰），电量/连接方式/读色要 69.1.0+（`0x2D`/`0x2E`，否则 CLI 报不支持、GUI 隐藏徽章与读色按钮）；v0.1 的改键、宏、灯效和逐键上色应直接兼容原厂固件。

## 文档

| 文件 | 内容 |
|---|---|
| [docs/HANDOFF.md](docs/HANDOFF.md) | **新会话入口**：现状、真机事实、CLI、门禁、剩余项、坑清单 |
| [docs/baseline/m1b-results.md](docs/baseline/m1b-results.md) | 真机全部实测结论、抓包对拍与未决项 |
| [docs/design.md](docs/design.md) | 设计方案：现成方案调研、能力矩阵、协议边界、架构 |
| [docs/plan-live-led-preview.md](docs/plan-live-led-preview.md) | 实时灯效预览：律动帧镜像、固件效果 0x2D 回读（USB 30 fps）、底部漫反射渲染（P1/P2 已实现，USB 回读真机已验，律动同步性待验） |
| [docs/plan.md](docs/plan.md) | 实施计划：官方功能对标、crate 选型、仓库结构、M0–M8（M1 拆 a/b）里程碑与验收标准、风险 |
| [docs/business-logic.md](docs/business-logic.md) | 写事务、actor、索引映射、Profile 应用与错误语义 |
| [docs/ui-skeleton.md](docs/ui-skeleton.md) | 单页工作台结构、组件边界、灯效模式口径与验收 |
| [docs/release-notes-0.3.0.md](docs/release-notes-0.3.0.md) | 0.3.0 产物、SHA256、MSI 属性、12-03/12-04/12-05 三次重打与当前包 |
| [docs/release-notes-0.3.1.md](docs/release-notes-0.3.1.md) | 0.3.1 相对 0.3.0 的变化、版本锚点、CI 产物清单与人工验收边界 |
| [docs/plan-github-actions.md](docs/plan-github-actions.md) | tag 驱动出包与发布：门禁复用、版本校验、产物约定、发布动作选型与验收 |
| [docs/verification-runbook.md](docs/verification-runbook.md) | 修复轮真机验证流程、DFU 验收矩阵与坑速查 |
| [docs/design-refresh-brief.md](docs/design-refresh-brief.md) / [docs/design-refresh-plan.md](docs/design-refresh-plan.md) | 视觉改造需求与实施记录（拍板结论、阶段执行、偏差与未覆盖项） |
| [docs/performance-optimization-plan.md](docs/performance-optimization-plan.md) | 前端/后端/固件性能候选清单与三批实施记录 |
| [docs/baseline/battery-health-research.md](docs/baseline/battery-health-research.md) | 充电上限可行性调研：硬件事实、可落地提醒与不可行结论 |
| [prototypes/python/](prototypes/python/) | Python 历史骨架；协议常量可参考，完整算法以计划中固定的外部 commit 为准 |

## 技术栈（定案）

Rust 1.92（edition 2024，Tauri 2.13 MSRV；开发用 stable 1.100+）· `hidapi` 2.6 · `wasapi` 0.28（WASAPI 回环，v0.2）+ `rubato` 5.1（重采样）· `realfft` 3.5（v0.2）· `tauri` 2.13 · `nusb` 0.2.9 + `sha2` 0.11（v0.3 DFU；WB32 私有协议，标准 DFU 栈不适用）

GUI：React 19.3 + TypeScript 7 + Vite 8 + Tailwind CSS 4 + Radix UI 1.8 + React Three Fiber 9 / Drei 10 / Three.js 0.187；Rust 独占 HID、协议、设备 actor 与配置安全，3D 键盘只负责展示和交互。VIA 只作交互参考：移植时保留几何/材质/UV，Redux 接线重写（详见 plan.md §5.2）。

`Cargo.lock` 与 `pnpm-lock.yaml` 均提交；依赖清单与备选方案见 [docs/plan.md §5](docs/plan.md)。

## License

本仓库主机代码采用 **GNU GPL v3.0**，Copyright © 2026 lie-jiu。固件部分（[nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb)）衍生自 QMK，为 GPL-2.0，作为独立作品分发；若未来随主机一起捆绑，需单独审查组合分发许可。
