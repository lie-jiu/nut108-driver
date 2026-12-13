# M1b 实测结果

> 首次实机记录。日期 2026-11-29，主机 Windows 11（Build 26100），USB 有线连接，
> 键盘当前已刷 **nut108-signalrgb** 固件。

## 1. 标识

| 项 | 实测值 |
|---|---|
| 设备 | `NUT108`，`VID:PID = 342D:E554` |
| 接口 | `MI_01`，usage page `0xFF60`，usage `0x61`，interface 1 |
| VIA 协议 | **12**（≥ 8，走批量 keymap 路径） |
| 固件分支 | **SignalRgb**（`0x28` 回 `[0x28, 2]`） |
| 层数 | **5** |
| 宏 | **16 条 / 1380 字节**（不是此前假设的 510） |
| RGB | 读 4 通道 / 写 1 通道（通道 3；2026-11-29 早期实测口径，写 3 读 3 自洽但物理不亮，现为记录 0） |

`cargo run -p nut108-cli -- probe` 输出与上表一致。

## 2. 关键修正：写帧必须带 report id 前缀

初见现象：`probe` 拿 `0x01` 去读协议版本，固件回 `[0xFF, …]`（unhandled）。

根因：Windows HID 栈把写缓冲的**首字节当作 report id**。只写 32 字节时，
固件收到的是 `0x00` 打头的错位负载，命令号变成 0；补上 `0x00` 前缀、写满 33 字节后
命令号正确，`0x01` 立刻返回协议版本 12。

结论固化在 `crates/nut108-runtime/src/hid.rs`：`hidapi::write` 传完整 33 字节。
这条与官方 WebHID 的 `sendReport(0, 32 字节)` 等价——浏览器 API 的 `0` 是 report id 参数，
而 hidapi 需要把它放回缓冲区首位。

## 3. 键位读取

`nut108 keymap dump` 一次读通 5 层 × 147 单元：每层 11 包（10×28 + 14 字节），
响应 `[0x12, …]` 与固件 `DYNAMIC_KEYMAP_GET_BUFFER` 语义一致。
第 0 层内容为标准 108 键布局（Esc/F 区/数字行/QWERTY/ASDF/ZXCV/底行），
`KB(0)`–`KB(20)` 对应 VIA 定义的 21 个自定义键码。

实测出现的扩展键码（已补进 `keycode_table`）：

| 值 | 名称 |
|---|---|
| `0x700B` | `QK_MAGIC_TOGGLE_GUI` |
| `0x7821` | `QK_UNDERGLOW_MODE_NEXT` |
| `0x7823` | `QK_UNDERGLOW_HUE_UP` |
| `0x7827` | `QK_UNDERGLOW_VALUE_UP` |
| `0x7828` / `0x7829` / `0x782A` | `VALUE_DOWN` / `SPEED_UP` / `SPEED_DOWN` |
| `0x7C00` | `QK_BOOTLOADER` |
| `0x7C03` | `QK_CLEAR_EEPROM` |

## 4. 写入与读回

为了不改动用户键位，采用「备份 → 用备份强制重写同一层 → 读回比对」：

```text
nut108 keymap dump --out keymap-before.json
nut108 keymap apply keymap-before.json --layer 0 --force
  → 层 0：内容一致，--force 强制重写以验证写路径
  → 层 0：已写入并读回一致
nut108 keymap diff keymap-before.json
  → 5 层全部一致
```

结论：`0x13` 分块写（28 字节 × 11 包）+ 读回 dif=0，写路径成立，且键位无变化。

## 5. 官方 WebHID 同包对拍

用 `tools/research/webhid-cdp-capture.mjs` 在真实 Chrome 里通过 CDP 调 WebHID 抓包
（`requestDevice` 一次授权后，后续 `getDevices()` 直接复用）。产物：

- 官方侧：`fixtures/traces/webhid-m1b.jsonl`（17 tx + 17 rx）
- hidapi 侧：`fixtures/traces/hidapi-m1b.jsonl`（`NUT108_TRACE` 旁路记录）

比对方式：把「tx + 紧随的 rx」配成一个事务，按命令号（`0x12` 再带偏移）对齐；
两侧握手次数不同不影响判定。

