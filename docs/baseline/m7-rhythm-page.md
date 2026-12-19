# M7 音乐律动：落地与门禁（2026-12-02）

> 结论：**代码完成，离线门禁与 UI 冒烟全过；真机五状态、登录自启与 30 分钟门禁未验。**
>
> 2026-12-02 单页工作台重构后，律动 UI 已并入底栏 `rhythm` 模式；下文保留 M7 初版落地记录，涉及的入口与门禁数字已同步当前口径。
>
> 基线：`docs/plans/plan.md` M7、`docs/HANDOFF.md` §0.2、`docs/baseline/m6-audio.md` 第六版音频算法。
> 固件侧 69.0.3 已就绪（`0x2A` / `0x2B` / `0x2C`）。

## 1. 代码落点

| 层 | 文件 | 内容 |
|---|---|---|
| audio | `crates/nut108-audio/src/analysis.rs` | `AudioConfig::validate()`：fps 1–30 / gain 0–3 / desat 0–1 / tilt −30..30 / floor 0–1 / peak 0–2，CLI 与 GUI 共用 |
| audio | `crates/nut108-audio/src/wasapi.rs` | `WasapiLoopback::list_render_devices()` 枚举输出端点，标记默认设备 |
| app | `crates/nut108-app/src/settings.rs` | `settings.json` 原子读写；`RhythmSettings` / `AppSettings` / `StartupMode`，损坏文件回退默认值 |
| app | `crates/nut108-app/src/autostart.rs` | HKCU `Run` 项 `NUT108 Driver`；`--autostart` 标记，便携模式额外带 `--portable` |
| app | `crates/nut108-app/src/state.rs` | `AppState.settings`、`settings_path()` / `save_settings()`；`RhythmStatus` 增 `paused` / `target_fps` / `levels[21]` / 累计帧包；`RhythmSession.pause` |
| app 命令 | `crates/nut108-app/src/commands.rs` | `get_app_settings` / `update_app_settings` / `reset_app_settings` / `rhythm_devices` / `pause_rhythm` / `resume_rhythm`；`start_rhythm` 读设置、校验 fps ≤ 模式上限、支持指定设备 |
| runtime | `crates/nut108-runtime/src/actor.rs` | `RuntimeClient.tx` 改 `Arc<Sender<Request>>`，`Drop` 只在最后一个句柄消失时发 `Shutdown` |
| web | `web/src/components/LightingBar.tsx` + `Spectrum.tsx` | 单页工作台底栏 `rhythm` 模式：21 段电平柱、回环设备、五条参数滑条、启停/暂停/继续、保存/保存并重启/恢复默认、开机自启与启动模式；旧 `pages/RhythmPage.tsx` 已于 2026-12-03 删除 |
| web | `web/src/store/app.ts` | bootstrap 幂等、按 revision 去重刷新、只读项并行、启动模式恢复、设置动作集中 |
| web | `web/src/api/mock.ts` | 新命令与模拟 21 段电平，供浏览器预览与 UI 冒烟 |
| tools | `tools/ui/ui-smoke.mjs` | 59 项为 M7 当时口径；断言数现以脚本实际输出为准，覆盖确认框、暂停归零、保存并重启、恢复默认、启动只刷新一次 |

## 2. 设置与自启

### 文件位置

- 普通模式：`%LOCALAPPDATA%\nut108\settings.json`
- 便携模式：程序目录 `settings.json`（必须带 `--portable` 启动）
- 损坏/缺失：回退 `AppSettings::default()`，不阻断启动
- 与方案/备份分开；恢复默认不碰键位、宏、灯效、RGB 与 EEPROM

### 注册表

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Run
  NUT108 Driver = "C:\...\nut108-app.exe" --autostart
  （便携版）    = "C:\...\nut108-app.exe" --portable --autostart
