# 实施计划（Rust）

> 更新：2026-12-02。方向修正：**先移植官方普通驱动，再叠加音乐律动**；许可采用 **GPL-3.0**，GUI 使用 **Tauri 2 + React + React Three Fiber** 实现 VIA 风格 3D 键盘。
>
> 2026-12-02 同步：前端重构为**单页键盘工作台**——启动即渲染 3D 键盘，未连接时用 `FALLBACK_LAYOUT` 预览，设备连接与画布解耦；顶栏、底部灯效栏、右侧设置抽屉与宏抽屉叠加在同一主视图，不做页面跳转。旧 `pages/*` 已于 2026-12-03 删除（连同 `components/Shell.tsx`、`PaneShell.tsx`），详见 [ui-skeleton.md](../ui-skeleton.md) §9。`tools/ui/ui-smoke.mjs` 现为 59 项断言，web vitest 现为 35 项；真机门禁口径仍以 [HANDOFF.md](../HANDOFF.md) 为准（M7 真机状态矩阵/自启/30 分钟门禁未验）。
>
> 2026-12-01 同步：固件侧音乐律动已完成并实机刷入（`nut108-signalrgb` 69.0.2-rc1，新增 `0x2A` 帧提交 / `0x2B` 频段电平）。**M6 代码已落地**：`nut108-audio` 的 capture/Processor/21 段算法、`0x2A`/`0x2B`、actor 推流与 CLI `rhythm`；release 实机 60 秒 29.6 fps / 148 包/s、零队列丢帧。**30 分钟连续门禁与真机拔插/切换设备仍未验**。
>
> 当前状态：**M0 / M1a / M1b / M2 / M3 全部完成**，**M4 代码已落地、真机 GUI 点击写入 5/5 通过**，**M6 代码完成**（离线 fixture 与 release 60 s 实机通过，30 分钟门禁未验），**M7 代码完成**（律动并入单页工作台底栏、设置持久化、暂停/停止语义、21 段电平与开机自启；离线门禁与 UI 冒烟通过，真机未验），**2026-12-02 单页键盘工作台重构代码完成**（3D 常驻 + 底栏/抽屉叠层，旧 `pages/*` 已删除；UI 冒烟在 mock 设备通过，真机未验）。git 提交/推送状态以 `git status` 为准，文档不记录易漂移的哈希。新会话请先读 [HANDOFF.md](../HANDOFF.md)。
>
> 文档优先级：本文件 > 官方 Web Driver 的功能/交互基线 > 固定 commit 的固件协议与参考实现 > [design.md](../design.md)、[business-logic.md](../business-logic.md) 与 [ui-skeleton.md](../ui-skeleton.md) 中的实现细化。若冲突，以本文件为准并同步修订其他文档。
>
> 2026-11-29 开工前修订：MSRV 按 Tauri 2.13 提升到 Rust 1.92；前端切到 React 19 + R3F 9 兼容组并固定锁文件；M1 拆为 fake 与实机两段；写事务改为 actor 单命令并保证退出；区分 147 EEPROM 槽位 / 130 逻辑灯 / 109 键帽；v0.1 RGB 只写固件渲染用记录 0（原「通道 3」口径已被 D13 取代）；实机验证不得整体推迟到 M5。
>
> ~~2026-11-30 修订：v0.3 的 DFU 协议层复用现成 crate `dfu-core` 0.11.1，**不自研 DFU 栈**；官方 `wb32-dfu-updater_cli` 留作交叉验证与回退路径（D7 / §5.1 / M8 同步）。~~ **（已作废，保留作决策追溯；以下一条为准）**
>
> **2026-12-02 更正（M8 实现时核实）**：上述 2026-11-30 的 `dfu-core` 判断**不成立**。NUT108 的 WB32FQ95 bootloader 不是 USB DFU 1.1/DfuSe 设备（接口 class `0xFF/0xFF`、只有 bulk `0x01`/`0x81`、命令是 Westberry 私有帧），`dfu-core` / `dfu-util` / `dfu-nusb` 都驱动不了它。M8 改为：USB 传输用纯 Rust 的 **`nusb` 0.2.9**，命令层按官方 Apache-2.0 工具 `wb32-dfu-updater` 的 `dfufwdevice.c` 逐字节移植（约 200 行，留在项目侧）；官方 `wb32-dfu-updater_cli` 仍作交叉验证。细节见 [`baseline/m8-dfu.md`](../baseline/m8-dfu.md)。

### 状态看板

| 里程碑 | 状态 | 备注 |
|---|---|---|
| M0 官方基线与工作区 | ☑ 完成 | 基线事实/trace/索引映射/工作区/CI 全落；hidapi、Tauri 2.13、React 19+R3F 9 三个 spike 均通过（MSVC 17.14 就绪）；官方 WebHID 抓包按计划在 M1b；VIA 3D 移植验证推迟到 M4 前 |
| M1a VIA transport（fake） | ☑ 完成 | fake transport + 握手/能力 + actor 单命令写事务 + 文件租约，全部无硬件门禁；测试数以 `cargo test` 输出为准 |
| M1b 实机 smoke | ☑ 完成 | 真机：协议 12 / SignalRgb / 5 层 / 16 宏 / 1380 字节；键位读通 5×147，`--force` 写回读回 diff=0；官方 WebHID 对拍 16 个事务逐字节一致；真机租约、官方页面只读占用已验。**actor 内自动重连真机通过**：`nut108 watch` 下拔线 `Disconnected rev=2` → 插回 `Connecting rev=3` → `Ready rev=4`，等待期间不刷事件，见 `baseline/m1b-results.md` §8.2。页面写入冲突风险保留 |
| M2 改键与宏 | ☑ 完成 | keymap codec / 键码解析 / CLI 完成；宏写入读回一致并**播放验证通过**（`01 01..` 前缀、容量 1380、IME 会吞 Enter） |
| M3 灯效/RGB/休眠 | ☑ 完成 | 灯效读写+保存（容差校验）、4 记录读取、记录 0 整记录写回 0 差异（物理生效）、休眠读写；1/2/3 只读 |
| M4 Profile 与四模块 GUI | ☑ 真机 5/5 通过 | 已落：`runtime::profile_store`（原子写/独立锁/损坏隔离/官方降级导入/上限 10）、`runtime::apply`（单事务分阶段应用 + 进度）、actor 命令 `ApplyProfile`、CLI `profile` 全套子命令 + `--portable`、Tauri 命令/事件/托盘/单实例、前端四模块（3D/2D + 写入前弹窗）、前端 lint/test 门禁。**2026-11-30 真机 GUI 点击写入验收**：改键、灯效（H200 紫色）、逐键 RGB（物理生效）、宏、方案应用（读回逐项一致）**五项通过**，CLI 交叉核对全绿（键位 5 层一致、RGB 147 格 0 差异）；宏页「+ 动作」黑屏已定位为键码目录重复 `raw` 值（Mantine `Select` 抛错卸载 React 树），后端/前端双重去重 + `PageBoundary` 修复并加单测，用户真机复测宏可用。**2026-11-30 修复轮**：检查报告 10 项问题已修复（键位索引错位 / 写入错误提示 / RGB 记录草稿隔离等），三项 P0 真机通过：键位错位复核关键边界键（73 ISO 变体剔除、74=Enter、phantom=109）、RGB 记录 1–3 不污染草稿、147 格写入中拔线立即错误提示且 `profile restore` 全阶段读回一致（keymap 5 层 + RGB 逐字节）。**新增限制**：写入中拔线后 WM_CLOSE 失效需强杀（actor 阻塞在 HID 读），列 M5 排查项。**仍未验**：取消弹窗真机零写帧、低性能自动降级、1080p+125% 真机上的人工焦点/aria 过审、109 键全量逐键对照（仅复核边界键）。**2026-11-30 收尾补强（M4 历史口径）**：关窗加 3 秒退出看门狗（actor 阻塞在 HID 读也能退出；2026-12-01 起关窗只隐藏、看门狗仅挂托盘退出）、监听 `webglcontextlost` 自动回退 2D、2D 视图套真机键帽配色、导入/导出/恢复接 `tauri-plugin-dialog` 原生对话框（浏览器预览回退填路径）、三种视口×五页零溢出采样。**打包修正**：release 一直没嵌前端（`tauri` 未开 `custom-protocol`，`is_dev()` 恒 true → 仍连 `localhost:1420`），已加同名 feature 并用 `--features tauri,custom-protocol` 构建，release 体积 13.5 MB（12.8 MiB）。证据：`baseline/m1b-results.md` §10–§12、`verification-runbook.md` |
| M5 v0.1 发布 | ◐ 产物已出 | 已就绪：`tauri-plugin-dialog`、**打包修正**（`custom-protocol`）、tauri-cli 2.13 + MSI（5.23 MiB）、便携 exe 12.98 MiB、SHA256、退出看门狗、三视口采样。**未做**：NSIS、安装/卸载实测、干净 Windows 验收、WebView2 检测、代码签名、中文语言包、正式图标、完整实机矩阵。详见 `release-notes-0.1.0.md` |
| M6 音频引擎与推流 | ◐ 代码完成 / 实机短跑通过 | `nut108-audio`：`Capture`/`Processor`、2048 FFT、第六版 21 段（tilt / 85 分位 / 空间+时间平滑 / 平滑后桥接）、rubato 重采样；`core` 补 `0x2A`/`0x2B` 与固件版本能力；actor `StartStream/StreamFrame/StopStream`；CLI `rhythm`（compact/full、Ctrl-C 交还）；单页工作台底栏 `rhythm` 模式（后台线程 + 1 s 状态事件，托盘退出/断开才停，关窗只隐藏）。离线 fixture 11 项全过；release 实机 60 s = **29.6 fps / 148 包/s / 0 队列丢帧**，GUI 开关 29.9 fps / 149 包/s。**未验**：30 分钟连续、音频设备拔出/切换、老固件真机回退 |
| M6.5 方向键装饰灯控制（2026-12-01 追加） | ☑ 代码完成 / 真机命令通过 | 固件 69.0.3-rc1 新增 `0x2C`（D2 脉冲：50 ms 切下一档 / 100 ms 加亮度），驱动侧 `SrgbCommand::SetArrowLight` + `ArrowLightAction` + `capabilities.supports_arrow_light`（≥69.0.3）、runtime `pulse_arrow_light`、Tauri `pulse_arrow_light` / `device_capabilities`、GUI 灯效页「方向键装饰」分区、CLI `nut108 light arrow mode\|brightness`。真机：`probe` 回 69.0.3 / `0x2C true`，三条 `0x2C` 命令成功且设备仍在线，刷前刷后 5 层键位 0 差异。**未验**：肉眼确认换档/加亮、按 `Fn+[` 后 D2 不卡高（无读回通道） |
| M7 v0.2 音乐律动 | ◐ 代码完成 / 离线门禁通过 | 回环设备选择、fps/gain/desat/tilt/floor/peak、启停/暂停/继续、21 段电平柱、fps/包/s/累计统计（2026-12-02 起律动并入单页工作台底栏 `rhythm` 模式，不再独立成页，功能语义不变）。`settings.json` 原子持久化（普通模式数据目录 / `--portable` 程序目录）；Windows HKCU Run 项自启开关与「普通/律动」启动模式，设备未就绪停在暂停态且失败只提示一次。断连不自动续播；暂停保持最后一帧且包/s 为 0，停止发 `0x26` 交还固件。CLI/GUI 共用 `AudioConfig::validate()` 范围；运行中改参数用「保存并重启」立即生效。Rust 全测 + clippy `--all-features`、前端 typecheck/oxlint/vitest(35)/build、UI 冒烟通过（脚本现 59 项断言，以 `tools/ui/ui-smoke.mjs` 当前输出为准）。**未验**：真机五种状态 CPU/内存/包/s 曲线、登录重启自启与老固件回退 |
| 单页键盘工作台重构（2026-12-02 追加，M4 UI 范畴） | ☑ 代码完成 / UI 冒烟通过（mock 设备） | 启动即渲染 3D 键盘，未连接用 `FALLBACK_LAYOUT` 预览，设备连接与画布解耦；顶栏 + 底部常驻灯效栏 + 右侧检查器/设置抽屉 + 宏抽屉/确认/Toast 叠加在同一主视图，不做页面跳转。旧 `pages/*` 已于 2026-12-03 删除。`useWorkspace` 管本机 UI 偏好、选中键、灯效模式与 RGB 草稿，与设备数据的 `store/app.ts` 分离；灯效模式互斥、动态分组折叠、方向键装饰灯只在底栏弹层操作。`tools/ui/ui-smoke.mjs` 59 项断言覆盖单一主视图、选中键/草稿/确认/零写/读回、灯效互斥与折叠、宏抽屉覆盖、设置五分区、自启保存、律动启停、断连不空白；web vitest 35 项，数量以脚本/门禁输出为准。**未验**：真机 GUI 交互与叠层布局复核 |
| M8 v0.3 DFU | ☑ 代码完成 / 真机验收通过（2026-12-02） | `nut108-dfu`：WB32 私有命令层（`GET_INFO`/`ERASE`/`WRITE_PAGE`/`READ`/`RESET`）、nusb 传输、SHA-256 镜像校验、整片备份（bin+json 元数据）、页擦写+读回校验、复位等待重枚举；CLI `nut108 dfu status\|info\|backup\|flash\|restore\|reset\|keyboot\|restore-esc`。真机：备份 256 KiB（`bc65304c…`）→ 与官方工具读回哈希一致 → 刷 69.0.3（268 页/5.3 s）→ 重枚举 → 整片恢复（1024 页/13.7 s）→ `keymap diff` 5 层 0 差异。离线 30 项单测。固件扩展调研完成 + 固件 69.1.0 已刷机验证（0x2D/0x2E 全通过），**驱动侧已接入（CLI `status`/`colors`、GUI 连接徽章与只读读色，当时冒烟 52/52）** |