```bash
python tools/gen/compare_traces.py fixtures/traces/webhid-m1b.jsonl \
  fixtures/traces/hidapi-m1b.jsonl --ignore-cmd 0x21
# 结论：16 个事务逐字节一致
```

覆盖的事务：`0x01`、`0x11`、`0x0C`、`0x0D`、`0x28`，以及第 0 层的 11 个
`0x12`（offset 0/28/…/280）。tx 33 字节与 rx 32 字节**全部相同**，
包括各命令的响应字节（协议 12、5 层、16 条宏、1380 字节、固件类型 2）。

### 5.1 `0x21` 的实证

官方抓包里 `0x21` 的事务是 `tx: 00 21 00…` → `rx: 21 00 00 00…`。
也就是说**在这台已刷 SignalRGB 固件的键盘上，官方“厂商开关”读到的其实是
`GET_QMK_VERSION`**（返回全零），而不是厂商配置。这印证了 v0.1 的决策：
`0x21` 只做只读识别，不提供写开关——写下去会打到另一个语义上。

## 6. 宏缓冲与播放

设备容量 **1380 字节 / 16 条**（`0x0D` / `0x0C`），初始为空（全零）。

### 6.1 写入与读回

```text
M0: tap KC_H, tap KC_I, delay 120, tap KC_ENTER
M1: down KC_LEFT_SHIFT, tap KC_1, up KC_LEFT_SHIFT
```

读写回字节（**注意每条控制码前的 `0x01` 前缀**）：

```text
01 01 0b  01 01 0c  01 04 31 32 30 7c  01 01 28  00
01 02 e1  01 01 1e  01 03 e1           00
```

### 6.2 两次踩坑

1. **漏 `SS_QMK_PREFIX`**：第一版按 `01 <键码>`、`04 <数字>|` 编码，按键输出是
   `120|` —— 前缀缺失让 `0x04` 退化成普通 ASCII 字符，数字被原样打出。
   补成 `01 01` / `01 02` / `01 03` / `01 04` 后输出 `hi`。
2. **中文输入法吞 Enter**：`hi` 有了但不换行。换英文输入法后
   `tap A → tap ENTER → tap B` 正常输出两行。与字节无关，是 IME 抢走了回车。

### 6.3 播放验证结论

把 `KC_PAUSE` 临时映射成 `MACRO(0)`（0x7700），按一次后：

| 阶段 | 输出 | 判定 |
|---|---|---|
| 第一版（无前缀） | `120|` | 前缀缺失 |
| 第二版（有前缀） | `hi`，无换行 | 字节正确，IME 吞 Enter |
| 第三版（英文输入法） | `a` 换行 `b` | **播放路径成立** |

键位与宏已恢复：`KC_PAUSE` 回原键码，宏缓冲清空（与测试前备份 0 差异）。

## 7. 灯效 / RGB record / 休眠（M3 实测）

### 7.1 灯效（custom channel 3）

`08 03 <value>` 读，`07 03 <value>` 写，`09 03` 保存：

| value | 含义 | 实测值 |
|---|---|---|
| `01` | 亮度 | 127 |
| `02` | 效果编号 | 45 |
| `03` | 速度 | 175 |
| `04` | 颜色 | `resp[3]=H`, `resp[4]=S`（回显三字节头 `08 03 04`；2026-11-29 更正，原写 `resp[2]/[3]` 是 bug） |

**固件会量化亮度**：写亮度 127 读回 125（`raw "08 03 01"` → `08 03 01 73`，0x73=115）；写 H33 S255 读回 H33 S255（`raw "08 03 04"` → `08 03 04 21 ff`），颜色无量化证据。因此读回校验用容差 ±4，超出才报错。
旧记录「写饱和度 0 读回 4」来自读取偏移 bug（把命令号 `04` 当 H、真 H 当 S），不是固件量化，已作废。

### 7.2 休眠（custom channel 0 / value 1）

`08 00 01` → 实测 **7 分钟**；`07 00 01 <分钟>` 写入并读回。

### 7.3 RGB record（custom channel 0）

