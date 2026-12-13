# 双进程架构重构：`nut108d` 守护进程 + 界面壳

> 更新：2026-12-06。目标版本 v0.4。状态：**P0–P4 全部落地，52 个命令全部转发到守护进程，
> `stub!` 桩已清零**；安装版实测见 §17.3。逐阶段记录见 §10–§17。
> 文档优先级：本文件只覆盖「进程拆分」这一件事；设备协议、写事务语义、律动算法仍以
> [plan.md](plan.md)、[business-logic.md](../business-logic.md) 为准，冲突时以那两份为准并回来修本文件。

## 0. 一句话结论

把今天「一个 Tauri 进程 = 窗口 + 设备 + 律动 + 托盘」拆成两个进程：

- `nut108d.exe`：常驻、无 GUI、不链接 Tauri / WebView2 / React / Three.js，独占设备与
  律动，持有托盘，写配置。
- `nut108-app.exe`：纯界面壳，只负责窗口与交互；关窗即**进程退出**。

两者用 **Windows 命名管道**上的带版本号 RPC 通信；界面所有状态从守护进程拉，重开窗口靠
一次 `session.bootstrap` 恢复，且**不重新读设备**。

### 0.1 现状盘点（为什么必须拆）

今天一个进程里同时跑着这些东西：

| 线程 / 组件 | 位置 | 职责 |
|---|---|---|
| Tauri 主线程 | `nut108-app/src/lib.rs` | win32 消息循环、托盘、WebView2 |
| actor 线程 | `nut108-runtime/src/actor.rs` | HID 串行、写事务、revision |
| forwarder 线程 | `commands.rs:742` | `Snapshot` → `device-state-changed` |
| rhythm 线程 | `commands.rs:1285` | WASAPI 采集 + 30 fps 推流 + 镜像帧 |
| led preview 线程 | `commands.rs:1079` | `0x2D` 回读 130 颗灯，30 fps / 1 Hz |
| tauri async runtime | `commands.rs:105` | `spawn_blocking` 跑所有阻塞命令 |
| WebView2 进程组 | 系统 | `msedgewebview2.exe` ×3–5，RSS 200–400 MB |

由此产生的四个问题，正好对应这次重构要解决的：

1. **关窗不等于退出**。`lib.rs:96-103` 的 `CloseRequested` 只 `prevent_close()` + `hide()`，
   WebView2 常驻。律动开着时整体 RSS 300 MB+，而用户「已经关掉了」。
2. **托盘绑死在窗口进程上**。托盘在 `lib.rs:125` 由 Tauri 创建，所以窗口进程不能真退；
   一旦真退，托盘、设备租约、律动全部消失。这是「关窗只隐藏」的根本原因。
3. **开机自启拉起一整个浏览器**。`autostart.rs:44` 写的是 `nut108-app.exe --autostart`，
   登录后要等 WebView2 起来、React 挂载、`get_bootstrap` 往返，才开始连设备。
4. **HID 阻塞能拖死窗口**。写事务卡在设备读时，主线程消息循环一起卡住（`baseline` 里
   「写入中拔线后 WM_CLOSE 失效需强杀」就是它）。现在的 `spawn_exit_watchdog()`
   （`lib.rs:114`）是给这个耦合打的补丁。

### 0.2 目标与非目标

| 项 | 目标 |
|---|---|
| daemon 常驻 RSS | ≤ 30 MB（无 WebView2） |
| 登录 → 设备就绪 | ≤ 1.5 s（`startup_mode=normal`，不启动 UI） |
| 关窗后界面进程占用 | 0（进程消失，任务管理器里没有） |
| 重开窗口 → 完整界面 | ≤ 300 ms，**不发一次 HID 读** |
| 律动在关窗期间 | 继续跑，帧率不掉 |

非目标：多设备并发；跨用户共享；TCP / WebSocket 监听（不出本机）；重写前端交互。

---

## 1. 进程职责边界

### 1.1 能力归属表

| 能力 | 归属 | 理由 |
|---|---|---|
| 设备枚举、握手、`device-*.lock` 租约 | daemon | 租约必须与 HID 句柄同生命周期 |
| 全部 HID 读写、写事务、读回校验 | daemon | 单一写者，actor 已经是串行的 |
| 音乐律动（WASAPI / FFT / 推流 / 镜像帧） | daemon | 与窗口可见性无关，关窗要继续 |
| `0x2D` 回读预览 | daemon | 与律动互斥，必须同进程调度 |
| `ProfileStore`（方案、备份、导入导出） | daemon | 文件锁 `LeaseKind::Profile` 已在 runtime |
| `settings.json`、HKCU Run 自启项 | daemon | 常驻进程持有唯一真相 |
| DFU（`nusb` 独占 + 重枚举） | daemon | 会打断设备会话，必须与 actor 同侧 |
| 系统托盘、托盘菜单 | daemon | 见 §4 |
| 窗口、WebView2、React、Three.js | UI | 可随时销毁 |
| 原生文件对话框（`tauri-plugin-dialog`） | UI | 拿到路径字符串再发给 daemon |
| 3D 相机、抽屉开合、选中键、滚动位置 | UI（localStorage） | 纯本机偏好 |
| 未提交的编辑草稿 | **daemon 代持** | 见 §3.4，UI 退出后要能恢复 |

### 1.2 硬边界（禁止清单）

- daemon **不得**依赖 `tauri` / `wry` / `webkit2gtk` / 任何 JS 运行时。允许依赖 `tao` +
  `tray-icon`，但只用于 Win32 消息循环与托盘图标，**永不创建窗口**（见 §4.1、§9.1）。
- daemon **不得**读取 `localStorage`、不得知道 DOM / 页面概念。
- UI **不得**打开 HID、不得读写 `settings.json` / `profiles/`、不得自己跑律动线程。
- UI **不得**缓存「设备真相」超过一个 `revision`；所有写操作必须经 daemon 转发。

### 1.3 文件与资源归属

