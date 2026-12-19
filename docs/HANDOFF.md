# 会话交接（现状更正至 2026-12-19；正文多为 2026-12-03～12-10 的逐阶段记录）

> 新会话从这一页开始。本文只记**现状与入口**；决策过程见 [plan.md](plans/plan.md)，官方事实见 [m1b-results.md](baseline/m1b-results.md)。

> **⚠️ 2026-12-19 现状更正（与下方历史正文冲突时以本块为准）**
>
> - **UI 形态**：2026-12-11 `61c2695` 删除 `ModeRail.tsx`，现行是**底栏 3 模式**
>   （`lighting / rhythm / snake`，`Ctrl/⌘+1…3`）、舞台右侧综合检查器、顶栏宏浮层、
>   设置抽屉（通用 / 自启 / 方案 / 设备 / 刷机 / 关于 / 许可）。**刷机不是独立页**，
>   `DfuPage` 在设置抽屉 `flash` 分区内嵌。权威描述见 [ui-skeleton.md §11](ui-skeleton.md)。
> - **Windows 拖拽上色坑**：`tauri.conf.json` 窗口必须保留 `"dragDropEnabled": false`。Tauri 默认会替换 WebView2 的拖放处理器，导致 HTML5 `dragover`/`drop` 不触发、底栏色块拖到键帽无反应；同时拖拽载荷双写 `application/x-nut108-paint` 与 `text/plain` 兜底（`web/src/lib/paintDrag.ts`）。底栏色块点击只提示「拖动上色」、不改变选中态；预设入口在底栏色盘旁（`PaintPresetPicker`），设置抽屉「上色预设」保留重命名/删除管理。
> - **命令数**：`bridge.rs` / `generate_handler!` 当前为 **52 个** Tauri 命令（删除 10 个 profile 命令、新增 4 个 paint_preset 命令；下方「52/58」等为历史口径）。
> - **配置方案与自动备份已删除（2026-12-19）**：移除 `nut108-runtime` 的 `profile_store.rs` / `apply.rs`、daemon 的 `service/profile.rs` / `service/apply.rs`、CLI 的 `profile` 子命令、应用前自动备份与界面「方案」分区；改由**逐键上色预设**替代：`nut108-runtime/src/paint_preset.rs`（`%LOCALAPPDATA%\nut108\paint-presets`，便携模式程序目录，上限 20 份），RPC `paint_preset_list/save/rename/delete`，设置抽屉「上色预设」分区（`web/src/features/paint/PaintPresets.tsx`）。预设**只保存上色层锁定的格子与颜色，不读设备 RGB**；损坏文件 `.broken.<ts>.json` 会被 `list()` 跳过，不再反复隔离改名。DFU 整片备份 / 一键还原不受影响。
> - **`beforeBuildCommand`**：当前 `tauri.conf.json` 为 `cargo build --release -p nut108-daemon`，
>   并非置空；前端仍需先 `pnpm --dir web build`（该命令不构建前端）。下方「已置空 / 写 pnpm」两条已失效。
> - **测试数**：`tools/ui/ui-smoke.mjs` 的「方案」段已改为「上色预设」段；vitest 数量以 `pnpm test` 输出为准（当前 97）。
> - **`release-linux`**：除 tag 外也接受 `workflow_dispatch`（只出包、不发布）。
> - **字体字形**：`web/src/fonts/static-glyphs.json` 当前 `totalChars = 783`、`hanziCount = 664`；
>   下方 693 / 750 / 634 均为旧快照。

> **⚠️ 架构已改（2026-12-06）：单进程 → 双进程。**
> 本文档正文仍按**单进程**描述（`nut108-app` 持有设备会话、托盘、律动线程）。
> 现状以 `crates/nut108-ipc` / `crates/nut108-daemon` 与 [business-logic.md](business-logic.md) 为准。
> 当年逐阶段（P0 / P1a / P1b / P2）的落地记录已随计划清理，原文见 [plans/README.md](plans/README.md)。
>
> 具体变化：
>
> - `crates/nut108-app/src/` 只剩 `lib.rs` / `main.rs` / `bridge.rs` / `daemon.rs` /
>   `forward.rs`。**`state.rs`、`commands.rs`、`dfu.rs`、`settings.rs`、`autostart.rs`
>   已删除**（内容分别落到 `nut108-daemon` 与 `nut108-core` / `nut108-runtime`）。
> - 界面进程不再依赖 `nut108-runtime`（hidapi / actor / 租约）、`nut108-audio`
>   （WASAPI）、`nut108-dfu`（nusb）；「不含设备逻辑」是编译期保证。
> - 托盘与单实例归 `nut108d`；关窗即退出界面进程。
> - 命令层是 `bridge.rs` 的 58 个命令，全部转发到守护进程（2026-12-06 起没有「未实现」桩）。
> - 文中提到的 `commands.rs` 门禁、`AppState`、`prevent_close`、`tauri-plugin-single-instance`
>   等均已失效，照抄会失败。

## 0.6 主机侧贪吃蛇灯效（2026-12-10 完成，USB 真机直连验证）

**2D 键位蛇 + AI 自动玩，主机侧全量 130 灯推流；core / daemon / CLI / GUI 全链路已接。**

| 层 | 落点 |
|---|---|
| core | `nut108-core/src/snake.rs`：按 `KeyLayout` 物理坐标构图（**不要用 matrix row/col**，方向键区会瞬移）；宽键（空格/Shift/Enter）与孤立键不参与，当前 101 个可玩节点；BFS 追食物 + 追尾安全校验，连续 40 步吃不到或贴脸两步不敢吃就换食物，避免绕圈；死亡只闪蛇身一帧，不再铺满键盘 |
| daemon | `service/snake.rs`：全量 130 灯、绝对节拍（默认 4 fps，上限 10）；`start_snake` / `stop_snake` / `snake_status`；`snake-status-changed` 1 Hz 事件；启动时清 `0x2F` 上色层，停止后由 GUI 用本地草稿恢复 |
| CLI | `nut108 snake [--fps] [--hue] [--sat] [--seconds] [--seed]`；启动前清上色层并提示「CLI 不保存、不恢复」 |
| web | 新增「贪吃蛇」一级上下文（`Ctrl/⌘+5`）；速度 3–10 fps、色相/饱和度、实时 fps/蛇长；`paintSuppressed` 抑制上色层推送与预览叠加，停止后自动重推 |
| 验证 | 真机 20 s = 80 帧 / 1200 包（4 fps）；10 fps = 150 包/帧；`--fps 11` 在碰设备前被拒；CLI 5 s 实跑确认 `0x2F` 清空；浏览器 mock 启动冒烟通过。GUI 真机窗口未做逐项点击复验 |

## 0.7 Windows 后台物理按键（2026-12-12 真机验证通过）

**按下 NUT108 的键 → 那颗键变苹果 → 蛇掉头去吃，整条链在 Windows 上通了。** 验的过程中修掉两个真问题：

| 问题 | 现象 | 处理 |
|---|---|---|
| `GetRawInputData` 第二次调用的 `pcbSize` 传了 0 | `WM_INPUT` 收得到、`handle_wm_input` 里静默返回，一个键都放不了苹果；日志 `raw 取数据失败 got=4294967295`，系统错误 `ERROR_INVALID_HANDLE`(6) | `pcbSize` 是入参+出参，第二次必须填缓冲区字节数（`read = size`）。长度查询成功、取数据失败，就是这个特征 |
| Win32 FFI 写在 daemon 里 | `cargo build -p nut108-daemon` 在 Windows 上 23 个 `usage of an unsafe block` 直接失败，撞 workspace 的 `unsafe_code = "forbid"` | 抽成 `crates/nut108-wininput`（唯一不继承 workspace lint 的 crate），全部 Win32 收在这里；daemon 只传「usage→灯」表和两个回调，仍禁 unsafe |

- 实测证据（4 fps 全量推流）：`vk=0x31(1) → usage 0x1E → led 21`、`vk=0x4C(L) → usage 0x0F → led 70` 均 `放苹果=true`；`Enter` 被正确拒绝（宽键不进网格）；蛇长 3→8。
- 设备过滤口径验证过：`GetRawInputDeviceList` 里 NUT108 是 `HID#VID_342D&PID_E554&MI_00` 与 `&MI_02&Col04` 两个键盘集合，路径含 `VID_342D`/`PID_E554`，`RIDEV_INPUTSINK` 在 message-only 窗口上后台可收（同机另有罗技键盘不会误触）。
- 门禁：`nut108-core` 97 + 6、`nut108-daemon` 60、`nut108-wininput` 2，clippy 无新增告警。
- 未做：GUI 里点「贪吃蛇」页启动的逐项复验（守护进程是经 RPC 驱动的）；已安装的 0.4.0（12-09）不含贪吃蛇，要用得重新出包。

## 0. 固件侧音乐律动已就绪（2026-12-01）

**固件已实现并实机刷入；驱动侧 M6 代码已完成，30 分钟门禁未验。**

| 项 | 固件侧（nut108-signalrgb） | 本仓库（nut108-driver） |
|---|---|---|
| 版本 | 69.0.2-rc1（main HEAD `710da0d5`，`0x21` 回 `[0x21,69,0,2]`） | 握手已读 69.0.2，能力三项 true；`firmware_version` 进 DeviceInfo |
| 协议 | `0x21`–`0x2B`，新增 `0x2A` 整帧提交 / `0x2B` 21 段电平 | `0x2A`/`0x2B` 已定义；compact 帧序 3×`0x24` → `0x2B` → `0x2A` 有字节断言 |
| 律动 | compact 3 包推颜色 + `0x2B` 电平 + `0x2A` 提交；键区从下往上亮；侧灯条横向柱 | CLI `nut108 rhythm` 已通；GUI 律动功能属 M7（M7 阶段为独立律动页，现已并入单页工作台底栏） |
| 验证 | 真机 3 秒端到端跑通后 `off` 交还；刷前备份键位与刷后 0 差异 | release 实机 60 s = 29.6 fps / 148 包/s / 0 队列丢帧；30 min 未验 |