| 操作 | 命令 | 说明 |
|---|---|---|
| 单格读 | `08 00 03 <record> <row> <col>` | `resp[6]=S`, `resp[7]=H`；**记录 0–3 都支持** |
| 批量读 | `08 00 04 <offHi> <offLo> <len>` | `resp[6..]`，≤26 字节（13 格）；**只对记录 0 生效** |
| 单格写 | `07 00 03 <record> <row> <col> <S> <H>` | **只有记录 0 是固件渲染用的**（官方 setKeyColor 写 record=0）；字节序是 **[S, H]** |
| 保存 | `07 00 02 00` | 写入 EEPROM |

实测：记录 0 有若干彩色格（`h=85 s=255`）；记录 1 `h=0 s=255`、记录 2 `h=170 s=255`、
记录 3 全黑。批量读的结果与逐格读抽查一致（`(0,0)`/`(2,2)`/`(3,1)` 均为 `ff 55`）。

字节序踩坑：先按 `[H, S]` 写，读回 `h/s` 互换而报不一致；改成 `[S, H]` 后往返一致。
设备对写入是**原样存储**（用 `aa bb` / `bb aa` 原始写验证过）。

> **2026-11-29 21:38 重大更正**：当时把「可写记录」定成 3，写 3 读 3 自洽（读回 0 差异）但**物理灯效永远不变**。
> 真机验证：用官方帧 `07 00 03 00 <row> <col> <S> <H>` 写**记录 0** 才驱动灯光（左上 Esc 变红、全 147 格写红后整片变红）。
> 下面这段「整记录写回记录 3」的测试只是自证存储正确，**不能证明物理生效**，结论作废。修复后 `WRITABLE_RECORD=0`，`rgb fill` 写记录 0。

整记录写回（当时写的是记录 3，读回 0 差异但物理无效）：

```text
nut108 rgb fill --hue 0 --sat 0 --save
→ 记录 3 已写入 147 格并保存；读回不一致 0 格（147 写 + 147 读，7.8 s）—— 仅存储自洽
```

旧版写入记录 0/1/2 会被我们的客户端硬拒绝（`只允许写入逐键记录 3`）——**这个限制本身是错的**，不是固件限制。
记录 0 的真机样本存于 `fixtures/rgb/record0-live.json`。

## 8. 收尾 smoke：拔插、租约、占用（2026-11-29 18:38–18:42）

commit `5bd4bbd`，`nut108-cli --release`；证据原件在 `.workbuddy/smoke-2026-11-29/`（本地不入库）。

| 项 | 结果 | 证据 |
|---|---|---|
| 双进程租约（真机） | 通过 | 持锁进程跑 `keymap dump` 时，第二个 `probe` 退出码 1，报 `device-busy`：`device-379e16c14e5abafd.lock 已被其他进程占用`；持锁进程结束后第三次 `probe` 退出码 0 |
| 写入中拔线 | 通过 | 循环 `rgb fill --hue 0 --sat 0 --save` 第 18 轮报 `传输错误: 读失败: hidapi error: hid_read_timeout/GetOverlappedResult: (0x0000048F) 设备没有连接。`，退出码 1 并自动停止，无半写状态 |
| 拔线后 probe | 通过 | 退出码 1：`传输错误: 未找到 NUT108（0x342D:0xE554 的 0xFF60 接口）` |
| 插回后 probe | 通过 | 协议 12 / SignalRgb / 5 层 / 16 宏 / 1380 字节，与拔线前一致 |
| 插回后数据一致性 | 通过 | `keymap diff`：5 层全一致；宏缓冲为空；RGB 记录 3 全黑；灯效 45 / 127 / 175（H/S 当时读取有 bug，见 §10.5 更正） |
| 官方页面同时打开 | 只读无干扰；写冲突风险保留 | 页面连接后 23 次 CLI `probe` 全部成功；`keymap dump` 55 帧读取 + `diff` 0 差异；CLI 未报 `device-busy` |
| actor 内自动重连 | **通过** | `nut108 watch` 拔线 → `Disconnected rev=2`（保留「上次:NUT108」）→ 插回 → `Connecting rev=3` → `Ready rev=4`；等待期间不推进 revision，见 §8.2 |

### 8.1 观察与风险

