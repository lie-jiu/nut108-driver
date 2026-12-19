# 真机验证流程（2026-11-30 修复轮）

> 对象：`nut108-driver-check-report.md` 10 项修复的端到端复核，外加 HANDOFF §6 遗留真机项。  
> 硬件：NUT108 **USB 有线模式**（`342D:E554`，VIA 12 / SignalRgb / 5 层 / 16 宏 / 1380 B）。  
> 本轮代码**未提交**是 2026-11-30 的历史前提；当前工作区以 `git status` 为准，不要再期待固定 14 个 M。
> 证据统一回填 `docs/baseline/m1b-results.md` 新章节，别只靠肉眼「看着对」。
> **执行状态（2026-11-30）**：P0-1 / P0-3 / P0-2 三项已真机通过并恢复设备，详见 `m1b-results.md` §12。
> 新发现：写入中拔线后 WM_CLOSE 失效（actor 阻塞），需 `//F` 强杀释放租约——见 §5 与 HANDOFF §7。

## 0. 验证矩阵（先看清哪些不必真机）

| #  | 修复项                  | 验证环境                        | 真机必要   |
| -- | -------------------- | --------------------------- | ------ |
| 1  | 键位选中错位               | **真机 GUI**，逐键对照 + 物理按键      | ✅ 关键   |
| 2  | 写入失败无提示              | **真机**，写入中拔线                | ✅ 关键   |
| 3  | RGB 记录草稿污染           | **真机**，切记录 + 写记录 0 看物理灯     | ✅ 关键   |
| 4  | can_write_channel 边界 | 单测（已补 4/255）                | ❌ 无调用方 |
| 5  | reducedMotion        | GUI + 系统减动效 / CDP 模拟        | ✅ 视觉   |
| 6  | 3D 回退后重试             | GUI + 禁用 WebGL 启动           | ✅ 视觉   |
| 7  | 纹理 / chunk           | 构建产物 + release 采样           | ◐ 性能   |
| 8  | Unicode 截断           | vitest（已补 emoji 用例）         | ❌      |
| 9  | 订阅失败重试               | 真机观察事件链正常                   | ◐ 冒烟   |
| 10 | 未使用依赖                | `cargo check` 两种 feature 组合 | ❌      |

## 1. 准备（GUI 启动前，CLI 独占窗口）

```bash
export PATH="/c/Users/liejiu/.workbuddy/binaries/PortableGit/versions/1.2.0/usr/bin:/c/Windows/System32:/c/Windows:$PATH"
export PATH="$PATH:/c/Users/liejiu/.cargo/bin"
cd /c/Users/liejiu/Documents/GitHub/nut108-driver

# 1) 确认设备在线、未被占用
cargo run --release -p nut108-cli -- probe

# 2) 全量备份（GUI 一开，CLI 全部命令都会 device-busy，包括 profile save）
cargo run --release -p nut108-cli -- profile save "pre-fix-20261130"
cargo run --release -p nut108-cli -- keymap dump --out /tmp/keymap-pre.json
cargo run --release -p nut108-cli -- rgb dump --record 0 --out /tmp/rgb0-pre.json

# 3) 重新编译 GUI（Rust 改了 types.rs / Cargo.toml；前端由 dev server 热更新）
cd web && pnpm build && pnpm dev &
cd ..
cargo +stable-x86_64-pc-windows-msvc build -p nut108-app --features tauri
```

> 起 dev server 不要往 PATH 前面插 `%APPDATA%\npm`（会命中坏 shim）；用原 PATH 里的 pnpm。  
> 后台服务随 Bash 调用结束被杀——**起服务 + 后续操作要放在同一次调用**，或另开终端保持。

## 2. 启动 GUI

```bash
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9223" ./target/debug/nut108-app.exe &
```

debug 构建连 `devUrl`（`http://localhost:1420/`），不是 `web/dist`；窗口空白先查 `pnpm dev` 是否在跑。  
确认 GUI 已连上设备（状态栏 ready），之后**全程只用 GUI 写入**，CLI 只读命令在关窗前也别跑。

