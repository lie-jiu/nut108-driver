# 会话交接（2026-11-29）

> 新会话从这一页开始。本文只记**现状与入口**；决策过程见 [plan.md](plan.md)，官方事实见 [m1b-results.md](baseline/m1b-results.md)。

## 1. 现状一句话

**M0 / M1a / M1b / M2 / M3 全部完成**，**M4（ProfileStore + Tauri 四模块 GUI）未开始**。
runtime 自动重连 + CLI `watch` 已提交；提交/推送/工作区状态以 `git status` 为准，文档不记录易漂移的哈希。
测试全绿，MSVC 与 GNU、stable 与 1.92 四组组合、clippy 均通过。

## 2. 提交链（最新在前）

| 提交 | 内容 |
|---|---|
| `ca90c23` | M3 灯效读写、四记录 RGB、休眠；通道 3 整记录写回 0 差异 |
| `6f92533` | 宏控制码补 `SS_QMK_PREFIX`，播放验证通过 |
| `ebba976` | M2 宏 codec，实机写入读回一致 |
| `eb53bde` | 官方 WebHID 抓包与 hidapi 逐字节对拍一致 |
| `7d8b964` | M1b probe 与 keymap 读写，M2 键位编解码 |
| `b258856` | M1a fake transport、actor 写事务、文件租约 |
| `3674d58` | M0 基线、索引映射与工作区 |

另：最近一次为会话交接文档整理（`docs/HANDOFF.md` + 漂移修正）。

## 3. 已验证的真机事实（唯一权威：`baseline/m1b-results.md`）

| 项 | 结论 |
|---|---|
| 设备 | `342D:E554`，raw HID 接口 usage `0xFF60/0x61` |
| 固件 | VIA 协议 **12**、SignalRgb 分支、**5 层 / 16 宏 / 1380 字节** |
| 写帧 | hidapi 必须写 **33 字节**（首字节 `00` 是 report id），只写 32 字节固件回 `0xFF` |
| `0x21` | SignalRGB 固件上返回 `[21,00,00,00]`（GET_QMK_VERSION）；官方"厂商开关"撞号，v0.1 只读 |
| 键位 | 5 层 × 147 读通；`--force` 重写第 0 层读回 diff=0 |
| 抓包 | 官方 WebHID 与 hidapi 的 16 个事务逐字节一致 |
| 收尾 smoke | 拔插、真机双进程租约、官方页面占用（只读）均通过；页面开启时写入冲突风险保留；**actor 内自动重连已实现并真机通过**（rev=2→3→4），见 `baseline/m1b-results.md` §8.2 |
| 宏 | 控制码必须带 `0x01` 前缀（`01 01` tap / `01 04` delay）；播放验证通过，中文 IME 会吞 Enter |
| 灯效 | 通道 3：效果 45 / 亮度 127 / 速度 175 / H4 S0；固件量化，读回校验容差 ±4 |
| 休眠 | `08 00 01` = 7 分钟 |
| RGB | 单格读记录 0–3 都支持；批量读 `08 00 04` ≤26 字节且**只对记录 0 生效**；写入只允许记录 3，字节序 `[S,H]` |
| 副作用 | 灯效测试把亮度 127→125、S0→4（固件量化），肉眼无差别 |

## 4. CLI 速查

```bash
nut108 probe [--json]
nut108 keymap dump --out <file> | apply <file> [--layer N] [--dry-run] [--force] | diff <file>
nut108 macro dump [--out <file>] [--raw] | apply <file> [--dry-run] [--force] | reset --yes
nut108 light status | set [--effect] [--brightness] [--speed] [--hue] [--sat] [--save]
nut108 rgb dump [--record 0..3] [--out] [--non-black] | set --row --col --hue --sat [--save] | fill --hue --sat [--save]
nut108 sleep get | set <minutes>
nut108 raw "08 00 03 00 00 00"          # 任意帧诊断，不校验命令号
nut108 watch [--interval-ms 500] [--heartbeat-ms 2000]   # 长驻，看拔插/重连事件
```

所有可能写设备的子命令（含 `raw`）执行前向 stderr 输出一次官方页面占用提示（`--dry-run` 不提示）；CLI 无法检测 WebHID 句柄，两边同写会互相覆盖，仍需人工确认。

备份格式：`nut108.keymap/1`（键码名）、`nut108.macros/1`（动作 JSON）、`nut108.rgb/1`（格 HS）。

## 5. 门禁命令

```bash
export PATH="/c/Users/liejiu/.workbuddy/binaries/PortableGit/versions/1.2.0/usr/bin:/c/Windows/System32:/c/Windows:$PATH"
export PATH="$PATH:/c/Users/liejiu/.cargo/bin"
export PATH="/c/Users/liejiu/AppData/Local/Microsoft/WinGet/Packages/BrechtSanders.WinLibs.MCF.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe/mingw64/bin:$PATH"  # 仅 GNU 目标需要
cargo +stable-x86_64-pc-windows-msvc fmt --all --check
cargo +stable-x86_64-pc-windows-msvc clippy --workspace --all-targets -- -D warnings
cargo +stable-x86_64-pc-windows-msvc test --workspace --locked
cargo +1.92.0-x86_64-pc-windows-gnu test --workspace --locked   # MSRV
cd web && pnpm typecheck && pnpm build
```