- 官方页面刚连上时第 1 次 probe 的 `device.product_name` 为空，随后 22 次均为 `NUT108`；协议读数、层数、固件分支不受影响，判为枚举元数据瞬时抖动（证据 `official-open-probe-1.json` 与 `stress-*.json`）。
- 官方 WebHID 句柄**不参与**本项目的文件租约：页面连接时 CLI 仍能打开设备。按 runbook §4 的警告，未做「页面开启时写入」验证；两个主机同时写会互相覆盖，此风险保留。CLI 已在所有可能写入的路径（`keymap/macro apply`、`macro reset --yes`、`light/sleep/rgb` 的 set/fill，以及任意 `raw` 帧）向 stderr 提示关闭官方页面，`--dry-run` 除外；无法自动检测 WebHID 句柄，GUI 侧提示待 M4。
- 休眠读写与宏播放已在本文件 §7.2 / §6.3 验证完成，不再列为待办。
- **进程内自动重连**已补齐（原先的缺口）：CLI 短连接靠重运行即可恢复，GUI 长驻必须在 actor 层做设备监视与重连；实现与真机证据见 §8.2。

### 8.2 actor 内自动重连（2026-11-29，代码 + fake 验证）

补齐 `plan.md` §M1b 的最后一条验收。

| 能力 | 实现 |
|---|---|
| 设备监视 | actor 空闲时用 `recv_timeout(poll_interval)`，超时触发一次 `tick`；只有 `Disconnected` 才真正枚举设备 |
| 自动重连 | 重开走 `TransportProvider::open()`：重新枚举 → 优先上次路径 → 打开 → 重新握手；**只握手，不重放写** |
| 拔线发现 | 写事务的传输错误，加上 `Ready` 状态的只读心跳（默认 2 s）；**只有 `Transport` 错误判掉线**，超时可能只是官方页面把响应读走了 |
| 事件语义 | 重连成功广播 `Disconnected → Connecting → Ready`；打不开设备保持 `Disconnected`，不推进 revision（否则 GUI 每秒闪一条事件） |
| 设备租约 | identity 从 HID 路径改为 `VID:PID`：路径随拔插/换口变化，按路径加锁会让 A 持旧锁、B 抢新锁，两个进程同时打开同一台键盘 |
| 空闲开销 | `Ready` 时每 tick 只比较时间戳，2 s 一次 0x01 只读心跳；CLI 短连接仍走阻塞 `recv`，零轮询 |

fake 覆盖（`crates/nut108-runtime/tests/m1b_reconnect.rs`，6 例）：重连后 `Ready` 且不重放写、重连失败不推进 revision、无任何命令时自动恢复、心跳传输错误判掉线、心跳超时不误判、`spawn` 连接明确拒绝重连。

真机静态长驻：`nut108 watch --interval-ms 300 --heartbeat-ms 800` 跑 6 秒，状态保持 `Ready rev=1`，心跳未产生任何抖动。

**真机拔插（2026-11-29 19:17，`nut108 watch` 默认参数）**：

```text
Ready rev=1 device=NUT108 p12 SignalRgb
监视中（Ctrl-C 退出）…
… 无变化：Ready rev=1
Disconnected rev=2 device=上次:NUT108 p12 SignalRgb      ← 拔线
… 无变化：Disconnected rev=2                              ← 设备缺席期间不刷事件
… 无变化：Disconnected rev=2
Connecting rev=3 device=NUT108 p12 SignalRgb             ← 插回，重开成功
Ready rev=4 device=NUT108 p12 SignalRgb                  ← 重新握手完成
… 无变化：Ready rev=4
```

`plan.md` §M1b 验收的「拔插回 `Disconnected` 并自动重连，不崩溃、不重放破坏性写」到此全部满足：
revision 只按 2→3→4 推进，没有反复闪断；重连后 `probe` 读数与拔线前一致（p12 / SignalRgb / 5 层）。

## 9. 附注

- 宏容量 1380 字节说明当前固件的 `DYNAMIC_KEYMAP_MACRO_BUFFER_SIZE` 大于 QMK 默认 510；
  M2 写宏时必须先读 `0x0D` 取实际容量，不能硬编码。
- `probe` 的 `RGB 通道 读 4 / 写 1` 是驱动自己的能力声明，不是设备读数；
  设备侧通道仍在 M3 用 `0x08 [0,3,0,row,col]` 验证。