| UI 可读性与文案修整（2026-12-03 追加，M4 UI 范畴） | ☑ 代码完成 / 离线门禁通过 | 修正 6 处显示错误（方案时间按 UTC 截断、层号 0/1 基混用、宏条数硬编码、指向已移除热区的提示、设备效果裸数字、顶栏「未连接」重复）；`--faint` 对比度 3.3:1 → 4.6:1 并上调灯效栏字号；单色常亮 3 块不再空一列，律动栏 248 → 288px 且 desat 移入「频谱塑形」；色相/饱和度/亮度滑条改渐变（Mantine 9 的 `::before` 会盖掉 `styles.track`，只能覆盖 CSS）；输入框与下拉面板边框 0.14 → 0.22、focus 用 accent；确认框官方页面提示收成可折叠 `WriteWarning`；删除 `pages/*`、`Shell.tsx`、`PaneShell.tsx` 死代码（净 -2300 行）。`tsc` / oxlint(0) / vitest 35 / build 通过，冒烟 **59/59**。**未验**：真机视觉复核 |

状态只在此表维护；正文里程碑描述不写进度，避免两处漂移。

## 0. 一句话结论

先做一个能替代官方 Web Driver 日常使用的 **NUT108 基础驱动**：连接、改键、宏、灯效、逐键上色、休眠和配置方案都要有；做到功能与交互对标后，再增加音频律动和刷机。

- v0.1：官方基础驱动原生版，四个主模块——改键、灯效、宏、配置/其他；改键与灯效使用 VIA 风格 3D 键盘。
- GUI：Tauri 2.13 + React 19 + TypeScript 7 + React Three Fiber 9；Rust 负责 HID、协议、设备 actor 和配置安全，JavaScript 不直接访问 HID。
- v0.2：音乐律动，复用已有设备 actor 和灯效状态机。
- v0.3：DFU 刷写/回滚、开机自启与固件扩展；WB32 私有 DFU 命令层按官方 Apache-2.0 工具移植，USB 传输复用 `nusb`（标准 DFU 栈不适用，见页首 2026-12-02 更正）。
- 在 M1b 实机 smoke 完成前，不承诺具体工期。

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
- v0.1 允许读取 4 个 RGB 记录，但只允许写入固件渲染用的记录 0；1/2/3 仅用于只读备份和偏移 fixture，不提供覆盖入口。
- 不承诺厂商 `0x21` 的读写语义。该命令号与 SignalRGB 固件的 `GET_QMK_VERSION` 冲突，确认前只允许只读探测，不进入可写 UI。
- 不把“进程返回成功”当作设备写入成功；关键操作必须读回。

### 1.3 版本范围

| 版本 | 内容 |
|---|---|
| **v0.1 基础驱动** | Windows 11 x64、USB 有线；连接与设备信息；5 层改键；宏编辑；灯效模式/亮度/速度/颜色；4 记录读取、记录 0 逐键静态上色；休眠；配置方案导入导出；VIA 风格 3D 键盘；托盘与单实例 |
| **v0.2 音乐律动** | 系统输出回环、2048 点 FFT、21 段分析、compact 推流（`0x2A` 帧提交 + `0x2B` 电平、从下往上亮）、单页工作台底栏 `rhythm` 模式 |
| **v0.3 维护功能** | WB32 DFU 刷写/回滚（`nusb` 传输 + 官方私有命令层移植）、开机自启、固件读色/连接方式/电量扩展 |

## 2. 官方功能对标矩阵