## 3. P0-1 键位选中错位（最关键，逐键对照）

修复前：`keys[keyIndex]` 因过滤 cell 75 整体偏移，选 74–108 全落到下一个键，选 108 落到 phantom Esc，选 109 返回 undefined。

1. **改键页**：切到 2D 和 3D 两种视图，逐一点击下面边界键，核对 inspector 的「键 N · 矩阵槽位 M」与物理位置一致：


   | 点选                 | 期望 keyIndex | 期望 matrixCell | 修复前现象            |
   | ------------------ | ----------- | ------------- | ---------------- |
   | 第 73 键后第一颗         | 74          | 74            | 落到 75            |
   | 第 108 键            | 108         | 108           | 落到 phantom Esc   |
   | phantom Esc（显示层补的） | 109         | 0             | undefined / 无法改键 |
2. **端到端物理验证**：选一个边界键（如 keyIndex 74）改成 `KC_A` → 点「应用本层」→ 物理按该键，主机应收到 A；再用 2D 视图同样操作，结果一致。
3. 验证完用左下「重读设备」确认回显是刚写入的键码，不是隔壁键。
4. **判据**：3D 与 2D 对同一物理键的 keyIndex / matrixCell 完全相同；物理按键输出与改动一致；esc 可正常改键。

## 4. P0-3 RGB 记录草稿隔离

修复前：读记录 1/2/3 会把内容灌进 `rgbDraft`，随后「写入 147 格」把只读内容写回记录 0。

1. **逐键上色**页：先用「填充全部 147 格」把所有格涂成**红色**，点「写入 147 格并保存」→ 物理整片应变红。固件 69.2.0+ 的上色层会实时锁定这些键，切动态灯效也应保持红色；69.2.0 以下仍会被动态灯效覆盖，验色前先切静态效果 2 / 45。
2. 保持草稿不动，切到「只读记录」页：依次选记录 1、2、3 并点「读取」。
   - 预览区应显示「只读预览」+ 对应记录的颜色（记录 1-3 多为黑）；
   - 切回「逐键上色」页，画布必须**仍是红色草稿**，没有被只读记录覆盖。
3. 在只读预览状态点键帽：不应改草稿（hint 显示「正在预览只读记录 N（不会改动草稿，也不能写入）」）。
4. 再点一次「写入 147 格并保存」→ 物理仍应是**红色**，不是只读记录的颜色。
5. 托盘退出后用 CLI 交叉核对：`nut108 rgb dump --record 0 --non-black` 应全为红。
6. **判据**：记录 1-3 的读取完全不影响记录 0 的草稿与物理灯效。

## 4b. 上色页交互复核（2026-12-06）

1. **点键帽上色**：键帽不发亮/不抬起，选中态无任何额外高亮，只有颜色变化作为反馈；方向键移动选中仍可用，底部仍显示当前键位。
2. **切颜色不自动上色**：先在模型上选中一个键，再点快捷颜色或拖色相/饱和度 → 该键颜色不变；之后再点键帽才用新画笔上色。
3. **删除色**：快捷颜色行末尾选红斜杠色块 → 画笔区显示「删除色」；点一颗已上色键，真机该键交回基础灯效，模型同键熄灭；点任意颜色后退出删除色。
4. **清空图层**：真机不再有上色覆盖，模型全灭；记录 0 里预置的绿色 WASD/方向键/Esc 不应再出现在模型上，也不应有灰色差异。
5. **连接提示**：开启实时预览或律动推流期间，底部提示不应出现「未连接」。
6. **前灯条上色**：3D 前脸灯条与 2D 灯条按 21 格可点；点某格后真机导光条对应位置变为画笔色。固件 69.2.1+ 下切动态灯效/律动，或按 `Fn+Back` 切换侧灯模式，锁定格都应保持，未锁定格继续变化；删除色逐格解除。
7. **判据**：模型的上色/解锁/清空结果与真机一致，未锁定键与前灯条格不显示任何残留色。