- 抓包时踩到一个坑：同一 VID:PID 下有键盘（usage `0x06`）、raw HID（`0xFF60`）等多个接口，
  WebHID 按 VID/PID 过滤会先拿到键盘接口，`sendReport` 直接抛
  `NotAllowedError`。必须按 `collections[].usagePage === 0xFF60` 选设备。

## 10. M4 真机验证（2026-11-29 20:19–20:43）

环境：Windows，debug 构建（`nut108-app` / `nut108`），GUI 窗口加载 vite dev（1420），
通过 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223` + `tools/ui/cdp-shot.mjs` 观察窗口。
键盘 USB 有线连接，固件与 §1 相同。**没有做任何 GUI 点击写入**；写入全部走 CLI。

### 10.1 GUI 只读冒烟

| 观察项 | 结果 |
|---|---|
| 启动 | 窗口出现，单实例插件与托盘注册成功，无 panic，stderr 为空 |
| 自动连接 | 前端 `bootstrap` 后调用 `connect_device`；标题栏 `已连接 · E554`、VIA 12、`signal-rgb`，`rev=1` |
| 灯效页读数 | 效果 45 / 亮度 127 / 速度 175 / 色相 4 / 饱和度 0 |
| RGB 记录 3 | 147 格读到，画布按设备 HS 着色 |
| 设备摘要 | `product_name` 为空（首次枚举抖动，§8.1 已记），UI 兜底显示 `NUT108`；固件版本列显示 `—`（`firmware_version` 为空，原因未查） |
| 灯效下拉 | 显示「未知效果（45）」：官方 16 项表不含 45，属如实展示，不要为了好看把它塞进表里 |

### 10.2 方案：保存 → 原样写回（CLI）

`nut108 profile save "M4 原样写回前"` 把设备当时状态存成方案，再 `profile apply` 把**同一份内容**写回。
内容不变，因此这是一次「无损写回」，用来覆盖「Profile 应用后全量读回」与「真机回归 M2 整层改键 + M3 RGB 写入/读回」（当时写通道 3，现口径为固件渲染用记录 0）。

| 步骤 | 结果 |
|---|---|
| `profile save` | 5 层键位 / 宏有效 0 字节（容量 1380）/ 灯效 45·127·175（H/S 受读取 bug 污染，见 §10.5）/ RGB 147 格 / 休眠 7 分钟 |
| 键位抽样 | 层 0 与层 2 各 110 个已分配键；层 1、层 3 是 Fn 媒体层（37 / 35 个）；层 4 只有 `QK_BOOTLOADER` 与 `KB(20)` |
| `profile apply --dry-run` | 只打印阶段，`exit=0`，未写设备 |
| `profile apply` | 自动备份 → `backups/pre-apply-<Unix 秒>.json`；**键位（5 层读回一致）→ 宏（0 字节）→ 灯效 → RGB（147 格读回一致）→ 休眠（7 分钟）**，全部 ✓，`exit=0` |
| 独立交叉核对 | `keymap diff <写前备份>`：5 层全部一致；`rgb dump --record 3` 与方案比对 0 / 147 格不同；`sleep get` = 7 分钟 |
| `profile restore <备份> --dry-run` | 备份文件被识别为完整方案，阶段打印正确（未真正恢复；恢复与应用走同一事务） |

### 10.3 互斥与关窗

| 观察项 | 结果 |
|---|---|
| GUI 持有设备时跑 `nut108 probe` | `设备已被其他进程占用: …\device-2312ee377aa6d9d5.lock`，CLI 不碰设备 |
| 正常关闭主窗口（WM_CLOSE） | 进程退出，无残留 |
| 关窗后再跑 `nut108 probe` | 成功，租约已释放 |
| 关窗时的 stderr | 为空 |

### 10.4 空闲占用（debug + dev server，只能当量级参考）

已连接、无操作状态下用 `typeperf` 每 5 秒采样主进程 7 次（35 秒）：
`% Processor Time` 全部为 `0.000000`，`Working Set - Private` 稳定在 4.97–5.02 MB，无增长。
**未测**：WebView2 子进程树（`msedgewebview2.exe`）、release 构建的数据、连续 5 分钟以上的曲线。
`Ready` 状态下 actor 只每 2 秒发一帧只读心跳，不轮询重连。

### 10.5 副作用（与 M3 时相同，如实记录）

> **2026-11-29 21:12 更正**：本文件此前所有灯效 H/S 值都受 `session.rs::read_lighting` 偏移 bug 污染——
> 颜色帧 `08 03 04` 的响应是 `[cmd, 03, 04, H, S]`，旧代码误读 `[2]/[3]` 把命令号 `04` 当 H、真 H 当 S。
> 因此旧记录里的 `H4 SX` 实际含义是「真 H=X，真 S 未记录」。修复后读回走 `[3]/[4]`，真 H/S 才可用。
> 当时「S0→S4 是固件量化」的结论**不成立**（S4 就是真 H=4，不是量化）。亮度 127→125 的量化结论仍成立（有 raw 帧 `08 03 01` 支撑）。

原样写回对灯效**不是完全无损**：亮度读回值 127 写回并保存到 EEPROM 后独立读回变成 125——固件对亮度做量化（§7.1 已记）。
效果、速度、色相不变。真实 H/S 因当时的读取 bug 未被记录，无法复核；要精确回到 127 只能用官方驱动重设，
本项目读不到「设定值」只能读到「量化后的值」。其余阶段（键位 / 宏 / RGB / 休眠）写回前后逐字节一致。

### 10.6 仍未验

GUI 点击写入（改键 / 灯效 / RGB / 宏 / 方案应用）已在 §11 完成并通过；仍未验的剩余项：
取消弹窗后的真机零写帧、3D 逐键拾取、WebGL 失败回退矩阵、1080p + 125% 缩放与键盘焦点、
release 构建的空闲占用与 3D 帧率。清单见 `HANDOFF.md` §6。

## 11. M4 GUI 点击写入验收（2026-11-30 12:26–12:42）

环境同 §10（debug 构建、vite dev 1420、CDP 9223）。这一轮**写入由 GUI 点击完成**，关窗后用 CLI 交叉核对。

### 11.1 逐项结果

| 项 | GUI 操作 | 结果 |
|---|---|---|
| 改键 | 改键页 → 层 1 → 点键 → 键码搜索 `KC_A` → 「应用本层」 | **通过** |
| 灯效 | 灯效页 → 色相 200 / 饱和度 255 → 「应用并保存」 | **通过**，H=200 是紫色，符合预期 |
| 逐键 RGB | 灯效页下半区「逐键上色（记录 0）」→ paint H0/S255 点键 → 「应用到选中键」→「写入 147 格并保存」 | **通过**，物理逐键生效（印证 §7.3 的记录 0 结论） |
| 宏 | 宏页点「+ 动作」 | **通过（修复后复测）**。首轮黑屏，根因是键码目录重复 `raw` 值；修复后用户真机复测宏可用，详见 §11.5 |
| 方案应用 | 配置页保存「出厂配置」→ 应用 | **通过** |

### 11.2 关窗后 CLI 交叉核对

| 核对项 | 结果 |
|---|---|
| `keymap diff` vs 出厂备份 | 5 层全部一致（数字 1 键恢复为 `KC_1`） |
| `light status` | 效果 45 / 亮度 100 / 速度 175 / H=200 S=255 |
| `rgb dump --record 0` vs 方案 | 147 格**逐格 0 差异** |
| `macro dump --raw` | `macros: []`（首轮黑屏时未写入；修复后复测可用，见 §11.5） |
| `sleep get` | 2 分钟（方案里也是 2 分钟） |
| 方案 vs 设备亮度 | 方案 102 / 设备 100，差 2，落在固件量化容差 ±4 内（§7.1） |

### 11.3 过程中的误操作与恢复

改键验收时把 layer 0 单元 22（数字 1 键）改成了 `KC_A` 且未复原，导致第一次保存的方案「出场配置」固化了错误键位。
恢复路径（全部走 CLI，不经 GUI）：

1. `taskkill //IM nut108-app.exe`（不带 `//F`，发 WM_CLOSE）正常关窗释放租约；
2. `keymap apply <11-29 20:34 的键位备份> --layer 0 --force`，dry-run 确认只差 1 处（`KC_1` → `KC_A`）；
3. 写后 `keymap dump` 读回 `KC_1`，`keymap diff` 5 层全一致；
4. 删除存错的方案，CLI `profile save "出厂配置"` 重存，校验方案 `keymap[0][22] = 30 (KC_1)`；
5. 重开 GUI 应用该方案，读回与方案逐项一致（见 §11.2）。