```

- 路径带空格时加引号
- 删除必须 `open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)`；只读句柄 `delete_value` 报 `os error 5`
- 键/值不存在视为幂等成功
- `reset_app_settings` 顺序：先删 Run 项，再写默认 `settings.json`

### 启动模式

- `autostart=false`：不写 Run 项
- `autostart=true, startup_mode=normal`：登录只启动应用
- `autostart=true, startup_mode=rhythm`：设备就绪后前端只调用一次 `start_rhythm`，失败只提示一次；未就绪停在暂停态、不空转

## 3. 运行语义

| 动作 | 行为 |
|---|---|
| 开始 | `start_stream(true)` 进入推流；读设置并校验 fps ≤ `plan.mode.max_fps()`；compact 上限 30，full 上限 10 |
| 暂停 | 停发 HID，采集线程继续排空 WASAPI 但不分析；键盘保留最后一帧，包/s 归 0 |
| 继续 | 清暂停标志，重置统计窗口；不重建分析器 |
| 停止 | 线程 join 后发 `0x26` 交还固件灯效 |
| 断连 | 走 `stop_rhythm()`，不自动续播 |
| 设备切换 | 只有「跟随默认输出」才在端点变化时先发全黑帧再重开；显式选设备则锁定 |
| 保存并重启 | 运行中改参数需 `update_app_settings` → `stop_rhythm` → `start_rhythm` 才立即生效 |
| 恢复默认 | `reset_app_settings`，运行中按默认参数重启一次；同时关闭开机自启 |

21 段电平每 100 ms 推一次 UI；`peak` 只压发光亮度，不改变柱子高度。

## 4. 门禁

| 项 | 结果 |
|---|---|
| `cargo fmt --all --check` | 通过 |
| `cargo test --workspace` | 全绿：app 9 / audio 11 + 2 集成 / core 68 / runtime 54 + 集成 |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | 通过 |
| 前端 typecheck / oxlint / vitest | 通过；oxlint 0 错误，vitest 35 项 |
| `vite build` | 通过 |
| `tools/ui/ui-smoke.mjs` | **59/59（M7 当时口径）**：含 21 段、启停确认、暂停包/s 归零、停止交还、自启切换保存、保存并重启、恢复默认、启动只刷新一次，以及单页工作台结构断言；当前数以脚本输出为准 |
| `target/release/nut108-app.exe` | 用 `--features tauri,custom-protocol` 重建 |

本机 HKCU Run 项曾手动写入并读回验证格式，随后已用 `reset_app_settings` 对应的注册表操作清理，读回 `<not set>`。

## 5. 坑清单

1. **React 19 的 `event.currentTarget` 在 `setState` updater 里为 null**：先在 handler 里 `const checked = event.currentTarget.checked`，再进 updater。否则「保存配置」失效并报 `Cannot read properties of null`。
2. **任一 `RuntimeClient` 克隆析构不能杀 actor**：旧 `Drop` 直接发 `Shutdown`，律动线程退出会把 GUI 的 actor 关掉，报「actor 已退出」。改为 `Arc<Sender>` + 最后一个句柄判定。
3. **注册表删除要写权限**：`open_subkey()` 默认 `KEY_READ`，`delete_value()` 报 `os error 5`。
4. **启动慢 = 设备数据读两遍**：StrictMode 双调用 `bootstrap()`，且连接事件与 `connect()` 都触发刷新。现在 bootstrap 幂等、按 `snapshot.revision` 去重、键位与其他只读项并行。
5. **便携版自启必须带 `--portable`**：否则登录后会去默认数据目录读不到 `settings.json`。
6. **WASAPI 枚举别放启动路径**：推迟到切到底栏 `rhythm` 模式时做。

## 6. 未验 / 下一步

- 五种状态（最小化 / 暂停 / 停止 / 关窗隐藏 / 托盘退出）的 CPU、内存、包/s 曲线
- 登录/重启后自启并自动进律动、关闭开关后 Run 项确实删除
- 真机音频设备拔出/切换与老固件回退
- M6 遗留的 30 分钟 compact 门禁
- 启动全量只读仍有约 97 个 HID 事务（键位 30 / 宏 50 / RGB 12 / 灯效 4 / 休眠 1），actor 串行；若仍嫌慢，可把宏/RGB 改成进入对应抽屉或上色模式时再读