| 资源 | 位置 | 写入者 |
|---|---|---|
| `settings.json` | `%LOCALAPPDATA%\nut108\` 或程序目录（`--portable`） | daemon |
| `profiles/*.json`、`backups/` | 同上 | daemon |
| `device-<hash>.lock`、`profile-<hash>.lock` | 同上 | daemon |
| `logs/nut108d.log` | 同上（新增，滚动 2 × 2 MB） | daemon |
| `logs/nut108-ui.log` | 同上（新增） | UI |
| 命名管道 `\\.\pipe\nut108-<sid>-<uhash>[-p]` | 内核对象 | daemon 创建，UI 连接 |

---

## 2. 通信协议设计

### 2.1 传输选型

**决策 D1：Windows 命名管道（`tokio::net::windows::named_pipe`），不用 TCP、不用
stdin/stdout、不用共享内存。**

| 候选 | 否决理由 |
|---|---|
| TCP `127.0.0.1:port` | 占端口、可能触发防火墙弹窗、本机其他进程可连 |
| stdin/stdout 管道 | 只能一对一，daemon 要同时服务多个客户端（UI + 诊断 + 未来 CLI） |
| 共享内存 + 事件 | 需要自定义同步协议，跨进程生命周期管理复杂，收益不抵复杂度 |
| gRPC / HTTP | 引入 hyper/tonic 一整套，二进制 +3 MB，帧开销对 30 fps 事件不划算 |
| `interprocess` crate | 不在当前 `Cargo.lock`，离线构建会失败 |

管道名：

```
\\.\pipe\nut108-<session_id>-<user_hash>[-p]
```

- `user_hash`：用户名（或 SID）的 `DefaultHasher` 十六进制，避免同机多用户互连。
- `-p` 后缀：便携版专用，安装版与便携版可同时运行（数据目录本来就不同）。
- 单实例：第一个实例用 `ServerOptions::first_pipe_instance(true)`；第二个 `CreateNamedPipe`
  直接失败 → 该进程立刻以 exit code 0 退出，不当第二份 daemon。
- 安全：默认 DACL = 创建者本人；设置 `reject_remote_clients`，不暴露给 SMB。

> 非 Windows 分支留 `tokio::net::UnixListener`，路径取 `NUT108_IPC` 环境变量，仅测试用。
> 项目 v0.1 起只发 Windows，这里只为了 `cargo test` 能在 CI 上跑通协议层。

### 2.2 帧格式

统一长度前缀，避免任何一方假设「一次 read = 一条消息」：

```
+-----------+--------+---------------------------+
| u32 LE    | u8 tag | payload (len 字节)        |
| len       |        |                           |
+-----------+--------+---------------------------+
```

- `len` = payload 长度，不含 4 字节前缀与 1 字节 tag。
- 硬上限 `MAX_FRAME = 4 MiB`；超限立即断连（防 OOM，也防协议错位后无限读）。
- 键位一帧最大约 5 × 147 × 2 B，宏 1380 B，方案文件 < 256 KB，都远低于上限。

`tag` 取值：

| tag | 名称 | payload |
|---|---|---|
| `0x01` | `REQ` | JSON `{"id":u32,"method":String,"params":Value}` |
| `0x02` | `RES` | JSON `{"id":u32,"ok":bool,"result":Value?,"error":{code,message}?}` |
| `0x03` | `EVT` | JSON `{"event":String,"seq":u64,"data":Value}` |
| `0x10` | `LED` | 二进制定长帧（见下） |

`LED` 单独走二进制，是因为 130 颗 RGB 用 JSON 数组会从 390 B 膨胀到约 1.6 KB；30 fps 下
这是 12 KB/s vs 48 KB/s 的差别，且 JSON 序列化会进律动线程的关键路径。

```
LED payload:
u64 seq | u64 at_ms | u8 flags | u8 mode_len | mode[mode_len] | [21] levels? | u8 n | n*3 rgb
flags: bit0 = clear（清屏信号，不是可显示帧）
       bit1 = has_levels（仅 compact 镜像帧有）
```

### 2.3 握手与版本协商

连接后的**第一帧必须是** `REQ session.hello`：

```json
{"protocol":1,"app_version":"0.4.0","role":"ui","pid":1234,"portable":false}
```

`RES`：

```json
{"protocol":1,"server_version":"0.4.0","pid":9876,
 "boot_id":"5f2c…","session":{ …SessionSnapshot… }}
```

- `boot_id`：daemon 每次启动生成一次（`uuid` 或纳秒时间戳哈希）。UI 用它判断
  「daemon 是否重启过」——重启则本地缓存全部作废，必须重新 `bootstrap`（§3.5）。
- `role`：`ui` / `cli` / `diag`。daemon 只允许一个 `ui` 连接（§4.4）。
- 版本不一致：daemon 回 `{"ok":false,"error":{"code":"protocol-mismatch", …}}` 并附
  `server_protocol`；UI 提示「后台服务版本不匹配」并提供「重启服务」按钮
  （`daemon.shutdown` → 重新拉起）。同安装包内 protocol 恒定，只在热替换 / 半升级时出现。
- 未握手的连接 3 s 内不发 `hello` 直接断开。

### 2.4 方法表

**决策 D2：方法名沿用现有 Tauri 命令名**（`get_bootstrap`、`read_keymap`…），不改成
`device.read_keymap` 这类点号命名。

理由：Tauri 侧代理就是一行 `ipc.call("read_keymap", args)`，`grep` 一个名字能同时命中前端、
UI 代理、daemon dispatch 三处；点号命名只是好看，却让「命令 → 方法」多一层翻译表。
新增的、今天不存在的 RPC 用点号（`session.*` / `ui.*` / `daemon.*`），一眼能区分新旧。

完整 52 项映射见 **附录 A**。新增的 8 个：

| 方法 | 参数 | 返回 | 用途 |
|---|---|---|---|
| `session.hello` | `{protocol, app_version, role, pid, portable}` | `{protocol, server_version, pid, boot_id, session}` | 握手 |
| `session.bootstrap` | `{}` | `Bootstrap + session + cache` | 一次拿全（§3.3） |
| `session.sync` | `{since_revision, boot_id}` | `{revision, mirror_rev, changed[]}` | 断线重连补差（§3.5） |
| `ui.set_visible` | `{visible}` | `{}` | 窗口可见性，控制 `LED` 帧是否组包 |
| `ui.draft_put` | `{key, json}` | `{}` | 草稿代持（§3.4） |
| `ui.draft_get` | `{key}` | `{json?}` | 草稿取回 |
| `daemon.shutdown` | `{force}` | `{}` | 升级 / 诊断用 |
| `daemon.info` | `{}` | `{boot_id, pid, version, uptime_ms, clients}` | 诊断条 |

参数与返回**结构体定义放 `nut108-ipc::api`**，daemon 的 `rpc.rs` 与 UI 的 `bridge.rs` 共用
同一份类型，禁止两边各写一份 `#[derive(Deserialize)]`。

### 2.5 事件通道

今天前端订阅 7 个事件，全部原样保留（事件名与 payload 不变，前端零改动）：

`device-state-changed` / `write-progress` / `write-failed` / `keymap-updated` /
`rhythm-status-changed` / `led-frame` / `dfu://progress`

规则：

1. **必须显式订阅**。`ui.subscribe {events:[…]}`；未订阅的连接不投递。
2. **`led-frame` 双重门禁**：既要订阅，也要 `ui.set_visible {visible:true}`。窗口隐藏 /
   最小化时 daemon 直接不组帧——省掉 JSON 序列化、省掉 130 颗的 `expand_stream`，
   这正是今天 `preview_window_visible()`（`commands.rs:996`）在进程内做的事。
3. **背压：有界队列 + 丢最旧**。每连接一个 `bounded(8)` 的出站事件队列；满了丢队首。
   `led-frame` 是镜像帧、`seq` 单调，丢帧无害；`device-state-changed` 带 `revision`，
   丢帧后前端也能靠下一次快照收敛。**永远不阻塞写者**——这是律动 30 fps 不被 UI 拖累的
   前提。
4. **控制帧优先**。`RES` 不走事件队列，走独立的高优先级通道；单写者线程先排空控制帧
   再写事件帧。否则一次 UI 卡顿会让用户的「保存键位」等 8 帧。
5. **seq 水位**。daemon 维护全局 `led_seq`；UI 重连后从 `session.hello` 拿到当前水位，
   丢弃 `seq <= watermark` 的旧帧，避免重连瞬间把旧帧画到画布上。

### 2.6 错误模型

保持今天的 `{code, message}` 形状（`commands.rs:41` 的 `ApiError` 原样搬到
`nut108-ipc::error`），`code` 沿用 `nut108_core::Error::code()` 的稳定串：
`device-busy` / `transport` / `protocol` / `io` / `audio` / `serde` / `profile` / `internal`。

新增四个：

| code | 触发 | UI 表现 |
|---|---|---|
| `daemon-down` | 连不上管道 / 写失败 | 顶部横幅「后台服务未运行」，按钮重启 |
| `protocol-mismatch` | 握手版本不等 | 对话框，按钮「重启服务」 |
| `timeout` | 客户端超时 | 沿用今天的错误提示，**不自动重试** |
| `canceled` | 请求被 daemon 拒绝（如 DFU 进行中） | 直接提示 |

### 2.7 超时与幂等

| 类别 | 客户端超时 | 备注 |
|---|---|---|
| `session.hello` / `bootstrap` | 3 s / 10 s | 超时按 `daemon-down` 处理 |
| 只读命令 | 10 s | 读 130 颗灯最坏 305 ms |
| 写事务命令 | 120 s | 与今天 `spawn_blocking` 的实际耗时同量级 |
| `dfu_flash` / `dfu_restore` | 600 s | 整片 1024 页约 14 s，留足余量 |

**写命令不幂等**：客户端超时后只能提示「状态未知，请刷新」，**禁止自动重试**。这与今天
写事务「失败即失败、不自动补写」的语义一致（`actor.rs:760` 的 `try_reconnect` 注释）。

**取消语义**：`call` 的 future 被 drop（UI 切页 / 关窗）时，daemon 仍会把写事务做完。
写事务一旦发出 `0x01` 就必须读到 `0x2A` 才算结束，中途放弃会让设备停在半写状态。
UI 只是丢掉结果，daemon 在事务结束后推进 `revision`，下次 `sync` 自然收敛。

---

## 3. 状态恢复机制

### 3.1 三层状态

| 层 | 位置 | 生命周期 | 权威性 |
|---|---|---|---|
| 设备真相 | 键盘 EEPROM / RAM | 跨进程、跨重启 | 唯一权威 |
| 守护进程镜像 | daemon 内存 `DeviceMirror` | daemon 存活期 | 设备的**只读缓存**，带 `mirror_rev` |
| UI 草稿 | daemon `DraftStore` + `localStorage` | daemon 存活期 / 永久 | 非权威，用户未提交的编辑 |

分层的意义：**「重开窗口恢复完整状态」= 把第二层原样交给第三层**，而不是重读设备。
今天每次开窗都会走 `refreshDeviceData()` → `read_keymap` → 5 层 × 147 格 × 2 帧，
真机 USB 约 2 s、2.4G 约 4 s。这段等待在单进程时代被「关窗只隐藏」掩盖了；一旦关窗
真退出，它就会变成每次开窗的固定卡顿。

### 3.2 `DeviceMirror` 与失效规则

```rust
pub struct DeviceMirror {
    pub rev: u64,                                   // 每次写入 +1
    pub keymap: Option<Keymap>,                     // 5 层 × 147
    pub lighting: Option<LightingState>,
    pub rgb: [Option<Vec<HsColor>>; 4],             // 4 个记录
    pub macros: Option<Vec<u8>>,                    // 原始缓冲
    pub sleep: Option<u8>,
    pub status: Option<DeviceStatus>,               // 0x2E，TTL 2 s
    pub capabilities: Option<DeviceCapabilities>,
    pub paint: Option<PaintSnapshot>,               // 上色层 mask + colors + enabled
}
```

| 事件 | 动作 |
|---|---|
| 写命令成功（`apply_layer` / `apply_lighting` / `apply_rgb` / `write_macros` / `write_sleep` / `apply_paint_layer`） | 就地更新对应字段，`rev += 1` |
| `read_*` 命中缓存 | 直接返回，**不碰设备** |
| `read_*` 带 `?refresh=true` | 强制回读并刷新缓存（UI 的「重新读取」按钮） |
| 断连 / 重连成功 | **整表清空**（VIA / 官方页面可能改过设备，缓存不可信） |
| `disconnect_device` | 整表清空 |
| `apply_profile` 成功 | 按阶段逐项刷新（键位 / 宏 / 灯效 / RGB / 休眠） |
| `status` 超过 2 s | 惰性过期，下次读重取 |

这条规则是「重开窗口 ≤ 300 ms」的全部来源。没有它，拆进程只是把卡顿从一个进程挪到两个进程。

### 3.3 `SessionSnapshot` 与 `session.bootstrap`

```rust
pub struct SessionSnapshot {
    pub boot_id: String,
    pub protocol: u16,
    pub device: Option<DeviceInfo>,
    pub state: DeviceState,               // disconnected/connecting/ready/servicing
    pub revision: u64,                    // actor revision，单调
    pub mirror_rev: u64,
    pub capabilities: Option<DeviceCapabilities>,
    pub last_error: Option<String>,
    pub rhythm: RhythmStatus,             // 含 running/paused/fps/levels/error
    pub led_preview: bool,
    pub settings: AppSettings,            // autostart 为注册表实际值
    pub portable: bool,
    pub data_dir: String,
    pub led_seq: u64,                     // 帧水位
    pub ui_attached: bool,
    pub recovering: bool,                 // 同一 boot_id 内曾经断开过 UI
}
```

`session.bootstrap` 返回 = 今天 `Bootstrap`（`commands.rs:118`）的全部 10 个字段
+ `session` + `cache`：

```json
{ "snapshot": …, "version": "0.4.0", "layout": …, "profiles": […],
  "broken_profiles": [], "portable": false, "last_error": null,
  "keycodes": […], "data_dir": "…", "settings": {…},
  "session": { … },
  "cache": { "keymap": …, "lighting": …, "rgb": {…}, "macros": …,
             "sleep": 10, "status": …, "paint": …, "drafts": {…} } }
```

前端改动**只有一处**（约 15 行）：`bootstrap()` 里把 `payload.cache` 灌进 store，
并让 `refreshDeviceData()` 在 `keymap` 已存在时跳过。其余 52 个调用、7 个事件全部不动。

### 3.4 草稿代持

UI 退出时未保存的编辑（改键草稿、灯效滑条、涂色画布、宏编辑）如果只存在 React state 里，
关窗就丢。需求是「恢复完整状态」，所以草稿要寄存在 daemon：

- `ui.draft_put {key, json}`：`key ∈ {remap, lighting, paint, macros}`，单条 ≤ 256 KB，
  超限返回 `error.code = "internal"`。
- UI 侧 500 ms debounce，只写变化的那一份。
- daemon 退出即丢（草稿不需要跨重启；跨重启的「保存」语义仍走 `profile_save`）。
- `bootstrap` 时若 `session.recovering == true`，把 `drafts` 一起返回；否则不返回
  （避免「上次没保存的涂色」在几天后突然复活）。

### 3.5 `revision` 与重连补差

```
UI 启动
  → connect(pipe)
  → REQ session.hello            → 拿 boot_id / session / led_seq 水位
  → REQ session.bootstrap        → 拿全量 + cache
  → REQ ui.set_visible{true}
  → REQ ui.subscribe{[7 个事件]}
  → 开始接收 EVT

UI 断线重连（同一 daemon）
  → hello → boot_id 相同
  → REQ session.sync{since_revision, boot_id}
      ← {revision, mirror_rev, changed:["keymap","rhythm"]}
  → 只重拉 changed 里的项

UI 重连（daemon 重启过）
  → hello → boot_id 不同 → 丢弃全部本地缓存 → 走全量 bootstrap
```

`session.sync` 的 `changed` 由 daemon 比较 `mirror_rev` 与各子项的 `rev` 得出；UI 不需要
自己算脏标记。

### 3.6 一定丢 / 一定不丢

| 一定不丢（daemon 持有） | 一定丢（UI 本机） |
|---|---|
| 设备连接状态、`revision` | 3D 相机角度、缩放（localStorage 兜底，允许丢） |
| 律动运行 / 暂停 / 电平 / 统计 | 当前页签、抽屉开合（localStorage） |
| 键位、灯效、RGB、宏、休眠、上色层 | Toast、进度条历史 |
| 方案列表、设置、自启开关 | 选中键（可 localStorage） |
| 未提交草稿（同一次 daemon 存活期内） | DFU 进度历史（进行中的从 `dfu_status` 拿） |
| 预览帧水位 `led_seq` | 窗口位置尺寸（Tauri 自己持久化） |

---

## 4. 托盘归属

**决策 D3：托盘归 daemon，UI 完全删除托盘代码。**

理由是三条硬约束，缺一条都会退化成今天的形态：

1. 托盘必须比窗口活得久 → 只能挂在常驻进程上。
2. 托盘菜单要能开律动、切自启、看设备状态 → 这些能力全在 daemon。
3. 托盘「退出」必须先停律动、发 `0x26`、放租约 → 只有 daemon 能按顺序做。

### 4.1 线程模型

```
daemon 主线程        tao::EventLoop（ControlFlow::Wait，永不创建窗口）
  └ Event::NewEvents(StartCause::Init) → 创建 tray-icon
  └ Event::MenuEvent / TrayIconEvent → 处理（tray-icon 要求在主线程）
actor 线程            HID 串行（现有 actor，不动）
律动线程              WASAPI + 推流（现有 rhythm_loop，搬过来）
回读线程              0x2D（现有 led_preview_loop，搬过来）
tokio runtime         管道 accept + 每连接读任务 + 事件写任务
```

`tao` 只为了「一个合法的 Win32 消息循环 + `tray-icon` 要求的宿主」；全程不调用
`WindowBuilder`。代价是二进制 +约 1.6 MB、依赖树多 `tao`/`muda`/`tray-icon`——但这三个
本来就在 `Cargo.lock` 里（Tauri 拉的），不新增下载。

替代方案见 §9.1：直接用 `windows-sys` 写 `Shell_NotifyIcon`，零新增依赖，但要给 daemon
开 `unsafe_code`，与 workspace 的 `unsafe_code = "forbid"` 冲突。**建议不选**。

### 4.2 菜单

```
显示主窗口
──────────────
设备：NUT108 · 69.2.0 · USB        （disabled，无设备时显示「未连接」）
音乐律动                     ✓/空   （可点，运行中显示「暂停」）
──────────────
开机自启                     ✓/空
──────────────
退出
```

- 菜单项文案随状态刷新：`device-state-changed` / `rhythm-status-changed` 时重设
  `MenuItem::set_text`（`muda` 支持）。
- 图标两套：空闲 / 律动中（右下角小圆点），`include_bytes!` 的 PNG 在启动时
  `Icon::from_rgba` 一次，切换时 `TrayIcon::set_icon`。
- 左键单击 / 双击 → 拉起 UI（§4.3）。

### 4.3 托盘 → 拉起 UI

```
show_window():
  if let Some(conn) = self.ui_conn:
      conn.send_event("ui.focus", {})        // 已有 UI：让它 show + set_focus
  else:
      spawn_ui()                             // 没有 UI：新起进程
```

`spawn_ui()`：`Command::new(ui_exe).args(passthrough_portable).spawn()`，不等待、不持有句柄
（`DETACHED_PROCESS`）。UI 进程自己连管道，daemon 侧不需要传任何状态——这正是双进程的好处。

### 4.4 UI 单实例

不再用 `tauri-plugin-single-instance`（它要求两个实例都是 Tauri，且靠进程间消息）。

- daemon 记录当前 `ui_conn`（最多一个）。
- 第二个 UI 在 `session.hello` 时收到 `{"role":"ui","duplicate":true}` → 自己 `exit(0)`；
  同时 daemon 给旧连接发 `ui.focus`。
- 结果与今天一致：双击快捷方式只会有一个窗口，且被拉到前台。

### 4.5 退出序列（严格顺序，不可换）

```
0. 广播 daemon.quitting 给所有界面连接（绕过订阅表）
1. 停止律动：置 stop 标志 → join 律动线程 → 停回读线程
2. client.stop_stream()  → 发 0x26，交还固件灯效
3. 关闭监听管道（先断 UI，让它立刻收到 EOF 而不是等超时）
4. drop(lease)           → 释放 device-*.lock，CLI 立刻可用
5. 刷日志 → process::exit(0)
   兜底：3 s 看门狗线程 process::exit(0)（actor 卡在 HID 读时的唯一出路）
```

第 0 步是必须的：界面常驻一个 500 ms 重连循环，若只断管道，它会把刚退掉的
`nut108d` 重新拉起来，用户看到的就是「托盘点退出，图标过一会又出现」。界面收到
`daemon.quitting` 必须 `app.exit(0)` 并且**不再走重连分支**。

今天这段逻辑散在 `lib.rs:145-151`（托盘 quit）+ `state.rs:249`（`stop_rhythm`）+
`lib.rs:115`（看门狗）。搬到 daemon 后收敛成一个 `shutdown()`，由托盘、`daemon.shutdown`
RPC、Ctrl-C 三个入口共用。

---

## 5. 模块实现要点

### 5.1 新 crate `nut108-ipc`（约 900 行 + 测试）

```
crates/nut108-ipc/
  Cargo.toml        tokio{net,io-util,sync,rt,time}, serde, serde_json, thiserror
  src/lib.rs        导出 Frame/Tag/Codec/Client/Server/api/error
  src/frame.rs      长度前缀编解码（read_frame/write_frame，MAX_FRAME 校验）
  src/api.rs        52 个方法的 Params/Result 结构体（daemon 与 UI 共用）
  src/error.rs      ApiError { code, message }（从 commands.rs:41 搬）
  src/client.rs     IpcClient::call / subscribe / clone
  src/server.rs     IpcServer::bind(pipe_name) / accept 循环
  src/conn.rs       单连接：读循环、id→oneshot 表、出站队列、背压
  src/transport.rs  Windows 命名管道 / Unix socket 的端点命名与连接
  tests/roundtrip.rs  编解码往返 + 端到端（`tokio::io::duplex` 起一对连接）
```

要点：

- **不依赖任何设备 crate**。`cargo test -p nut108-ipc` 在无键盘、无 Windows 会话的 CI 上
  也能全绿。
- 编解码用手写 `read_frame` / `write_frame` 两个函数即可，别为此引入 `tokio-util` 的
  `Decoder`（它已在树里，但多一层 `BytesMut` 生命周期不值得）。
- `IpcClient` 必须 `Clone` 且共享写端——对应今天 `RuntimeClient` 的 `Arc<Sender>` 语义
  （`actor.rs:949`）。`Drop` 只在最后一个句柄时关连接，否则律动线程结束会顺手关掉 UI 的
  连接，重演「actor 已退出」那个 bug。
- 请求 id 用 `AtomicU32` 单调递增；`id → oneshot::Sender<Result<Value>>` 存 `Mutex<HashMap>`；
  连接断开时把所有 oneshot 统一置 `daemon-down`，避免 UI 的 await 永久挂住。
- 测试用例至少覆盖：帧超限断连、乱序响应按 id 归位、事件队列满时丢最旧、断线时所有
  未决请求立刻失败。

### 5.2 新 crate `nut108-daemon`（bin `nut108d`）

```
crates/nut108-daemon/
  Cargo.toml     nut108-{core,runtime,audio,dfu,ipc}, tokio, tao, tray-icon, winreg
  src/main.rs    参数、单实例、日志、装配、tao 主循环
  src/app.rs     AppState（从 nut108-app/state.rs 搬）+ DeviceMirror + DraftStore
  src/service/device.rs     connect/disconnect/status/colors/capabilities/pulse
  src/service/keymap.rs     read/apply_layer（+ 镜像写回）
  src/service/lighting.rs   read/apply_lighting/rgb/paint
  src/service/macros.rs     read/write
  src/service/sleep.rs      read/write
  src/service/profile.rs    list/show/save/rename/dup/delete/export/import/apply/restore
  src/service/rhythm.rs     commands.rs:1190-1674 整段搬（rhythm_loop / led_preview_loop）
  src/service/settings.rs   get/update/reset + autostart 同步
  src/service/dfu.rs        从 nut108-app/dfu.rs 搬（6 个命令 + 进度事件）
  src/rpc.rs      52 + 8 个方法的 dispatch 表
  src/events.rs   EventHub：订阅表、seq、可见性、有界队列
  src/tray.rs     tao + tray-icon
  src/autostart.rs  从 nut108-app 搬（含 Run 项迁移，§6.5）
  src/settings.rs   从 nut108-app 搬
```

搬迁时的机械替换（每条都会踩，先列出来省一遍返工）：

| 今天 | 搬到 daemon 后 |
|---|---|
| `AppHandle` 参数 | `&Daemon` / `&EventHub` |
| `app.emit("x", &v)` | `events.publish("x", v)`（带订阅过滤） |
| `emit_rhythm(&app, &s)` | `events.publish("rhythm-status-changed", s)` |
| `emit_led_frame(&app, …)` | `events.publish_led(frame)`（UI 不可见时直接 return） |
| `preview_window_visible(&app)` | `events.ui_visible()` |
| `run_blocking(...)`（tauri） | `spawn_blocking`（tokio）或专用工作线程 |
| `state.inner().clone()` | `Arc<Daemon>` |
| `tauri::State<'_, AppState>` | `&Arc<Daemon>` |
| `#[tauri::command]` | `rpc.rs` 里一行 `dispatch` |

**决策 D4：每连接串行处理请求，长任务另开线程。**
理由：actor 已经串行，命令层再并行只会把队列压得更深，还让「先读后写」的顺序变得不可推理。
例外是 `apply_profile`（含进度流）、`dfu_*`、`profile_save`（要回读全设备）——这三个各起
一个工作线程，并且同一时刻只允许一个（用 `Mutex` 排队），避免两条长任务抢 actor。

律动相关三条约束（都是今天踩过的坑，搬的时候别丢）：

1. `led_preview_loop` 停止时**不 join**（`state.rs:162` 注释）：调用方可能在 UI 线程上，
   join 会把窗口消息循环堵死。搬到 daemon 后调用方是 RPC 工作线程，可以 join，但保留
   「不 join + detach」更安全。
2. 律动线程只往 `EventHub` 的**有界队列** push，永不直接写管道。写管道是 tokio 任务的事。
3. 暂停 = 停发 HID、继续排空 WASAPI、键盘保留最后一帧、包/s 归 0（`commands.rs:1545`）。
   停止才发 `0x26`。这条语义一个字节都不能改。

### 5.3 `nut108-app` 瘦身（约 2500 行 → 400 行）

```
crates/nut108-app/
  src/main.rs     不变（仍是 windows_subsystem = "windows"）
  src/lib.rs      tauri::Builder + 窗口 + 装配 IpcClient
  src/daemon.rs   ensure_daemon()：连不上就 spawn，等管道就绪
  src/bridge.rs   52 个 #[tauri::command]，每个 3 行，转发到 ipc
  src/forward.rs  daemon 事件 → app.emit（事件名/payload 原样）
```

- `lib.rs` 删除：托盘（`build_tray`）、`tauri-plugin-single-instance`、`on_window_event`
  里的 `prevent_close`（改成 `CloseRequested` → `app.exit(0)`，进程真退）、
  `spawn_exit_watchdog`（搬到 daemon）。
- `Cargo.toml` 去掉 `tray-icon` / `image-png` feature，去掉
  `tauri-plugin-single-instance`；保留 `tauri`、`tauri-plugin-dialog`、`nut108-ipc`。
  `nut108-core/runtime/audio/dfu` 全部从 UI 的依赖里移除——**这是「UI 不含设备逻辑」的
  编译期保证**，比代码评审可靠。
- 启动顺序：`main()` → `ensure_daemon()` → `run()`。`ensure_daemon()` 失败时仍要起窗口
  （显示「后台服务未运行」横幅 + 重试按钮），不能白屏。
- `--portable` 必须透传给 daemon（管道名后缀 + 数据目录都靠它）。

### 5.4 `nut108-cli`

保持直连 HID，不受影响。新增可选的 `--via-daemon`（把 daemon 当传输），解决今天
「GUI 开着时 CLI 报 `device-busy`」的痛点。**本期不做**，列进 v0.5。

### 5.5 `web`

只改两处：

1. `store/app.ts` 的 `bootstrap()`：把 `payload.cache` 灌进 store（§3.3）。
2. `api/client.ts`：`asApiError` 识别 `daemon-down`，顶栏横幅 + 「重启后台服务」按钮。

其余 52 个 `call()`、7 个 `subscribe()`、`mock.ts` 全部不动。`isTauri` 判定不变——
UI 仍然是 Tauri 宿主，只是命令背后变成了管道。

---

## 6. 进程生命周期管理

### 6.1 状态机

```
daemon:  Starting ──→ Serving ⇄ Device{Connected, Disconnected} ──→ Draining ──→ Exited
                          ↑
                 (accept / rpc / tray / rhythm)

UI:      Launching → Connecting ──(spawn daemon, 最多 5 s)──→ Attached
                          │                                      │
                          └──→ Failed（横幅 + 重试）               └─(EOF)→ Exited
```

### 6.2 启动：UI 拉起 daemon

```
connect(pipe)
  ├─ 成功 → hello
  └─ 失败 → 退避重试 3 次（0 / 80 / 240 ms）
        └─ 仍失败 → spawn_daemon()
              Command::new(nut108d.exe)
                .args(portable ? ["--portable"] : [])
                .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
              → 轮询 connect，每 100 ms，最多 5 s
                    ├─ 成功 → hello
                    └─ 超时 → 横幅「后台服务启动失败」+ 日志路径
```

竞态：两个 UI 同时拉起 → `first_pipe_instance` 只有一个 daemon 成功，另一个进程
`CreateNamedPipe` 失败后 **exit 0**，UI 正常连上赢家。不需要额外锁。

### 6.3 关闭

| 动作 | 结果 |
|---|---|
| 点窗口 × | UI 进程退出；daemon 收到 EOF → `ui_attached=false`、停组帧；律动继续 |
| 托盘「退出」 | §4.5 五步；UI 收到 EOF → 显示「后台服务已退出」并退出 |
| 任务管理器杀 UI | 同「点 ×」 |
| 任务管理器杀 daemon | UI 所有 `call` 返回 `daemon-down`；下次开窗会重新拉起（新 `boot_id`） |
| 系统注销 / 关机 | Windows 先发 `WM_QUERYENDSESSION`；daemon 在 tao 里收到 `Event::LoopDestroyed` 前尽力发 `0x26`，失败也由 USB 断开兜底 |

首次关窗时弹一次托盘气泡「已最小化到托盘，后台继续运行」（只在第一次，写进
`settings.json` 的 `seen_tray_hint`），否则用户会以为程序没关掉。

### 6.4 崩溃恢复矩阵

| 崩谁 | daemon | UI | 恢复 |
|---|---|---|---|
| UI | 无感 | — | 重开窗口走 bootstrap，草稿从 `DraftStore` 恢复 |
| daemon | — | `daemon-down` 横幅 | 一键重启 → 新 `boot_id` → 全量 bootstrap |
| daemon 卡死（actor 阻塞在 HID） | 托盘退出 → 3 s 看门狗 | `timeout` | 强杀后重启，租约由 OS 释放 |
| 设备拔插 | actor 自动重连（1 s 轮询 + 2 s 心跳） | 收 `device-state-changed` | 镜像缓存清空，UI 重读 |

### 6.5 开机自启与便携

- Run 项改为指向 `nut108d.exe --autostart [--portable]`。
- **迁移**：daemon 启动时读 Run 项，若值里含 `nut108-app.exe`，改写为自身路径（幂等，
  只做一次，失败只记日志）。老用户不会留下「登录拉起旧 exe」的死项。
- 登录 → 只有 daemon：无 WebView2、无 React，目标 1.5 s 内 `Ready`。
- `startup_mode=rhythm` 时 daemon 自己进律动，**不需要 UI**。今天这条要等前端
  `tryAutostart()`（`store/app.ts:483`）才生效，本质是「必须开窗口才能自动律动」，
  正是这次要消掉的。
- 便携版：`--portable` 决定数据目录，管道名加 `-p`，与安装版互不干扰。

---

## 7. 迁移路线（每阶段可编译、可回滚）

| 阶段 | 内容 | 门禁 |
|---|---|---|
| P0 骨架 | 加 `nut108-ipc`（协议 + 编解码 + 测试）；加 `nut108-daemon` 空壳（能起、应答 `session.hello`）；不动现有代码 | `cargo test -p nut108-ipc`；`nut108d` 起来后 `nut108d --ping` 通 |
| P1 只读搬迁 | device / keymap / lighting / macros / sleep / settings / profile 的**读**命令搬进 daemon；UI 保留旧路径，加 `--use-daemon` 开关做 A/B | 两条路径返回逐字节一致（拿同一台设备跑两遍 diff） |
| P1a 已完成 | 设备会话 + 镜像缓存 + 除宏以外的读路径 RPC + `session.bootstrap` | 见 §11.2 |
| P2 写命令搬迁 | 全部 52 个方法；UI 默认走 daemon；`DeviceMirror` 上线 | 真机写事务 5/5（改键、灯效、RGB、宏、方案） |
| P3 律动 + 托盘 | rhythm / led preview / DFU 搬完；托盘迁到 daemon；删 UI 托盘与 single-instance | 律动 60 s 帧率 ≥ 29 fps；托盘五项可用 |
| P4 收尾 | 关窗真退出、草稿代持、自启迁移、双 exe 打包与签名 | 关窗后任务管理器无 UI 进程；重开 ≤ 300 ms 且无 HID 读 |

每阶段结束都跑：`cargo test --workspace`、`cargo clippy --all-features -- -D warnings`、
`pnpm --dir web typecheck/lint/test/build`、`node tools/ui/ui-smoke.mjs`，加上真机清单
（连接 / 改键 / 灯效 / RGB / 宏 / 方案 / 律动 / DFU 各一次）。

P2 是唯一有「不可回滚风险」的阶段（写命令走了新路径）。做法：保留 `--use-daemon=false`
开关到 P4 再删，出问题改一个命令行参数就能退回旧路径。

---

## 8. 风险与对策

| # | 风险 | 影响 | 对策 |
|---|---|---|---|
| 1 | `tao` 事件循环与 HID 抢主线程 | 律动掉帧 / UI 卡 | 主线程只跑 tao；HID 全在 actor；律动独立线程 |
| 2 | 管道写阻塞拖慢 30 fps 推流 | 帧率掉到 20 以下 | 推流只 push 有界队列（丢最旧），永不直接写 socket |
| 3 | 关窗后用户以为程序没了 | 「怎么还在跑」/ 反复双击 | 首次关窗气泡 + 托盘图标常驻 + 设置里写明 |
| 4 | 双 exe 打包 / 杀软误报 | 安装失败 | 两个 exe 同证书签；安装器一起注册；`nut108d` 不写注册表以外的东西 |
| 5 | 老 Run 项残留指向旧 exe | 登录拉起旧界面 | §6.5 幂等迁移 |
| 6 | 半升级（新 UI + 旧 daemon） | 命令不存在 / 字段缺失 | protocol 版本 + `protocol-mismatch` + 重启引导 |
| 7 | 跨进程后调试变难 | 排障成本上升 | `--log-level`、`logs/nut108d.log` 滚动、`daemon.info` 诊断 RPC |
| 8 | 管道名冲突（多用户 / RDP 同会话） | 连错 daemon | 名字含 session_id + user_hash；连上后 `hello` 校验 `pid` 与 `data_dir` |
| 9 | 镜像缓存与设备不一致（用户在 VIA 里改过） | UI 显示旧值 | 断连/重连清空镜像；UI 提供「重新读取」；`?refresh=true` |

---

## 9. 待拍板

1. **托盘实现**：`tao` + `tray-icon`（+1.6 MB，全安全 Rust，与 Tauri 同一套底层）还是
   `windows-sys` 直写 `Shell_NotifyIcon`（零新增依赖，但要给 daemon 开 `unsafe_code`，
   与 workspace 的 `forbid` 冲突）。**建议前者**。
2. **是否接受 UI 侧约 15 行改动**（bootstrap 灌 cache）来换「重开窗口 ≤ 300 ms、零 HID 读」。
   不接受的话，重开窗口会有 2–4 s 的键位重读。**建议接受**。
3. **CLI 是否本期接 `--via-daemon`**。建议下一期（v0.5），本期只做 `ipc-ping` 用于门禁。
4. **关窗是否保留「隐藏到托盘」选项**。需求要求真退出，建议强制真退出 + 首次提示，
   不给设置项（少一个状态分支）。

---

## 10. P0 落地记录（2026-12-06）

### 10.1 已落地

| 文件 | 内容 |
|---|---|
| `crates/nut108-ipc/src/frame.rs` | 帧编解码、`MAX_FRAME` 校验、`LedFrame` 二进制布局、游标式解码 |
| `crates/nut108-ipc/src/error.rs` | `ApiError {code,message}`（前端契约不变）+ `IpcError` + 稳定错误码表 |
| `crates/nut108-ipc/src/api.rs` | 方法名 / 事件名常量、`Hello*`、`SessionSnapshot`、`DaemonInfo`、订阅与可见性载荷 |
| `crates/nut108-ipc/src/transport.rs` | 端点命名（会话 + 用户哈希 + `-p`）、连接 |
| `crates/nut108-ipc/src/conn.rs` | `Outbox`（control / events 有界 / led watch）+ 读循环 + 写泵 |
| `crates/nut108-ipc/src/server.rs` | `first_pipe_instance` 单实例监听；Unix 侧探活后清理残留 socket |
| `crates/nut108-ipc/src/client.rs` | 请求配对、超时、事件广播、`Weak` 读线程（最后一个句柄释放即断链） |
| `crates/nut108-ipc/tests/roundtrip.rs` | 7 项端到端：握手、类型化返回、错误码、事件、灯色帧、超时后连接仍可用、最后一个句柄关闭连接 |
| `crates/nut108-daemon/src/main.rs` | 参数、日志、tokio 线程装配、accept 循环、心跳、`--ping` / `--stop` |
| `crates/nut108-daemon/src/app.rs` | 连接表、订阅、可见性、事件/灯色序号、设备槽位（P1 填充） |
| `crates/nut108-daemon/src/rpc.rs` | 分发：`hello` / `info` / `set_visible` / `subscribe` / `focus` / `shutdown` |
| `crates/nut108-daemon/src/tray.rs` | tao 消息循环 + tray-icon 菜单；动作走独立线程；图标代码生成 |
| `crates/nut108-daemon/src/diag.rs` | 文件日志（启动时滚动）、数据目录、UTC 时间戳 |

### 10.2 实测（本机 Windows，debug 构建）

| 项 | 结果 |
|---|---|
| `cargo test -p nut108-ipc` | 23 项全过（16 单元 + 7 端到端） |
| `cargo test --workspace` | 全绿（含既有 5 个 crate） |
| `cargo clippy -p nut108-ipc -p nut108-daemon --all-targets` | 0 告警（workspace 的 `clippy::all = deny`） |
| `cargo fmt --all --check` | 干净 |
| `nut108d --no-tray` + `--ping` | 拿到 `boot_id` / `pid` / `endpoint`，`clients=1` |
| 第二实例 | `CreateNamedPipe` 失败 → 静默 exit 0，不影响第一个实例 |
| `--stop` | 回包后 80 ms 触发 `request_shutdown` → 代理 → tao 事件 → exit 0；日志三行齐全 |
| 托盘模式 | 日志出现「托盘已创建」，托盘退出链路与 `--stop` 一致 |
| 关掉守护进程后 `--ping` | `daemon-down`，错误信息带端点路径 |

日志落在 `%LOCALAPPDATA%\nut108\logs\nut108d.log`，实测片段：

```
INFO  连接 #1 握手：diag v0.3.1 pid=23644 duplicate=false
INFO  收到退出请求
INFO  收到退出事件
INFO  退出，code=0
```

### 10.3 与设计稿的差异

1. **`SessionSnapshot` 是子集**。P0 没有设备与设置，只带 `device_state` / `revision` /
   `mirror_rev` / 律动与预览标志 / `led_seq` / `ui_attached` / `recovering`。
   P1 补齐 `settings`、`capabilities` 与完整 `DeviceInfo`。
2. **`session.bootstrap` / `session.sync` 返回 `protocol` 错误**，明确写「P1 起提供」，
   不做假数据。界面在 P1 之前仍走旧的 Tauri 命令路径。
3. **多了 `--stop`**（原设计只有 `daemon.shutdown` RPC）。安装器与卸载器需要一个
   「停掉常驻进程」的入口，放在同一个 exe 里比再写一个工具划算。
4. **`data_dir()` 暂时在 `diag.rs` 里复刻了一份**（与 `nut108_runtime::connect::data_dir`
   同规则）。P1 引入 runtime 依赖时合并，避免现在为一个 10 行函数拉 hidapi。
5. **`nut108-ipc` 用到了 `tokio` 的 `macros` 特性**，为此新增了 `tokio-macros` 依赖
   （原 lock 里没有，需要联网拉一次）。若要维持纯离线构建，把测试里的 `#[tokio::test]`
   换成手写 `Runtime::block_on` 即可。

### 10.4 P1 起手点

按 §7 的 P1 顺序，第一刀切 `service::device` + `service::keymap`：

1. `nut108-daemon` 加 `nut108-runtime` 依赖，`DeviceSlot` 换成真的 `DeviceSession`；
2. `connect_device` / `disconnect_device` / `device_status` / `read_keymap` 四个方法先通；
3. `DeviceMirror` 落地，`read_keymap` 命中缓存即返回；
4. `session.bootstrap` 返回 `Bootstrap + session + cache`，界面侧加 `--use-daemon` 做 A/B。

---

## 11. P1a 落地记录（2026-12-06）

### 11.1 已落地

| 位置 | 内容 |
|---|---|
| `nut108-core::catalog` | 键码目录（701 项）从 `nut108-app` 搬来，两个进程共用；含去重与 `QK_KB` 位置断言 |
| `nut108-runtime::settings` | 设置类型与文件读写从 `nut108-app` 搬来，界面侧只留 `pub use` 转发 |
| `nut108-runtime::lease` | 锁文件被独占打开时映射成 `device-busy`（见 §11.3） |
| `nut108-daemon::app` | `DeviceSession`（actor + 转发线程 + 租约）、`DeviceSlot`（状态 + 镜像缓存）、快照落库 |
| `nut108-daemon::service::device` | `connect` / `disconnect` / `snapshot` / `status` / `capabilities` / `pulse_arrow_light` / `read_led_colors` |
| `nut108-daemon::service::{keymap,lighting,sleep}` | 读路径，全部命中镜像缓存即返回 |
| `nut108-daemon::service::{settings,profile}` | 设置读取（`autostart` 取注册表实际值）、方案列表与读取 |
| `nut108-daemon::service::bootstrap` | `session.bootstrap`：布局 + 键码 + 方案 + 设置 + 会话 + 缓存 |
| `nut108-daemon::main` | 启动即连设备（失败只试一次）；`--rpc <方法> [--params JSON]` 客户端 |

新增 RPC 方法（沿用旧 Tauri 命令名）：`get_snapshot`、`connect_device`、
`disconnect_device`、`device_status`、`device_capabilities`、`read_led_colors`、
`pulse_arrow_light`、`read_keymap`、`read_lighting`、`read_rgb`、`read_sleep`、
`get_layout`、`keycode_catalog`、`app_data_dir`、`device_state`、
`get_app_settings`、`profile_list`、`profile_show`、`session.bootstrap`。

### 11.2 实测（本机 Windows，debug 构建）

| 项 | 结果 |
|---|---|
| `cargo test --workspace` | 23 个测试目标全绿（daemon 15 项，含 bootstrap 回归） |
| `cargo clippy --workspace --all-targets` | 0 告警 |
| `cargo fmt --all --check` | 干净 |
| `--rpc session.bootstrap` | 布局 109 键 / 键码 701 项 / 方案 2 个 / `cache.mirror_rev=0` / 设置读到 `autostart=true` |
| `--rpc get_layout` / `keycode_catalog` | 109 / 701，与界面旧路径同源 |
| `--rpc profile_list` | 读到真实方案目录（含设备范围与 5 层信息） |
| `--rpc get_app_settings` | 返回 `settings.json` 内容，`autostart` 取注册表实际值 |
| `--rpc device_status` / `read_keymap`（未连接） | `disconnected`，不 panic |
| `--rpc connect_device`（界面占着设备） | `device-busy`，日志一句话，进程不受影响 |
| `--rpc nope` | `protocol`：未知方法 |
| 启动自动连接 | 日志 `启动时连接设备失败：设备已被其他进程占用（device-busy）`，只试一次 |

### 11.2.1 真机 A/B（2026-12-06 18:10，固件 69.2.1 / VIA 12）

界面进程退出、设备空闲后补测。方法：CLI 与守护进程**先后**各读一遍
（守护进程持有租约时 CLI 连不上，只能串行），再逐字段比对。

| 数据 | CLI（旧路径） | 守护进程（`--rpc`） | 结论 |
|---|---|---|---|
| 键位 5 层 × 147 | `keymap dump` → 735 个键名 | `read_keymap` → 735 个 raw | **735 格一一对应，0 冲突**：150 个不同键名 ↔ 150 个不同 raw 构成双射；抽查第 0 格 `KC_ESCAPE`=0x29、第 13 格 `KB(15)`=0x7E0F |
| 灯效 | effect 43 / 亮度 162 / 速度 175 / H0 S0 | 完全一致 | 一致 |
| RGB 记录 0 | 147 格 H/S | 147 格 H/S | **0 格差异** |
| 休眠 | 7 分钟 | 7 | 一致 |
| 设备状态 | battery 100 / charging / full / USB 有线 | 同（守护进程给原始结构，CLI 额外拼 `label`） | 一致 |
| 灯色 130 颗 | `colors --json` | `read_led_colors` | **130/130 完全一致** |

缓存收益（同一台机器，含进程启动与管道握手）：

| 路径 | 耗时 |
|---|---|
| `read_keymap`（回读设备 5 层） | 278 ms |
| `session.bootstrap`（命中镜像缓存，含 109 键布局 + 701 键码 + 735 键位 + 灯效/RGB/休眠） | 57 ms |

2.4G 下差距会更大：旧路径读满 5 层要 2–4 s，缓存路径不受影响。

**未验**：真机写事务（P2）、律动（P3）、拔插重连后的镜像清空（代码里有，未实测）。

### 11.3 踩到的坑

1. **`bootstrap` 自锁**。把 `daemon.slot()` 的临时守卫写进结构体字面量，后面
   `daemon.snapshot()` 又要锁同一个 `std::sync::Mutex`（不可重入）→ 请求永不返回，
   界面表现为「一开就卡死」。修法：进结构体前把槽位里的值一次性取出来。
   已加回归用例 `bootstrap_does_not_self_deadlock`。
   同样的陷阱在 `service/*` 里也有：`if let Some(x) = daemon.slot().field` 的守卫
   会活到整个 `if let` 结束，块里不能再调会锁槽位的方法。
2. **租约错误码**。另一个进程以独占共享模式打开锁文件时，`OpenOptions::open`
   本身就失败，走不到 `try_lock`，用户看到的是 `os error 5`。现在映射成
   `device-busy`，界面与 CLI 都能按同一分支提示。
3. **`nut108-core::Error` 的 `From`**。把 `impl From<nut108_core::Error> for ApiError`
   放在 `nut108-ipc`（本地类型实现外来 trait 的合法位置），守护进程里
   `client.read_keymap()?` 就能直接上浮，不用到处 `map_err`。代价是 ipc 依赖 core
   （纯类型 + 错误分类，无 I/O），与「不依赖设备 crate」的约束不冲突。

### 11.4 P1b 起手点

1. 界面加 `bridge.rs`：`#[tauri::command]` 一律转发 `ipc.call(name, args)`，
   参数与返回都用 `serde_json::Value`——**界面侧不需要认识任何 Rust 类型**；
2. `store/app.ts` 的 `bootstrap()` 把 `payload.cache` 灌进 store；
3. A/B 门禁（等设备空闲时跑）：
   ```bash
   nut108 keymap dump > a.json
   nut108d --rpc read_keymap > b.json
   diff <(jq -S . a.json) <(jq -S . b.json)
   ```
4. 宏视图（`read_macros` / `write_macros`）与 `MacroActionDto` 一并搬进 P2：
   它们是读写共用一个 DTO，单独搬一半没有意义。

---

## 12. P1b 落地记录（2026-12-06）

目标：界面进程**不再持有设备逻辑**，命令一律经管道转给 `nut108d`；重开窗口时
从后台的镜像缓存恢复状态，不重读设备。

### 12.1 已落地

| 位置 | 内容 |
|---|---|
| `nut108-app::bridge` | 唯一的命令层：`Bridge` 持一条可重建的连接，`proxy0!` / `proxy1!` / `stub!` 三个宏生成 52 个 `#[tauri::command]`，参数与返回值全是 `serde_json::Value` |
| `nut108-app::daemon` | `ensure()`：快路径连 3 次（0/80/240 ms）→ 拉起 `nut108d.exe` → 每 100 ms 轮询共 5 s；`locate_exe()` 同目录解析，`NUT108D` 环境变量可覆盖 |
| `nut108-app::forward` | `events()` 与 `led_frames()` 两条流 `select!` 转发；断连回外层重连；灯帧在此摊平成前端要的 `colors: number[390]` |
| `nut108-app::lib` | `run()` 缩成「建桥 → 注册 52 个代理 → 开窗 → 转发事件」；托盘、单实例、`prevent_close`、退出看门狗全部删除 |
| `nut108-app::Cargo.toml` | 去掉 `tray-icon` / `image-png` / `tauri-plugin-single-instance` / `nut108-audio` / `nut108-dfu`；`nut108-ipc` 与 `tokio` 并进 `tauri` feature |
| `nut108-ipc::frame` | `LedFrame` 加 `source`（`stream` / `readback`），走 flags 的 `0b100` 位；前端据此决定是否叠上色层预览 |
| `web/src/api/types.ts` | 新增 `SessionSnapshot` / `DeviceCache`，`Bootstrap` 追加可选的 `session` / `cache` |
| `web/src/store/app.ts` | `bootstrap()` 把 `cache` 灌进 store（键位/灯效/RGB0/休眠/能力/状态），并把 `lastRefreshedRevision` 对齐到当前 revision |

命令状态：**21 个读命令走代理，31 个写命令是显式桩**（`not-implemented`）。
桩不做假成功——用户点了「保存」却什么都没写进设备，比报错危险得多。

`commands.rs` 与 `dfu.rs` 留在仓库里但不参与编译（见 §12.3 第 1 条），P2/P4 搬完即删。

### 12.2 实测

| 项 | 结果 |
|---|---|
| `cargo test --workspace` | 全绿（`nut108-app` 6 项、带 `tauri` feature 10 项、`nut108-ipc` 17 项 + 7 项 roundtrip） |
| `cargo clippy --workspace --all-targets` | 0 告警 |
| `cargo clippy -p nut108-app --features tauri --all-targets` | 0 告警 |
| `cargo fmt --all --check` | 干净 |
| `web: pnpm typecheck` / `pnpm test` | 通过 / 59 项全绿 |
| 守护进程冷启动 | `--ping` 失败 → 拉起 → 1.9 s 内 `--rpc daemon.info` 正常 |
| `session.bootstrap`（未读设备） | `cache.keymap = null`、`mirror_rev = 1`，界面走老路径 |
| 先 `read_keymap` + `read_lighting` 再 bootstrap | `cache.keymap` 5 层 / 735 格、`cache.lighting.effect = 43`、`mirror_rev = 3` |
| 耗时（含进程启动与握手） | `read_keymap(refresh=true)` 340 ms / `read_keymap`（命中缓存）71 ms / `session.bootstrap`（含 58 KB 键码目录）84 ms |

键码目录占 58 517 字节，每次 bootstrap 都要重发。已知优化（未做）：界面首次
拿到后缓存，之后走 `session.sync` 只取增量。

### 12.3 踩到的坑

1. **`#[tauri::command]` 的宏命名空间会撞**。`commands.rs`、`dfu.rs`、`bridge.rs`
   三处都定义 `dfu_reset` 之类的同名命令时，`__cmd__dfu_reset` 在 crate 根上重复
   定义，编译直接失败。P1b 的处理是把 `commands` / `dfu` 两个模块从 `lib.rs` 摘掉
   （文件保留作搬迁参照），P2 起整份删除。
2. **`forbid(unsafe_code)` 挡住环境变量测试**。edition 2024 里 `set_var` 是
   `unsafe`，所以 `locate_exe` 拆成纯函数 `resolve(override, current_exe)`，
   测试喂假路径，不改进程环境。
3. **`Client::close()` 是共享状态上的操作**。`Client` 克隆共享同一条连接，
   转发线程在流关闭时调 `close()` 会把整条连接标记为断开——包括 `Bridge` 里缓存
   的那份。这正是想要的行为（下一次 `bridge.client()` 会重连），但不要在没有
   断线的地方随手 `close()`。
4. **`Bridge` 必须懒建连**。窗口先出来、连接后建立，`setup` 里只 `spawn` 一个
   任务去连，不阻塞窗口创建；连不上就每 2 s 重试，用户点按钮时拿到同一条错误。

### 12.4 曾误判为「WebView2 崩了」（2026-12-06 19:00 更正）

**结论：WebView2 运行时没有坏，是执行环境的沙箱让 Chromium 子进程起不来。**

当时的现象：窗口建出来了（标题正常），但 WebView2 子进程一个都不起，`setup` 钩子
永不执行，白屏且进程不退；Crashpad 里 4 个转储的 `SubCode` 都是 `0x80000003`
（`STATUS_BREAKPOINT`），于是被当成「运行时与宿主不兼容」。

真正的证据来自浏览器进程自己的日志：

```bash
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--enable-logging --log-file=<路径> --v=1" nut108-app.exe
```

```text
ERROR:content\browser\gpu\gpu_process_host.cc:1097] GPU process exited unexpectedly: exit_code=5
WARNING:content\browser\gpu\gpu_process_host.cc:1566] The GPU process has crashed 6 time(s)
FATAL:content\browser\gpu\gpu_data_manager_impl_private.cc:404] GPU process isn't usable. Goodbye.
```

`exit_code=5` 是 Chromium 的 `RESULT_CODE_INVALID_SANDBOX_STATE`：子进程无法建立
自己的沙箱。父进程一旦已经被限制（AppContainer / job object / 沙箱化执行环境），
子进程就会以这个码退出，重试到上限后直接 `CHECK` 失败——那正是 `0x80000003`。

验证：加上 `--no-sandbox` 之后界面立刻正常：

```text
连接 #3 握手：ui v0.3.1 pid=23044 duplicate=false
```

并且 `session.bootstrap` 返回的镜像被填满（keymap 5 层 / 735 格、lighting effect 43、
sleep 7、rgb[0] 147 格、capabilities 有值）——**说明整条 IPC 链路与前端都是好的**。

结论与影响：

- 本机用户双击启动（不经沙箱化的 shell）不受影响，历史上 `EBWebView` 里有正常的
  浏览数据可以佐证；
- 只有「在受限 shell 里起 GUI」才会触发，**不要**为此在产品里加 `--no-sandbox`
  （那会把 Chromium 的沙箱整个关掉，是安全倒退）；
- 以后排查这类问题的顺序应该是：**先抓浏览器进程日志**（`--enable-logging
  --log-file`），再看 Crashpad 转储。只看转储的 `SubCode` 会把「子进程被环境杀掉」
  误判成「运行时坏了」。

### 12.5 P2 起手点

1. 写命令逐个搬到 `nut108-daemon::service`：`apply_layer` / `apply_lighting` /
   `apply_rgb` / `apply_paint_layer` / `clear_paint_layer` / `write_macros` /
   `write_sleep`；写事务用 `WRITE_TIMEOUT`（120 s），进度经 `write-progress` /
   `write-failed` 事件回传。
2. 写成功后必须**刷新镜像缓存**并推 `keymap-updated` / `lighting-updated` /
   `rgb-updated`，否则重开窗口会拿到旧值。
3. 界面侧只把 `stub!` 里对应的名字挪到 `proxy0!` / `proxy1!`，`web/` 不用改。
4. 写命令搬完就删 `commands.rs`，并从 `nut108-app` 去掉 `nut108-core` /
   `nut108-runtime` 依赖——那是「界面进程不含设备逻辑」的编译期保证。

---

## 13. P2 落地记录（2026-12-06）

目标：**写设备**也搬到守护进程，界面侧不再链接任何设备栈。

### 13.1 已落地

| 位置 | 内容 |
|---|---|
| `nut108-daemon::service::keymap::write` | 写一层键位；写完用「写入值 + 读回差异」修补镜像，不重读 5 层 |
| `nut108-daemon::service::lighting::{write,write_rgb,paint,clear_paint}` | 灯效、逐格 RGB（147 次单格写）、上色层、清空上色层 |
| `nut108-daemon::service::macros::write` | 编码 + 容量校验 + 读回比对，`verified` 如实上报 |
| `nut108-daemon::service::sleep::write` | 写后必读回；读回不一致按 `protocol` 报错 |
| `nut108-daemon::app::DeviceSlot::patch_layer` | 键位镜像修补：长度对不上就整块作废，宁可下次读设备也不写歪 |
| `nut108-daemon::rpc` | 7 个写方法 + 参数结构体；写后广播 `keymap-updated` / `lighting-updated` / `rgb-updated` |
| `nut108-ipc::api::event` | 新增 `LIGHTING_UPDATED` / `RGB_UPDATED` |
| `nut108-app::bridge` | 统一成 `command!(超时; 方法 { 参数 })` 宏：读 10 s、写 120 s；参数只允许 `Value` 与基本标量 |
| `crates/nut108-app/src/` | 删除 `state.rs` / `commands.rs` / `dfu.rs` / `settings.rs`（共 2110 行） |
| `nut108-app/Cargo.toml` | 去掉 `nut108-runtime`；界面只剩 `nut108-core`（错误分类）+ `nut108-ipc` |

命令状态：**27 个代理（含 `get_bootstrap`）+ 25 个显式桩**（律动 9、设置写入 2、方案 8、DFU 6）。

### 13.2 真机实测（固件 69.2.1，USB，debug 构建）

每个写命令都用**当前设备值**原样写回，避免改动用户配置：

| 命令 | 结果 | 耗时 |
|---|---|---|
| `apply_layer`（层 0 原值 147 格） | 读回差异 **0 条** | 202 ms |
| `write_sleep`（7 分钟） | 读回 `7` | 151 ms |
| `apply_lighting`（effect 43 / 亮度 162 / 速度 175，`save=false`） | 读回 **160**（固件按档位夹取，见 §13.3） | 163 ms |
| `apply_rgb`（记录 0 原值 147 格，`save=false`） | `mismatched: 0` | 1 322 ms |
| `write_macros`（16 条全空） | `verified: true`，`bytes: 0` | 348 ms |
| `apply_paint_layer`（全零 mask，`enabled=false`） | `null`（成功） | — |
| `clear_paint_layer(enabled=false)` | `null`（成功） | — |
| `apply_layer`（层 5） | `protocol`：层 5 超出设备层数 5 | — |
| `apply_layer`（3 格） | `protocol`：一层应有 147 个键码，收到 3 | — |
| `apply_paint_layer`（mask 2 字节） | `protocol`：上色层 mask 需要 17 字节 | — |

写后 `session.bootstrap` 的镜像：`keymap` 5 层 / 735 格且第 0 层与写入值逐格一致、
`lighting` = 读回值、`rgb[0]` 147 格、`sleep` = 7，`mirror_rev` 单调增长。

依赖验证（产物级）：

| 检查 | 界面 `nut108-app.exe` | 守护进程 `nut108d.exe` |
|---|---|---|
| `hidapi` 符号 | 0 | 5 |
| `wasapi` / `nusb` 符号 | 0 / 0 | — |
| `cargo tree -p nut108-app --features tauri` | 只有 `nut108-core` + `nut108-ipc` | — |

门禁：`cargo test --workspace` 全绿（daemon 27 项）、两种 feature 组合 clippy 0 告警、
`cargo fmt --check` 干净、`cargo build --features tauri,custom-protocol` 通过。

### 13.3 踩到的坑

1. **写事务会把自己的镜像清掉**。`apply_snapshot` 原本「进入 `Ready` 且之前不是
   `Ready` 就清镜像」，用来处理「重连后设备可能被 VIA 改过」。但一次写事务的轨迹是
   `ready → servicing → ready`，于是**每次写完都把刚写进去的键位镜像丢掉**——
   实测 `apply_layer` 之后 `cache.keymap` 变成 `null`。
   修法：只在 `disconnected | connecting → ready` 时清，写事务往返不动镜像。
   回归用例 `write_transaction_does_not_wipe_the_mirror` +
   `reconnecting_from_disconnected_still_clears_the_mirror`。
2. **灯效亮度会被固件夹取**。写 162 读回 160，所以 `apply_lighting` 必须返回
   **读回值**并写进镜像；返回请求值会让界面显示一个设备上不存在的亮度。
   同理 `write_sleep` 读回不一致直接报错，而不是「当作成功」。
3. **`Keycode` 是 `#[serde(transparent)]` 的 newtype**，所以 `Vec<Keycode>` 在前端就是
   `number[]`，`KeyDiff.expected/actual` 也是数字——旧前端契约不用改。
4. **参数类型收敛到 `Value`**。`apply_layer` 的 147 个键码、`LightingState`、`HsColor`
   全部由守护进程反序列化；界面侧连 `ArrowLightAction` 都不认识，`pulse_arrow_light`
   也收 `Value`。这样删掉 `nut108-runtime` 之后界面仍能编译。
5. **删除 `commands.rs` 前先确认未提交改动是纯删除**（`git diff --stat`：469 删 / 18 增，
   全是搬到 `nut108-core` / `nut108-runtime` 的部分），所以 `git show HEAD:...` 的版本
   是严格超集，删工作区副本不丢信息。

### 13.4 还没做的（P3 起）

1. **律动**（9 个命令）：线程从 `commands.rs`（`git show HEAD:crates/nut108-app/src/commands.rs`）
   搬到 `nut108-daemon::service::rhythm`，灯帧走 `publish_led`（通道已留好，`ui_visible`
   已接 `ui.set_visible`）。
2. **设置写入**（`update_app_settings` / `reset_app_settings`）：要连律动重启与 HKCU Run 项，
   与 P4 的自启迁移一起做。
3. **方案**（8 个命令）：`profile_list/show` 已通；`save/rename/duplicate/delete/export/import`
   是纯文件操作，可直接搬；`profile_apply` 要走 `apply_profile` 全事务 + 备份，最重。
4. **DFU**（6 个命令）：整片擦写 10 分钟级，要考虑进度事件与超时（`LONG_TIMEOUT` 600 s）。
5. 界面冒烟：受限 shell 里起 GUI 会被沙箱打断（§12.4），改用 `--no-sandbox` 可绕过；正常双击不受影响。

---

## 14. P3 落地记录（2026-12-06）

目标：**音乐律动与固件灯效回读**搬进守护进程，界面进程连音频栈都不再链接。

### 14.1 已落地

| 位置 | 内容 |
|---|---|
| `nut108-daemon::service::rhythm` | `RhythmStatus` / `RhythmSession` / `LedPreviewSession` / `RhythmDeviceInfo`；`start` / `pause` / `resume` / `stop` / `status` / `devices` / `start_led_preview` / `stop_led_preview` / `led_preview_running` |
| `nut108-daemon::service::rhythm`（线程） | 采集→分析→`stream_frame` 主循环与 `0x2D` 回读循环，逐行照搬旧实现（绝对时间节拍、暂停排空、端点切换重开、失败退让） |
| `nut108-daemon::app` | 新增 `preview: Arc<PreviewLayout>`、`rhythm` / `led_preview` 槽位、`ui_visible()`；`snapshot()` 里的 `rhythm_running` / `led_preview` 改成真实值 |
| `nut108-daemon::rpc` | 9 个方法；`start_rhythm` / `stop_rhythm` / `rhythm_devices` 走 `spawn_blocking`（COM 初始化、join 线程、端点枚举） |
| `nut108-daemon::tray` / `rpc` 退出路径 | 退出前先停律动并补发 `0x26`，否则键盘会停在最后一帧亮着 |
| `nut108-app::bridge` | 9 个命令转正；新增 `set_visible()`（去重）+ `push_visible()`（重连补发） |
| `nut108-app::lib` | `Resized` 时按 `is_minimized()` 更新可见性，最小化即停帧 |
| `nut108-app::forward` | 每次连上先补发 `ui.set_visible`：新守护进程默认不可见，不补发就没有实时预览 |
| `nut108-daemon/Cargo.toml` | 新增 `nut108-audio`（WASAPI 部分自带 `cfg(windows)`） |

命令状态：**36 个代理 + 16 个显式桩**（设置写入 2、方案 8、DFU 6）。

### 14.2 真机实测（固件 69.2.1，USB，debug 构建）

| 项 | 结果 |
|---|---|
| `rhythm_status`（空闲） | `running=false`、`target_fps=30`、`levels=[0;21]` |
| `rhythm_devices` | 枚举到 4 个回环端点（默认「扬声器 (DTC 480)」+ 3 个虚拟线） |
| `start_rhythm` | 87 ms 返回，`mode=compact`、`running=true`；设备描述解析为「扬声器 (DTC 480)（48000 Hz / 2 ch）」 |
| 推流 6 s（系统静音） | **29.9 / 30.5 / 30.0 fps**，**149 / 152 / 150 包/s**（compact = 3×`0x24` + `0x2B` + `0x2A`），`levels_max=0` |
| `pause_rhythm` | `running` 仍为 true、`paused=true`、fps/pps 归 0；2 s 后 `frames_total` **冻在 422**（确实不发 HID） |
| `resume_rhythm` | 恢复 30.5 fps / 152 pps，`frames_total` 继续增长 |
| `stop_rhythm` | `running=false`、fps/pps 归 0、发 `0x26`；再查 `rhythm_status` 回空闲态 |
| `start_led_preview` / `led_preview_status` / `stop_led_preview` | `null` / `true` / `null` / `false` |
| 律动运行中 `--stop` | 守护进程干净退出（日志只有「收到退出请求」），无 panic、无残留进程 |

与旧单进程实测（release 60 s = 29.6 fps / 148 包/s）一致，说明搬过来没有掉帧。

### 14.3 踩到的坑

1. **锁序反转会死锁**。`start_rhythm` 的锁序是「先 `rhythm` 再 `slot`」（拿 client 要锁槽位），
   而 `snapshot()` 原本先锁 `slot` 再读律动状态。`session.bootstrap` 每次都会调 `snapshot()`，
   于是「界面开窗」与「点开始律动」并发时就会互等。现在 `snapshot()` 在拿槽位锁**之前**
   取完律动/回读状态。
2. **`ui_visible` 默认 `false`**。P1 留的 `publish_led` 有可见性门，但没人发 `ui.set_visible`，
   灯色帧会被静默丢光——表现为「律动在跑、键盘在亮、界面预览是黑的」。现在窗口出现时发
   `true`，最小化发 `false`，重连后由转发线程补发。
3. **退出必须交还灯效**。托盘「退出」和 `daemon.shutdown` 两条路径原来直接 `exit(0)`，
   律动在跑时键盘会停在最后一帧。两条路径都改成先 `rhythm::stop`（join 线程 + `0x26`）。
4. **`blocking` 的边界**。`start_rhythm` 会做 COM 初始化 + 端点打开（几十到几百毫秒），
   `stop_rhythm` 要 join 采集线程，`rhythm_devices` 要枚举端点——三者都不能跑在只有两个
   worker 的 tokio 上，全部进 `spawn_blocking`。
5. **灯色帧没有 CLI 可观测点**。`--rpc` 是 `diag` 角色、不订阅 `led-frame`，所以帧路径
   只能靠单测（`led_frames_are_dropped_while_the_window_is_hidden`：不可见时 `led_seq`
   不推进）+ 前端冒烟验证。端到端已经用 `--no-sandbox` 跑通（§12.4）。

### 14.4 还没做的（P4 起）

1. **设置写入**（`update_app_settings` / `reset_app_settings`）：要连「保存后按新参数重启律动」
   与 HKCU Run 项；Run 项的目标要从 `nut108-app.exe` 改成 `nut108d.exe`，两件事一起做。
2. **方案**（8 个命令）：`save/rename/duplicate/delete/export/import` 是纯文件操作；
   `profile_apply` 要走 `apply_profile` 全事务 + 备份。
3. **DFU**（6 个命令）：整片擦写，进度事件 + `LONG_TIMEOUT` 600 s。
4. **托盘迁移收尾**：`ui.focus` 目前只在握手时用；界面重复打开应把已有窗口拉到前台
   （`forward` 里订阅 `ui.focus` 再调 `window.set_focus()`）。

### 14.5 端到端跑通（2026-12-06 19:55）

§12.4 更正之后，界面第一次真正连上守护进程，于是有了这条链路的第一份端到端证据：

```bash
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--no-sandbox" nut108-app.exe
nut108d --rpc session.bootstrap   # 看前端到底读了什么
```

| 项 | 结果 |
|---|---|
| 握手 | `连接 #3 握手：ui v0.3.1 pid=23044 duplicate=false` |
| `session.ui_attached` | `true` |
| 前端读到的镜像 | `keymap` 5 层 / 735 格、`lighting` effect 43 亮度 162、`sleep` 7、`rgb[0]` 147 格、`capabilities` 有值 |

**第一次跑是空的**：`ui_attached: true` 但 `cache` 全 `null`。原因是前端 `bootstrap()`
里的判空写错了——`payload.cache` 永远是个对象（字段全 `null` 也是对象），
`if (cache)` 恒真，于是把 `lastRefreshedRevision` 对齐到当前 revision，
紧接着的 `refreshDeviceData()` 被去重逻辑挡掉，一台设备都没读。

修法：把「缓存转补丁」抽成纯函数 `cachePatch()`，**没有任何可用值时返回 `null`**，
调用方只有拿到非 `null` 才对齐 revision。补了 3 个回归用例（含「休眠 0 分钟是有效值」）。

这个 bug 单测和 `--rpc` 都抓不到：`--rpc` 走的是 diag 角色、不经过前端。只有
「界面真的连上、再回头查后台缓存」才能发现。

---

## 15. P4 落地记录（2026-12-06）

目标：把「配置侧」的最后一公里收掉——设置写入、开机自启、方案文件操作，
以及单实例仲裁。

### 15.1 已落地

| 位置 | 内容 |
|---|---|
| `nut108-daemon::autostart` | 从只读扩成读写：`command_for` / `enable` / `disable` / `is_enabled` / `migrate`。**目标改成 `nut108d.exe`** |
| `nut108-daemon::service::settings` | `update` / `reset`：校验 → 注册表 → `settings.json` → 内存，顺序不能反 |
| `nut108-daemon::main` | 启动时 `migrate_autostart`（把 0.3.x 指向 `nut108-app.exe` 的 Run 项改写）；`--autostart` 且 `startup_mode=rhythm` 时等设备就绪后自动开律动 |
| `nut108-daemon::service::profile` | `save`（抓设备）/ `rename` / `duplicate` / `delete` / `export` / `import` |
| `nut108-app::forward` | `ui.focus` 由界面进程自己消费（显示 + 取消最小化 + 置前），不再漏给前端；握手 `duplicate=true` 时新进程直接 `exit(0)` |
| `nut108-app`（crate） | 删掉 `autostart.rs` 与 `nut108-core` 直接依赖；依赖表只剩 tauri / dialog / ipc / tokio / serde |

命令状态：**44 个代理 + 8 个显式桩**（`profile_apply` / `profile_restore` + 6 个 DFU）。

界面进程的依赖现在只剩 `nut108-ipc`（外加 tauri 本身）。`cargo tree` 里仍能看到
`nut108-core`，那是 `nut108-ipc` 的传递依赖（纯类型与错误分类，无 I/O），不是界面的直依赖。

### 15.2 实测

| 项 | 结果 |
|---|---|
| `update_app_settings`（fps=0） | `audio`：fps 必须在 1..=30；`settings.json` **未被写**（mtime 不变） |
| `update_app_settings`（autostart=true，debug 构建） | `io`：当前为开发构建，无法设置开机自启 |
| `profile_save`（真机） | 抓出 5 层键位 + 灯效 + 休眠 7，`source=capture` |
| `profile_rename` / `duplicate` | 返回更新后的方案 / 新 id |
| `profile_export` | 写出 13 663 字节文件 |
| `profile_import` | 新 id，`degraded=false`，0 条 warning |
| `profile_delete` ×3 | 列表回到 0；删不存在的 id 报 `profile`：方案不存在 |
| 界面端到端（`--no-sandbox`） | `ui_attached=true`，`cache` 填满（keymap 5 层 / effect 43 / sleep 7 / rgb 147 格） |
| 重复打开界面 | 第二个实例握手拿到 `duplicate=true`，**467 ms** 内自行退出；日志同时给出两个 `ui` 握手 |

方案相关的写入全部在**便携模式**下验证（`nut108d --portable`），数据落在
`target/debug/profiles`，用户真实方案目录与 `settings.json` 一个字节都没动。

### 15.3 踩到的坑

1. **自启的 happy path 没法在 debug 下验**。`enable()` 拒绝开发构建（debug 的
   `nut108d` 是控制台程序，写进 Run 项登录会闪黑框），而 `update(autostart=false)`
   会**删掉用户现有的 Run 项**且无法在 debug 下重建。所以这一轮只验证了两条错误路径，
   并确认 `settings.json` 未被写——注册表写入必须用 release 包验收。
2. **`reg.exe` 被安全策略拦**。想直接 `reg query` 看 Run 项被拒；改用守护进程自己的
   `get_app_settings`（`is_enabled()` 走 winreg）读，这既是产品代码路径，也不用绕过拦截。
3. **单实例不能靠锁文件**。界面进程没有任何单实例机制，完全由守护进程仲裁：
   握手时若已有 `ui` 连接，就给旧的发 `ui.focus`、给新的回 `duplicate=true`，
   新进程自己退出。窗口在前台这件事也由这条消息驱动，不需要额外 IPC。
4. **`ui.focus` 不能漏给前端**。它和业务事件同走 `events()` 流，转发时必须拦下来，
   否则 `web/` 会收到一个没人订阅的 `ui.focus`（无害但会让人以为协议泄漏）。

### 15.4 还没做的

1. **`profile_apply` / `profile_restore`**：整份写事务（`ApplyPlan` + 分阶段进度 +
   应用前备份）。进度要经 `write-progress` / `write-failed` 回传，超时用 `WRITE_TIMEOUT`。
2. **DFU**（6 个命令）：`nusb` 整片擦写，进度事件 + `LONG_TIMEOUT` 600 s；
   还要考虑「设备被 DFU 占用时界面进程不能抢租约」。
3. **打包**：`tauri.conf.json` 要加 `externalBin` 把 `nut108d.exe` 一起装进安装包，
   安装脚本负责迁移 Run 项（代码里已有 `migrate`，但只在 release 生效）。
4. 托盘「显示主窗口」现在会 `spawn_ui`；如果界面已经在跑，新进程会被仲裁掉并让旧窗口
   置前——这条链路已通，但没在真机点过托盘菜单。

---

## 16. 打包：把 `nut108d.exe` 装进安装包（2026-12-06）

双进程改造之前，安装包里只有一个 exe；现在少了守护进程，界面双击就报
「找不到后台服务程序」。这一节记录怎么把它塞进去，以及为什么不能更简单。

### 16.1 机制

`bundle.externalBin` 是 Tauri 的 sidecar 机制：构建期把
`binaries/nut108d-<triple>.exe` 复制进 `target/<profile>/nut108d.exe`（与界面 exe
同目录），打包时再随安装包落到安装目录。名字里的 triple 后缀会被剥掉，所以运行期
`daemon::locate_exe()` 按同目录找 `nut108d.exe` 就能找到。

### 16.2 先有鸡还是先有蛋

`copy_binaries` 是在 **build script 阶段**跑的（`tauri_build::build()`），也就是说
sidecar 必须在 `cargo build` **开始之前**就存在。而 `nut108d` 是另一个 crate，cargo
不保证先构建它。三条路都试过：

| 方案 | 结果 |
|---|---|
| build script 里嵌套 `cargo build -p nut108-daemon` | 外层 cargo 持有 target 锁 → 死锁 |
| 提交 `binaries/*.exe` 进仓库 | 陈旧副本会被静默打进包，比缺失更危险 |
| **build script 从 `target/<profile>/nut108d.exe` 复制** | ✅ 采用 |

`crates/nut108-app/build.rs` 负责这一步：找名为 `build` 的祖先目录推出 `<profile>`
（与 `tauri-build` 自己的 `target_dir_from_out_dir` 同一套规则，不数层数——实测
`OUT_DIR` 的层级和预期差一级），再从那里复制。两种情况会退化：

- 源存在 → 复制，并 `rerun-if-changed`（守护进程重建后必须重新复制）；
- 源不存在但目标已存在 → 沿用并 `cargo:warning` 提示可能是旧版本；
- 两者都没有 → **直接报错**并给出 `cargo build -p nut108-daemon`。

`binaries/` 已 gitignore。

### 16.3 配套改动

| 位置 | 内容 |
|---|---|
| `tauri.conf.json` | `bundle.externalBin = ["binaries/nut108d"]`；`beforeBuildCommand` 从空改成 `cargo build --release -p nut108-daemon`（**只**建守护进程，前端仍要手动 build，保留 2026-12-06 的决定） |
| `build.rs` | sidecar 摆放 + 缺失时的可执行报错 |
| `.gitignore` | `crates/nut108-app/binaries/` |
| CI `check` job | 两个 tauri check 之前加 `cargo build [-p / --release -p] nut108-daemon`——`cargo check` 不链接，产不出 exe |
| CI `release` job | 收集 `nut108d.exe`；额外打 `NUT108-Driver_<ver>_x64-portable.zip`（里面是 `nut108-app.exe` + `nut108d.exe`，散着下载太容易只拿一个）；`SHA256SUMS.txt` 覆盖四个产物 |
| README | 便携版从「一个 exe」改成「zip / 两个 exe 必须同目录」；关窗语义更正 |

### 16.4 本地验证

```bash
cargo build --release -p nut108-daemon
cargo check --release -p nut108-app --features tauri,custom-protocol   # 不再报 resource path 不存在
ls target/release/nut108d.exe crates/nut108-app/binaries/              # 两份都在
```

debug 组合同理（`cargo build -p nut108-daemon` → `cargo build -p nut108-app --features tauri`）。

### 16.5 打包验证

`node web/node_modules/@tauri-apps/cli/tauri.js build --bundles msi --ci -f tauri,custom-protocol`
实际跑通，产物见 §16.6。这条链路只能靠真打包验证——`cargo check` 只走到 sidecar
复制，走不到 WiX 生成。

### 16.6 实测

`tauri build --bundles msi --ci -f tauri,custom-protocol` 实际跑通（2 min 38 s）：

```text
Running beforeBuildCommand `cargo build --release -p nut108-daemon`   ← 先建守护进程
Built application at: ...\target\release\nut108-app.exe
Running light to produce ...\bundle\msi\NUT108 Driver_0.3.1_x64_en-US.msi (6.58 MiB)
```

产物核对：

| 检查 | 结果 |
|---|---|
| `target/release/nut108-app.exe` | 12 457 472 B |
| `target/release/nut108d.exe` | 4 360 192 B（`tauri-build` 从 sidecar 复制来的） |
| WiX 源 `target/release/wix/x64/main.wxs` | 含 `<Component Id="nut108d.exe">` + `<ComponentRef Id="nut108d.exe"/>` |
| MSI | `NUT108 Driver_0.3.1_x64_en-US.msi`，6.90 MB |

WiX 的 `<Component>` 没有指定子目录，所以 `nut108d.exe` 落在**安装目录**，与
`nut108-app.exe` 同级——正是 `locate_exe()` 期待的布局。

顺带一提：0.3.0 的 MSI 是 18.1 MB，这次 6.9 MB。差的不是守护进程（它只有 4.3 MB，
且是**新增**），而是前端 dist 瘦了（字体子集化之后），压缩率也跟着变好。

---

## 17. 最后 8 个桩清零（2026-12-06）

### 17.1 已落地

| 位置 | 内容 |
|---|---|
| `nut108-daemon::service::apply` | `apply` / `restore`：作用域校验 → 抓备份 → 写事务 → 逐阶段进度 |
| `nut108-daemon::service::dfu` | `status` / `info` / `backup_flash` / `flash` / `restore` / `reset`，逐行照搬旧 `dfu.rs` |
| `nut108-daemon/Cargo.toml` | 新增 `nut108-dfu`（nusb） |
| `nut108-app::bridge` | 8 个命令转正；**删除 `stub!` 宏**，52 个命令全部是转发 |

进度事件：`write-progress` / `write-failed`（方案应用）与 `dfu://progress`（刷机），
名字与载荷逐字沿用旧实现，前端订阅不用改。

超时分三档：读 10 s、写设备 120 s、**整份方案应用与 DFU 600 s**（`LONG_TIMEOUT`）。
方案应用是 5 层键位 + 宏 + 灯效 + 147 格 RGB + 休眠；DFU 是整片擦写，120 s 不够。

### 17.2 实测

| 项 | 结果 |
|---|---|
| `dfu_status` | `{app_present: true, devices: []}`（设备在应用模式，无 DFU 设备） |
| `dfu_info` / `dfu_reset`（无 DFU 设备） | `dfu`：没有找到 DFU 设备（342D:DFA0）：请先让键盘进入 DFU… |
| `dfu_flash` / `dfu_restore`（`confirmed=false`） | `dfu`：会覆盖整个应用区且不可撤销；**在打开 USB 之前**就拒绝 |
| `cargo test -p nut108-daemon` | 49 项全绿（新增 apply 3 项、dfu 3 项） |

**未验**：`profile_apply` / `profile_restore` 的真机写事务，以及 DFU 的实际刷写。
前者被「用户正开着安装版界面」挡住（设备租约被占），后者需要把键盘切进 DFU 模式——
两者都该由用户主动触发，不该由我代劳。

### 17.3 安装版实测（2026-12-06 19:16–19:23）

用户装了 §16 打出来的 MSI 并直接打开，日志证实了三件此前只能靠推理的事：

```text
11:16:19Z INFO  启动项已迁移到 nut108d.exe
11:22:54Z INFO  nut108d 0.3.1 启动（portable=false，autostart=false，tray=true）
11:22:55Z INFO  设备已连接：NUT108（rev 1）
```

| 结论 | 证据 |
|---|---|
| MSI 把守护进程装到了安装目录 | 界面从 `D://APP//nut108//nut108-app.exe` 启动后拉起了 `D://APP//nut108//nut108d.exe` |
| 界面能找到同目录的守护进程 | 同上（`locate_exe` 走的就是同目录解析） |
| 自启迁移在真实发布版上生效且幂等 | 11:16:19 迁移一次，11:22:54 再启动没有重复迁移 |
| 托盘归守护进程 | 两次启动都打了「托盘已创建」 |

这条路径在 debug 下永远验不到（`enable()` 拒绝开发构建、`update(autostart=false)` 又会
删掉用户条目），只能靠发布版跑一次。§15.3 记的那个「没验的 happy path」到此闭环。

### 17.4 52 个命令的最终状态

| 档位 | 数量 | 说明 |
|---|---|---|
| 转发到守护进程 | **52** | 读 21、写设备 7、律动 9、设置 2、方案 8、DFU 6、静态 4、会话 1 |
| 「未实现」桩 | **0** | `stub!` 宏已删除 |

界面进程的依赖表：`tauri` + `tauri-plugin-dialog` + `nut108-ipc` + `tokio` + `serde` +
`serde_json`。设备栈（hidapi / WASAPI / nusb）一个都不在。

---

## 附录 A：52 个命令 → 方法 → 模块

参数与返回结构不变（`nut108-ipc::api` 里各写一份，UI 与 daemon 共用）。

| 方法 | 目标模块 | 备注 |
|---|---|---|
| `get_bootstrap` | `rpc`（组装） | 改为 `session.bootstrap`，多带 `session` + `cache` |
| `get_snapshot` | `service::device` | 读 actor 快照 |
| `get_layout` | `rpc`（静态） | `fixtures/layout` 编译期嵌入 |
| `keycode_catalog` | `rpc`（静态） | `BASIC_KEYCODES` + `EXTENDED_KEYCODES` |
| `connect_device` | `service::device` | 抢租约 → actor → 握手 |
| `disconnect_device` | `service::device` | 停律动 → 停回读 → 关 actor → 放租约 |
| `read_keymap` | `service::keymap` | 命中 `DeviceMirror` 直接返回 |
| `apply_layer` | `service::keymap` | 写事务 + 更新镜像 + `keymap-updated` |
| `read_lighting` | `service::lighting` | 命中镜像 |
| `apply_lighting` | `service::lighting` | 写事务 + 容差校验 |
| `pulse_arrow_light` | `service::device` | `0x2C`，不进写事务 |
| `device_capabilities` | `service::device` | 读握手缓存 |
| `device_status` | `service::device` | `0x2E`，镜像 TTL 2 s |
| `read_led_colors` | `service::device` | `0x2D`，律动中拒绝 |
| `read_rgb` | `service::lighting` | 4 个记录 |
| `apply_rgb` | `service::lighting` | 单格 / 整记录 |
| `apply_paint_layer` | `service::lighting` | `0x2F`，需 ≥ 69.2.0 |
| `clear_paint_layer` | `service::lighting` | 同上 |
| `read_macros` | `service::macros` | 原始缓冲 |
| `write_macros` | `service::macros` | 写事务 + 读回比对 |
| `read_sleep` | `service::sleep` | — |
| `write_sleep` | `service::sleep` | 写事务 + 读回 |
| `start_rhythm` | `service::rhythm` | 起线程 + 事件 |
| `pause_rhythm` | `service::rhythm` | 保留最后一帧 |
| `resume_rhythm` | `service::rhythm` | 重置统计窗口 |
| `stop_rhythm` | `service::rhythm` | join + `0x26` + 清帧 |
| `rhythm_status` | `service::rhythm` | 读会话状态 |
| `start_led_preview` | `service::rhythm` | 起回读线程 |
| `stop_led_preview` | `service::rhythm` | 不 join（detach） |
| `led_preview_status` | `service::rhythm` | — |
| `rhythm_devices` | `service::rhythm` | WASAPI 枚举 |
| `get_app_settings` | `service::settings` | `autostart` 取注册表实际值 |
| `update_app_settings` | `service::settings` | 先注册表后落盘 |
| `reset_app_settings` | `service::settings` | 删 Run 项 + 写默认 |
| `profile_list` | `service::profile` | 含损坏项 |
| `profile_show` | `service::profile` | — |
| `profile_save` | `service::profile` | 长任务（回读全设备） |
| `profile_rename` | `service::profile` | — |
| `profile_duplicate` | `service::profile` | — |
| `profile_delete` | `service::profile` | — |
| `profile_export` | `service::profile` | 路径由 UI 的文件对话框提供 |
| `profile_import` | `service::profile` | 同上 |
| `profile_apply` | `service::profile` | 长任务 + `write-progress` |
| `profile_restore` | `service::profile` | 长任务 + `write-progress` |
| `app_data_dir` | `rpc`（静态） | 启动时算好 |
| `device_state` | `service::device` | 字符串态 |
| `dfu_status` | `service::dfu` | — |
| `dfu_info` | `service::dfu` | — |
| `dfu_backup` | `service::dfu` | 长任务 + `dfu://progress` |
| `dfu_flash` | `service::dfu` | 长任务，超时 600 s |
| `dfu_restore` | `service::dfu` | 长任务，超时 600 s |
| `dfu_reset` | `service::dfu` | — |