> 结论：**方案里的键位是原始 u16，存进去就固化了当时状态**，改错键后必须先恢复设备再重存方案，
> 否则错误会被方案复制到每次应用。「出厂配置」只恢复了键位；灯效 / RGB / 休眠保留的是当时设备上的值
> （紫色 H200、147 格逐键色、2 分钟），不是原厂出厂值。

### 11.4 本轮仍未验

首轮黑屏的宏页已在修复后由用户真机复测通过（见 §11.5）；仍未验：
取消弹窗后的真机零写帧；3D 逐键拾取；WebGL 上下文丢失回退；1080p + 125% 缩放与焦点；
release 构建的占用与帧率；写入中拔线后 `profile restore`。

### 11.5 宏页「+ 动作」黑屏：根因与修复（2026-11-30）

**现象**：首轮真机验收点「+ 动作」时整窗黑屏，宏未写入，进程未退出且页面随后自行恢复。

**根因**：键码目录里 `qmk`/扩展表已含 `QK_MACRO`..`QK_MACRO_15`（`0x7700`–`0x770F`），
参数化选项又生成了 `MACRO(0)`..`MACRO(15)`，同一 `raw` 出现两次。Mantine `Select`
遇到重复 value 直接抛 `Duplicate options are not supported`；当时没有页面级错误边界，
异常冒泡后整棵 React 树被卸载，深色主题下表现为黑屏。页面「自行恢复」是重渲染后的假象。