## 5. P0-2 写入失败提示 + HANDOFF 遗留：写入中拔线 restore

一次操作覆盖两项。修复前：写 action 无 catch，Promise 拒绝未处理，用户无感知。

1. GUI「逐键上色」页点「写入 147 格并保存」（整记录写入数秒，适合抓时机）。
2. **确认弹窗点「确定」后立刻拔掉 USB 线**。
3. 期望：GUI 弹出**错误 toast**（如 transport/device 错误），不会静默卡死、不会误报「写入一致」；busy 状态解除。
4. 插回设备，GUI 应能重连（actor 内自动重连已实现；若界面没刷新手动重开）。
5. 托盘退出后用 CLI 恢复半应用状态：


   ```bash
   cargo run --release -p nut108-cli -- profile backups
   cargo run --release -p nut108-cli -- profile restore <上一步的备份文件> --dry-run
   cargo run --release -p nut108-cli -- profile restore <上一步的备份文件>
   cargo run --release -p nut108-cli -- keymap diff /tmp/keymap-pre.json
   ```
6. **判据**：有错误 toast；restore 后 `keymap diff` 全部一致、RGB 与 `/tmp/rgb0-pre.json` 一致（灯效亮度可能被固件量化成 125，属已知副作用）。

> **2026-12-01 起关窗只隐藏到托盘，不再退出**。要用 CLI 交叉核对，必须从托盘「退出」（会自动停律动并交还灯效）；`taskkill //IM nut108-app.exe` 只会隐藏窗口、租约仍被占用。测试强制收尾时按 PID 用 `//F`，别用 `taskkill //IM chrome.exe //F` 杀掉烈酒开着的 Chrome。

## 6. reducedMotion（视觉确认）

系统开「减少动画」（Windows 设置 → 轻松使用 → 显示 → 动画效果关闭），或 CDP 模拟：  
`Emulation.setEmulatedMedia` → `features: [{name: "prefers-reduced-motion", value: "reduce"}]`。

1. 打开 3D 视图，拖动/松手：应**瞬间停位**，无阻尼回弹、无吸附动画。
2. 点选键帽：键帽弹起应**瞬间就位**，无逐帧插值。
3. 关掉减动效重启 GUI：阻尼和弹起插值应恢复。
4. **判据**：同一操作在开/关减动效下表现可区分；链路 Keyboard3D → ViaKeyboard → Board → Keycap 已打通。

## 7. 3D 回退后重试

用禁用 WebGL 的 WebView2 参数启动可复现：  
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--disable-gpu --disable-webgl"` 启动 GUI。

1. 若 WebGL 完全不可用：应回退 2D，hint 显示「WebGL 不可用」，此时**不应**出现「切回 3D」按钮（能力探测为 false）。
2. 若 WebGL 可用但 3D 渲染抛错：应回退 2D 并显示「已回退 2D：3D 渲染出错」+「切回 3D」按钮。
3. 点「切回 3D」：应重新挂载 3D 边界并尝试渲染（修复前按钮不显示，无从重试）。
4. 用 `SegmentedControl` 从 2D 切 3D 也应走同一重试路径。
5. **判据**：失败后按钮可见、点击确实重试；能力不可用时按钮隐藏。

## 7b. WebGL 上下文丢失 / 托盘退出看门狗 / 原生对话框（2026-11-30 晚新增）

**上下文丢失回退**（GUI 开着、CDP 9223 已连）：

```js
// tools/ui/cdp.mjs 的 evaluate
const gl = document.querySelector("canvas").getContext("webgl2") ?? document.querySelector("canvas").getContext("webgl");
gl.getExtension("WEBGL_lose_context").loseContext();
```

期望：画面切 2D，toolbar 显示「已回退 2D：WebGL 上下文丢失」+「切回 3D」；点「切回 3D」能重新渲染（不能只显示按钮不重挂载）。

**托盘退出看门狗**（actor 阻塞时也能退出；2026-12-01 起关窗只隐藏到托盘，不再退出）：