- 固件文档权威源：[protocol.md](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/docs/protocol.md)、[audio.md](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/docs/audio.md)、[handoff.md](https://github.com/lie-jiu/nut108-signalrgb/blob/710da0d5efb251740d2389f0e546ade2d1a5be0d/docs/handoff.md)；哈希锚点见 `baseline/sources.md`。
- **M6 代码（2026-12-01）**：`nut108-audio` 已实现 `wasapi::WasapiLoopback`、`Processor`、2048 FFT 与第六版 21 段；`core::protocol` 已补 `0x2A`/`0x2B`；runtime actor 增加 `StartStream/StreamFrame/StopStream`；CLI 增加 `nut108 rhythm`。离线 fixture 在 `fixtures/audio/`，生成脚本 `tools/gen/gen_audio_fixture.py` 用 numpy 独立实现参考值；**不要用运行时输出回填 fixture**。
- 固件现场未决：电流声已定位为灯珠电流 di/dt 型（静态全亮 30 s 无声、`--peak 0.03` 无声），固件「锚点错峰刷出」是下轮候选；`v69.0.2` 正式 tag 未打（当前 rc1）。

## 0.1 方向键装饰灯控制（2026-12-01 追加，已刷机验证）

方向键区那两组装饰灯（「⊐」形导光条 + 右上角方灯）不在 `rgb_matrix` 里，由 D2 所接的外部灯控芯片驱动。固件 **69.0.3** 新增 `0x2C` 把 `Fn+[` / `Fn+]` 的硬件动作搬到主机侧；驱动已全链路接好，**只差刷机后真机点两下**。

| 层 | 落点 |
|---|---|
| 固件（nut108-signalrgb） | `signalrgb.h` 版本 69.0.3、`SET_ARROW_LIGHT = 0x2C`；`signalrgb.c` 的 `arrow_light_pulse()` 复用键盘 `HS_SIDE_LIGHT_DEFAULT_TIMER`(50 ms) / `HS_SIDE_LIGHT_VAI_TIMER`(100 ms)，同步等到点再拉低 D2 |
| core | `SrgbCommand::SetArrowLight`、`ArrowLightStatus`、`encode_arrow_light`；`types::ArrowLightAction{Mode,Brightness}`、`DeviceCapabilities.supports_arrow_light`（≥69.0.3） |
| runtime | `Session::pulse_arrow_light`（校验 `response[2]` 状态字节）、`Request::PulseArrowLight` / `Request::Capabilities` |
| app | Tauri `pulse_arrow_light(action)`、`device_capabilities()`（读 actor 缓存，不重新握手） |
| CLI | `nut108 light arrow mode\|brightness`；`probe` 多打一行 `装饰灯 0x2C true/false` |
| web | 灯效页「方向键装饰」分区两个按钮；`store.capabilities` 在 `refreshDeviceData` 里取，老固件置灰并提示刷 69.0.3+ |

**限制（硬件决定，不是没写）**：只能「切下一档」和「加亮度」，没有「选第 N 档」也没有「亮度 −」（外部芯片无读回协议）；这两组灯不在 130 颗逻辑灯里，`0x24` 推流和逐键上色都改不到；脉冲期间主循环阻塞 50–100 ms，**不要**放进律动路径。

**真机验证（2026-12-01 晚，固件 tag `v69.0.3-rc1` / commit `060fd11`）**：`nut108 probe` 回 `固件版本 69.0.3` + `装饰灯 0x2C true`；`nut108 light arrow mode` ×2 + `brightness` ×1 都成功、之后 `probe` 仍在线；刷前备份的 5 层键位刷后 `keymap diff` **0 差异**（`dist/keymap_backup_2026-12-01_pre6903.json`）。进 DFU 用 `keyboot` + 按 Esc，刷完 `-t -R -D` 没自动回 app，单独补一次 `wb32-dfu-updater_cli.exe -R` 后恢复；Esc 已是 `0x29`，无需再 restore。

**仍未验**：装饰灯肉眼是否真的换了预设/加亮、按 `Fn+[` 后 D2 是否不卡高——外部芯片没有读回通道，这两项只能人眼看。

## 0.2 M7 律动能力（2026-12-02 代码完成，已并入单页工作台）

**代码完成、离线门禁与 UI 冒烟 59/59 通过；真机状态矩阵与登录自启未验。** M7 阶段落地记录见 [`baseline/m7-rhythm-page.md`](baseline/m7-rhythm-page.md)——其中「独立律动页 / `ui-smoke` 29/29」是**历史口径**；当前 UI 结构以 [`ui-skeleton.md`](ui-skeleton.md) §11 为准（§10 是 12-05～10 的历史形态）。

| 层 | 落点 |
|---|---|
| audio | `AudioConfig::validate()` 成为 CLI/GUI 共用的参数范围（fps 1–30 / gain 0–3 / desat 0–1 / tilt −30..30 / floor 0–1 / peak 0–2）；`WasapiLoopback::list_render_devices()` 枚举输出端点并标记默认设备 |
| app | `settings.rs`：`settings.json` 原子持久化（普通模式数据目录 / `--portable` 程序目录），默认参数与固件第六版一致；`autostart.rs`：HKCU `Run` 项 `NUT108 Driver`，值带 `--autostart`，便携模式额外带 `--portable`（否则重启后读不到程序目录里的设置），关闭即删 |
| app 命令 | `get_app_settings` / `update_app_settings`（先写注册表再落盘）/ `reset_app_settings`（删 Run 项 + 写回默认 `settings.json`）、`rhythm_devices`、`pause_rhythm` / `resume_rhythm`；`start_rhythm` 改为读设置、校验 fps ≤ 模式上限、设备名可选；`RhythmStatus` 增 `paused` / `target_fps` / `levels[21]` / 累计帧包数 |
| runtime 语义 | 暂停只停 HID 发送，采集线程继续排空 WASAPI（不分析），键盘保留最后一帧，包/s 归 0；恢复重置统计窗口；停止发 `0x26` 交还固件；断连走 `stop_rhythm()`，不自动续播；显式选设备后不随系统默认输出切换 |
| web | M7 阶段新增独立「律动」页（`web/src/pages/RhythmPage.tsx`）；**2026-12-02 单页工作台重构后**律动降为底部灯效栏的一个模式（`components/LightingBar.tsx` + `Spectrum.tsx`），`pages/*` 已于 2026-12-03 删除。能力保留：21 段电平柱、参数滑条、设备选择、启停/暂停/继续、开机自启与启动模式；「保存并重启」在律动运行时做 `update_app_settings` → `stop_rhythm` → `start_rhythm`，让新参数立即生效（参数只在启动时读取）；「恢复默认」带确认框，调 `reset_app_settings` 并按默认参数重启；画布上不再放热区，方向键装饰灯只从底栏弹层操作；mock 支持新命令与模拟电平 |

**启动恢复**：`get_bootstrap` 带 `settings`；若 `autostart=true && startup_mode=rhythm`，前端在设备就绪后只调用一次 `start_rhythm`，失败只提示一次；设备未就绪时停在暂停态、不空转。配置写在 `settings.json`，不写 EEPROM。

**门禁（当前）**：`cargo test --workspace` 全绿（按 `#[test]` 计：app 11 / audio 11 + 2 集成 / core 74 / runtime 57 + 集成 / dfu 30）；`cargo clippy --workspace --all-targets -- -D warnings` 通过；`cargo check -p nut108-app --features tauri` 通过；前端 typecheck / oxlint(0) / vitest(35) / build 通过；改 `commands.rs` 须另跑 `cargo test -p nut108-app --features tauri`（默认 workspace 门禁不编译该模块）；`tools/ui/ui-smoke.mjs` **59/59**（单页工作台：启动只读一次、单一主视图、连接徽章、键位草稿/确认/零写/读回、灯效互斥与动态折叠、读色 130 颗、宏抽屉覆盖、设置五分区与自启保存、装饰灯预览色板、律动启停/暂停包/s 归零、实时预览徽章与回读开关、断开后主视图不空白）。旧 **29/29** 为 M7 独立律动页阶段的历史口径，不代表当前脚本。

**仍未验**（M7 遗留，单页重构后未补验）：① 五种状态（最小化 / 暂停 / 停止 / 关窗隐藏 / 托盘退出）的 CPU、内存、包/s 曲线；② 登录/重启后自启并自动进律动、关闭开关后不再自启；③ 真机音频设备拔出/切换与老固件回退；④ 30 分钟 compact 门禁（M6 遗留）。

## 0.3 M8 DFU 刷机（2026-12-02 代码完成，真机验收通过）

**关键更正：WB32 bootloader 不是标准 DFU/DfuSe，`dfu-core` 驱动不了它。** 设备是 vendor class（`FF/FF`），只有 bulk `0x01`/`0x81`，命令为 Westberry 私有帧。M8 用 `nusb` 0.2.9 做 USB 传输，命令层按官方 Apache-2.0 工具 `wb32-dfu-updater` 移植。细节与证据见 [`baseline/m8-dfu.md`](baseline/m8-dfu.md)。

| 层 | 落点 |
|---|---|
| 新 crate | `crates/nut108-dfu`：`protocol`（帧编解码/状态码）、`transport`（`Transport` trait + `NusbTransport` + 测试假 bootloader）、`device`（`Wb32Dfu`）、`image`（SHA-256）、`backup`（bin + json 元数据）、`flash`（页擦写 + 读回 + 复位） |
| CLI | `nut108 dfu status\|info\|backup\|flash\|restore\|reset\|keyboot\|restore-esc`；`flash`/`restore` 必须 `--yes`；`keyboot` 把 Esc 原值存 `%LOCALAPPDATA%\nut108\dfu-esc.json` |
| 错误 | `nut108_core::Error::Dfu(String)`（code `dfu`） |
| 有意不做 | 读保护自动解锁（写 INFO4/5/6 = 整片擦除）；`.dfu`/`.hex`；GUI 入口；自动下载固件 |

**门禁**：`cargo test -p nut108-dfu` **30 passed**（假设备端到端：帧布局、ZLP、读保护、未知芯片、越界、末页尾部保留、写失败中止、备份篡改）；workspace 全测 + `clippy -D warnings` + `fmt --check` 通过。

**真机（2026-12-02 18:30–18:45，USB 有线，69.0.3）**：备份 256 KiB（`bc65304c…6846`，0.5 s）→ 官方 `wb32-dfu-updater_cli -U` 读回 **SHA-256 完全一致** → 刷 69.0.3（68520 B / 268 页逐页读回 / 5.3 s）→ 20 s 内回 app、`probe` 69.0.3 → 整片恢复（1024 页 / 13.7 s）→ `keymap diff` 5 层 **0 差异** → `restore-esc` 写回 0x29。bootloader 实测 **0.4**、芯片 `0x3A50E980`、SRAM 36 KiB。

**未验**：读保护（`0x1A`）现场未复现；失败中断（写保护/拔线）只有假设备覆盖；原厂 stock 固件回滚未单独跑（本次用刷前整片备份回滚，等价）。

**已知坑**：GUI 与 CLI 同时开会串 HID 响应（报「响应命令号 0x01 与请求 0x1x 不符」）；租约只在同一数据目录生效，做 DFU 前先退 GUI。

## 0.4 M8 固件扩展：读色 / 连接方式 / 电量（2026-12-02 驱动侧已接入）

读色 / 连接方式 / 电量三项**全部可做且已落地**，结论与线格式见 [`baseline/m8-firmware-ext.md`](baseline/m8-firmware-ext.md)。固件 69.1.0-rc1 已刷机，USB 与 2.4G 双链路验证通过；驱动侧本轮按 §6 预案接完 core / runtime / CLI / GUI。

| 层 | 落点 |
|---|---|
| core | `SrgbCommand::GetLedColors(0x2D)` / `GetDeviceStatus(0x2E)`；`encode_led_colors_query` / `decode_led_colors` / `decode_device_status`；`ConnectionKind` / `Transport` / `ModuleState` / `DeviceStatus`（含 `battery_display()` 口径）；能力位 `supports_led_readback` / `supports_device_status`（≥69.1.0） |
| runtime | `Session::device_status` / `read_led_colors` / `read_all_led_colors`（15 包分页）；actor `Request::DeviceStatus` / `ReadLedColors` / `ReadAllLedColors`；读色在律动推流中被拒绝（15 包会拉出明显空档），状态查询允许（只落两帧之间）；**握手前 `drain_pending()`** 清 2.4G dongle 残留响应 |
| CLI | `nut108 status [--json]`（连接/电量/充电/接管）；`nut108 colors [--start --count] [--json]`（130 颗，只读）；`probe` 增 `读色 0x2D` / `状态 0x2E` 两行 |
| app | Tauri `device_status` / `read_led_colors` |
| web | 顶栏连接徽章（`USB 有线` / `2.4G · 78%` / 蓝牙不支持，2 s 轮询）；底栏顶部「灯色」弹层里的「读取灯色」→ 130 格只读色条；律动运行时按钮禁用 |

| 项 | 结论 | 依据 |
|---|---|---|
| 读色 | `0x2D GET_LED_COLORS`，读 `rgb_matrix_ws2812_array`，**零新增 RAM** | 该数组是 QMK 全局符号，`nut108.c` 已 extern 并用于镜像 |
| 电量 | `0x2E` 里的 `battery` 字节，走 `md_getp_bat()`（0–100） | `module.h` 导出；模块经 `MD_REV_CMD_BATVOL(0x5C)` 回报。**推翻 design.md 旧结论「可能做不了」** |
| 连接方式 | 同 `0x2E`，返回 `devs`/`transport`/`md_state` | `wireless_get_current_devs()`、`get_transport()`、`md_getp_state()` |

**真机（69.1.0，USB 有线）**：`nut108 status` 回 `USB 有线 / 充电中 / 接管 否`，电量为「—」（USB 下无线模块不在线，固件值是初值 100）；`nut108 colors` 15 包读满 130 颗，连接后 64 ms（`HidApi::new()` 枚举本身在部分环境要数秒，属既有问题）；读色数值与原厂渐变一致。

**最关键的一条坑**：`patch_nut108.py` 第 5 步把 `housekeeping_task_user()` 整段短路，而电量轮询（`INQVOL`）、充电脚（`HS_BAT_CABLE_PIN`/`BAT_FULL_PIN`）都在里面 —— 接管期间全部冻结。新命令必须自己补查询，不能直接读缓存（固件侧已按此实现）。

**产品口径**：USB 有线不显示电量（实测 `md_state = DISCONNECTED`、`bat` 恒 100）；蓝牙模式无 raw HID 通道，驱动永远连不上，UI 只能提示切 USB/2.4G；读色只读预览，不写设备、不进 Profile、不触发 EEPROM。

**仍未验**：2.4G 下接管期间电量随时间变化；读色与 30 fps 推流并发（本轮按协议直接禁止并发）；蓝牙配对后主机是否真的枚举不到 raw HID。

## 0.5 实时灯效预览（P1/P2 已实现，USB 真机初步验收）

**3D 的键帽底色仍来自记录 0 的 HS 示意，但现在多了一层由实时帧驱动的键下光晕与前灯条**——律动颜色不再只停在后端。实现细节与当年方案见 [plans/README.md](plans/README.md) 的 `plan-live-led-preview.md` 条目：

| 层 | 落点 |
|---|---|
| core | 新增 `preview.rs`；fixture 新增 `key_rank` / `anchor_key_count`（**直接从固件 `signalrgb.c` 解析**，row/col 推导会差 10 颗、y/x 推导差 2 颗）；单测逐字节对拍固件常量与 level 0/1/127/128/255 边界 |
| app | `led-frame` 事件（source=stream/readback，seq，390 B 扁平 RGB，clear 信号）；律动线程 33 ms 节流镜像自己推的帧；暂停保留末帧、停止/断连发 clear 帧、窗口最小化不发；compact 按固件 rank 展开、full 直接用 130 色 |
| app | `start_led_preview` / `stop_led_preview` / `led_preview_status`；`nut108-led-preview` 线程按 `0x2E.transport` 选 USB 33 ms / 2.4G 1000 ms，读走 `read_all_led_colors_pipelined`（8 包在途），律动启动/断连自动停、非 Ready 让路；默认关闭 |
| web | 模块级 `liveFrame` store（TTL 500 ms，不进 React）；3D `KeyGlow`（109 片 instanced、additive、逐帧 lerp）+ 前灯条 10 fps 重画 canvas；2D 10 fps 回退；灯色弹层开关与「律动镜像 / 固件回读」徽章。**真机修正**：光片 z 从 -2 改到 6（原位置被键帽遮住），暗色用 gamma 0.45 × 可调预览增益（默认 2.5×，1–4×，「灯色」弹层可改，仅显示不写设备）|
| test | mock 按固件表发两种源；`ui-smoke` **59/59**（新增徽章、2D 实时色、停止消失、回读开关、装饰灯色板） |

- **装饰灯**无读回通道：3D 里固定示意色，但可从「装饰灯」弹层手动切换（青/红/绿/蓝/紫/白/关，本地偏好、不写设备）；前灯条 21 锚点两条路都覆盖。Esc 的孤儿灯（物理 10）没有独立字段，但固件补丁把它镜像到物理 11（逻辑灯 0，`~` 键），预览按 0 号灯渲染即与真机同源；**不要退回「借最亮键」**，那会在灯效变化时让 Esc 逐帧跳色（2026-12-05 用户报的「锁定后 Esc 一直闪绿」）。P3（字透 / 灯板贴图 / Bloom）未做。
- **门禁（2026-12-02 晚）**：`cargo fmt --check`、clippy `--all-targets -D warnings`、`cargo test --workspace`、`cargo check -p nut108-app --features tauri` 全绿；前端 typecheck / oxlint(0) / vitest 22 / build 通过；冒烟 59/59（mock + headless）。
- **USB 真机已验（2026-12-02 22:00–22:45）**：回读 5–7 fps、键下光晕与前灯条跟随 `0x2D` 颜色；装饰灯色板切换（青→红）；Esc 补光；暗色预览增益默认 2.5× 下前灯条明显可见。定位并修复两处渲染问题：光片 z=-2 被键帽遮挡（改 6）、设备锚点仅 10–20/255（gamma + 可调增益）。
- **前灯条方向与颗粒度修正（2026-12-02 深夜，用户真机复现「一呼百应」）**：现象是按最左键时真机前灯左→右，3D 却右→左。两处根因都在 `Case`：① 四段的 `z` 从 `-totalBar/2` 递增分配，而 `group` 绕 Y 转 -90° 后 internal **z 增大 = 屏幕左移**，锚点 0（物理最左）被放到了最右；改为 `z` 从 `+totalBar/2` 递减。② 灯条纹理原来按 canvas 横轴（256×8）画渐变，但 box 的 ±y 面 **u 沿 6 mm 高、v 沿灯条宽度**，颜色全挤在 6 mm 里，正面看每段只是个纯色块（「只分了 4 段」的观感来源）；改成 8×256 竖条、按 21 锚点等宽分格（段内 5/5/5/6 格，格间 1–2 px 羽化），与固件「21 锚点 + 99 镜像从灯 = 120 颗灯珠均光成 4 段」的实际排布一致。已用 mock 探针帧（anchor 0 纯白、其余全黑）确认白点落在灯条最左端；typecheck / oxlint(0) / vitest 22 全绿。
- **上述修正的 USB 真机复验（2026-12-02 23:29，69.1.0，effect 43「一呼百应」，回读 31 fps）**：GUI 用 debug + `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223`，页面内 30 ms 采样 `currentLiveFrame()` 的 21 锚点亮度（2160 帧，444 帧点亮）。按最左键后**最先亮的是 anchor 0/1（`0x2D` 索引 109/110），随后最左亮锚点索引 0 → 4 → 8 → 11 → 16 → 18 向右推进**，屏幕前灯条同步从最左端起点亮 —— 回读索引顺序 = VIA 坐标从左到右，渲染方向与颗粒度均与真机一致。**结论：`0x2D` 的 109–129 就是物理左→右，不要在前端翻转锚点顺序。**
- **回读帧率优化（2026-12-02 深夜，USB 真机 69.1.0）**：旧实现 `sleep(120 ms)` + 整帧 64–73 ms → 实测 5–7 fps。改成绝对节拍（33 ms 周期，读帧耗时算在周期内，失败翻倍退让到 500 ms）+ `Session::read_all_led_colors_pipelined(8)`（先发 8 个 `0x2D` 查询再按序收，逐包校验回显 `start`/`count`，错位整帧作废并清在途响应）。**20 s 实测 607 帧 = 30.3 fps、0 失败，单帧中位 25.6 ms / 最慢 31.9 ms**（原来整帧 73 ms，单帧上限 13.7 fps）。**GUI 端到端已复验**：release（`custom-protocol`）连真机，CDP 读徽章连续 9 s 为 30/31 fps。复测：`cargo run --release -p nut108-cli --example readback_bench`。CLI `colors` 仍走一包一发一收；2.4G 仍窗口 1 + 1 Hz。
- **真机仍未验**：律动与键盘是否同一拍、暂停/停止/切歌/断连/最小化无残影、CPU 与 3D 帧率、30 fps 回读连跑数小时对固件主循环的影响、2.4G 回读 1 Hz 下的写事务并发。固件私有「拾音灯」（`MUS_CUT`）主机无模式读写通道；采样 8 次 `0x2D` 锚点恒为 `[10,0,10]`、键区全黑，无法靠回读镜像，只能另做主机侧示意。真机 GUI 用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` + `tools/ui/cdp.mjs`，release 构建须带 `--features tauri,custom-protocol`（否则会去连 dev server）。

## 0.6 UI / 显示 / 文案修整（2026-12-03，无协议改动）

一轮面向「看得清、读得懂、不误导」的整理，逐项落点见 [`ui-skeleton.md`](ui-skeleton.md) §9.4。

| 类别 | 改动 |
|---|---|
| 显示错误 | 方案时间把 UTC 直接截断显示（比北京时间慢 8 小时）→ `toLocaleString("zh-CN")`；层号 0 基/1 基混用 → 统一 0 基；宏抽屉硬编码「编辑 16 条宏」→ `macros.count`；「方向键上方灯点可切换灯效」是已移除热区的过时提示；设备效果徽章只显示裸数字 → 映射中文效果名；顶栏「未连接」重复 |
| 可读性 | `--faint` 对比度 3.3:1 → 4.6:1；灯效栏小字 +1px；频谱段号 6.5 → 9px；低高度屏不再隐藏律动 fps/包/s |
| 布局 | 单色常亮只剩 3 块却按 4 列排 → 三列均分（1180/700 断点回落）；律动栏 248 → 288px，并把 desat 移入「频谱塑形」；频谱柱加轨道 |
| 颜色控件 | 色相/饱和度/亮度滑条改渐变。**Mantine 9 的坑**：轨道底色在 `.mantine-Slider-track::before` 上，`styles.track` 会被盖掉，只能写 CSS 覆盖 `::before` 并把 `bar` 设透明 |
| 输入控件 | 边框 0.14 → 0.22、背景改深、focus 用 accent + 柔光；下拉面板与开关轨道同步提亮 |
| 文案 | 去开发口吻（「不会残留旧控件」「索引与推流一致」等）；「去白 desat」→「去饱和 desat」；「恢复默认应用设置」→「重置律动与自启」；「键」→「键位」、「矩阵」→「矩阵槽位」 |
| 清理 | 删除 `pages/*`（5 个文件）、`components/Shell.tsx`、`components/PaneShell.tsx`——完整死代码闭环，删后 `tsc` 直接通过，净 -2300 行；新增 `components/WriteWarning.tsx` 把每个确认框重复的整段官方页面提示收成一行可展开 |

**门禁（当时口径；当前 vitest 35）**：`tsc --noEmit`、oxlint(0)、vitest 22、`vite build` 通过；`tools/ui/ui-smoke.mjs` **59/59**。
**未验**：本轮视觉改动没有真机复核（用户明确这一轮不做验收）。
**别踩**：冒烟断言弹窗文本用 `textContent`，`<details>` 收起时内容仍在 DOM；改成 `innerText` 会挂。

## 0.7 DFU 一键更新 / 一键还原（2026-12-06，无协议改动）

把刷机从「选文件 + 填哈希 + 勾解锁」改成两个明确动作，固件随包内置。取代 §0.3 里
「GUI 无入口 / 不自动下载固件」的口径。

| 层 | 改动 |
|---|---|
| 资产 | 新增 `firmware/`：`update.bin`（正式版 69.2.1，69 692 B）、`stock.bin`（原厂，70 796 B）、`manifest.json`；`tools/firmware/sync-firmware.mjs` 只同步**正式版**（本地 dist 优先，缺了从 GitHub `/releases/latest` 下载并复核 `SHA256SUMS.txt`），`--check` 已进 CI |
| dfu crate | `catalog.rs`：编译期 `include_bytes!` 两份固件与清单；`catalog()` / `resolve(id)`；`NUT108_FIRMWARE_DIR` 可整份改用外部目录，**哈希不符直接报错，不静默回退** |
| daemon | `firmware_catalog`（纯本地，不开设备）、`dfu_install { target: update\|stock, confirmed }`（目录解析 → 哈希复核 → 同一套页擦写）；未确认的拒绝发生在打开 USB 之前 |
| app / CLI | 桥接转发两条命令；CLI 增 `dfu catalog` / `dfu install <update\|stock> --yes`（无 `--yes` 时纯本地拒绝） |
| web | `DfuPanel` 重做：两张主操作卡（一键更新 / 一键还原官方固件）+ DFU 状态 2.5 s 轮询 + 按钮旁写明禁用原因；「如何进入 DFU / 首次装驱动」与「高级选项」两个折叠区；自定义刷写 = 解锁开关 + 原样输入「刷写」，备份恢复 = 原样输入「恢复」 |
| 版本检测 | `lib/firmwareVersion.ts`（semver + `rcN` 数值比较）+ `api/github.ts`（`/releases` 取 tag，30 min sessionStorage 缓存，CSP 只放开 `api.github.com`）；设备 `69.x` 旧于「内置/远端取高」时面板出「可更新到 X」并弹一次 Toast；**原厂固件不检测**；内置与远端都只认正式版（rc 不算目标，设备停在 rc 会提示刷正式版） |

**门禁**：`cargo test --workspace`、`clippy --all-features -D warnings`、`fmt --check`、
`node tools/firmware/sync-firmware.mjs --check`、`tsc`、oxlint、vitest 62、`vite build`、
`tools/ui/ui-smoke.mjs` **65/65**（新增 11 条 DFU 断言：一键更新可用性、危险确认、结果行、
高级折叠、确认词放行）。

**未验**：内置固件的真机刷写（本轮只跑 mock 与目录/CLI 校验）。刷第一台真机时按
[`firmware-update.md`](firmware-update.md) §刷完自检 核对 layer 1 row 2 col 8。
**体积**：两份固件 136 KB 嵌进 `nut108d.exe`，release 门禁（≤18 MB）不受影响。

## 0.8 进 DFU 的按键组合（2026-12-08 真机实测，无代码改动）

用户报「按住 Esc 插电，界面仍显示应用模式」。查下来不是界面判错：`lsusb` 只有 `342d:e554`，
键盘确实没进 bootloader。**连着 USB 直接按 `Fn` + 右 `Shift` + `Esc`** 后灯灭，`lsusb` 立刻出现
`342d:dfa0 Westberry Tech. WB Device in DFU Mode`。

- **结论：这是热键入口，不用拔电、不用断电、不用重插**；且这台机器（至少该批次）**单按 Esc 无效**，
  必须带 `Fn` + 右 `Shift`。固件仓库 `docs/flashing.md` 的「按住 Esc 插线」在本机不成立，
  它括号里的 `Fn` + `右 Shift` + `Esc` 才是对的——本项目早先两处文案抄漏了括号，
  才造成「提示与实际不符」。
- 已改文案：`DfuPanel.tsx` 折叠区步骤②（原「按住 Esc 不放，插上 USB」就地改掉，没有另起一段）、
  两条按钮禁用原因、`docs/firmware-update.md` §前置条件 2、`docs/baseline/m8-dfu.md` §7。
- **仍未验**：`0x0B BootloaderJump`（`plan.md:326` 标「未确认可用」）。若它能用，GUI 就能
  一键进 DFU，用户不必记组合键；已验证的软件路径是 CLI `dfu keyboot`（写 `QK_BOOT`），
  **GUI 目前没有对应入口**，这是缺口。
- 守则不变：bootloader 不点灯、键盘不出字。退出用 `wb32-dfu-updater_cli -R`，或断电重开
  （`nut108 dfu reset` 走 USB 批量端点，Windows 端仍需先给 `342D:DFA0` 绑 WinUSB）。

## 0.9 刷机（DFU）独立成页（2026-12-08；历史形态，2026-12-11 后迁入设置抽屉）

> 本节中的 `mode: "dfu"`、独立页与模式数 7→8 均为历史口径；现行入口是
> 「设置抽屉 → 刷机」分区内嵌 `DfuPage`，见 [ui-skeleton.md §11](ui-skeleton.md)。

「设备」上下文最下面那行 `DfuPanel` 拆成一级上下文 **刷机**（`mode: "dfu"`）：进入后
`AppShell` 用 `DfuPage` 顶掉 `Stage` + `Dock`，整屏放操作面板 + 「准备清单」。

| 层 | 改动 |
|---|---|
| store | `WorkspaceMode` 增 `dfu`（共 8 项，`?ctx=dfu` 可直达） |
| layout | `ModeRail` 增「刷机」项（`DownloadIcon`）；`AppShell` 在 `mode === "dfu"` 时渲染 `DfuPage` 代替 `Stage` + `Dock` |
| device | 新增 `DfuPage.tsx`（左 `DfuPanel` / 右四段引导）；`DockDevice` 去掉 `DfuPanel`；`DfuPanel` 去掉自己的标题和「如何进入 DFU」折叠区，只留一行 `dfu-enter-hint` |
| 文案（这次的重点） | 引导写明：① 进 DFU 是 `Fn + 右 Shift + Esc` 热键，**不用拔线/断电**；② **Windows 不会自动认 `342D:DFA0`**——没有 HID 接口、没有标准 DFU 描述符，设备管理器里的「未知设备」/代码 10、28 属正常，需 Zadig 绑 WinUSB 且别绑错成 `E554`；③ 退出与断电恢复；④ 别同时开 WebHID / VIA / CLI；⑤ 刷完自检 |
| 门禁 | `ui-smoke` 模式数 7→8，DFU 断言移到 `ctx=dfu` 并新增 6 条（独立页、顶掉舞台、引导文案）；`font-coverage` 的 `MODES` 加 `dfu`；`static-glyphs.txt` 重抽到 634 汉字 / 750 字符，**woff2 需重跑 `pnpm font:build`**，否则新增字形回退雅黑 |

验证：`tsc -b --noEmit` ✅、`oxlint src` 0 warning、`vitest run` **82/82**、`ui-smoke.mjs` **73/73**
（含本轮新增 6 条刷机页断言，dev server + headless Chrome 实跑）。
视觉在 1440×920 / 1100×820 / 900×900 三档核对：≥1280 双栏（左操作 / 右 380px 引导），
更窄时引导整块落到下方，均无横向溢出。`vite build` 在本机被沙箱卡在 `vite:prepare-out-dir`
（`copyFileSync` 拷 `public/draco` 时 EPERM），非代码问题，748 个模块已 transform 完成，CI 会跑。
已知小噪音：Toast 固定在右下，会短暂盖住引导④（约 4 s 自动消失）。

## 0.10 Linux 托盘（2026-12-09，真机 D-Bus 实跑）

0.4.0 之前 Linux 没有托盘：`tray.rs` 只在 `cfg(windows)` 编译，界面上也没有「退出后台」，
结果**关窗后 `nut108d` 常驻占着设备，CLI 只能 `device-busy`**，README 却说「从托盘退出」——
在 Linux 上根本没有托盘可点。

| 层 | 改动 |
|---|---|
| 方案 | Linux 走 **StatusNotifierItem + DBusMenu**（`ksni 0.3`，纯 Rust / zbus），**不引 GTK + libappindicator**。理由：`tao` 在 Linux 要先 `gtk::init()` 再跑 GTK 主循环，ssh / `systemd --user` / 无图形会话时直接 panic——托盘失败不该把设备服务一起带走；SNI 只是一组 D-Bus 对象，失败降级即可 |
| `tray_linux.rs` | `Nut108Tray`：左键 `activate` 拉起界面、菜单「显示主窗口 / 状态行（灰色，Informative）/ 退出」；退出回调**丢给独立线程**跑 `service::lifecycle::shutdown`（D-Bus 任务里不能 join 律动线程再 `exit`） |
| `tray_icon.rs`（新） | 图标像素唯一来源：`rgba()` 给 Windows `tray-icon`，`argb()` 转 ARGB32 网络字节序给 SNI。32×32 输出与改造前逐字节一致 |
| `tray_common.rs`（新） | 两平台共用 `spawn_ui()` 与菜单状态行，避免同一个版本两套说法 |
| `main.rs` | Linux 分支 `spawn_runtime_tray(..., !no_tray)`；托盘在 `serve()` 里 **bind 之后**创建（第二实例已退出，不会两个图标），句柄挂在 `serve` 的局部变量上活到进程结束（`ksni::Handle` 一 drop 图标就没） |
| 降级 | `assume_sni_available(true)`：登录自启时宿主可能晚于守护进程，先占位等它回来；连不上会话总线就 WARN + 提示 `nut108d --stop`，**不退出进程** |
| 界面进程 | `tray_common::spawn_ui()` 在 Linux 上 `process_group(0)`（对应 Windows 的 `DETACHED_PROCESS`），`packaging/linux/nut108d.service` 加 `KillMode=process`：少了任一条，`systemctl --user stop/restart nut108d` 都会把用户正开着的窗口一起收掉 |

验证（本机 Arch + 会话总线，`NUT108_IPC` 指到临时 socket，HOME 隔离）：
- 启动日志 `托盘已创建（StatusNotifierItem）`，总线出现 `org.kde.StatusNotifierItem-<pid>-1`，
  `RegisteredStatusNotifierItems` 里有它；
- `dbusmenu.GetLayout` 返回 5 项：`显示主窗口` / separator / `设备：未连接`（enabled=false）/
  separator / `退出`；
- `org.kde.StatusNotifierItem.Activate` → 日志 `已拉起界面进程 pid=…`，界面正常握手；
- `dbusmenu.Event(id=5, clicked)` → `开始退出：tray` → `清理完成，退出`，总线名消失；
- `cargo test -p nut108-daemon` 62 passed（新增 8 条：图标 RGBA→ARGB、状态行、菜单结构与 id）。
- **未验**：GNOME 需 AppIndicator 扩展（本机没有）、KDE Plasma 面板视觉、HiDPI 缩放、
  Wayland 下左键唤起窗口的 `xdg_activation_token`（当前没传 token，KWin 可能只闪任务栏）。

## 1. 现状一句话

**M0 / M1a / M1b / M2 / M3 / M4 全部完成**；M4 真机 GUI 点击写入 **5/5 通过**（改键 / 灯效 / 逐键 RGB / 宏 / 方案应用），修复轮三项 P0 真机复核通过。宏页「+ 动作」黑屏已定位并修复，用户真机复测宏可用。
**M5 进行中**：版本 0.1.0 已出 MSI（5.23 MiB）+ 便携 exe（12.98 MiB）+ SHA256 + 发布说明；打包版特有的「cmd 窗口 / CSP 拦 Draco 导致 3D 卡加载」已修并用发布产物实测四页（**M5 历史口径**：「四页」是当时形态）。剩余：干净 Windows 安装/卸载、NSIS、中文安装界面、正式图标、代码签名、WebView2 检测、完整实机矩阵。
**M7 功能代码完成**：设置持久化、暂停/停止、21 段电平、开机自启均已落地；律动现在是单页工作台底栏的一个灯效模式，不再是独立页面；离线门禁与 UI 冒烟 59/59 通过，真机状态矩阵/登录自启/30 分钟门禁未验。
**M8 代码完成 + 真机验收通过（2026-12-02）**：`nut108-dfu` + `nut108 dfu` 子命令（状态/芯片信息/整片备份/带 SHA-256 的刷写/恢复/复位/keyboot）；离线 30 项测试通过；真机走通备份 256 KiB → 刷 69.0.3 → 重枚举 → 整片恢复 → `keymap diff` 0 差异，官方工具读回哈希一致。注意：`dfu-core` 不适用 WB32，实际用的是 `nusb` + 官方私有命令层移植。**M8 第二批（69.1.0）已接入**：`0x2D` 读色与 `0x2E` 设备状态（CLI `status`/`colors`、GUI 连接徽章与只读灯色预览），真机 USB 链路通过、冒烟 59/59。
**当前 UI（2026-12-09）**：单页键盘工作台——顶栏 + 48px 模式导航（9 个一级上下文，2026-12-10 增「贪吃蛇」，带脏点与 `Ctrl/⌘+1…9`）+ 3D 舞台 + 固定 224px 配置坞，无页面跳转；改键面板已并入坞（舞台不再有右侧浮层，选中键特写居中），刷机是独立页（左教程 / 右操作）。内容走 `--shell-max: 1360px` 居中容器，主按钮固定在坞右侧动作列。未连接时用打包布局照常预览。见 [`ui-skeleton.md`](ui-skeleton.md) §10；§9 只留结构演进。旧「四页面 / 五页」导航均为历史口径。
提交/推送/工作区状态以 `git status` 为准，文档不记录易漂移的哈希。
Rust 测试在 MSVC 与 GNU、stable 与 1.94 四组组合、clippy `--all-features` 均通过；前端 typecheck / lint / test / build 通过。

**M6 当前状态（2026-12-01）**

| 层 | 文件 | 内容 |
|---|---|---|
| core | `protocol.rs` / `types.rs` | `0x2A`/`0x2B`、stream/levels 编码、`FirmwareVersion`、`supports_compact/frame_commit/levels` |
| audio | `analysis.rs` / `engine.rs` / `wasapi.rs` | 55–16k 21 段、tilt/参考/平滑/平滑后桥接、rubato 重采样、WASAPI 回环 |
| runtime | `session.rs` / `actor.rs` / `stream.rs` | 无响应帧排错、compact/full 规划、actor 长写事务 |
| CLI | `nut108 rhythm` | compact 默认 30 fps、`--full` 10 fps、Ctrl-C 发 `0x26`；结束打印 fps/包率 |
| app | `state.rs` / `commands.rs` / `LightingBar` | 底栏「音乐律动」模式 + 开关；`start_rhythm/stop_rhythm/rhythm_status`；后台线程 1 s 发 `rhythm-status-changed`；关窗只隐藏、律动继续，托盘退出/断开才停 |
| fixture | `fixtures/audio/engine-vectors.*` | 44 KB 固定 PCM + numpy 参考；`cargo test -p nut108-audio` 对拍 |

release 实机（DTC 480，48 kHz / 2ch，测试音）：60 s = 1775 帧 / 8875 HID 帧 / 29.6 fps / 148 包/s / 队列丢 0。静音桌面下 0 帧 0 包（不空转推流）。Tauri release 真机点开关：启动后 29.9 fps / 149 包/s，关闭后回「已停止」且 `light status` 恢复。**未验**：30 分钟、音频设备拔出/切换、老固件真机回退。

## 2. 提交链（M4 之前，最新在前）

| 提交 | 内容 |
|---|---|
| `ca90c23` | M3 灯效读写、四记录 RGB、休眠；通道 3 整记录写回 0 差异（提交当时口径，现为记录 0） |
| `6f92533` | 宏控制码补 `SS_QMK_PREFIX`，播放验证通过 |
| `ebba976` | M2 宏 codec，实机写入读回一致 |
| `eb53bde` | 官方 WebHID 抓包与 hidapi 逐字节对拍一致 |
| `7d8b964` | M1b probe 与 keymap 读写，M2 键位编解码 |
| `b258856` | M1a fake transport、actor 写事务、文件租约 |
| `3674d58` | M0 基线、索引映射与工作区 |

M4 的工作区改动见第 6 节「本次落地」，是否已提交以 `git log` 为准。

## 3. 已验证的真机事实（唯一权威：`baseline/m1b-results.md`）

| 项 | 结论 |
|---|---|
| 设备 | `342D:E554`，raw HID 接口 usage `0xFF60/0x61` |
| 固件 | VIA 协议 **12**、SignalRgb 分支、**5 层 / 16 宏 / 1380 字节**；2026-12-01 现场已刷 69.0.2-rc1（`0x21` 回 `[0x21,69,0,2]`） |
| 写帧 | hidapi 必须写 **33 字节**（首字节 `00` 是 report id），只写 32 字节固件回 `0xFF` |
| `0x21` | SignalRGB 固件上返回 `[21,00,00,00]`（GET_QMK_VERSION）；官方"厂商开关"撞号，v0.1 只读 |
| 键位 | 5 层 × 147 读通；`--force` 重写第 0 层读回 diff=0 |
| 抓包 | 官方 WebHID 与 hidapi 的 16 个事务逐字节一致 |
| 收尾 smoke | 拔插、真机双进程租约、官方页面占用（只读）均通过；**actor 内自动重连已实现并真机通过**（rev=2→3→4），见 `baseline/m1b-results.md` §8.2 |
| 宏 | 控制码必须带 `0x01` 前缀（`01 01` tap / `01 04` delay）；播放验证通过，中文 IME 会吞 Enter |
| 灯效 | 通道 3：效果 / 亮度 / 速度 / 颜色帧 `08 03 04` → `[cmd,03,04,H,S]`，**H/S 在 response[3]/[4]**（2026-11-29 修复，旧记录 `H4 Sx` 中的 `x` 其实是真 H）；固件量化亮度（127→125），读回校验容差 ±4 |
| 休眠 | `08 00 01` = 7 分钟 |
| RGB | 单格读记录 0–3 都支持；批量读 `08 00 04` ≤26 字节且**只对记录 0 生效**；**只有记录 0 是固件渲染用的（官方 `setKeyColor = 07 00 03 00 ...`），写入只允许记录 0**，字节序 `[S,H]`。写记录 3 读回自洽但物理不亮，2026-11-29 已修 |
| M4 真机 | GUI 只读连上并读到灯效 / RGB；CLI 方案原样写回 5 阶段全部读回一致；GUI 与 CLI 互斥、正常关窗退出均已验（M4 历史口径；2026-12-01 起关窗只隐藏到托盘，见下文「关闭窗口行为」）（`baseline/m1b-results.md` §10）。**2026-11-30 GUI 点击写入 5/5 通过**：改键、灯效、逐键 RGB、方案应用真机通过并经 CLI 交叉核对（键位 5 层一致、RGB 147 格 0 差异）；宏页「+ 动作」黑屏已定位并修复（键码目录重复 `raw` 值），用户真机复测宏可用，见 §11 |
| 副作用 | 灯效测试把亮度 127→125（固件量化）。旧记录「S0→4 是量化」是读取 bug 造成的误判，已更正 |

## 4. CLI 速查

```bash
nut108 probe [--json]
nut108 keymap dump --out <file> | apply <file> [--layer N] [--dry-run] [--force] | diff <file>
nut108 macro dump [--out <file>] [--raw] | apply <file> [--dry-run] [--force] | reset --yes
nut108 light status | set [--effect] [--brightness] [--speed] [--hue] [--sat] [--save]
nut108 light arrow mode | arrow brightness            # 方向键装饰灯：切下一档 / 亮度 +（固件 69.0.3 起）
nut108 rgb dump [--record 0..3] [--out] [--non-black] | set --row --col --hue --sat [--save] | fill --hue --sat --save
nut108 sleep get | set <minutes>
nut108 raw "08 00 03 00 00 00"          # 任意帧诊断，不校验命令号
nut108 watch [--interval-ms 500] [--heartbeat-ms 2000]   # 长驻，看拔插/重连事件
nut108 rhythm [--seconds N] [--device 名称] [--peak 0.3]  # 系统回环 → 21 段律动（Ctrl-C 交还灯效）
nut108 rhythm --full --fps 10                             # 强制全量 130 灯（30fps 会被拒绝）

# 配置方案（M4）。`<方案>` 可以是 id 或唯一名称
nut108 profile list [--json] | show <方案> [--json]
nut108 profile save "<名字>"                        # 读全设备 → 新方案（键位/宏/灯效/RGB 记录 0/休眠）
nut108 profile apply <方案> [--dry-run]             # 自动备份 → 键位→宏→灯效→RGB→休眠，逐阶段读回
nut108 profile rename <方案> "<新名>" | copy <方案> "<新名>" | delete <方案> --yes
nut108 profile export <方案> <文件> | import <文件>  # import 认自有格式与官方 keycode-profile.json
nut108 profile restore <文件> [--dry-run]           # 恢复应用前备份
nut108 profile backups                             # 列出 backups/
```

所有可能写设备的子命令（含 `raw`、`profile apply|restore`）执行前向 stderr 输出一次官方页面占用提示（`--dry-run` 不提示）；CLI 无法检测 WebHID 句柄，两边同写会互相覆盖，仍需人工确认。

`--portable`（全局）：方案、锁、备份都写到程序目录，目录不可写时直接报错，不静默回退到 `%LOCALAPPDATA%`。

备份格式：`nut108.keymap/1`（键码名）、`nut108.macros/1`（动作 JSON）、`nut108.rgb/1`（格 HS）、`nut108.profile/1`（完整方案，键码为原始 u16）。

## 5. 门禁命令

```bash
export PATH="/c/Users/liejiu/.workbuddy/binaries/PortableGit/versions/1.2.0/usr/bin:/c/Windows/System32:/c/Windows:$PATH"
export PATH="$PATH:/c/Users/liejiu/.cargo/bin"
export PATH="/c/Users/liejiu/AppData/Local/Microsoft/WinGet/Packages/BrechtSanders.WinLibs.MCF.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe/mingw64/bin:$PATH"  # 仅 GNU 目标需要
cargo +stable-x86_64-pc-windows-msvc fmt --all --check
cargo +stable-x86_64-pc-windows-msvc clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo +stable-x86_64-pc-windows-msvc test --workspace --locked
cargo +1.94.0-x86_64-pc-windows-gnu test --workspace --locked   # MSRV
cargo +1.94.0-x86_64-pc-windows-gnu check -p nut108-app --features tauri --locked
cargo +stable-x86_64-pc-windows-msvc test -p nut108-app --features tauri --locked   # commands.rs 只在 tauri feature 下编译
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build
```

**启动 GUI（开发）**：`generate_context!` 编译期要 `web/dist` 存在；debug 构建连的是 `devUrl`（1420），所以要先起 `pnpm dev`：

```bash
cd web && pnpm build && pnpm dev &          # build 产物给编译用，dev 给窗口加载
cargo +stable-x86_64-pc-windows-msvc run -p nut108-app --features tauri
```

**打包 release（嵌前端，脱离 dev server 可双击运行）**：必须带 `custom-protocol`，否则 `tauri::is_dev()` 恒为 true，二进制仍然去连 `localhost:1420`：

```bash
cd web && pnpm build
cargo +stable-x86_64-pc-windows-msvc build --release -p nut108-app --features tauri,custom-protocol
# 产物 target/release/nut108-app.exe（约 12.8 MiB）直接双击即可；启动后地址是 http://tauri.localhost/
```

**出 MSI（tauri-cli）**：`@tauri-apps/cli` 2.13 已作为 `web` 的 devDependency（`pnpm --dir web exec tauri` 可直接调）。CLI 会自动加 `custom-protocol`：

```bash
cd crates/nut108-app
node ../../web/node_modules/@tauri-apps/cli/tauri.js build --bundles msi --ci
# → target/release/bundle/msi/NUT108 Driver_0.1.0_x64_en-US.msi
# 首次会自动下载 WiX 3.14 到 ~/.tauri，之后离线可重复构建
```

产物、SHA256、MSI 属性与已知限制见 0.1.0 的 GitHub Release 页面（历史发布文档已清理）。

验证是不是真的嵌入了：CDP 连上后 `location.href` 应为 `http://tauri.localhost/`；若仍是 `localhost:1420`，就是漏了 `custom-protocol`。

**看真实窗口长什么样**（无需人工看屏）：

```bash
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9223" ./target/debug/nut108-app.exe &
CDP_NAVIGATE="http://localhost:1420/?view=2d&mode=2&effects=0" CDP_WAIT_MS=9000 node tools/ui/cdp-shot.mjs out.png 9223
```

**前端交互冒烟（必须对着 mock，别指向真机窗口）**：`tools/ui/ui-smoke.mjs` 的断言数随 UI 改版变化，当前以脚本实际输出为准（现状见本文顶部更正）。历史覆盖范围包括启动自动连接且只读一次、连接徽章、单一主视图、键位草稿/确认/零写/读回、灯效互斥与动态折叠、读色 130 颗、宏浮层覆盖、设置分区与自启保存、律动启停/暂停包/s 归零、断开后主视图不空白、未连接 3D 全景。

```bash
cd web && pnpm dev &
"/c/Program Files/Google/Chrome/Application/chrome.exe" --headless=new --disable-gpu --remote-debugging-port=9224 \
  --user-data-dir=<临时目录> --window-size=1440,920 about:blank &
CHROME_PID=$!
node tools/ui/ui-smoke.mjs 9224 .workbuddy     # 断言数以脚本输出为准，含「取消路径零写命令」
kill $CHROME_PID                            # 收尾按 PID；**不要** `taskkill //IM chrome.exe`，那会把烈酒开着的 Chrome 一起杀掉
```

浏览器直接开 `http://localhost:1420/?view=2d&mode=2&effects=0` 也是 mock 设备：`?view=2d|3d` 选画布、`?mode=rhythm|paint|<效果号>` 指定底栏灯效模式、`?effects=0|1` 固定动态分组折叠，只用于截图排障；单页工作台不识别旧的 `?page=` 参数。

## 6. M4：本次落地与验收清单

**本次落地**

| 层 | 文件 | 内容 |
|---|---|---|
| runtime | `profile_store.rs` | Profile schema v1、`<id>.json` + 临时文件原子替换、`LeaseKind::Profile` 独立锁、损坏文件隔离成 `.broken.<时间>.json`、上限 10、官方扁平数组降级导入、`--portable` 可写校验 |
| runtime | `apply.rs` | `ApplyPlan` / `WriteStage` / `ApplyReport` / `ApplyProgress`；单事务分阶段执行；`capture_profile` 读全设备 |
| runtime | `actor.rs` | `Request::ApplyProfile`、`RuntimeClient::apply_profile`、`take_events()` |
| CLI | `main.rs` | `profile` 全套子命令、`--portable`、应用前自动备份、`resolve_profile`（id 或唯一名称） |
| app | `state.rs` / `commands.rs` / `lib.rs` / `main.rs` | `AppState`（会话/方案/布局/便携/律动）、31 个命令（M4 历史口径；当前 `commands.rs` 有 44 个 `#[tauri::command]`）、7 类事件、单实例、托盘（显示/退出）、关窗隐藏到托盘 |
| app | `tauri.conf.json` / `capabilities/default.json` / `icons/` / `build.rs` | 窗口 1280×800（最小 1100×720）、CSP、`core:default`、占位图标（`tools/gen/gen_icons.py` 可重生成） |
| web | `api/` `store/` `components/` `lib/` | Tauri 客户端 + 浏览器 mock、Zustand 设备快照与草稿、全局确认框、四页面、3D/2D 共用布局（**M4 历史口径**：四页面；当前为单页工作台，见 §1 与 `ui-skeleton.md` §9） |
| web | `eslint`→`oxlint`、`vitest` | lint 与单测门禁（原 typescript-eslint 不支持 TS 7） |
| CI | `.github/workflows/ci.yml` | rust job 先构建 `web/dist`；clippy `--all-features`；web job 加 lint/test |

**验收清单（口径以 plan.md §10 M4 为准；真机证据在 `baseline/m1b-results.md` §10）**

| 验收项 | 状态 | 怎么验 / 证据 |
|---|---|---|
| ProfileStore：默认值、损坏 JSON、数量上限、导入校验、原子替换 | ☑ 单测 | `profile_store.rs` 14 个用例 |
| 方案应用：单事务、失败即停、不回滚、进度上报 | ☑ 单测 | `tests/m4_apply.rs` 5 个用例 |
| Profile 应用后全量读回 + 真机回归整层改键与 RGB（M4 当时写通道 3，现为记录 0） | ☑ **真机** | `profile save` → `profile apply` 原样写回：键位 5 层 / 宏 / 灯效 / RGB 147 格 / 休眠全部读回一致；独立 `keymap diff` 5 层一致、RGB 0/147 不同。**副作用**：亮度被固件量化成 125（见 m1b-results §10.5；旧 H4/S4 记录受读取 bug 污染已更正） |
| GUI 写入前弹窗，取消时零写帧 | ☑ UI 路径 / ☐ 真机 | `tools/ui/ui-smoke.mjs` 历史口径 14/14（M4，mock，断言写命令 0 次）；当前脚本仍含「取消路径零写命令」（断言数见顶部更正）。真机点一次「取消」后 `nut108 keymap diff` 无变化（未做） |
| 启动先取快照再订阅；丢弃旧 revision | ☑ 实现 | `store/app.ts` `bootstrap` |
| GUI 与 CLI 不同时持有设备 | ☑ **真机** | GUI 开着时 `nut108 probe` 报 `device-busy` |
| 关闭窗口行为 | ☑ 改口径（2026-12-01） | 关闭窗口默认**隐藏到托盘**，设备会话与律动继续；托盘「退出」才结束进程并交还灯效。历史 M4 的「关窗即退出」记录保留作追溯，不再代表当前行为。 |
| 空闲态不轮询、CPU 回落 | ◐ 部分 | debug 构建主进程空闲 35 s 采样 CPU 0.000%、私有工作集 ≈5 MB 不增长；**WebView2 进程树、release、5 分钟曲线未测** |
| 官方四模块真机逐项通过（GUI 点击写入） | ☑ **5/5 通过** | 改键、灯效（H200 紫色）、逐键 RGB（物理生效）、宏、方案应用（读回逐项一致）均真机通过。宏页「+ 动作」黑屏已定位：键码目录重复 `raw` 值导致 Mantine `Select` 抛错；已后端/前端双重去重（曾加的 `PageBoundary` 从未接线、已删），用户真机复测宏可用。证据 `baseline/m1b-results.md` §11 |
| 3D 键盘准确选中全部真实键位；层切换、HS 上色与 2D 一致 | ◐ 部分 | 键位索引错位已修复并真机复核关键边界键（73 为 ISO 变体剔除、74=Enter、phantom Esc=109），见 `m1b-results.md` §12；**109 键全量逐键对照 + 层切换/HS 上色与 2D 一致仍未验** |
| WebGL 失败 / 上下文丢失 → 自动 2D | ◐ 部分 | `hasWebgl()` 不可用时回退、3D 渲染抛错由 `StageBoundary` 接住、**`webglcontextlost` 已监听并回退 2D**（提示「WebGL 上下文丢失」，「切回 3D」重挂载重试）；**低性能自动切换未做** |
| 1080p 与 125% 缩放可用；键盘焦点、标签、reduced-motion | ◐ 部分 | **缩放已采样（M4 历史口径，当时五页；单页工作台后未重采）**：CDP 模拟 1536×864@1.25（1080p@125%）、1100×720（最小窗口）、1280×800（默认）三种视口过五页，无滚动溢出、无越界元素、109 键最小 31×31、无 <9px 文字（脚本见 `.workbuddy/tmp/dpi-check.mjs`，截图 `.workbuddy/ui-shots/dpi/`）；**焦点顺序、aria 标签、reduced-motion 仍需真机人工过一遍** |
| 3D 首帧、p95 帧率、WebView2 进程树内存 | ☐ 未记录 | release 构建后再量 |
| 官方页面打开时取消弹窗零写帧；关闭页面后写入读回一致 | ☐ 未做 | 需要真机 + 浏览器同时开 |
| 写入中拔线 → `profile restore` 恢复 diff=0 | ☑ **真机** | 147 格写入中拔线 → 立即错误提示、半写只影响 RGB 记录 0；关窗后 `profile restore` 全阶段读回一致，keymap diff 5 层一致、RGB 与备份逐字节一致。见 `m1b-results.md` §12 |

### GUI 外观移植（2026-11-30）

按 [the-via/app](https://github.com/the-via/app) @ `75a7275` 重做配置器外观，功能契约与 `data-testid` 不变：GlobalMenu + 键盘画布 + 三列 pane；改键 = VIA Keycode pane，灯效 = ControlRow，宏/配置共用 pane 骨架。3D 换成 VIA 挤出外壳 + GLB 键帽，按真机三视图上色（顶行 Esc 红 / F1-F4 棕 / F5-F8 铁灰蓝 / F9-F12 暖灰褐 / F13 黄 / Print 组铁灰蓝 / 右端 4 颗自定义；底行石板蓝、金属空格），前脸导光条 4 段按 RGB 锚点（cell 126–146）上色。

两处数据修正：① 固件灯表漏 Esc（孤儿物理灯 10），显示层补一颗；② `KeymapPage` 原先用 `keyIndex`（逻辑灯序）查 `keymap`（matrix_cell 序），已全改为 `matrixCell`；③ VIA KLE 里的 ISO Enter 变体键（cell 75，真机 ANSI 没有）在显示层剔除，画布按实际键位重算尺寸。

前灯独立模式（拾音灯等）由固件自定义键码切换，协议无主机写模式通道；VIA 的 21 个 customKeycodes 已按 `QK_KB_0..20`（0x7E00+）补进 catalog 与 mock，改键页「自定义」分类可选。拾音灯主机侧实时预览属 v0.2（`nut108-audio` 目前只有常量）。

许可：移植了 VIA 的代码与 GLB 资产（GPL-3.0），清单与源码获取方式见 `THIRD_PARTY_NOTICES.md`；UI 细节与真机对照见 `docs/ui-skeleton.md` §8（历史视觉移植），现行工作台形态见 §11。门禁（GUI 移植当时，**历史口径**）：前端 20 测试 / oxlint 0 / typecheck / build / `ui-smoke` 14/14；当前测试数一律以 `pnpm test` / `ui-smoke.mjs` 实际输出为准（见本文顶部更正）。

**下一步建议顺序**（2026-12-02 更新；M7 功能已并入单页工作台，M8 代码已落地）：
0. ~~M8 真机刷写验收~~ **已完成（2026-12-02 18:45）**：备份→刷 69.0.3→重枚举→整片恢复→`keymap diff` 0 差异，官方工具交叉验证哈希一致；记录见 [`baseline/m8-dfu.md`](baseline/m8-dfu.md) §6。
1. **M6 + M7 合并门禁**：release 跑 30 分钟 compact（`nut108 rhythm --seconds 1800 --peak 0.03`）；验证音频设备拔出/切换错误提示；真机老固件（无 69 前缀）回退 full。
2. **M7 真机状态矩阵**：最小化 / 暂停 / 停止 / 关窗隐藏到托盘 / 托盘退出五种状态各采 CPU、内存与包/s；确认空闲态包/s 为 0、托盘退出无残留进程/句柄。
3. **M7 自启实测**：开自启 + `startup_mode=rhythm`，登录/重启后自动进律动；设备未插时停在暂停态、只提示一次；关闭开关后 Run 项被删除且不再自启。
4. 烈酒用含单页重构的新 MSI / exe 复验：双击不弹 cmd、3D 可转可点键、键帽文字正常；底栏律动模式的设备/参数/启停/暂停都点一遍，宏与设置抽屉开合一遍。
5. 真机复验三项新口径：写入中拔线后从**托盘「退出」**≤3 s 结束进程并交还灯效（关窗只隐藏到托盘、不退出，退出看门狗只挂托盘退出）、手动触发 `webglcontextlost` 后回退与重试、原生文件对话框的导入/导出/恢复。
6. 干净 Windows 11 上 MSI 安装/卸载 + 双击可用；release 占用与 5 分钟 CPU 曲线。
7. 若继续发布：NSIS、中文安装界面、`zh-CN` WiX 语言包、正式图标、WebView2 检测与提示、Authenticode 签名。
8. 109 键全量逐键对照、Tab 焦点环与 aria 人工过审、低性能自动降级仍未做。

旧清单（已完成，留作追溯）：① 写入中拔线后 `profile restore` 验证 diff=0；② WebGL 失败矩阵中的「不可用」与「上下文丢失」；③ 1080p+125% 三视口采样；④ M5 打包前补 `tauri-plugin-dialog`。

### 收尾补强（2026-11-30 晚）

| 项 | 变更 | 状态 |
|---|---|---|
| 退出卡死 | `lib.rs` 的 `spawn_exit_watchdog()` 现在只挂在托盘「退出」：先起 3 秒看门狗，`app.exit(0)` 走不完就 `std::process::exit(0)`，避免 actor 阻塞在 HID 读写时进程残留、租约不放。关窗已改为隐藏到托盘，不再走退出路径。 | 已实现 |
| WebGL 上下文丢失 | `ViaKeyboard` 监听 `webglcontextlost` → `KeyboardStage.fallBack("WebGL 上下文丢失")` → 2D + 「切回 3D」重试 | 已实现（CDP 可模拟，见 runbook） |
| 2D 配色 | `Keyboard2D` 支持 `toneOf`，改键页 2D 与 3D 用同一套真机键帽配色（金属空格单独高光） | 已用 mock 截图核对 |
| 文件对话框 | 接 `tauri-plugin-dialog 2.8.4`：导入/导出/恢复走系统原生对话框；浏览器预览仍回退「填路径」 | 已实现，待真机点一次 |
| 视口采样 | 1536×864@1.25 / 1100×720 / 1280×800 × 五页，零溢出（M4 历史口径，单页后未重采） | 已采样 |
| 打包（真嵌入） | 发现 release 一直没嵌前端：`tauri` 的 `custom-protocol` feature 未开 → `is_dev()` 恒 true。新增同名 feature，release 改 `--features tauri,custom-protocol` | 已修，CDP 确认 `http://tauri.localhost/` |
| release 体积 | `target/release/nut108-app.exe` **13.5 MB（12.8 MiB）**（嵌入前端 dist 2.8 MB：three 813 KB / 主包 555 KB / 3D 225 KB / GLB 1.05 MB），低于 25 MB 目标 | 已记录 |
| MSI + 校验和 | tauri-cli 2.13 出 `NUT108 Driver_0.1.0_x64_en-US.msi`（5.23 MiB，perMachine、`UpgradeCode 937b71b5-…`）；便携 exe 12.98 MiB、GUI 子系统、内嵌前端；SHA256 见 0.1.0 的 Release 页面，本地产物在 `release/0.1.0/`（gitignore） | 已出，安装/卸载未验 |

`tauri-plugin-dialog` 的坑：默认 feature 会开 `gtk3` → `rfd` 拉 `gtk-sys 0.18`，与 `tauri 2.13` 的 `gtk 0.19` 撞 `links = "gtk-3"`，`cargo check` 直接解析失败。v0.1 只发 Windows，固定 `default-features = false` 即可（Windows 后端不依赖 gtk）。

## 7. 坑清单（别重复踩）

- hidapi 写 33 字节；WebHID 必须按 `collections[].usagePage === 0xFF60` 选设备，否则 `sendReport` 抛 `NotAllowedError`。
- 抓包 `cmd` 字段：tx 取 `hex[1]`，rx 取 `hex[0]`。
- 宏缺 `SS_QMK_PREFIX` 时输出 `120|`；IME 中文状态吞 Enter，不是字节错。
- 键码 `raw` 必须全局唯一：`EXTENDED_KEYCODES` 的 `QK_MACRO`..`QK_MACRO_15`（0x7700–0x770F）与参数化 `MACRO(0)`..`MACRO(15)` 撞值，Mantine `Select` 遇到重复 value 会抛 `Duplicate options are not supported`；没有错误边界时整棵 React 树被卸载（深色主题下表现为黑屏）。已在后端 `catalog_entries()` 与前端 `toKeycodeOptions()` 双重去重；页面级错误边界始终没接线（`PageBoundary` 已于 2026-12-13 删除），现在只有 3D 画布自带 WebGL 降级，顶层仍无兜底。
- RGB 写 `[H,S]` 会读回互换，必须 `[S,H]`；设备原样存储。
- **写哪个记录才是关键坑**：官方 `setKeyColor = 07 00 03 00 <row> <col> <S> <H>` 写记录 **0**，固件渲染读记录 0。早期把 `WRITABLE_RECORD` 定为 3，写 3 读 3 自洽（读回 0 差异）但物理灯效永远不变——「读回一致」不等于「物理生效」。2026-11-29 真机验证后改为 0，写全 147 格红物理整片变红。
- 动态灯效（如效果 6 红尘滚滚）会覆盖逐键颜色；验逐键上色先切静态效果（2 单色常亮 / 45）。GUI 逐键区有两个 H/S 滑条（上半区全局灯效、下半区逐键 paint），点键帽即用当前 paint 涂色、「清空」会把 147 格全设黑。
- 灯效颜色帧 `08 03 04` 响应是 `[cmd,03,04,H,S]`，H/S 在 **[3]/[4]**；旧代码读 `[2]/[3]` 把命令号 04 当 H、真 H 当 S，2026-11-29 已修（含回归测试）。历史文档里所有 `H4 Sx` 都要按「真 H=x、S 未知」解读。
- 灯效亮度固件量化（127→125），严格相等会误报；饱和度**没有**量化证据（旧「S0→4」是上面那个读取 bug 的误判）。
- Vite 默认只绑 IPv6 `::1`，`127.0.0.1` 连不上导致白屏；`web/vite.config.ts` 已加 `host: "::"` 双栈监听。
- `File::try_lock()` 命中 Rust 1.89+ std 固有方法，fs4 trait 被遮蔽 → 直接用 std。
- 设备租约 identity 必须用 `VID:PID`，不能用 HID 路径：路径随拔插/换口变化，按路径加锁会让两个进程各持一把锁、同时打开同一台键盘。
- 心跳只在 `Error::Transport` 时判掉线；超时可能只是官方页面把响应读走，误判会让 GUI 反复闪断。
- RGB `(5,6)` 特判：官方 `setKeyColor` 会连带写 `(4..8,6)` 五格并保存，**M4 未照抄也未实测**；逐键上色若发现第 6 行某几格总被一起改，先查这里。
- 官方「其他」页 `0x21` 是 SignalRGB 的 `GET_QMK_VERSION`，v0.1 只做只读识别，不提供写开关。**69 前缀固件回 `[0x21,69,0,2]`**（旧 0.1.0 回全 0），用它判 `0x2A`/`0x2B` 支持；SignalRGB 兼容性判定另走 `0x22=1.0.6`，两者互不影响。
- **`RuntimeClient` 克隆退出不能关 actor（2026-12-02 M7 实测踩到）**：旧 `Drop` 只要任一 client 句柄析构就发 `Shutdown`，律动线程结束时它那份克隆会把 GUI 还在用的 actor 关掉，后续命令报「actor 已退出」。现在 `tx` 用 `Arc<Sender<Request>>` 包一层，`Drop` 只在 `Arc::strong_count == 1` 时发 `Shutdown`；回归用例 `dropping_a_cloned_client_does_not_shut_down_actor`。
- **律动三坑（2026-12-01 固件定案，M6 必读）**：① 断灯真凶不是带宽——1000 包/s 实测零丢包，旧「200 包/s 墙」是肉眼数灯误判；真凶是 16 ms flush 快照落在半成品帧缓冲 + 凹陷填补在平滑之前。② `0x24` 颜色、`0x2B` 电平、`0x2A` 提交必须按序发；`0x24`/`0x2A`/`0x2B` 都无成功响应，错误帧异步回。③ 柱子高度取 `smoothed` 与 `--peak` 无关，`--peak` 只压发光亮度；`--floor` 默认 0 是产品语义。
- **进 DFU 是热键，不是上电复位（2026-12-08 真机）**：`Fn` + 右 `Shift` + `Esc` 在**连着 USB 的运行状态**下直接按就进（灯全灭即成功），**不用拔线、不用断电、不用重插**；单按 Esc 无效，也不是「按住 Esc 插电」那种 bootmagic。`keyboot`（写 `QK_BOOT`）仍是已验证的软件路径，GUI 尚无入口。
- **M8 的 `0x2A`/`0x2B` 冲突已解决**：这两个命令号已被固件律动占用（帧提交 / 频段电平）；读色/连接方式/电量后来重分配为 `0x2D`/`0x2E`，已在固件 69.1.0 落地并接入驱动（见 `baseline/m8-firmware-ext.md`）。
- **发布包体积只由 `web/dist` 决定**（2026-12-06）：`generate_context!` 把 dist 原样压进 `.rdata`，字体是唯一大头。`@fontsource` 完整包混进来时 exe 从 **12.3 MB 涨到 26.8 MB**（460 个 `.woff`/`.woff2`）、MSI 18.1 MiB；子集化后 exe **12.25 MB**、MSI 只有 **5.05 MiB**（app 瘦身为「窗口 + IPC 桥」、audio/dfu 移入 daemon 后实测）。两道 CI 门禁兜底（dist ≤10 个字体且 ≤8 MB；exe ≤18 MB）。另外：MSVC 下 COFF 符号表本来就是 0 条，`strip` 对体积零收益，别浪费一轮编译。
- **`beforeBuildCommand` 当前只构建守护进程**（`tauri.conf.json`）：值是 `cargo build --release -p nut108-daemon`，不是置空、也不构建前端。CI 的 release job 与本机都必须先显式跑 `pnpm --dir web build`，否则嵌进 exe 的是上一次的 `web/dist`——26.8 MB 那个包就是这么来的。`beforeDevCommand` 仍保留 `pnpm --dir ../web dev`。
- **`0x2C` 方向键装饰灯三坑**：① 只能「下一档 / 加亮度」，固件和外部芯片都没有读回通道，UI 不要做「当前第几档」；② 固件是**同步**发脉冲（50/100 ms 阻塞），响应在脉冲结束后才回，别把它塞进 30 fps 推流；③ 能力位是 `supports_arrow_light`（69.0.3 起），老固件必须置灰并提示刷机，不要靠「发一帧试试」探测——老固件对未知命令回 `0xFE`/不回包，会被当成协议错误弹窗。
- 官方 16 项灯效表里**没有 45**，而真机当前就是效果 45：灯效页显示「未知效果（45）」是正确行为，不要为了好看把它塞进表里。
- **启动连接慢 = 设备数据被读两遍（2026-12-02）**：StrictMode 在 dev 下双调用 `bootstrap()`，且 `device-state-changed` 与 `connect()` 都会触发 `refreshDeviceData()`。现在 `bootstrap` 幂等、`refreshDeviceData` 按 `snapshot.revision` 去重并把键位读取与其他只读项并行；WASAPI 设备枚举也推迟到切到律动模式时（`LightingBar.tsx` 中 `modeKind === "rhythm"` 的 effect）。UI 冒烟断言 `read_keymap` 启动只调用 1 次。
- **删 HKCU Run 项要用 `KEY_SET_VALUE` 打开（2026-12-02）**：`RegKey::open_subkey()` 默认只有 `KEY_READ`，紧接着 `delete_value()` 会报 `os error 5 / 拒绝访问`。改用 `open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)`；键不存在仍按幂等成功处理。
- **React 19 的 `event.currentTarget` 在 `setState` updater 里是 null（2026-12-02）**：`setDraft(current => ({ autostart: event.currentTarget.checked }))` 会在下一次渲染执行 updater 时读到 null，直接报 `Cannot read properties of null (reading 'checked')`，界面看起来就是「保存配置没生效」。事件处理里先 `const checked = event.currentTarget.checked` 再进 updater；`ui-smoke` 已加自启切换 + 保存断言。
- TS 7 移除 `baseUrl`；three 的 `Color.set()` 不认空格分隔的 `hsl()`，用 `setHSL`；`InstancedMesh` 首次 `setColorAt` 后要 `material.needsUpdate`。
- **typescript-eslint 8.74 不支持 TS 7**（启动即报 `does not support TS 7.0`）→ 前端 lint 用 oxlint（`.oxlintrc.json`）。oxlint 要关 `react/react-in-jsx-scope`（automatic runtime）与 `react/set-state-in-effect`（从 store 同步草稿）。
- **Tauri debug 构建走 `devUrl`**（`http://localhost:1420/`），不是 `web/dist`：窗口空白先查 `pnpm dev` 是否在跑。要验证打包进二进制的资源必须 `--release`。
- **`--release` 也不够，必须带 `custom-protocol`**（2026-12-02 又踩一次）：`tauri::is_dev()` 等于 `!feature = "custom-protocol"`，只 `cargo build --release` 出来的 exe 仍去连 `localhost:1420`，页面是 Edge 的 `chrome-error://` +「localhost 拒绝连接」，CDP 里 `location.href` 一眼可辨。正确命令：`cargo build -p nut108-app --features tauri,custom-protocol --release`（或走 tauri CLI）；验证内嵌成功看 `location.href === "http://tauri.localhost/"`。
- **回读帧率不是协议上限，是线程节拍**（2026-12-02）：`0x2D` 整帧 15 包，一包一发一收 73 ms，但「读完再 `sleep(120 ms)`」把周期推到 ~193 ms → 5–7 fps。改绝对节拍（33 ms，读帧耗时算进周期）+ `read_all_led_colors_pipelined(8)` 先发后收后为 30 fps（整帧 25 ms，物理上限约 40 fps）。窗口 8 已实测 600 帧零掉包；调大没有收益，调小（1）就退回一包一发一收。
- **`generate_context!` 编译期要 `web/dist` 存在**，CI 的 rust job 得先构建前端；`cargo check -p nut108-app --features tauri` 在没有 dist 时直接失败。
- `tauri-build` 的条件使用：`build.rs` 用 `#[cfg(feature = "tauri")]` 守住调用；Cargo 1.100 的 `unused_dependencies` manifest lint 不理解 cfg，会在默认 feature 下误报未使用。2026-11-30 起把它设为 optional build-dependency 并并入 `tauri` feature（`dep:tauri-build`），默认构建不编译它、无警告，`--features tauri` 下仍正常调用（两种组合均已验证）。旧笔记「Cargo 不支持 optional build-dependency」已过时。
- `tauri-build` 每次生成 `crates/nut108-app/gen/schemas`，已加 `.gitignore`。
- Tauri 的 `State<'_, T>` 不能跨 `await`：命令里先 `state.inner().clone()`（字段都是 `Arc`）再丢进 `spawn_blocking`。
- actor 的事件接收器只能有一个消费者：GUI 用 `RuntimeClient::take_events()` 交给转发线程，CLI 仍用 `wait_event`。
- 3D 相机必须按画布宽高比自适应（`FitCamera`）：固定机位在灯效页的窄画布上会把键盘左右裁掉。
- Rust 下发的布局/快照是 snake_case，前端类型沿用 snake_case；只把 `KeyLayout` 转成 camelCase 的 `KeyboardLayout` 给 3D/2D 组件。
- 首次 `probe` 的 `product_name` 可能是空串（枚举瞬时抖动），UI 兜底显示 `NUT108`。
- **灯效「原样写回」不是无损**：方案只能存读回值（亮度 127），写回后固件再量化成 125。原样写回验证别把灯效当「一定一致」，读回比对靠 ±4 容差。（旧记录里的 S0→S4 是读取 bug 误判，已更正。）
- 方案里存**紧凑的宏字节**（`compact_macro_bytes` 去掉容量补零），否则空宏也会把 1380 个零再写一遍（50 个空块）。
- **关窗不再退出进程**（2026-12-01 改）：`CloseRequested` 走 `prevent_close() + hide()`，窗口关闭后托盘常驻、设备租约仍被 GUI 持有，CLI 会报 `device-busy`。要释放设备必须从托盘「退出」（会先停律动、发 `0x26`、3 秒看门狗兜底）。测试时 `taskkill //IM nut108-app.exe` 只会隐藏窗口，不能用它释放租约；需要强制收尾时按 PID 用 `//F`。
- **`tauri build` 的 `beforeBuildCommand` 跑在 tauri.conf.json 目录的“上一级”**（本仓库 = `crates/`），既不是仓库根也不是 tauri 目录。当前值是 `cargo build --release -p nut108-daemon`（守护进程 sidecar 必须在 build script 阶段就存在）；`beforeDevCommand` 为 `pnpm --dir ../web dev`，写 `../../web` 会解析成 `GitHub/web` 并报 `ENOENT`。
- **打包版才有 CSP，dev 没有**（dev 走 Vite 的 devUrl，Tauri 注不进 CSP 头）——所以「dev 好好的、装完就坏」先查 CSP。2026-11-30 一次性踩了三层：① `connect-src` 一旦显式声明就不再继承 `default-src 'self'`，同源取 GLB/资源要补 `'self'`；② WASM 需要 `script-src 'wasm-unsafe-eval'`；③ Draco 解码器在 **Blob Worker** 里跑，需要 `worker-src 'self' blob:`。缺任何一条，`useGLTF` 的 Suspense 都不 resolve，表现为 3D 永远「正在加载」。
- **drei 的 `useGLTF` 默认去 `gstatic.com` 下 Draco 解码器**：打包版 CSP 不允许外网，且我们离线分发不该依赖谷歌。解码器已放 `web/public/draco/`（three 自带的 gltf 版，Apache-2.0，已记进 THIRD_PARTY_NOTICES），代码里 `useGLTF(MODEL_URL, "/draco/", false)`。
- **`webglcontextlost` 不等于「真的丢上下文」**：three 的 `WebGLRenderer.dispose()` 会调 `forceContextLoss()`，正常卸载/切 2D 也会触发。监听里要延迟一拍再判断 `canvas.isConnected`，否则会把正常销毁误报成「上下文丢失」并踢回 2D（2026-11-30 GLB 加载失败时就误报过）。
- **clippy 偶发 `failed to write asset from …os error 5`（拒绝访问）**：`tauri::generate_context!` 读 `target/debug/build/nut108-app/*/out/tauri-codegen-assets/` 下的资源副本时被系统/杀软瞬时锁住，重跑一次就过，不用清 `target`、不用改代码（2026-11-30 遇到两次，均重跑即好）。
- **exe 必须显式声明 Windows 子系统**：`main.rs` 顶部 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`，否则 release 双击会先弹 cmd 控制台窗口。验证：PE 头 `e_lfanew+0x5C` 的 Subsystem，`2`=GUI、`3`=console。
- **`custom-protocol` feature 决定「真打包」还是「连 dev server」**：`tauri::is_dev()` 的实现就是 `!cfg!(feature = "custom-protocol")`；不开它时 `generate_context!` 固定用 `devUrl`、`tauri-build` 也跳过嵌入 `web/dist`，于是 `--release` 出来的 exe 双击后仍去连 `localhost:1420`（本机常驻 Vite 时看不出问题，换机器/关掉 dev server 就是白屏 + `asset not found: index.html`）。2026-11-30 实测踩到，现已在 app crate 加 `custom-protocol = ["tauri?/custom-protocol"]`，release 用 `--features tauri,custom-protocol`。CDP 查 `location.href` 是 `http://tauri.localhost/` 才算打包正确。`tauri build` 会自动加这个 feature（实测 exe 13.46 MB），但手写 `cargo build` 时必须自己带。
- **`tauri-plugin-dialog` 默认 feature 会撞 gtk**：默认开 `gtk3` 让 `rfd` 依赖 `gtk-sys 0.18`，而 `tauri 2.13` 用 `gtk 0.19`，两者都声明 `links = "gtk-3"` → cargo 解析直接失败（报「only one package may specify the same links value」）。v0.1 只发 Windows，用 `default-features = false` 即可；真要在 Linux 用，再开 `xdg-portal`。
- **GUI 独占时 CLI 不能碰设备**：`nut108 profile save` 等写盘命令也要先开设备，一样报 `device-busy`。要代用户在 GUI 里保存方案，走 CDP 点击（`tools/ui/cdp.mjs` 的 `evaluate`）+ React 受控 input 要用 `Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set` 触发 `input` 事件才生效。
- **方案会固化当时的错误**：改键改错后存了方案，错误就跟着方案复制到每次应用。改错键要先恢复设备 → 重存方案 → 才能应用。恢复路径见 `baseline/m1b-results.md` §11.3。
- **律动采集不能和 HID 发送同线程**：WASAPI 回环缓冲只有几十 ms，`stream_frame` 单帧约 5 ms，debug 下 FFT 又慢，主线程一忙就覆盖丢样。现在 `nut108 rhythm` 用独立 `nut108-audio` 线程持续读，主线程只发 HID，队列满时丢帧不阻塞采集。实测 debug 只有 4–27 fps，**release 才稳定 29.6–29.9 fps**。
- **`PollingShared` 的 buffer 不能照默认 10 ms**：调试构建会被调度抖动打穿；`wasapi.rs` 固定至少 50 ms（`default_period.max(500_000)`）。改小前先跑 60 s 看 `采集样本/s` 是否接近 96 k（48 kHz 双声道）。
- **静音桌面回环可能完全不产包**：没有活动音频会话时 `0x24` 一帧都不发，这是产品语义（0 包/s），不是采集挂死；测试要先放一段循环音频。
- **切换系统默认输出后旧回环流不会自动跟过去**：`WasapiLoopback` 绑定的是打开时的端点，旧流不再出包，固件就停在最后一帧（前灯残留）。现在每 500 ms 比较 `default_render_device_id()`，变化时先发全黑帧、重开新端点；连续 1 s 无数据也发黑帧，避免前灯留色。实机 DTC 480 → High Definition 切换后设备名与 30 fps 均恢复。
- Bash 工具里**不能调 `powershell.exe`**（被安全策略拦），要 PowerShell 就用 PowerShell 工具；采进程计数器用系统自带 `typeperf` 即可，不需要 PowerShell。
- **清理后台进程一律按 PID**（`cmd & PID=$!; …; kill $PID`）。`taskkill //IM chrome.exe //F` 会把用户开着的 Chrome 一起杀掉——2026-11-29 收尾冒烟时犯过一次。
- 本机 Bash 每次调用需先 `export PATH=...`（见上文），否则连 `ls` 都没有；后台进程随调用结束被杀，起服务 + 截图/冒烟要在同一次调用里完成。

## 8. 文档地图

| 文件 | 用途 |
|---|---|
| [plan.md](plans/plan.md) | 决策、架构、里程碑定义、状态看板（进度只在此表维护） |
| [ui-skeleton.md](ui-skeleton.md) | 界面骨架：§0–§8 为多页方案（历史口径），§9 为当前单页工作台，§9.4 是 2026-12-03 UI 修整 |
| [baseline/m1b-results.md](baseline/m1b-results.md) | 真机全部实测结论与未决项 |
| [baseline/m6-audio.md](baseline/m6-audio.md) | M6 音频复用取舍、代码落点、fixture、60 s 实测与剩余门禁 |
| [baseline/official-web-driver.md](baseline/official-web-driver.md) | 官方命令矩阵、灯效表、宏编码、错误文案 |
| [baseline/trace-format.md](baseline/trace-format.md) | trace 格式与对拍方法 |
| [baseline/layout-derivation.md](baseline/layout-derivation.md) | 147/230/130/109/21 的推导 |
| [baseline/m1b-runbook.md](baseline/m1b-runbook.md) | 新设备接入的操作手册 |
| [baseline/m8-dfu.md](baseline/m8-dfu.md) | WB32 私有 DFU 协议、备份/刷写/回滚与真机验收 |
| [baseline/m8-firmware-ext.md](baseline/m8-firmware-ext.md) | 读色 / 连接方式 / 电量调研：可行性、`0x2D`/`0x2E` 线格式、待固件侧确认清单 |
| [verification-runbook.md](verification-runbook.md) | 2026-11-30 修复轮的真机验证流程（10 项修复 + 遗留项） |
| [baseline/sources.md](baseline/sources.md) | 上游 URL + commit + SHA256（固件基线 2026-12-01 更新至 `710da0d5`） |
| [plans/README.md](plans/README.md) | 已清理计划的索引（双进程、Linux 移植、UI 重构、视觉改造、性能、CI 发布）：主题与结论落点、git 取回方式 |
| [baseline/battery-health-research.md](baseline/battery-health-research.md) | 充电上限可行性：硬件事实与不可行结论 |

## 9. Linux

> 逐条真机证据：`baseline/linux-verification.md`；移植计划已清理，原文与结论索引见 [plans/README.md](plans/README.md)。
> 这一节只记"以后会踩到"的东西。

### 9.1 已经定下来的事实

| 项 | 事实 | 影响 |
|---|---|---|
| hidraw 写帧 | **接受 33 字节**（`0x00` + 32 负载），回 32 字节，协议版本 `u16 BE = 12` | `WRITE_SIZE` / `read` 两种分支原样保留，`nut108-core` 零改动 |
| 枚举与权限 | 无权限时 hidapi **仍能完整枚举**（usage 来自世界可读的 `report_descriptor`），只有 `open()` 报 EACCES | 权限判据在 `open` 的 errno，不在"枚举为空"；`/sys` 扫描只做交叉验证 |
| IPC 端点 | `$XDG_RUNTIME_DIR/nut108/<name>.sock`，目录 0700、socket 0600 | 不在 `/tmp`：那里同机其他用户能连上（IPC 无认证，等于能改配置/刷机） |
| 自启 | XDG autostart 写 `~/.config/autostart/nut108d.desktop`；另提供 systemd 用户单元 | 二选一，别同时开 |
| 退出 | `service::lifecycle::shutdown` 统一四个入口，带幂等 + 3 s 看门狗 | Linux 原来 `park_forever` 不接信号 → `systemctl stop` 直接杀，键盘卡最后一帧 |
| 律动 | `parec` 抓 monitor source（`float32le` 48k 2ch `--raw`） | `--raw` 不能省；少了会在流首塞 44 字节 WAV 头 |

### 9.2 udev

- 规则在 `packaging/linux/70-nut108.rules`，`TAG+="uaccess"` + `MODE="0660"`，含 DFU 那条。
- 属性名**必须全小写**（`ATTRS{idVendor}`）；写成 `342D` 永远匹配不到。
- 装完规则对已插入设备**不生效**，必须 `udevadm control --reload && udevadm trigger`；
  deb/rpm 的 `postinst` 已经替用户做了这件事。
- `uaccess` 绑的是 **seat 上的活动会话**：ssh 里测必然失败，不是规则写错。
- `udevadm trigger` 那一瞬间设备会被重新 add，hidraw 节点短暂消失 —— 探针与
  界面都会看到"设备不见了"，等一秒重试即可。

### 9.3 `parec` 的三类错误（别混着报）

| 现象 | 探测 | 处置 |
|---|---|---|
| 没有 `pactl` / `parec` | spawn 返回 `NotFound` | 提示 `pulseaudio-utils`（纯 PipeWire 的 Fedora 默认不装） |
| 有 `pactl` 但没有 `.monitor` 源 | `pactl list short sources` 无 monitor 行 | "当前音频服务未提供回环源" |
| `parec` 起来立刻退出 | 60 ms 内 `try_wait` 有退出码 | 把它 stderr 原样带出来（源名不对最常见） |

另外：Linux 的 monitor source **静音时也持续出静音样本**，所以"没声音"表现为
21 段电平全黑，不是"读不到数据"——别用字节数判断有没有在放歌。

### 9.4 WebKitGTK 渲染（编译已过，渲染待目视）

- **编译**（gtk 0.19 / webkit2gtk 3.0 / tao 0.38 / wry 0.58）在 Linux 上已通过，
  `clippy --all-features -D warnings` 也干净；剩下的是**看得见**的部分。
- 3D 键盘走 WebGL，WebKitGTK 上要确认 `webglcontextlost` 时 2D 回退生效。
- 中文字体与 WebView2 有差异，子集化字体在 WebKitGTK 上可能掉字；`docs/fonts.md`
  的字体栈需要复核一次。
- 文件对话框走 XDG Desktop Portal（`tauri-plugin-dialog` 的 `xdg-portal` feature）：
  `xdg-desktop-portal` 必须装着并在跑，否则导入/导出会静默失败。

### 9.5 门禁

`ci.yml` 有两个 Linux job：

- `linux`（ubuntu-22.04）：fmt / clippy `-D warnings` / test / `--features tauri` /
  `custom-protocol` / S0 探针可编译。**不含真机测试**。
- `release-linux`（tag 或 `workflow_dispatch`）：出 deb / rpm / AppImage 并上传 artifact，
  由 Windows 的 `release` job 取回后并入同一个 Release。它标了
  `continue-on-error`：Linux 出包失败**不阻断** Windows 发版（缺的资产由
  `fail_on_unmatched_files: false` 放行），但失败态在 run 里看得见。

> **踩过的坑**：`cargo check --all-targets` 会把 **examples** 也拉到目标平台上编译。
> `examples/linux_probe.rs` 里直接写了 `std::os::unix::fs::PermissionsExt`，
> Windows job 因此报 E0433（2026-12-08 PR #1 首跑）。平台专属的 example 必须两端都能编：
> 把 unix 调用收进 `#[cfg(target_os = "linux")]` 的小函数，`main` 在别的平台上打一行提示就返回。

本地（有 GTK dev 头的机器）等价命令：

```bash
cargo fmt --all --check
cargo build -p nut108-daemon
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo check -p nut108-app --features tauri,custom-protocol
```