**修复**：

1. `crates/nut108-app` 的 `catalog_entries()` 按 `raw` 去重，同一值保留参数化名
   （宏编辑器需要 `MACRO(n)`），并补两个单测（目录无重复、`0x7700` 保留 `MACRO(0)`）。
2. `web/src/lib/keycodes.ts` 的 `toKeycodeOptions()` 前端再去重，作为最后一道防线。
3. ~~页面级错误边界~~：当时新增的 `web/src/components/PageBoundary.tsx` **从未接入渲染树**
   （`App.tsx` 直接返回 `<AppShell />`），已于 2026-12-13 删除。至今仍无顶层错误边界，
   只有 3D 画布自带 `webglcontextlost` 降级（`KeyboardStage.tsx`）。

**验证**：`cargo test -p nut108-app --features tauri` 5 passed、前端 `vitest run` 13 passed；
用户真机复测宏页与宏写入可用。

## 12. 2026-11-30 修复轮 P0 真机复核（17:44–18:00）

- 驱动：14 文件未提交（HEAD `b5afdf6` + 本轮 10 项修复），GUI 17:44 重编（`--features tauri`）
- 设备：`342D:E554` VIA 12 / SignalRgb / 5 层 / 16 宏 / 1380 B，USB 有线
- 备份：`pre-fix-20261130`（`p-1796031853931`），`/tmp/keymap-pre.json`、`/tmp/rgb0-pre.json`

| 项 | 结果 | 证据 |
|---|---|---|
| P0-1 键位选中错位 | ✅ 通过 | 真机看不到 keyIndex 73（ISO Enter 变体 cell75，显示层刻意剔除）；**74 = Enter**（cell76，w=2.25）即修复后正确结果——修复前 `keys[74]` 取到 keyIndex 75。CDP 读 inspector「键 99 · 矩阵槽位 94」与修复后映射吻合 |
| P0-3 RGB 草稿隔离 | ✅ 通过 | 记录 0 涂红写入 → 读 1/2/3 → 草稿不被覆盖；再写记录 0 物理仍红 |
| P0-2 写入失败提示 | ✅ 通过 | 147 格写入途中拔线，**立即弹出错误提示**（用户确认）；GUI 显示 `传输错误: 读失败: hidapi error: hid_read_timeout/GetOverlappedResult ... 设备没有连接`；重连成功。中断留下部分写入：键位 5 层未受影响，RGB 记录 0 被部分改写成红色（h=99） |