1. 逐键上色写 147 格，写入过程中拔线，等错误 toast 出现。
2. 从托盘菜单点「退出」（不要用 `taskkill //IM nut108-app.exe`，它只会隐藏窗口、租约仍被占用）。
3. 期望：**3 秒内**进程消失（任务管理器里 `nut108-app.exe` 与 CDP 9223 都应断开），随后 `nut108 probe` 能连上（租约已释放）。修复前这一步会一直挂住，只能按 PID `//F` 强杀。

**原生文件对话框**（Tauri 宿主，不是浏览器预览）：

1. 配置方案页 →「导入」：应弹 Windows 打开文件对话框（默认过滤 `.json`），取消时什么都不发生。
2. 选中方案 →「导出 JSON…」：应弹另存为对话框，默认文件名 `<方案名>.json`。
3. 「从文件恢复…」：应弹打开对话框，选中备份后走 restore 流程。
4. 浏览器预览（`localhost:1420`）里这三个按钮仍是弹窗填路径——mock 环境没有原生对话框，属预期。

## 8. 性能与事件冒烟（可选，release）

- release 构建后再量 3D 首帧时间、p95 帧率、WebView2 进程树内存；纹理由 512² 降到 256²，理论省约 75% 显存。
- 观察 GUI 写进度 toast、`keymap-updated` 自动重读、`write-failed` 错误提示是否都正常到达（验证订阅链完整）。
- chunk 体积属构建产物：`Keyboard3D` 应约 224 KB（原 1037 KB），three 独立块约 813 KB，看 `pnpm build` 输出即可，无需真机。

## 9. HANDOFF 遗留真机项（未覆盖的另开一轮）

| 项                            | 做法                             | 期望                       |
| ---------------------------- | ------------------------------ | ------------------------ |
| 官方页面占用时取消弹窗零写帧               | 真机 + 浏览器同时开，点写入弹窗选「取消」         | `nut108 keymap diff` 无变化 |
| 1080p / 125% 缩放、键盘焦点与标签      | 缩放已用 CDP 三视口采样（见 HANDOFF §6）；真机只补 Tab 焦点环、`aria-label`、125% 下 3D 清晰度 | 无错位、焦点可见                 |
| release 占用与 5 分钟 CPU 曲线      | release 构建 + `typeperf` 采进程计数器 | 空闲回落、无句柄泄漏               |
| MSI（0.1.0）                | **已出包**：`release/0.1.0/`，SHA256 与属性见 0.1.0 的 Release 页面 | 剩：干净 Windows 安装/卸载实测 |
| 打包版 3D / cmd 窗口           | **已实测**：发布目录里的 exe 双击不弹 cmd（PE Subsystem=2）；CDP 过单页工作台（顶栏 + 3D 画布 + 底栏灯效栏 + 抽屉），3D canvas 正常、无 loading/回退 | 真机再确认一次 |

## 10. 记录模板（回填 m1b-results.md）

```markdown
## 12. 2026-11-30 修复轮真机复核

- 驱动工作区：14 文件未提交（HEAD `b5afdf6` + 本轮改动）
- 日期 / 连接方式 / 固件版本：

| 项 | 结果 | 证据 |
|---|---|---|
| 键位选中（2D/3D 边界键 + 物理按键） | | inspector 截图 / 按键输出 |
| RGB 记录隔离（读 1-3 后写记录 0） | | rgb dump --non-black |
| 写入失败 toast + restore diff=0 | | toast 截图 / keymap diff |
| reducedMotion 开关差异 | | 录屏或对照截图 |
| 3D 回退后重试 | | 截图 |
| 性能（release，若测） | | 数值 |
```

## 13. DFU 刷机验收（M8，2026-12-02 新增，待执行）

前置：USB 有线；`342D:DFA0` 已用 Zadig 绑 WinUSB；已 `nut108 keymap dump --out keymap.json`。
进 DFU 必须人工按 **`Fn` + 右 `Shift` + `Esc`** 热键（2026-12-08 真机结论：单按 Esc 无效，
不用拔线/断电），脚本无法代替。