官方入口：[Softwares & Firmwares](https://weikav.com/waikv-software/) → [NUT108 Online Driver](https://weikavnut108.hsgaming.cn/)。以下矩阵来自官方页面与其公开前端资源的只读分析；M0 会保存功能清单和交互记录。本仓库为 GPL-3.0，复用 [VIA App](https://github.com/the-via/app) 的 GPL 代码或资产时必须保留其许可与版权声明。

| 模块 | 官方已有能力 | v0.1 原生验收 |
|---|---|---|
| 连接 | WebHID 选择/连接设备，显示产品名，监听拔插 | hidapi 枚举、连接、断开重连、设备信息；错误提示明确 |
| 改键 | 层切换、键码分类、拖放/指定键码、自定义键码、配置方案 | 5 层 7×21 键位读取/写入；3D 键盘选中/赋值；写后读回；支持 QMK 常用键码与宏/层键 |
| 宏 | 宏列表、按键动作、延迟、导入/导出、写入宏缓冲 | 宏 count/buffer 查询；动作编辑；官方字节格式对拍；写后读回 |
| 灯效 | 官方效果列表、亮度、速度、颜色、逐键颜色、保存 | 效果/亮度/速度/颜色读写；3D 键盘逐键 HS 预览与编辑；4 记录读取、记录 0 保存与读回 |
| 休眠 | 读取/设置休眠时间 | 读写 custom channel 0 / value 1，并显示当前值 |
| 配置方案 | 3 个默认方案，自定义方案最多 10 个，重命名/复制/删除/导入/导出/应用 | 原生 ProfileStore；JSON 兼容官方导出格式；应用前校验并写后读回；失败不自动回滚 |
| 其他 | 版本信息、EEPROM 重置、厂商 `0x21` 开关 | 显示真实版本；重置需备份+确认；`0x21` 仅记录只读探测，确认固件分支与参数语义后才决定是否提供 |

重要事实：

- 官方“配置方案”保存在浏览器 `localStorage`，不是固件里的 10 套配置；原生版改存 `%APPDATA%`。
- 官方网页暴露了 `jumpToBootloader()` 方法，但没有证据表明网页有完整刷机流程；DFU 不列入 v0.1。
- 官方灯效列表来自按 VID/PID 加载的 JSON；v0.1 必须固定数据版本，不能把当前看到的 20 个效果名硬编码后就永久不再维护。
- 官方 Web Driver 的前端代码、图片、字体和效果资源不因本仓库采用 GPL-3.0 而自动获得再分发权。`docs/baseline/` 只保存可验证事实、协议记录、自行整理的 schema 与页面哈希，不提交官方打包产物。
- `0x21` 在 SignalRGB 固定基线中是 `GET_QMK_VERSION`，与官方 Other 页中的厂商设置存在命令号冲突。`DeviceCapabilities` 必须区分原厂固件与 SignalRGB 固件；未知语义时禁止发送写包。

## 3. 固定参考基线

### 3.1 官方驱动

- 官方软件页：<https://weikav.com/waikv-software/>
- 官方 Web Driver：<https://weikavnut108.hsgaming.cn/>
- 3D 交互参考：[the-via/app](https://github.com/the-via/app) @ `75a7275fd4e13b20f6d646583c5b6cbac8a9e92d`，GPL-3.0。
- VIA 3D 参考基线（只用于移植对照，不是本项目版本）：React 18.3、Vite、Three.js 0.169、`@react-three/fiber` 8、`@react-three/drei` 9、`@react-spring/three` 9.7；键帽文字/颜色使用 CanvasTexture，外壳与键帽来自 GLB/几何体。移植到 React 19 / R3F 9 的改动清单见 §5.2。
- 分析日期：2026-11-28
- M0 记录：页面 build ID、四个主模块、控件清单、配置 JSON 结构、宏 JSON 结构、错误文案分类、3D 交互与性能参数。
- M0 保存固件侧**原始 HID 帧**（完整请求/响应字节），M1b 再补齐官方 WebHID 同包 trace；两者都不能只保存分析脚本的二次输出。
- 记录行为与协议；本仓库为 GPL-3.0，可复用 GPL 兼容的 VIA 代码/资产，但必须保留版权与许可声明，第三方品牌素材另行核对。官方 Web Driver 产物不默认属于可复用资产。

### 3.2 固件与主机脚本

- 固件仓库：`lie-jiu/nut108-signalrgb`
- 基准 commit：`710da0d5efb251740d2389f0e546ade2d1a5be0d`（2026-12-01，固件 69.0.2-rc1；旧基线 `2d28bf8` 仅作追溯，见 `baseline/sources.md`）
- 流式协议：[docs/protocol.md](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/docs/protocol.md) — 含新增 `0x2A` 帧提交、`0x2B` 频段电平
- 律动算法与调参：[docs/audio.md](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/docs/audio.md) — 第六版定案：平滑后桥接 + tilt shelf + 从下往上亮
- 固件现场：[docs/handoff.md](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/docs/handoff.md)
- 律动参考：[tools/nut108_stream.py](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/tools/nut108_stream.py)
- 逐键上色：[tools/nut108_rgb.py](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/tools/nut108_rgb.py)
- 键位导出：[tools/nut108_via_dump.py](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/tools/nut108_via_dump.py)
- 刷机参考：[tools/nut108_flash.py](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/tools/nut108_flash.py)

`nut108-via` 的 commit、布局 JSON 与 keycode 表版本在 M0 固定，记录到 `docs/baseline/sources.md`。当时的 `prototypes/python/`（2026-12-13 已删除）只是历史骨架，不是完整协议真相来源。

固定固件 commit 的协议文档确认：**130 颗逻辑灯 = 109 颗按键灯 + 21 颗侧灯锚点**；而 RGB record 使用 147 个矩阵槽位。两者不是同一套索引，必须分别建模。

## 4. 决策与工程默认

| ID | 决策 | 结论 |
|---|---|---|
| D1 | 首发方向 | **已确认：先做官方基础驱动，音频律动后置** |
| D2 | 连接方式 | **已确认：v0.1 仅 USB 有线**；2.4G/蓝牙后续实测 |
| D3 | 最低系统 | 工程默认：v0.1 Windows 11 x64；Windows 10 22H2 复测后再加入 |
| D4 | 配置位置 | 工程默认：`%LOCALAPPDATA%\nut108`（与 `connect::data_dir()` 一致，设备租约也在此目录）；显式 `--portable` 时放程序目录 |
| D5 | EEPROM 重置 | 工程默认：默认隐藏；进入前强制备份、输入确认、写后全量校验 |
| D6 | 音频回退 | v0.2 再定：无 compact 时每次询问，非交互默认中止。新固件已证实全量 30 fps（450 包/s）不丢包，「带宽墙」是旧误判；仍以 compact 为默认以避开帧撕裂 |
| D7 | DFU | v0.3 单独里程碑；**WB32 用私有命令协议（vendor class + bulk 端点），标准 DFU/DfuSe 栈不适用**：USB 传输复用 `nusb`，命令层按官方 Apache-2.0 工具 `wb32-dfu-updater` 移植；WB32 入口/退出与固件包校验留在项目侧；官方 `wb32-dfu-updater_cli` 作为交叉验证与回退路径；不自动下载未知固件；不自动写选项字节解读保护 |
| D8 | 项目许可 | **已确认：GPL-3.0**；复用 VIA 代码/资产保留许可与版权声明 |
| D9 | GUI 与 3D | **已确认：Tauri 2 + React + TypeScript + R3F**；Rust 独占 HID/runtime，3D 只负责展示与交互 |
| D10 | 工具链版本 | **Tauri 2.13 / MSRV Rust 1.92 / edition 2024**；开发用 stable，锁定 `Cargo.lock`，CI 同时验证声明 MSRV |
| D11 | 前端版本 | **React 19.3 + R3F 9.8 + Drei 10.7 + Three 0.187 + Mantine 9.8 + Vite 8 + TS 7**；VIA 只作交互参考，不再跟随其 React 18 基线；提交 `pnpm-lock.yaml` |
| D12 | 设备所有权 | **单进程独占**：GUI 与 CLI 通过 `std::fs` 独占文件锁（必要时命名互斥量）竞争设备租约，未持有者快速失败并提示，不并发收发 HID；官方 Web Driver 的 WebHID 句柄不受租约约束，GUI 写入前必须弹窗提示关闭官方页面 |
| D13 | RGB 写范围 | **v0.1 四通道可读、只写固件渲染用的记录 0**（官方 `setKeyColor=07 00 03 00 ...`，2026-11-29 真机验证；旧决策「写通道 3」是误读子命令号，写 3 读 3 自洽但物理不亮）；1/2/3 仅只读备份与 fixture，不提供覆盖入口 |
| D14 | 失败恢复 | **不自动回滚**；保留备份与首个失败阶段，由用户手动恢复并重新读回验证 |
| D15 | 后台占用 | **关闭窗口默认隐藏到托盘并保持设备会话与律动**（2026-12-01 用户改口径），不自启除非 D16；只有托盘「退出」才结束进程。律动在窗口隐藏/最小化时继续，暂停/静音/断连即停采集与推流，停止/退出发 `0x26`；compact 30fps 为上限，禁止 full 30fps。托盘常驻的 CPU/内存与空闲包率须单列门禁 |
| D16 | 开机自启与律动恢复 | **显式开关，默认关**：`state.json` 保存 `autostart` + `startup_mode`（`normal`/`rhythm`）。开启后随登录启动；`startup_mode=rhythm` 时手动启动与开机自启都直接进入律动。便携版写启动文件夹快捷方式、不写注册表，关闭开关即移除。回环设备未就绪/静音则停在暂停态（包/s 为 0），不空转、不弹窗轰炸 |

## 5. 架构与仓库结构

### 5.1 依赖

| 用途 | crate | 引入方式 | 说明 |
|---|---|---|---|
| HID 收发 | `hidapi` 2.6 | M0 `cargo add hidapi` | 默认 C 后端；`windows-native` 可去 C 编译链，但 #189 未修，先保底 C |
| 进程内消息 | `crossbeam-channel` 0.5 | M0 引入 | RuntimeClient → actor 线程；支持请求应答与多订阅者事件 |
| 系统音频回环 | `wasapi` 0.28 | M6 引入 | v0.2 使用；loopback 用 polled 模式更稳，API 经 `capture` trait 隔离 |
| 采样率归一 | `rubato` 5.1 | M6 引入 | WASAPI 混音格式不保证 48 kHz，统一重采样到分析器输入 |
| 备选回环 | `flexaudio` | M6 feature spike | 只做 per-process 能力验证，不进 v0.2 主路径 |
| FFT | `realfft` 3.5 | M6 引入 | v0.2 使用，不进 v0.1 依赖图 |
| CLI | `clap` 4.5 | M0 `cargo add clap` | 设备诊断与脚本化基线 |
| 配置/状态 | `serde` + `serde_json` | M0 `cargo add` | ProfileStore、备份、schema version |
| 配置路径 | `directories` 6.0 | M0 引入 | `%LOCALAPPDATA%\nut108`（与 `connect::data_dir()` 一致）；不手拼环境变量 |
| 原子写/文件锁 | `atomicwrites` 0.4（M4）+ `std::fs` 文件锁 | M1a 已用 std | Windows 覆盖写用 `AllowOverwrite`；设备租约与 ProfileStore 各用独立文件锁，不兼用 |
| 错误 | `thiserror` 2 | M0 `cargo add` | 协议、设备、配置、音频分类 |
| 日志 | `tracing` + `tracing-subscriber` + `tracing-appender` | M0 引入 | 默认 info，滚动文件日志，诊断包导出 |
| 窗口 + 托盘 | `tauri` 2.13 | M0 `cargo add tauri@2.13` | WebView2；不捆绑 Python/Electron |
| 单实例 | `tauri-plugin-single-instance` 2.5 | M4 引入 | 二次启动唤起主窗口 |
| 更新 | `tauri-plugin-updater` 2.14 | M5 引入 | 签名更新通道；与 Authenticode 分开 |
| DFU 传输 | `nusb` 0.2.9 + `sha2` 0.11 | M8 已落地 | 纯 Rust USB（不引入 libusb 运行时）；WB32 私有命令层在 `nut108-dfu` 按官方工具移植；`wb32-dfu-updater_cli` 作交叉验证；**`dfu-core` 未引入——它只支持 DFU 1.1/DfuSe，驱动不了 WB32** |
| 前后端类型 | `ts-rs` 12.0 | M0 引入 | Rust 类型生成 TS；CI 重新生成并 diff |
| 测试 | `insta` 1.49 + `proptest` 1.12 | M0 dev-deps | 协议快照与 codec 往返；CI 用 `cargo-nextest` |
| 许可/审计 | `cargo-deny` | CI | 挡 GPL-2.0-only 等不兼容许可证与 advisory |

**版本策略**：上表是 2026-11-29 的实际解析目标；M0 用 `cargo add` 后提交 `Cargo.lock`，CI 同时跑 `cargo +1.92 check --locked` 和 stable。升级单独提交，若新依赖要求更高 Rust，必须显式提升 MSRV，不允许静默漂移。

> **落地状态说明（2026-12-02 核对）**：上表「引入方式」列标 M6/M8 的（wasapi/rubato/realfft/flexaudio/tauri-plugin-updater）属 v0.2/v0.3 规划，尚未引入；`dfu-core` 经 M8 核实**不适用 WB32，已由 `nusb` 取代**；标 M0 但 lock 里实际没有的 `directories`（改用 std 拼 `%LOCALAPPDATA%`）、`atomicwrites`（用 std 文件锁 + 原子替换）、`ts-rs`（TS 类型手工维护）、`insta`/`proptest`（用 vitest 与内置单测）、`tracing-subscriber`/`tracing-appender`（仅 `tracing`）、CI 的 `cargo-nextest`/`cargo-deny`（用 `cargo test`/手工审计）均为规划未落地，**当前 CI 门禁以 `.github/workflows/ci.yml` 为准**。已落地且版本匹配：hidapi 2.6.7、crossbeam-channel 0.5.17、clap 4.6.10、tauri 2.13.0、single-instance 2.5.5、tracing、nusb 0.2.9、sha2 0.11.2。

MSRV **1.92**、edition 2024（Tauri 2.13 的 MSRV 是 1.92；开发用 stable 1.100+，`rust-toolchain.toml` 固定 stable 并声明组件）。前端同样提交 `pnpm-lock.yaml`，CI 使用 `--frozen-lockfile`。

便携 exe 目标 **≤25 MB（含 React 与 3D 资源）**，是优化目标而非删功能硬门禁；M5 必须记录实际体积、构成和超限原因。不捆绑语言运行时，但依赖系统 WebView2。

### 5.2 前端与 3D 技术栈

| 用途 | 选型 | 说明 |
|---|---|---|
| 前端框架 | React 19.3 + TypeScript 7 + Vite 8 | React 19 是当前生态基线；VIA 的 React 18 仅作交互参考 |
| DOM 组件 | Mantine 9.8（peer React ^19.2） | 表单、弹窗、标签页、通知；3D 键盘单独实现 |
| 3D 渲染 | Three.js 0.187 + `@react-three/fiber` 9.8 | WebGL 场景、键帽、拾取、灯光；与 React 19 配套 |
| 3D 工具 | `@react-three/drei` 10.7 | PresentationControls、RoundedBox、Html、Instances、加载与相机工具 |
| 3D 动效 | 规划：`@react-spring/three` 10.1；**实际：R3F `useFrame` 插值 + drei `PresentationControls` damping** | 悬浮、按压、选中；`prefers-reduced-motion` 下关闭阻尼与插值。spring 依赖未引入，规划值仅作参考 |
| 3D 后处理 | `@react-three/postprocessing` 3.2（可选，未引入） | Bloom 做键帽发光；低端 GPU 可关闭；当前未装此依赖 |
| 前端状态 | Zustand 5.1 | 只存 UI 草稿与视图状态；设备真相以 Rust runtime 快照/事件为准 |
| 前后端桥接 | Tauri 2.13 commands / `Channel` / events | 使用 serde 类型；JS 不直接调用 hidapi 或读写 HID；30fps 预览走 Channel。ts-rs 规划未引入，TS 类型在 `web/src/api/types.ts` 手工维护 |
| 构建工具 | Node.js 24 LTS + pnpm | `.nvmrc` / `packageManager` 固定；提交 `pnpm-lock.yaml`，仅构建需要 |

**兼容组合是门禁**：React 19.3 + R3F 9.8 + Drei 10.7 + Three 0.187 + Mantine 9.8 是一组，不得只升级其中一项；R3F 9.8 的 peer 是 React ≥19 <19.4，Mantine 9 要求 React ≥19.2，不要单独升到 React 19.4。M0 记录实际解析版本并跑 3D 验收；VIA 的 React 18/R3F 8 代码只能作为移植来源，不得直接接入主树。

3D 首版优先移植 VIA 的几何/材质/UV 算法（不含 Redux 接线），或自写 `RoundedBox + CanvasTexture Atlas`；109 键用合并几何/InstancedMesh，避免 109 个 draw call。Bloom 走 `@react-three/postprocessing` 3.2（要求 R3F ≥9.7），低端 GPU 可关。复用 VIA 的 GLB 或组件按 GPL-3.0 保留声明并记录来源。

#### VIA 3D 组件移植边界（2026-11-29 评估）

VIA 3D 渲染层共 10 个文件、1,779 行（`src/components/three-fiber/`）；核心几何/材质/动画约 1,300 行：

| 文件 | 行数 | 处理 |
|---|---:|---|
| `unit-key/keycap.tsx` | 488 | 移植；`useRef<T>()` 补初值、CanvasTexture 显式 sRGB、去掉无关键 props 透传 |
| `case.tsx` | 423 | 移植；`useAppSelector` 换成 props/主题参数 |
| `canvas-router.tsx` | 314 | **不移植**：wouter 路由、FontAwesome、WebHID reload 都是 VIA 应用层 |
| `keyboard-canvas.tsx` | 133 | 移植；PresentationControls 保留，spring 改为 useFrame 插值（未引入 spring 依赖） |
| `key-group.tsx` | 123 | 移植几何；Redux 选择器重写为 `KeyVisual[]` 入参 |
| `matrix-lines.tsx` | 82 | 可移植；按需使用 |
| `loader-cubey.tsx` | 64 | 可选；换成自己的 loading |
| `update-uv-maps.ts` | 55 | 移植；纹理图集 UV |
| `export-scene.tsx` | 54 | 不必要；调试用 |
| `camera.tsx` | 43 | 移植 |

**结论：不用重写渲染层，重写的是接线层。** VIA 3D 代码里没有 `forwardRef` / `defaultProps` / `ReactDOM.render`；R3F 9 / Drei 10 仍提供 `PresentationControls`、`Html`、`useGLTF`、`useProgress`、`OrbitControls`、`SpotLight`、`ThreeEvent`。需要改的只有：

1. React 19 类型：`useRef<THREE.CanvasTexture>()` → `useRef<THREE.CanvasTexture | null>(null)`，并给 `needsUpdate` 加空值保护。
2. R3F 9 颜色管理：`<canvasTexture attach="map">` 显式加 `colorSpace={THREE.SRGBColorSpace}`，否则键帽文字/颜色会偏。
3. R3F 9 类型：`Props` → `CanvasProps`；`MeshProps` / `Object3DNode` → `ThreeElements['mesh']` / `ThreeElement`。
4. React 19 StrictMode 继承：effect 在开发态双跑，纹理重绘、事件监听、GLTF 加载必须幂等并有清理。
5. 状态接线：`key-group.tsx`、`case.tsx`、`keyboard-canvas.tsx`、`keycap.tsx` 里的 `useAppSelector` / `useAppDispatch` 全部换成 props、Zustand 或 Rust 快照；**不引入 react-redux**。

预计工作量：几何/材质/动画 1,200–1,300 行可复用；接线与类型修复约 500 行；M0 spike 3–5 天可出可交互版本，不是重写。GLB（`keyboard_components.glb`，1.05 MB）可复用，需在 `THIRD_PARTY_NOTICES` 记录 VIA 版权与 GPL-3.0。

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
    nut108-cli/         probe / keymap / macro / light / rgb / sleep / raw / watch / profile（M4）
    nut108-app/         Tauri commands/events、托盘、单实例
  web/                 React + TypeScript + Vite
    src/features/       keymap / lighting / macro / profiles
    src/components/     keyboard3d / controls / dialogs
    src/lib/            tauri bindings、UI store、layout types
  fixtures/
    traces/             原始 HID 请求/响应完整帧（JSONL，带来源与固件版本）
    via/                键位、宏、灯效、RGB record 逐字节派生样本
    layout/             147 矩阵槽位 → 130 逻辑灯 → 109 键的映射与不变量
    profiles/           官方配置方案 JSON 样本
    audio/              v0.2 固定 PCM 与期望输出
  prototypes/python/   历史骨架；不再扩展（2026-12-13 已删除）
  THIRD_PARTY_NOTICES  VIA/前端/3D 依赖与资产来源
  docs/
    baseline/           官方功能事实、页面哈希、来源与不提交官方产物的说明
```

### 5.4 核心类型

- `Keymap { layers, rows, cols, keycodes: Vec<u16> }`
- `MacroBuffer { count, capacity, bytes }`
- `LightingState { effect, brightness, speed, color }`
- `RgbRecord { channel, cells: [HsColor; 147] }`，HS 而非 RGB
- `Profile { id, name, device_scope, keymap, macros, lighting, rgb_record, sleep_timeout }`
- `KeyLayout { keys: Vec<KeyLayoutItem>, width, height }`，供 3D 与 2D 共用
- `KeyVisual { keycode, label, hs_color, selected }`，3D 只消费展示数据
- `DeviceInfo { path, product_name, vid, pid, serial: Option<String>, protocol, firmware_version, firmware_kind }`
- `DeviceCapabilities { firmware_kind, protocol, layers, macro_capacity, rgb_channels_read, rgb_channels_write, vendor_0x21 }`

**索引必须用不同类型隔离**：

- `MatrixCellIndex`：0..147，RGB record EEPROM 槽位；
- `LogicalLedIndex`：0..130，流式逻辑灯（109 键 + 21 锚点）；
- `KeyIndex`：0..109，可渲染键帽；
- `AnchorIndex`：0..21，侧灯锚点。

`KeyLayoutItem` 显式携带 `key_index`、`matrix_cell`、`logical_led`，禁止把 147 直接当 130 或 109 用。映射表放 `fixtures/layout/` 并有数量与双向唯一性测试。

### 5.5 线程所有权与状态

```text
CLI ───────────────┐
                   ├→ RuntimeClient → 设备 actor（专用 OS 线程）→ hidapi → 键盘
React → Tauri 适配 ┘                         │
                                             └→ 快照/事件（revision）→ Tauri → React
```

- 只有一个 actor 持有 HID 句柄；CLI 与 GUI 共用同一 `nut108-runtime`，CLI 不经过 Tauri。
- `hidapi` 是阻塞 API：actor 跑在专用 OS 线程，不用 async 任务假装可取消。Tauri command 只把请求投递到 actor 并等待应答。
- Rust 下发 `KeyLayout` / `KeyVisual` / `DeviceInfo` / `DeviceCapabilities`；前端只回传选中键、层、草稿和用户命令。
- 队列有 `High` / `Normal` 两级。`High` 只能插到**尚未开始的**普通请求之前，不能抢占正在进行的 HID 收发；停止/断连通过取消标志让当前写事务在安全边界结束，绝不允许第二个 HID 调用并发进入。
- 一次写事务（备份、分包、读回、提交）作为**单条 actor 命令**执行，`Servicing` 期间不处理其他普通命令。
- v0.2 音频帧使用容量 1 的 latest-wins 通道，不加入 v0.1 关键路径。

状态：`Disconnected → Connecting → Ready ↔ Servicing`；断连回 `Disconnected`，按固定节奏轮询重连（默认 1 s，`ReconnectPolicy` 可调；枚举开销可忽略，不用指数退避以免插回后等待过久）；破坏性写不自动重放。`Ready` 时发只读心跳（默认 2 s）发现「拔线但主机未报错」，只有 `Transport` 错误判掉线。actor 线程 panic 视为致命，进程进入 `Disconnected` 并重建 actor，不自动重放未完成写入。

**跨进程设备租约**：v0.1 用 `std::fs` 独占文件锁（`%LOCALAPPDATA%\nut108\device-<hash>.lock`）按 `VID:PID` 独占 HID：路径随拔插/换口变化，不能用来做锁标识；必要时可换 Windows 命名互斥量。GUI 或 CLI 未取得租约时快速返回 `DeviceBusy`，提示关闭另一个进程；不允许两个进程同时打开设备“试试看”。ProfileStore 使用**另一把独立**文件锁（`LeaseKind::Profile`）与 `atomicwrites` 原子替换写入，两把锁不可合并：单进程持有设备锁时 CLI 仍可能读写 Profile。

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
| `0x21` | 命令号冲突：SignalRGB `GET_QMK_VERSION` / 官方厂商设置 | v0.1 只做只读识别；按 `firmware_kind` 分流，未知语义不进入 UI。新固件返回 `[0x21,69,0,2]`，用于判定 `0x2A`/`0x2B` 支持 |
| `0x22` / `0x23` | SignalRGB 协议版本 / 唯一 ID | 只读识别；兼容性判定走 `0x22=1.0.6` |
| `0x24` | SignalRGB 推流 | v0.2 使用；成功无响应，错误帧异步返回 |
| `0x25` / `0x26` | 接管 / 交还灯效 | v0.2 启停；`0x26` 停止时归还固件 |
| `0x27` / `0x28` | 可寻址灯数 / 固件类型 | 能力探测；`0x28` 回 `[2]` 判 SignalRGB |
| `0x29` | SET_SIGNALRGB_COMPACT | v0.2 compact 开关，`[0x29,on]` |
| `0x2A` | SIGNALRGB_FRAME_COMMIT（69.0.1 起） | v0.2 compact 一帧发完后提交，消除帧撕裂；无响应 |
| `0x2B` | SET_SIGNALRGB_LEVELS（69.0.2 起） | v0.2 推 21 段电平 `[0x2B,lvl0..20]`，从下往上亮；无响应 |
| `0x2C` | SET_ARROW_LIGHT（69.0.3 起） | 方向键装饰灯 D2 脉冲 `[0x2C,action]` → `[0x2C,action,status]`；action 0 = 切下一档 50 ms / 1 = 加亮度 100 ms。只能「下一档」，无读回、无「亮度 −」 |

### 6.3 改键

- 矩阵 7×21，实际层数通过 `0x11` 读取，最大按 5 层设计；实读 >5 时进入只读保护并提示，不静默截断。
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
- 批量包最多 26 字节，即 13 个连续位置；**真机限定：value 4 批量读只对记录 0 生效**，记录 1/2/3 必须逐格读 `0x08 00 03`（见 `baseline/m1b-results.md` §7）。
- 保存：`[0x07, 0x00, 0x02, 0x00]`。
- v0.1 读取 4 个记录；**只提供记录 0 的写入与保存**。1/2/3 仅用于只读备份、偏移校验和 fixture，不向 UI 暴露覆盖入口。
- 写后读取 HS 并 diff；V 由全局亮度决定，UI 必须说明这一限制。
- 147 个矩阵槽位不等于 130 颗逻辑灯，也不等于 109 个键帽；写入和预览必须使用 §5.4 的显式映射。

**休眠**

- `[0x08, 0x00, 0x01]` 读取，`[0x07, 0x00, 0x01, value]` 写入。
- 保存行为按官方实现确认，不擅自假定。

### 6.6 配置方案

- 官方默认 3 套，自定义最多 10 套；原生版保留**自定义上限 10** 的数量语义。
- **原生版不伪造官方三项空配置**：官方「配置1/2/3」只是设备当时键位的本地副本，没有独立预设数据。ProfileStore 初始为空，用户第一次「保存当前为新方案」就是第一个方案；UI 空状态说明这一点。
- Profile 是主机侧数据结构，不是固件槽位。
- 自有格式导入/导出 JSON 必须带 `format`、`version`、设备作用域（VID/PID、矩阵、层数、固件类型）和时间；不做跨型号静默套用。
- 官方 `keycode-profile.json` 是扁平 `{key}` 数组，无上述字段：走**专用降级识别**，只还原键位，`format/version` 用默认值、设备作用域绑定当前设备、时间用导入时间，并在 UI 标注“官方导入·仅键位”；不得按自有格式直接拒绝，也不得当作完整 Profile 应用。
- 应用 Profile 的顺序：停流 → 校验 → 进入 `Servicing` → 备份当前 → 写键位 → 写宏 → 写灯效/RGB → 写休眠 → 全量读回。
- 任一失败不更新“当前方案”指针，停在该阶段，保留备份与首个失败位置；**不自动回滚**，由用户执行“恢复备份”，恢复本身也走完整写事务并读回。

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
- 编辑是本地草稿；“应用并保存”才写 EEPROM。v0.1 没有“仅本次推流预览”的通道，不向用户暗示该能力。
- 记录 0 是唯一可写记录。UI 可查看与备份 1/2/3，但不显示编辑或保存按钮。
- 写前显示通道、写入位置数和磨损提示；写后读回。

### 7.5 配置方案

- 列表、重命名、复制、删除、导入、导出、应用。
- 默认方案不可删除，数量上限 10。
- 应用前展示差异摘要；当前方案与设备实际状态不一致时显示“未应用/有修改”。
- 应用失败时停在首个失败阶段并保留备份；提供手动“恢复备份”，不自动回滚。

### 7.6 其他

- 设备页显示产品名、VID/PID、VIA 协议、固件版本、固件类型、能力集合与连接状态。
- EEPROM 重置默认隐藏，入口需备份、二次确认和恢复指引；无法备份的字段必须明确列为“重置后不可恢复”。
- 厂商 `0x21` 只做只读识别。由于它同时是 SignalRGB 的 `GET_QMK_VERSION`，必须按固件类型与响应分流，确认前不显示任何写开关。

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

- R3F 场景懒加载，先显示 DOM 骨架；首版移植 VIA 的键帽/外壳几何与 UV（见 §5.2），或自写 `RoundedBox + CanvasTexture Atlas`；109 键合并几何/InstancedMesh，避免 109 个 draw call。
- 键帽几何按尺寸分桶复用；文字与颜色绘制到图集，避免 109 个键帽各建一张 512×512 纹理。
  **现状（2026-11-30）**：几何已按 GLB 网格名分桶复用，但纹理仍是每键一张 CanvasTexture；已从 512² 降到 256²（显存约省 75%），图集化仍未做，属后续优化项。
- DPR 上限 1.5，阴影贴图 1024；空闲时 `frameloop="demand"`，交互动画使用 100–150ms spring；`prefers-reduced-motion` 时缩短或关闭 spring。
  **现状（2026-11-30）**：实际 `dpr [1, 1.75]`、阴影贴图 2048²、未启用 `frameloop="demand"`；动效为 `useFrame` 插值 + `PresentationControls` damping（未引入 spring），`prefers-reduced-motion` 下关闭阻尼与插值（已真机代码验证）。上述上限/target 为优化目标，非当前实现。
- 性能口径：1080p、100% 缩放、参考机配置写入测试报告；FPS 取交互期间 p95；CPU/内存统计 WebView2 **整棵进程树**，空闲指连接后静置 60 秒。目标为交互 p95 ≥60fps、空闲 CPU <1%、总内存 <150MB；不达标先降 DPR/阴影，不删功能。

**交互与可访问性**

- 3D 负责视觉拾取；精确赋值同时提供键码搜索和点选列表，避免拖放在 3D 中难以命中。
- WebGL 不可用或性能不足时自动切换 2D 键盘，不阻塞改键和灯效功能。
- 所有 3D 选中状态都有对应 DOM 标签与键盘焦点路径。

**GPL 复用**

- 复用 VIA App 的组件、GLB 或纹理时，在 `THIRD_PARTY_NOTICES` 记录来源、版权和 GPL-3.0；发布包附对应源码获取方式。
- 不复用来源不明的品牌图片、字体或模型。

## 8. v0.2 音频律动（后置）

基础驱动稳定后再实施，不占用 v0.1 关键路径。算法与协议以固件仓库 `710da0d5` 的
`docs/audio.md`（第六版 + 从下往上亮）与 `docs/protocol.md` 为唯一基准；旧基线 `2d28bf8`
的 §8.1 描述已被推翻，勿再照抄。

### 8.1 固定算法（2026-12-01 按固件第六版修订）

以固定 commit 的 `tools/nut108_stream.py::eff_audio()` 为唯一基准：

- 48 kHz f32 双声道输出回环，混单声道取均值；块长 **2048**（48 kHz 下 23.4 Hz 分辨率）。
- 55 Hz–16 kHz 对数 21 段，段内频谱幅度 RMS。
- 统一参考：85 分位（避开单段尖峰），**在 tilt 倾斜后的谱上取**；attack 0.42，fall 0.60 dB/帧。
- `--tilt` 低频 shelf：默认 16 dB（实测 24 dB 定调待复测），段 0–6 满量、段 12 归零；修「左边光墙」——流行曲低频常年削顶。
- `FLOOR_DB=-78` 绝对噪声门；`--floor` 默认 **0**（无能量=纯黑是产品语义，0.18 的霓虹底观感已弃用）。
- 空间平滑 `0.25/0.5/0.25` → **时间平滑 `max(new, old*0.68)` → 平滑后再桥接一轮**（`min(邻位)×0.85`）。
  桥接必须在平滑之后：旧版放在平滑之前，盖不住「衰减尾巴-真空-新峰」洞，实测 31/1406 帧断裂（段 12–17）。
- 固定位置色相 `band_hue[k]`（主键区与侧灯条共用）；`--desat` 控饱和度；`--peak` 全局缩放发光亮度，**不决定柱子高度**。
- **从下往上亮（69.0.2）**：`lit = round(smoothed[k] × 该列灯数)`，每列 4–6 颗不等，固件用
  `signalrgb_anchor_key_count[21]` / `signalrgb_key_rank[109]` 两张预计算表铺开；侧灯条只有一排锚点，保持横向频谱柱。
- fixture 必须包含固定 PCM、21 段期望值、RGB 期望值与 21 段电平；数值容差 `0.01 + 2%`，RGB 每通道 ≤1。
- 电流声已定位为**灯珠电流的快速变化（节拍同步 di/dt 型）**：`--peak 0.03` 满载推流无声、静态全亮 30 s 无声。
  主机侧避免改 `--peak` 以外的供电时序；固件「锚点错峰刷出」是下轮候选，不在 v0.2 主路径。

### 8.2 推流（2026-12-01 按新协议修订）

- 带宽结论已推翻（2026-11-30 实测）：旧「~200 包/s 墙、burst 丢 34%/66%」是肉眼数灯误判；
  **1000 包/s burst 零丢包**，全量 30 fps（450 包/s）持续无超时。断灯真凶是**帧撕裂**（flush 16 ms
  快照落在半成品帧缓冲）与平滑后的洞，**不是带宽**。工程仍默认 compact，compact 的价值是 3 包近似原子提交。
- compact：21 灯、3 包/帧，默认 30 fps = 90 包/s；`0x24` 写锚点颜色 → `0x2B` 写 21 段电平 → `0x2A` 整帧提交（shadow→active）。
- full：130 灯、15 包/帧；实测 450 包/s 可承受，但工程保守上限仍设为 10 fps（D15），禁止 full 30 fps 成为默认。
- `0x24` / `0x2A` / `0x2B` 均无成功响应，错误帧异步返回 `[0x24,code,...]`，必须由 actor 统一读取。
- 能力判定：`0x21` 返回 69.x.y 才发 `0x2A`/`0x2B`；老固件不认则回退逐包立即生效（颜色从最大通道反推电平，仍能看到从下往上亮）。
  SignalRGB 生态兼容性判定走 `0x22=1.0.6`，与自有版本互不影响。
- 无 compact 时每次询问；非交互默认中止，只有显式参数允许 full 10 fps。
- 暂停保持最后一帧；停止/退出发送 `0x26` 交还固件。用户按灯效键 / 从 VIA 切走时固件 `signalrgb_sync_mode()` 自动让出。
- **降低后台占用**：静音/暂停/断连时停 WASAPI 采集与推流定时器，推流包/s 归零，不空转 90 包/s；恢复播放由用户显式触发，不自动续播。
- **启动恢复（D16）**：`startup_mode=rhythm` 时，无论手动启动还是开机自启，启动完成后直接进入律动；回环设备未就绪/静音则停在暂停态，不后台轮询设备，由用户恢复或显式重试。

## 9. 数据与安全

### 9.1 状态与 ProfileStore

路径：`%LOCALAPPDATA%\nut108\`（Windows）或 `$XDG_DATA_HOME/nut108`，与 `connect::data_dir()` 一致，设备租约文件也在这里；`--portable` 时使用程序目录。

- `state.json` 保存窗口状态、当前 Profile、设备偏好、`autostart` 与 `startup_mode`（`normal`/`rhythm`），带 schema version。
- Profile 与备份使用独立文件：同目录临时文件 → flush → 原子替换，并持**独立的**跨进程文件锁（与设备租约锁分开、不兼用），避免 GUI/CLI 互相覆盖。
- 不存密钥；损坏 JSON 不覆盖原文件，保留 `.broken` 供诊断。
- 自有格式导入先校验格式、版本、矩阵、层数、设备作用域和大小上限；校验失败不写入 ProfileStore。官方扁平数组按 §6.6 的专用降级路径识别为“仅键位”，补齐字段后按不完整 Profile 入库，不覆盖原有宏/灯效/休眠。
- `--portable` 写入程序目录前必须验证目录可写；安装在 `Program Files` 等只读位置时明确报错，不静默回退。

### 9.2 备份

- 键位备份包含 5×7×21 全部槽位、协议/固件版本、固件类型、设备作用域和 SHA256。
- 恢复写全部槽位，包括 0；旧脚本跳过 0 的问题必须修正。
- 宏、灯效、4 通道 RGB record、休眠和已确认的厂商设置都应纳入整机备份；RGB 记录 0 可批量读，1/2/3 必须逐格读（§6.5），不得因走批量路径而产出不完整备份。
- EEPROM 重置前必须列出“已备份 / 未建模 / 不可恢复”三类字段；未覆盖的字段不得宣称可完整恢复。
- 刷机前备份为 v0.3 强制步骤。

### 9.3 破坏性操作

- EEPROM 重置、批量 RGB 写入、整层恢复、宏覆盖都必须有确认与读回。
- 写失败保留原状态备份，不宣称成功。
- 应用新 Profile 前自动备份当前状态。

## 10. 里程碑与验收

### 10.0 里程碑门禁总表

每个里程碑必须满足退出门禁才能进入下一阶段；门禁未过时不许用“先做后面的”绕过。表里明确允许并行的 M1b 与 M2/M3 除外。

| 里程碑 | 退出门禁（缺一不可） | 实机依赖 | 不达标时 |
|---|---|---|---|
| M0 | 官方基线事实 + 固件侧原始帧/trace 格式 + 索引映射 + 工作区 CI + 锁文件 + 许可模板 | 否 | 补齐基线，不进 M1a |
| M1a | fake transport 全过 + actor 单命令事务 + 进程租约测试通过 | 否 | 修 runtime，不进 M1b |
| M1b | probe 正确 + 可恢复写入/读回 + 拔插恢复 + 至少一组官方 WebHID 同包抓包 | 是 | 可继续写 M2/M3 代码，但 M4 不得完成 |
| M2 | 整层写入读回 diff=0（含零键码）+ 宏逐字节一致 | 否（fixture） | 修 codec，不进 M3 |
| M3 | 记录 0 全 147 格读回一致 + 1/2/3 写入被硬拒绝 | 否（fixture） | 修分包，不进 M4 |
| M4 | 官方四模块真机逐项通过 + M1b + 真机 M2/M3 核心回归 + 3D/2D 一致 | 是 | 不宣称完成；降级 2D 只解决渲染问题 |
| M5 | 干净 Windows 11 双击可用 + 完整实机矩阵 + 许可/对应源码齐全 + 体积已记录 | 是 | 不发布 |
| M6 / M7 | 音频 fixture 通过 + compact 30fps 连续 30 分钟稳定；`0x2A`/`0x2B` 逐帧顺序 + 老固件回退 | 是（音频设备） | 不进 v0.2 验收 |
| M8 | 备份→DFU→刷写→重枚举→恢复→diff 全通过 | 是 | 不进 v0.3 验收 |

**实机解耦有边界**：M2/M3 可以先用 fixture 并行开发，不被 M1b 阻塞；但 M4 的“官方功能对标完成”必须有真机证据，不能拿假设备验收。这样既不浪费等待硬件的时间，也不会把协议误解拖到 M5 才发现。

### M0 · 官方基线快照与工作区

**交付**

- 官方四模块功能清单、交互记录、配置/宏 JSON schema、错误文案与页面哈希；不提交官方打包产物。
- trace 格式与固件侧原始帧：完整 33 字节写帧、32 字节读帧、来源、固件版本、协议版本。官方 WebHID 抓包在 M1b 补齐。
- 147 矩阵槽位 → 130 逻辑灯 → 109 键帽的映射 fixture 与不变量测试。
- Cargo 工作区（根 `Cargo.toml` 手写 `[workspace]`）、toolchain/格式/lint、Windows CI。
- Rust/前端锁文件、统一版本组合与最小构建。
- `hidapi` / Tauri 最小编译 spike。
- React 19/Vite 8/Tauri 2.13 shell 与 R3F 9 单键盘 spike（含 VIA 3D 移植验证）；可与 M1a 并行，不作为 M1a 门禁。
- GPL-3.0、VIA 复用来源与第三方许可记录模板。
- 修正 Python 原型说明，明确不能生成 audio golden。

**验收**

- 干净环境按文档构建，CI 在 Rust 1.92 与 stable 上全绿，前端 `--frozen-lockfile` 通过。
- 固件侧 trace 能从仓库离线重放；fixture 期望值来自原始字节或固件源码，不由运行时编码器生成。
- 布局映射数量、双向唯一性、侧灯锚点过滤与孤儿灯测试通过。
- R3F spike 验证懒加载、按需渲染、2D 回退，以及 React 19/R3F 9 的 sRGB、StrictMode、`useRef` 兼容性；未完成不阻塞 M1a，但 M4 前必须完成。
- 官方功能矩阵每项标为“官方已有/计划实现/不移植”，不留下模糊项。

### M1a · VIA transport 与设备模型（fake）

**交付**

- VIA 握手、设备信息、`DeviceCapabilities`、actor 线程、命令队列、错误分类。
- `HidTransport` fake 与脚本化响应测试。
- RuntimeClient（请求应答 + revision 事件）、跨进程设备租约与 ProfileStore 互斥骨架。
- 写事务作为单条 actor 命令执行，所有出口保证离开 `Servicing`。

**验收**

- 32 字节收发、错命令、短帧、超时、unhandled/error 测试通过。
- 写事务中途失败、读回失败、落盘失败、断连都能回到确定状态，不残留 `Servicing`。
- 两个进程竞争设备租约时只有一个成功，另一个返回 `DeviceBusy`。
- 事件 revision 单调递增，前端重连可通过快照恢复。

### M1b · 实机 smoke

**交付**

- USB 有线实机探测：VID/PID、protocol、层数、宏容量、RGB 通道、固件类型。
- 一个可恢复项目的写入/读回/恢复（优先选择键位或休眠，并先备份）。
- 官方 WebDriver 的完整请求/响应抓包，至少覆盖 probe、一次读取、一次写入。
- 拔插与占用场景记录。

**验收**

- `probe` 返回与固定协议/固件一致。
- 写入、读回、恢复 diff=0；失败能显示具体阶段。
- 官方抓包与 hidapi 同包逐字节一致，差异有解释。
- 拔插回 `Disconnected` 并自动重连，不崩溃、不重放破坏性写。
- 结果按驱动 commit、固件 commit、连接方式记录。

### M2 · 改键与宏

**交付**

- keymap buffer codec、慢速回退、键码解析器。
- `KeyLayout` / `KeyVisual` DTO 与固定布局 fixture，供 3D 和 2D 共用。
- macro count/size/read/write/reset codec。
- CLI `keymap` / `macro` 子命令；CLI 与 GUI 共用 runtime 客户端。
- 官方样本 golden vectors，区分原始 trace 与派生期望值。

**验收**

- 整层读取→修改→写回→diff = 0，包含零键码。
- 宏写入后读回字节完全一致。
- 键码别名、层键、宏键、自定义键码对拍通过。
- 固件推导向量通过，且期望值不是用自身编码器生成；官方 WebHID 同包对拍在 M4 前补齐。

### M3 · 灯效、RGB record 与休眠

**交付**

- 标准灯效读写与保存。
- 4 记录 HS 读取模型；记录 0 写入、13 格连续分包、读回。
- 休眠读写。
- CLI `light` / `rgb` / `sleep`。

**验收**

- 效果、亮度、速度、颜色写后读回一致。
- 记录 0 全 147 格写入/读回一致，边界与连续块测试通过。
- 通道 1/2/3 读取与偏移 fixture 正确；任何写入 API 对 1/2/3 硬拒绝，错误不落到固件。
- 磨损提示与保存确认生效。

### M4 · ProfileStore 与 Tauri 四模块

**交付**

- 改键、灯效、宏、配置/其他四个主页面。
- VIA 风格 3D 键盘：层切换、悬停/选中、键码预览、HS 上色、交互动效（useFrame 插值 + PresentationControls，非 spring）、2D 回退。
- Profile 重命名/复制/删除/导入/导出/应用/手动恢复备份。
- 设备信息、托盘、单实例、状态记忆、跨进程占用提示。
- 空状态、错误态、断连、确认框、危险操作文案。
- 写入前弹窗：改键、宏、灯效、RGB、休眠、配置应用等所有写设备的动作，下发写帧前必须显式提示关闭官方 Web Driver 页面，说明 WebHID 句柄不参与文件租约、两边同写会互相覆盖，由用户确认后才继续。
- 启动时先取 runtime 快照再订阅 revision 事件；Tauri 仅加载本地打包资源，配置 CSP 与最小命令权限。

**验收**

- 官方四模块在真机上逐项通过；「其他」页的厂商 `0x21` 写开关例外——按 `firmware_kind` 只读识别，不提供写控件。
- M1b 全项完成（含 actor 内自动重连）后，真机回归 M2 整层改键与 M3 记录 0 RGB 写入/读回。
- 3D 键盘可准确选中全部真实键位；层切换、键码预览、HS 上色与 2D 状态一致。
- WebGL 失败或低性能时自动退回 2D，功能不丢失。
- Profile 应用后全量读回；失败停在该阶段并保留备份，手动恢复后可验证 diff=0。
- GUI 所有动作走 runtime，不绕过 actor；JS 不直接访问 HID；CLI 与 GUI 不会同时持有设备。
- 官方页面打开时，GUI 任一写动作都先弹窗且取消时零写帧；确认或关闭页面后写入读回一致。CLI 侧对应提示已覆盖所有写入路径（含 `raw`）。
- 1080p 与 125% 缩放可用，键盘焦点、标签、reduced-motion 路径完整。
- 记录 3D 首帧、交互 p95 帧率、整棵 WebView2 进程树内存与空闲 CPU；达到 7.7 口径或记录降级方案。
- 空闲态（连接完成、无操作 5 分钟）不轮询设备，进程 CPU 回落到空闲基线；关闭窗口默认隐藏到托盘，托盘「退出」后才无残留进程或 HID 句柄。

### M5 · v0.1 打包发布

**交付**

- 便携 exe、MSI、SHA256、发布说明。
- WebView2 检测与安装提示。
- GPL-3.0 文本、第三方许可清单、VIA 复用声明，以及与该 tag 对应的完整源码归档、锁文件和构建说明。

**验收**

- 干净 Windows 11 双击可用，无需开发工具链。
- DOM 外壳可交互目标 <1.5s；3D 场景懒加载，不阻塞连接与配置。
- 安装/升级/便携/卸载验证。
- 记录 exe/MSI 体积、构成和测量环境，目标 exe ≤25MB；软目标未达时说明原因，不删 GPL/许可文件。
- 便携二进制目录不捆绑源码；Release 页面必须提供对应 commit 的完整源码与构建说明。
- 发布包不含密钥、调试日志或未声明固件。

### M6 · v0.2 音频引擎与推流

**交付**

- capture trait、FFT、21 段算法、fixture（含第六版平滑后桥接 / tilt / 21 段电平期望值）。
- compact/full 推流、`0x2A` 帧提交 + `0x2B` 电平、老固件回退、错误帧处理。

**验收**

- 音频 fixture 全部通过；第 12–17 段的「快退中间断」用真实录音离线回放验证归零。
- compact 30fps 连续 30 分钟稳定；full 不超过 10fps。
- 逐帧顺序断言：`0x24`×3 → `0x2B` → `0x2A`；老固件（无 69 前缀）不发后两帧。
- 音频设备拔出/切换有明确错误，不卡 UI。
- 静音/暂停/断连时推流包/s 归零、采集线程不空转；恢复后仍稳定在 30fps ± 抖动（compact）。

### M7 · v0.2 音乐律动（2026-12-02 起并入单页工作台底栏 `rhythm` 模式）

**交付**

- 回环设备、gain/desat/tilt/peak/fps、启停、21 段电平、包/s 统计。
- 暂停/停止/退出语义。
- 开机自启开关、启动模式（普通/律动）设置与启动恢复；关闭开关时移除启动项。

**验收**

- 所有控件与 CLI 行为一致。
- 暂停保持、停止恢复；断连不自动续播。
- 记录最小化、暂停、停止、关闭窗口（隐藏到托盘）、托盘退出五种状态的进程 CPU、内存与包/s：空闲态包/s 为 0，内存不持续增长，托盘退出后无残留进程/句柄。
- 开启自启且 `startup_mode=rhythm` 时，登录/重启后自动进入律动；关闭开关后不再自启；设备未就绪时停在暂停态、不空转，错误只提示一次。

### M8 · v0.3 刷机与固件扩展

**已落地（2026-12-02，代码 + 离线门禁）**

- `crates/nut108-dfu`（新 crate）：
  - `protocol`：WB32 私有命令帧与状态码，逐字节对齐官方 `wb32-dfu-updater` 的 `dfufwdevice.c`；`GET_INFO` 的「状态后多一个长度字节」与 `READ` 的数据偏移 2 也照抄。
  - `transport`：`Transport` trait；`nusb` 实现（bulk `0x01`/`0x81`、帧长整包补 ZLP、5 s 超时）；`#[cfg(test)]` 的假 bootloader（含 flash 模型、读保护、写失败注入）。
  - `device`：`GET_INFO`（校验低 14 位 `0x2980`）、分块 `READ`、页 `ERASE`、页 `WRITE_PAGE`、`RESET`；状态 `0x1A` 统一映射成 `ReadProtected`。
  - `image` / `backup` / `flash`：SHA-256 镜像校验；整片备份写 `.bin` + `.bin.json`（schema、base、size、sha256、芯片信息）；刷写按 256 字节页擦→写→读回，末页先读回保留尾部，最后复位。
- CLI：`nut108 dfu status|info|backup|flash|restore|reset|keyboot|restore-esc`；`flash`/`restore` 强制 `--yes`；`keyboot` 把 Esc 原值存到 `%LOCALAPPDATA%\nut108\dfu-esc.json`，`restore-esc` 写回。
- 明确不做：读保护自动解锁（写 INFO4/5/6 等于整片擦除，只提示走官方 `-t`）；`.dfu`/`.hex` 封装（只吃裸 `.bin`）；自动下载固件。
- 依赖：`nusb` 0.2.9、`sha2` 0.11.2；**`dfu-core` 不适用，未引入**。

**验收**

- 离线：`cargo test -p nut108-dfu` 30 项（帧布局、ZLP、读保护、未知芯片、越界、末页保留、写失败中止、备份篡改检测）。
- 真机（2026-12-02 通过）：备份→DFU→刷写→重枚举→恢复→diff 全通过；官方工具读回与本工具备份 SHA-256 一致。
- 超时/失败不丢 Esc 原键值（`dfu-esc.json`）；整片恢复实测通过。
- 未确认协议不显示为可用功能：当前只有 CLI 显式命令，GUI 无入口。

**调研完成（2026-12-02）**：读色 / 连接方式 / 电量，结论与线格式见 [`baseline/m8-firmware-ext.md`](../baseline/m8-firmware-ext.md)。三项均可做——读色复用 `rgb_matrix_ws2812_array`（零新增 RAM）；电量走 `md_getp_bat()`（**推翻旧结论「可能做不了」**）；连接方式走 `wireless_get_current_devs()`/`get_transport()`/`md_getp_state()`。提案 `0x2D GET_LED_COLORS` / `0x2E GET_DEVICE_STATUS`，版本 69.1.0，`0x2F` 留白。

**命令号已定（2026-12-02）**：`0x21`–`0x2C` 全占（`0x21` 另有 VIA/SignalRGB 冲突），`0x2A`/`0x2B`/`0x2C` 不可复用；`0x16`–`0x20` 属 VIA 保留段不用；`0x2D`/`0x2E` 在 69.0.3 上实测回 `0xFF`，确认空闲。

**固件 69.1.0 已出包刷机、真机验证通过（2026-12-02 19:20）**：tag `v69.1.0-rc1`，CI `46869530296`（1m50s），bin 68736 B / SHA256 `450d35b3…8543`；269 页逐页读回，`probe` 回 69.1.0，刷后 5 层键位 0 差异。`0x2E` 回 `2e 00 64 00 01 00 03`（bat 100 / USB / USB / md_state 3 / flags 0x03）；`0x2D` 读 9 灯正常，`count=10`→254、`127+9`→253、`121+9`(130 边界)→通过；compact `29 01` 后 `27` 回 21、`29 00` 后回 130；接管 `25` 后 flags `0x07`、`26` 后回 `0x03`。**实测结论**：USB 下 `md_state=DISCONNECTED`、`bat` 恒 100，印证「USB 不显示电量」。**驱动侧可以接入**：`SrgbCommand` 加两号、`DeviceCapabilities` 加 `supports_led_readback`/`supports_device_status`（≥69.1.0）、`Error::Unhandled`、CLI `status`/`colors`。**2.4G 已验**：`2E` 回 `devs=6/transport=2/md_state=2`；单连接 30/30、p50 **20 ms**；全量读色 15 包 **305 ms**、compact 3 包 **63 ms**。**短连接陷阱**：CLI 每次新开进程不 drain 时约 15% 拿到迟包，长连接不受影响。未验：接管期电量刷新、读色与推流并发、蓝牙枚举。

**驱动侧落地（2026-12-02）**：core 两号与编解码 + `DeviceStatus`；runtime 三方法（全量 15 包分页、推流中禁读色）+ 握手前 `drain_pending()`；CLI `nut108 status` / `nut108 colors`；Tauri `device_status` / `read_led_colors`；web 顶栏连接徽章（2 s 轮询）与灯效页 130 格只读色条。真机 USB 下 `status` 回「USB 有线 / 充电中 / 接管 否」、`colors` 读满 130 颗（连接后 64 ms）；`Error::Unhandled` 未引入（按版本位判能力，保留原 `Protocol` 分类）。

## 11. 测试策略

### 11.1 自动化

- **VIA codec**：单键/缓冲 keymap、宏、custom channel、RGB record、休眠、错误码。
- **trace 重放**：原始 HID 帧逐字节重放，验证请求长度、响应长度、字节序和错误分类。
- **fake transport**：超时、短帧、错命令、过期响应、断连、占用。
- **WB32 DFU**：命令帧字节布局与 ZLP 规则、`GET_INFO` 长度前缀、读保护/未知芯片/越界、末页尾部保留、写失败中止、备份 SHA-256 篡改检测。
- **actor/事务**：中断、读回失败、落盘失败、断连、取消标志、`Servicing` 必退出、无并发 HID。
- **进程租约**：两个进程竞争同一设备只允许一个成功；ProfileStore 并发写不丢数据。
- **keycode parser**：官方别名、QMK 键、层键、宏键、自定义键。
- **ProfileStore**：默认值、schema 迁移、损坏 JSON、数量上限、导入校验、原子替换。
- **前端逻辑**：Tauri command/event mock、快照 + revision、Profile 应用顺序、差异摘要、危险操作状态。
- **索引映射**：147/130/109/21 的数量、双向唯一性、伪键过滤、选中索引与 2D 一致。
- **3D 布局**：真实键位数量、坐标/尺寸/旋转、选中索引与 2D 一致。
- **3D 回退**：WebGL 上下文丢失、资源加载失败、低性能自动切 2D、reduced-motion。

### 11.2 实机矩阵

| 维度 | 必测 |
|---|---|
| 系统 | Windows 11 x64；Windows 10 仅在加入支持后 |
| 连接 | USB 有线；2.4G/蓝牙明确提示不支持 |
| 固件 | 原厂、SignalRGB 1.0.0；确认基础功能不依赖流式补丁 |
| 改键 | 5 层全量、零键码、自定义键、宏键 |
| 宏 | 空、最大容量、超容量、延迟、导入导出 |
| 灯效 | 每个官方效果、亮度/速度/颜色、保存后重启 |
| RGB | 4 记录只读；记录 0 全量、连续 13 格分包、读回；1/2/3 写请求在 runtime 被拒 |
| 休眠 | 读值、设置、保存、重启 |
| 3D GUI | 全部键位拾取、层切换、HS 预览、2D 回退、首帧/p95 帧率/进程树内存/空闲 CPU |
| 竞争 | VIA 打开时写入；GUI 与 CLI 同时启动；关闭占用者后重试 |
| 稳定性 | 反复拔插 20 次；连续配置操作 30 分钟 |

硬件不进 CI；实机结果记录驱动 commit、固件 commit、连接方式与差异。

## 12. CI 与发布

- PR 当前门禁（已落地）：Windows Rust 1.92 与 stable 双工具链 `fmt` / `cargo check --workspace --all-targets --locked` / `cargo test --locked` / `cargo check -p nut108-app --features tauri --locked`；stable 上 `clippy -D warnings --workspace --all-targets --all-features`；前端 `typecheck` / `lint`（oxlint）/ `test`（vitest）/ `vite build` / `pnpm install --frozen-lockfile`；fixture JSON 与 py_compile 校验。Rust job 在 Tauri 检查前先构建 `web/dist`（`generate_context!` 编译期嵌入）。
- PR 目标门禁（仍未接入）：`cargo nextest`、release build、`cargo deny check`、`ts-rs` 生成 diff 与 `insta` 快照校验。`ts-rs` 当前未引入：前端类型手写在 `web/src/api/types.ts`，与 Rust serde 输出靠 code review 对齐，是已知漂移风险。
- 依赖锁校验：`cargo check --locked`、`pnpm install --frozen-lockfile`；依赖升级不得绕过锁文件；`cargo deny` 挡 GPL-2.0-only 与 advisory。
- tag：构建便携 exe + MSI，生成 SHA256，上传 Release，并附对应 commit 的源码归档。
- v0.1 Release 必须包含：官方功能对标结果、支持固件、WebView2 要求、已知问题。
- 随包附 GPL-3.0 文本与第三方许可清单；复用 VIA 代码/资产时保留其版权和许可声明，并提供对应源码获取方式。
- 代码签名不是首版阻塞项；未签名时说明 SmartScreen 提示。

## 13. 风险与对策

| 风险 | 影响 | 对策 |
|---|---|---|
| 官方前端行为未完整记录 | 移植遗漏 | M0 建功能矩阵，逐项验收 |
| 宏编码只靠猜测 | 写坏宏缓冲 | 原始 trace + 固件推导向量双来源对拍，读回验证 |
| 实现与 fixture 同源，错得一致 | 测试全绿但实机失败 | 至少一组官方抓包或独立固件向量；M4 真机回归 |
| 效果列表/键码表版本漂移 | UI 与固件不一致 | 固定 JSON commit，版本写入 Profile |
| Rust/前端依赖无锁漂移 | 构建或 3D 组合突然不可用 | MSRV 1.92 双工具链、Cargo.lock、pnpm-lock、兼容组合门禁 |
| R3F 9 行为变化 | 键帽颜色偏、effect 双跑 | 显式 sRGB、幂等 effect、M0 与 VIA 截图对拍 |
| VIA 移植带入 Redux | 架构污染、状态双源 | 只搬渲染层，接线层重写；禁止 react-redux |
| 147/130/109 索引混用 | 写错灯或 3D 错位 | 强类型索引 + 映射 fixture + 双向唯一性测试 |
| `0x21` 固件语义冲突 | 未知写入或错误设置 | 按 `firmware_kind` 分流，v0.1 只读，未知不显示 |
| RGB record 写 EEPROM | 磨损 | v0.1 只写记录 0（固件渲染用），本地草稿，应用才写，确认+读回 |
| Profile 应用中途失败 | 设备状态半新半旧 | 先备份，分阶段读回，保留当前 Profile 指针；手动恢复，不自动回滚 |
| EEPROM 重置 | 配置丢失 | 默认隐藏，强制备份与二次确认，列出未建模字段 |
| VIA 或另一进程抢 HID | 写失败/错包 | 单进程设备租约 + `DeviceBusy`；错误分类并提示关闭占用者 |
| 官方 Web Driver 页面占用 | 文件租约挡不住 WebHID，两边写入互相覆盖 | CLI 已在所有写入路径（含 `raw`）输出 stderr 提示；M4 GUI 写入前弹窗确认关闭官方页面；页面开启时的写入冲突仍未做真机验证 |
| WebHID 与 hidapi 行为差异 | 官方能连、原生不能连 | M1b 对同包逐字节对拍 |
| 3D 纹理/ draw call 过多 | 内存高、交互掉帧 | 纹理图集、合并几何/InstancedMesh、按需渲染、DPR/阴影降级 |
| 3D 拾取不准 | 改错键 | 射线拾取 + 2D 精确模式 + 选中状态一致测试 |
| GPL 复用遗漏声明 | 分发不合规 | `THIRD_PARTY_NOTICES`、随包许可证、与该 tag 对应的完整源码归档与构建说明 |
| 音频范围膨胀 | 基础驱动延期 | v0.2 单独门禁，不进入 v0.1 验收 |
| DFU 失败 | 键盘暂不可用 | v0.3 独立里程碑、独立实机验收；刷前强制整片备份、逐页读回、失败即停并提示回滚；不复位可单独 `dfu reset` |

## 14. 执行顺序与完成定义

**立即执行顺序**

1. 完成 M0 官方基线快照、原始 trace、索引映射与工作区。
2. M1a 打通 fake transport、actor 与进程租约；M1b 尽快做实机 smoke。
3. M2 改键/宏 → M3 灯效/RGB/休眠 → M4 Profile 与四模块 GUI（M4 前 M1b 必须完成）。
4. v0.1 发布后，再开始音频 fixture 与 M6 回环 spike。
5. DFU 必须等键位/宏/Profile 备份稳定后再做。

### 14.1 下一步清单（M0 第 1 天）

按顺序做完再回来更新 §0 状态看板：

1. 建 `docs/baseline/`：保存官方页面 build ID、页面哈希、四模块控件清单、自行整理的配置/宏 schema、错误文案。**基线必须离线可读**，但不提交官方打包产物。记录来源和抓取日期。
2. 手写根 `Cargo.toml` 的 `[workspace]`，再分别 `cargo new --lib crates/nut108-core` 等；`cargo add` 后提交 `Cargo.lock`，先用 Rust 1.92 与 stable 跑通 `fmt` / `clippy -D warnings` / `test` 空测试。`cargo new --workspace` 不是合法参数。
3. `pnpm create vite web --template react-ts` 后按 §5.2 固定 React 19.3 / R3F 9.8 / Drei 10.7 / Three 0.187 / Mantine 9.8 / Vite 8 / TS 7；模板默认 React 19 不要再降级。提交 `pnpm-lock.yaml`、`.nvmrc` 与 `packageManager`；再接 Mantine 与最小 3D 键盘。3D spike 可与 M1a 并行。
4. 建 `fixtures/traces/`：先保存固件固定 commit 推导的完整 33 字节写帧、32 字节读帧、来源、固件类型/版本和协议版本；官方 WebHID 抓包在 M1b 同格式补齐。再由 trace 生成 `fixtures/via/` 派生样本，**不能只保存自己脚本的输出**。
5. 建 `fixtures/layout/`：固定 147 矩阵槽位、130 逻辑灯、109 键帽、21 锚点的映射与数量/唯一性测试，特别验证 99 个镜像侧灯、孤儿灯和未映射槽位，具体数量以映射表为准、不先假定。
6. 建 `THIRD_PARTY_NOTICES`，先记录 VIA App GPL-3.0 复用边界；不复用来源不明的品牌素材，也不把官方 Web Driver 资源当 GPL 资产。
7. 固定 `nut108-via` 的 commit、布局 JSON 与 keycode 表版本，与固件 commit 一并写入 `docs/baseline/sources.md`。

> 已于 2026-11-28 完成：`prototypes/python/README.md` 中“三页交给 VIA”“audio.py 算法已调好”的过时表述已修正，明确标注 import 失效与 `_run()` 未实现。（该目录已于 2026-12-13 删除。）

### 14.2 M0 落地记录（2026-11-29）

| 项 | 产物 | 状态 |
|---|---|---|
| 官方基线 | `docs/baseline/official-web-driver.md`、`sources.md` | ✅ 含命令矩阵、16 项灯效表、宏编码骨架、错误文案、页面哈希 |
| trace 格式 | `docs/baseline/trace-format.md` + `fixtures/traces/*.jsonl` | ✅ 固件派生 14 帧 + VIA 骨架 15 帧，离线校验测试通过 |
| 索引映射 | `docs/baseline/layout-derivation.md` + `fixtures/layout/nut108-layout.json` | ✅ 147/230/130/109/21/99/17 全部由脚本校验 |
| Cargo 工作区 | 根 `Cargo.toml` + 5 个 crate | ✅ `fmt` / `clippy -D warnings` / `test` 在 stable 与 1.92 双工具链通过 |
| hidapi spike | `nut108-runtime::devices::enumerate_nut108` | ✅ GNU 目标编译并枚举通过 |
| 前端 spike | `web/`（React 19.3 + R3F 9.8 + Drei 10.7 + Three 0.187 + Mantine 9.8 + Vite 8 + TS 7） | ✅ 类型检查与 `vite build` 通过；3D 懒加载、2D 回退、按需渲染已接 |
| 许可模板 | `THIRD_PARTY_NOTICES.md` | ✅ 数据来源、依赖许可、只参考未复制清单 |
| Tauri 最小编译 | `nut108-app` 的 `tauri` feature | ✅ VS Build Tools 2022 17.14.45（MSVC 14.44 + SDK 10.0.26100）装好后 `cargo check -p nut108-app --features tauri` 通过 |
| 官方 WebHID 抓包 | — | ⏭ 按计划在 M1b 采集 |

工具链现状（2026-11-29）：VS Build Tools 2022 17.14.45 已装（MSVC 14.44.35207 + Windows SDK 10.0.26100），
MSVC 目标下 `cargo test` 与 Tauri 编译均可用；GNU 工具链（stable / 1.92 两套）保留为交叉验证，需把 WinLibs 的 `mingw64/bin` 加进 PATH。

### 14.3 M1a 落地记录（2026-11-29）

| 交付 | 位置 | 验收点 |
|---|---|---|
| `HidTransport` 抽象（33 写 / 32 读，短帧可见） | `nut108-core::transport` | 短帧、错命令、超时、unhandled 均有测试 |
| 握手与能力探测（协议、层数、宏条数/容量、固件分支） | `nut108-runtime::session` | `0x28` 回 `[2]` 判 SignalRGB；`0xFE`/`0xFF`/超时一律降级 Stock，不让握手失败 |
| 脚本文传输 | `nut108-runtime::fake` | 脚本用尽即超时；多余读帧立刻暴露 |
| actor（单线程、串行、快照 + revision 事件） | `nut108-runtime::actor` | 写事务唯一出口 `end_transaction`，成功/读回不符/断连都离开 `Servicing` |
| 跨进程租约（设备 / ProfileStore 分开加锁） | `nut108-runtime::lease` | 第二个句柄拿锁返回 `DeviceBusy`；用 std 文件锁（Rust 1.89+），不引第三方 crate |
| 集成测试 | `crates/nut108-runtime/tests/m1a.rs` | 8 个用例覆盖 ready/写回/读回不符/断连/未握手/握手失败/revision 单调/租约竞争 |

测试总数从 42 增至 **63**；GNU 与 MSVC、stable 与 1.92 四组组合均通过。

### 14.4 M1b 与 M2 键位（2026-11-29，实机）

| 项 | 结果 | 位置 |
|---|---|---|
| 真机 probe | `342D:E554`、VIA 协议 12、SignalRgb、5 层、16 宏 / 1380 字节 | `docs/baseline/m1b-results.md` |
| 写帧格式修正 | hidapi 必须写 **33 字节**（首字节 `0x00` 作 report id）；只写 32 字节时固件命令号错位、回 `0xFF` | `crates/nut108-runtime/src/hid.rs` |
| 键位读取 | 5 层 × 147 单元，11 包/层（28 字节分块） | `nut108 keymap dump` |
| 键位写入 | 用备份 `--force` 重写第 0 层，读回 diff=0；全 5 层仍与备份一致 | `nut108 keymap apply/diff` |
| 键码解析 | 199 个基础键码 + 432 个扩展键码（magic/lighting/quantum）+ 127 个别名，来自 QMK `6ed61c6` | `core::keycode`、`tools/gen/gen_keycode_table.py` |
| 备份格式 | `nut108.keymap/1`：`{schema, device, layers: [[键码名 ×147] ×N]}` | `nut108-cli` |
| 拔插恢复 | `rgb fill` 写入中拔线报 transport error + 退出码 1；拔线态 probe 未找到设备；插回后能力/5 层键位/宏/灯效全一致 | `nut108 probe/keymap diff/rgb dump` |
| 真机租约 | 并发 `keymap dump` + `probe`：后者退出码 1、报 `device-busy`；释放后恢复 | `nut108-runtime::lease` |
| 官方页面占用 | 页面连接下 23 次 probe + keymap dump/diff 均正常；CLI 文件租约不覆盖 WebHID 句柄，页面开启时写入冲突未测、风险保留 | `docs/baseline/m1b-results.md` §8 |
| 自动重连 | 已实现：actor 空闲节拍轮询重开设备 + `Ready` 只读心跳（1 s / 2 s 默认，`ReconnectPolicy` 可调）；重连只重新握手、不重放写；打不开设备不推进 revision。6 个 fake 用例覆盖，真机长驻心跳稳定 | `crates/nut108-runtime/src/actor.rs`、`tests/m1b_reconnect.rs` |
| 自动重连真机复核 | **通过**（2026-11-29 19:17）：`nut108 watch` 拔线 → `Disconnected rev=2`（保留「上次:NUT108」）→ 插回 → `Connecting rev=3` → `Ready rev=4`；等待期间每 5 s 只报「无变化」，不推进 revision | `nut108 watch` |

官方 WebHID 对拍已完成：`fixtures/traces/webhid-m1b.jsonl` 与 `hidapi-m1b.jsonl` 的 16 个事务
（0x01/0x11/0x0C/0x0D/0x28 + 第 0 层 11 个 0x12）逐字节一致；`0x21` 在 SignalRGB 固件上返回
`[0x21,0,0,0]`（即 GET_QMK_VERSION），实证了厂商开关与 SignalRGB 命令撞号。
验收与全部实测结论见 `docs/baseline/m1b-results.md`；收尾实测在 §8、自动重连在 §8.2，宏与灯效实测分别在 §6 / §7。

每完成一个里程碑，单独提交一次（Conventional Commits + 中文描述），并在 §0 状态看板打勾；不要把多个里程碑混进一个提交。

**v0.1 完成定义**

- 官方改键、灯效、宏、配置/其他四模块在真机逐项通过。
- 3D 键盘覆盖全部真实键位，层切换、选中、键码与 HS 预览和 2D 状态一致；WebGL 失败可回退。
- 5 层键位与宏写后读回一致。
- 4 记录 RGB 读取正确，记录 0 全量写回通过，1/2/3 写入被拒绝。
- Profile 导入/导出/应用通过；失败保留现场与备份，手动恢复后可验证 diff=0。
- GUI 与 CLI 不会同时持有设备；进程租约与 `DeviceBusy` 行为已验证。
- 干净 Windows 11 可安装并双击运行。
- GPL-3.0、第三方许可与 VIA 复用声明齐全，Release 提供对应 commit 的完整源码与构建说明。
- 所有破坏性操作有备份、确认和读回；未确认协议不显示为可用。