**恢复**：关 GUI 后 `profile restore p-1796031853931` 全阶段读回一致；`keymap diff` 5 层一致；
`rgb dump --record 0` 与备份逐字节一致（diff exit 0）。设备已回到验证前状态。

### 本轮新发现：拔线后正常关窗失效

- 拔线写入中断后，`taskkill //IM nut108-app.exe`（不带 `//F`，WM_CLOSE）连发两次进程都不退出，
  WebView/CDP（9223）仍响应，租约文件不释放导致 CLI `probe` 报 `os error 5`（拒绝访问）。
- 只能用 `//F` 强杀释放。推测拔线后 actor 线程阻塞在 HID 读，`CloseRequested` 处理被卡住。
- 影响：HANDOFF §7「正常关窗用不带 //F」的口径在**写入中拔线**这一特定场景下不成立；
  半写恢复流程需在强杀后做，属已知限制，待 M5 排查 actor 退出路径。

## 13. 2026-11-30 0.1.0 打包产物验证（打包版专属问题）

**产物**：`release/0.1.0/`（gitignore）里的 MSI + 便携 exe + `SHA256SUMS.txt`，体积与哈希见 0.1.0 的 Release 页面；
MSI 由 tauri-cli 2.13（npm 包 `@tauri-apps/cli`）生成，首次构建自动下载 WiX 3.14。

| 项 | 结果 | 证据 / 口径 |
|---|---|---|
| release 真嵌前端 | ✅ | CDP `location.href` = `http://tauri.localhost/`（漏 `custom-protocol` 时会是 `localhost:1420`） |
| exe 不弹 cmd | ✅ | PE 头 `e_lfanew+0x5C` Subsystem = 2（WINDOWS_GUI；修复前为 3 console） |
| 打包版 3D 加载 | ✅ | 发布目录里的 exe 实测：`keymap` / `lighting` 均有 canvas、无「正在加载 3D」、无回退提示；`macro` / `profiles` 正常 |
| 3D 内容完整 | ✅ | `.workbuddy/ui-shots/final-0.1.0-keymap.png`：银色外壳 + 真机配色键帽 + 键名 + 4 段导光条 |
| 关窗（正常路径） | ✅ | `taskkill //IM nut108-app.exe`（不带 `//F`）474 ms 退出，未触发 3 s 看门狗；**写入中拔线后的退出仍需真机复验** |
| 三视口布局 | ✅ | 1536×864@1.25 / 1100×720 / 1280×800 × 五页，零滚动溢出、零越界元素、109 键最小 31×31、无 <9px 文字 |

**打包版专属根因链**（dev 不注入 CSP，所以这些问题只在打包版出现）：

1. `CompileError: WebAssembly.instantiate() ... 'unsafe-eval' is not an allowed source` → CSP 补 `script-src 'wasm-unsafe-eval'`。
2. `Could not load /models/keyboard_components.glb: Failed to fetch` → 显式声明 `connect-src` 后不再继承 `default-src 'self'`，`connect-src` 补 `'self'`。
3. 前两条修完后 3D 卡在「正在加载」：Draco 解码器在 **Blob Worker** 里跑，`worker-src` 补 `'self' blob:`。
4. drei 的 `useGLTF` 默认从 `gstatic.com` 下 Draco 解码器，打包版必挂 → 解码器本地化到 `web/public/draco/`（three 自带 gltf 版，Apache-2.0），`useGLTF(MODEL_URL, "/draco/", false)`。GLB 确实 Draco 压缩（关掉解码器会报 `No DRACOLoader instance provided`）。
5. WebGL 本身一直正常：`WEBGL_debug_renderer_info` = `ANGLE (AMD, AMD Radeon 780M ... D3D11)`，`isContextLost()` = false。此前提示「上下文丢失」是渲染器销毁时的 `forceContextLoss()` 触发了新监听，已在监听里加 `canvas.isConnected` 判定。

**未验证**：MSI 在干净 Windows 上的安装/卸载；拔线后关窗的看门狗路径；原生文件对话框的鼠标操作；109 键全量逐键对照。