| 步骤 | 命令 / 动作 | 期望 |
|---|---|---|
| 1 | `nut108 dfu keyboot` | 打印 Esc 原值；`%LOCALAPPDATA%\nut108\dfu-esc.json` 出现 |
| 2 | 按 `Fn` + 右 `Shift` + `Esc` | 键盘灯灭、设备断开 |
| 3 | `nut108 dfu status` | DFU 在线 1 台、app 不在 |
| 4 | `nut108 dfu info` | bootloader `0.4`、芯片 ID `0x3A50E980`（低 14 位 `0x2980`）、flash 大小合理 |
| 5 | `nut108 dfu backup --out before.bin` | 生成 `before.bin` + `before.bin.json`，SHA-256 打印一致 |
| 6 | `nut108 dfu flash <固件.bin> --sha256 <值> --yes` | 逐页进度到 100%，读回校验开，复位后 20 s 内回 app |
| 7 | `nut108 probe` | 固件版本与刷入一致 |
| 8 | `nut108 dfu restore before.bin --yes` | 再次回 app；`nut108 keymap diff keymap.json` **0 差异** |
| 9 | `nut108 dfu restore-esc` | Esc 恢复原值，`keymap diff` 仍 0 差异 |
| 10 | 官方交叉验证：`wb32-dfu-updater_cli -l`、`-U readback.bin -Z <len>` | 能枚举；读回内容与本工具备份一致（哈希相同） |

> **2026-12-02 实测：1–10 全过。** 备份 256 KiB / 0.5 s（`bc65304c…`），官方工具读回哈希一致；刷 69.0.3 共 268 页 / 5.3 s；整片恢复 1024 页 / 13.7 s；两次 `keymap diff` 均 0 差异；`restore-esc` 写回 0x29。细节见 `baseline/m8-dfu.md` §6。

失败分支：

- `打开 342D:DFA0 失败`：驱动不是 WinUSB / 被占用（官方 CLI 也会独占）。
- `芯片处于读保护`：先用官方 `-t` 解锁（整片擦除），再重跑；本项目不自动写选项字节。
- 刷完停在 DFU：`nut108 dfu reset`；仍不行拔插 USB 后重试，必要时 `dfu restore before.bin --yes` 回滚。
- 刷后键位丢了：`QK_BOOT` 会清动态键位，`nut108 keymap apply keymap.json` 写回。

## 11. 坑速查

- hidapi 写 **33 字节**（首字节 `00` 是 report id）；WebHID 按 `usagePage === 0xFF60` 选设备。
- RGB 写 `[S,H]`；只有记录 0 物理生效。固件 69.2.0+ 有上色层（`0x2F`），动态灯效/律动不会改锁定键；老固件仍会被动态灯效覆盖，验色先切静态效果。
- GUI 独占设备时 CLI 全部命令都 `device-busy`——备份必须在开 GUI 前做，交叉核对必须在关 GUI 后做。
- `generate_context!` 编译期要 `web/dist` 存在；debug 走 devUrl，验打包资源要 `--release`。
- 方案会固化当时的错误：改错键要先恢复设备 → 重存方案 → 再应用。
- 托盘「退出」才结束进程；关窗只隐藏到托盘。测试强制收尾按 PID 用 `//F`。
- Bash 每次调用先 `export PATH=...`；后台服务随调用结束被杀，起服务与验证放同一次调用。
- WB32 DFU 不是标准 DFU/DfuSe（vendor class + bulk 端点），`dfu-util`/`dfu-core` 用不了；官方 `wb32-dfu-updater_cli` 与本项目都要求 WinUSB 独占。
- 官方 `-t -R -D` 里的 `-R` 不生效（`main.c` 只有一个 `mode` 变量，`-D` 覆盖了 `-R`），刷完停在 DFU 属正常；本项目把复位拆成独立步骤。
- 进 DFU 的 `QK_BOOT` 会触发 `eeconfig_disable()`，动态键位清零；刷前 dump、刷后 apply。