## 6. 剩余项与下一步

**M1b 已全部完成**（2026-11-29 19:17 真机拔插通过：`Disconnected rev=2` → `Connecting rev=3` → `Ready rev=4`，等待期间不刷事件），见 `baseline/m1b-results.md` §8.2。自动重连由 `ReconnectPolicy` + `TransportProvider` + 只读心跳实现，6 个 fake 用例兜底。
保留风险：官方页面开着时**未做写入验证**，CLI 文件租约不覆盖 WebHID 句柄。CLI 已在所有可能写入的路径（含 `raw`）输出提示；GUI 仍需在写入前弹窗提示关闭官方页面，且取消时零写帧（M4）。

**M4 前置清单（启动前逐项确认，口径以 plan.md §10 为准）**

| 项 | 状态 | 说明 |
|---|---|---|
| 真机 M2/M3 核心回归 | 已有证据 | 整层改键写读回 diff=0（`m1b-results.md` §4）、通道 3 全 147 格写读回 diff=0（§7.3）；若要重跑按这两节命令复现 |
| 配置路径与文件锁 | 已定案 | `%LOCALAPPDATA%\nut108`；设备租约与 ProfileStore 是两把独立锁，不可合并 |
| 官方 JSON 降级导入 | 已定案 | 扁平 `{key}` 数组识别为「仅键位」Profile，缺失字段按当前设备与默认 schema 补齐并标注来源 |
| RGB 4 通道备份边界 | 已定案 | 记录 0 可批量读；记录 1/2/3 必须逐格读 `08 00 03` |
| 3D 索引口径 | 已定案 | 渲染 109 键 + 21 侧灯锚点（130 逻辑灯）；147 是 RGB 矩阵槽位，不是键数 |
| sRGB / WebGL 失败矩阵 | **未验证** | 移植 VIA `keycap.tsx` 时显式 `SRGBColorSpace`；补上下文丢失、加载失败、低性能回退 |
| 前端 lint / test 门禁 | **未接入** | M4 落地前补 test/lint 并进 CI，至少覆盖索引映射与 2D/3D 状态一致 |
| 官方页面写入冲突真机验证 | **未做** | M4 验收补：取消弹窗零写帧、关闭页面后写入读回一致 |

**下一步**：① 清掉上表两个「未验证/未接入」；② ProfileStore 与 CLI `profile`/`--portable` 同步落地；③ Tauri 四模块 GUI 接 actor（3D 键盘覆盖 109 键 + 21 锚点，WebGL 失败回 2D，`web/` spike 只复用渲染层）。

## 7. 坑清单（别重复踩）

- hidapi 写 33 字节；WebHID 必须按 `collections[].usagePage === 0xFF60` 选设备，否则 `sendReport` 抛 `NotAllowedError`。
- 抓包 `cmd` 字段：tx 取 `hex[1]`，rx 取 `hex[0]`。
- 宏缺 `SS_QMK_PREFIX` 时输出 `120|`；IME 中文状态吞 Enter，不是字节错。
- RGB 写 `[H,S]` 会读回互换，必须 `[S,H]`；设备原样存储。
- 灯效读回量化（127→125、S0→4），严格相等会误报。
- `File::try_lock()` 命中 Rust 1.89+ std 固有方法，fs4 trait 被遮蔽 → 直接用 std。
- 设备租约 identity 必须用 `VID:PID`，不能用 HID 路径：路径随拔插/换口变化，按路径加锁会让两个进程各持一把锁、同时打开同一台键盘。
- 心跳只在 `Error::Transport` 时判掉线；超时可能只是官方页面把响应读走，误判会让 GUI 反复闪断。
- RGB `(5,6)` 特判：官方 `setKeyColor` 会连带写 `(4..8,6)` 五格并保存，M1b 未实测；M4 逐键上色前必须定案照抄与否，不要凭猜测实现。
- 官方「其他」页 `0x21` 是 SignalRGB 的 `GET_QMK_VERSION`，v0.1 只做只读识别，不提供写开关。
- TS 7 移除 `baseUrl`；three 的 `Color.set()` 不认空格分隔的 `hsl()`，用 `setHSL`；`InstancedMesh` 首次 `setColorAt` 后要 `material.needsUpdate`。
- 本机 Bash 每次调用需先 `export PATH=...`（见上文），否则连 `ls` 都没有。

## 8. 文档地图

| 文件 | 用途 |
|---|---|
| [plan.md](plan.md) | 决策、架构、里程碑定义、状态看板（进度只在此表维护） |
| [baseline/m1b-results.md](baseline/m1b-results.md) | 真机全部实测结论与未决项 |
| [baseline/official-web-driver.md](baseline/official-web-driver.md) | 官方命令矩阵、灯效表、宏编码、错误文案 |
| [baseline/trace-format.md](baseline/trace-format.md) | trace 格式与对拍方法 |
| [baseline/layout-derivation.md](baseline/layout-derivation.md) | 147/230/130/109/21 的推导 |
| [baseline/m1b-runbook.md](baseline/m1b-runbook.md) | 新设备接入的操作手册 |
| [baseline/sources.md](baseline/sources.md) | 上游 URL + commit + SHA256 |
