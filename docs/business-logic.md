# v0.1 核心业务逻辑

> 这是 [plan.md](plans/plan.md) 的实现级细化：只回答"数据怎么流、顺序是什么、失败怎么办"。
> 技术选型、版本范围、里程碑仍在 plan.md；本文不重复。
>
> 配套图稿：[写事务流程](diagrams/write-transaction.svg) · [Profile 应用事务](diagrams/profile-apply.svg)

> **2026-12-19 现状更正**：本文 §3 的 `CLI / React → RuntimeClient → 设备 actor` 是单进程时期（v0.1）的图。
> 2026-12-06 起设备 actor、托盘、配置与音频都住在 `nut108d`；界面壳 `nut108-app` 只通过
> `bridge.rs` 把 Tauri 命令转发到 `nut108-ipc`，再交给守护进程。写事务、actor、索引与错误语义
> 在守护进程内仍然成立；跨进程路径见 `crates/nut108-ipc` / `crates/nut108-daemon` 与
> [HANDOFF.md](HANDOFF.md) 顶部更正。

## 0. 一句话结论

所有设备写操作都是同一个事务模板的变体：

> **本地草稿 → 官方页面占用确认（取消则零写帧）→ 前置校验 → 备份 → 分包写 → 读回 diff → 提交 / 保留现场**

GUI 的占用确认不可省略：WebHID 句柄不参与本项目文件租约，官方页面与 CLI/本程序同时写会互相覆盖；CLI 侧以 stderr 提示代替弹窗，两边都必须在第一帧写帧前完成提示。

差异只在"写什么、备份多少、diff 粒度"。谁绕过这个模板，谁就在制造半成品状态。

## 1. 领域模型与不变量

| 类型 | 真相来源 | 不变量 |
|---|---|---|
| `DeviceInfo` | probe 实读 | 未被 probe 前字段为 `Unknown`，不猜默认值；记录 `firmware_kind` |
| `Keymap { layers, matrix: 7×21 }` | 设备 EEPROM | 层数以 `0x11` 实读为准，5 只是上限 |
| `MacroBuffer { count, capacity, bytes }` | 设备 | `bytes.len() <= capacity`；写入前必 `0x10` reset |
| `LightingState` | 设备 channel 3 | UI 滑条值是草稿，不等于设备状态 |
| `RgbRecord { record, cells: [HsColor; 147] }` | 设备 custom channel 0 的记录 | 可读取 4 个记录；v0.1 只允许写固件渲染用的记录 0 |
| `Profile` | 主机 `%APPDATA%` | 是数据快照，不是固件槽位；绑定设备作用域，不跨型号静默套用 |
| `DeviceCapabilities` | probe 实读 + 固件源码 | 实机确认前集中一处；`0x21` 语义按固件类型分流 |

**索引域必须分开**：

| 类型 | 范围 | 含义 |
|---|---|---|
| `MatrixCellIndex` | 0..147 | RGB record EEPROM 槽位 |
| `LogicalLedIndex` | 0..130 | 流式逻辑灯：109 键 + 21 侧灯锚点 |
| `KeyIndex` | 0..109 | 可渲染键帽 |
| `AnchorIndex` | 0..21 | 侧灯锚点 |

`KeyLayoutItem` 必须同时携带 `key_index`、`matrix_cell`、`logical_led`。147 个矩阵槽位与逻辑灯不是一一对应：21 个侧灯锚点、99 个共享 `(5,3)` 的镜像灯、孤儿灯和空槽都需要映射表处理，不能直接当 109 个键或 130 颗灯使用。

不变量被破坏时拒绝操作并报明确错误，不“自动修复”——自动修复会掩盖协议理解错误。

## 2. 统一写事务模板

事务在**设备 actor 的专用线程**中同步执行，不以可随时取消的 async 函数跨越 HID 调用。整个事务是 actor 的一条命令，`Servicing` 期间不处理其他普通命令。

```rust
fn handle_write<T>(&mut self, plan: WritePlan<T>) -> Result<T, WriteError> {
    plan.validate()?;                       // 1. 容量/层数/通道/设备身份，不碰设备

    self.enter_servicing()?;                // 2. 从这里开始独占
    let outcome = self.run_transaction(&plan);
    self.finish_transaction(&outcome);      // 3. 所有返回路径都必须收尾
    outcome
}

fn run_transaction<T>(&mut self, plan: &WritePlan<T>) -> Result<T, WriteError> {
    let backup = self.read_backup(&plan.scope)
        .map_err(|cause| WriteError::stage(Stage::Backup, cause))?;

    for chunk in plan.chunks() {
        self.write_chunk(chunk)
            .map_err(|cause| WriteError::partially_written(backup.clone(), cause))?;
    }

    let actual = self.read_back(&plan.scope)
        .map_err(|cause| WriteError::stage(Stage::VerifyRead, cause))?;
    let diff = plan.expected.diff(&actual);
    if !diff.is_empty() {
        return Err(WriteError::verify_failed(diff, backup));
    }

    self.apply_device_truth(actual.clone()); // 6. 设备真相与本地 Profile 指针分开
    self.persist_pointer(plan)
        .map_err(|cause| WriteError::persist_failed_after_device_update(cause))?;

    Ok(actual)
}
```

关键约束：

- **备份在进入 `Servicing` 之后**，避免备份与另一次写事务交错。
- `run_transaction` 内部可以提前返回，但所有出口都由外层 `finish_transaction` 收尾，不存在“`?` 跳过了 leave”。
- `finish_transaction` 的选择：
  - 成功 / 读回失败 / 部分写入：回 `Ready`；读回失败与部分写入把缓存标为 `dirty`，禁止继续写，先重读或恢复备份。
  - HID 断开、句柄失效：回 `Disconnected`，不自动重放；长驻连接（GUI、`nut108 watch`）由 actor 按固定节奏重开设备并**只重新握手**，插回后广播 `Connecting → Ready`。
  - 本地落盘失败：回 `Ready`，设备真相已更新，保留旧 Profile 指针与“本地记录失败”提示；期间允许只读，只允许重试落盘，不重复写设备。
- actor 线程 panic 视为致命：进程进入 `Disconnected`，重建 actor，不自动重放未完成事务。
- `persist_pointer` 由 `WritePlan.commit_policy` 控制。普通单范围写可更新设备快照；Profile 的分阶段写只更新设备快照，当前方案指针必须等全量 diff 通过后再单独提交。

| 失败步骤 | 语义 | UI 提示 | 自动重试 |
|---|---|---|---|
| 1 校验 | 未接触设备 | 直接指出非法参数 | 否 |
| 2 备份 | 已进入独占但未写入 | “读取当前配置失败，未做任何修改” | 否 |
| 4 分包 | **可能已部分写入** | “写入中断，保留现场；可恢复备份” | 否 |
| 5 读回 | 写入未被设备接受 | 展示 diff 摘要，提供“恢复备份” | 否 |
| 6 落盘 | 设备已正确，本地记录失败 | “设备已更新，本地记录失败” | 仅重试落盘 |

**写操作绝不盲目重试**：`0xFF` unhandled 和 `0xFE` error 都不是成功；只读查询最多重试 2 次。恢复备份也是一次完整写事务，不自动执行。

## 3. 设备 actor 与命令优先级

```text
CLI ───────────────┐
                   ├→ RuntimeClient → 设备 actor（专用 OS 线程）→ hidapi → 键盘
React → Tauri 适配 ┘                         │
                                             └→ snapshot / revision event → React
```

- HID 句柄只被 actor 持有；CLI 不经过 Tauri，和 GUI 共用 `nut108-runtime` 的客户端接口。
- actor 跑在专用 OS 线程。`hidapi` 是阻塞 API，不用 async 任务包装成“可取消”的假象。
- JS 不直接访问 HID，也不发原始字节。
- 命令队列分两级：`High`（停止 / 断连 / 模式切换）只能插到尚未开始的普通请求之前；正在进行的 HID 收发必须先到安全边界，绝不允许第二个 HID 调用并发进入。
- 停止 / 断连由客户端线程设置原子取消标志，actor 在每个完整包边界检查；High 请求本身不会并发调用 HID。
- `Servicing` 期间不接受新的普通写命令；取消标志生效后，事务停在安全边界并回 `Ready(dirty)` 或 `Disconnected`。
- 状态：`Disconnected → Connecting → Ready ↔ Servicing → Disconnected`；读回失败或部分写入时回 `Ready` 但把缓存标为 `dirty`，禁止继续写，直到重读或恢复备份。破坏性写不自动重放。

**跨进程设备租约**

- v0.1 用 `std::fs` 独占文件锁（`%LOCALAPPDATA%\nut108\device-<hash>.lock`；Rust 1.89+ 自带，不引第三方 crate）按 `VID:PID` 独占 HID，必要时可换 Windows 命名互斥量；GUI 与 CLI 不并发打开同一设备。
- 未取得租约的进程返回 `DeviceBusy`，提示关闭占用者；不允许“打开试试”或绕过租约。
- ProfileStore 使用独立的跨进程文件锁（与设备租约锁分开、不兼用）；写入流程为同目录临时文件 → flush → 原子替换，避免 GUI/CLI 互相覆盖。
- 只有一个进程能写设备，但 ProfileStore 仍可能被 CLI 读写，因此两把锁不可合并成 UI 层的“单实例”判断。

## 4. 改键

**读路径**

1. `0x01` 握手 → 记录 protocol；`0x11` 读实际层数。v0.1 只支持 1–5 层；实读 >5 时进入只读保护，禁止写并提示升级范围，不静默截断。
2. protocol ≥8：`0x12/0x13` 缓冲读，每包 14 个 keycode；否则 `0x04` 单键读。
3. 偏移 `layer * 147 * 2 + matrix_index * 2`，keycode 大端。
4. 校验 7×21 全覆盖，**包括零键码**——旧脚本跳过 0 的问题是明确要修的 bug。
5. `matrix_index` 是 `MatrixCellIndex`，不是 3D 的 `KeyIndex`，也不是流式的 `LogicalLedIndex`。

**写路径**：整层用 `0x13` 分包，单键用 `0x05`；写后读回该层 diff。UI 草稿与设备真相分离，写成功才更新真相。

## 5. 宏

1. `0x0D` 读容量 → 检查待写字节数。
2. `0x10` reset 清空缓冲。
3. `0x0F` 分块写，每块 ≤28 字节。
4. 写结束符 → 读回逐字节比对。
5. 应用前显示"将覆盖 N 个宏"，容量不足直接拒绝。

**唯一高风险点**：官方宏 JSON 编码有版本差异，必须从固定样本提取 codec 逐字节对拍，不能按 VIA 文档猜。

## 6. 灯效

- 标准灯效走 channel 3：value 1 亮度 / 2 效果 / 3 速度 / 4 颜色，保存用 `0x09`。
- 滑条拖动期间只更新本地草稿，**不发送 HID**；`pointerup` 才写入并保存，避免高频 EEPROM 写。
- 效果列表来自固定版本 JSON，UI 显示官方名称与编号；不把当前 20 个效果名硬编码成永久真理。

## 7. 逐键上色（RGB record）

| 规则 | 实现 |
|---|---|
| 记录保护 | 可读取 4 个记录；v0.1 **只允许写记录 0**（固件渲染用），写入 API 对 1/2/3 硬拒绝，不发送写包 |
| 分包 | 26 字节 = 13 个连续位置；批量读只对记录 0 生效，偏移 `matrix_cell*2` |
| 索引 | 147 个矩阵槽位 ≠ 130 逻辑灯 ≠ 109 键；镜像侧灯与空槽由映射表处理 |
| 字节序 | EEPROM 顺序 `[S, H]`；`0x0000` 黑，`0x0101` 白 |
| 保存 | `[0x07, 0x00, 0x02, 0x00]` |
| 写入提示 | 显示记录号、写入格数、EEPROM 磨损提示 |
| 校验 | 写后读回 HS 并 diff；V 由全局亮度决定，UI 必须说明该限制 |

3D 与 2D 共享同一份 HS 草稿；“应用并保存”才触发写事务。v0.1 没有“仅本次推流预览”的持久通道，不提供会误导用户的 RAM 保存选项。

## 8. Profile 应用（事务中的事务）

```text
停流(v0.2) → 校验 → 进入 Servicing → 备份当前 → 写键位+读回
          → 写宏+读回 → 写灯效/RGB+读回 → 写休眠+读回
          → 全量 diff → 更新设备真相 → 提交 Profile 指针
```

- 校验项：`format` / `version` / 设备作用域（VID/PID/矩阵/层数/固件类型）/ 宏容量。
- 任一阶段失败：**停在该阶段**，保留备份与首个失败位置；退出 `Servicing`，缓存标为 `dirty`。
- **不做自动回滚**——回滚本身是一次写操作，可能覆盖用户想要的半应用状态。UI 提供“恢复备份”按钮，由用户决定；恢复也走完整写事务并重新读回。
- “当前方案”指针只在全量 diff 通过后更新，否则保持旧值并显示“有未应用修改”。
- 设备真相与 Profile 指针分开提交：即使本地落盘失败，也必须先反映设备已经发生的真实变化，不能向 UI 谎报设备未更新。

**实现（M4 落地）**

- 整个应用是 actor 的**一条命令** `Request::ApplyProfile`：`nut108_runtime::apply::run` 在一次 `Servicing` 内按顺序执行，中途不退出；进度经 `Sender<ApplyProgress>` 逐阶段上报（GUI 转 `write-progress` / `write-failed`）。
- 阶段失败不是 `Err`：`ApplyReport { complete, failed_stage, may_have_partially_written, stages[] }` 让 CLI/GUI 拿到结构化的「停在哪、是否可能部分写入」。只有拿不到会话、设备不兼容、传输层致命错误才走 `Err`。
- 备份由调用方负责：进入事务前用 `capture_profile` 读全设备并写到 `<数据目录>/backups/pre-apply-<Unix 秒>.json`（CLI 与 GUI 共用同一目录约定）；`profile restore <文件>` 把这份完整方案重新走一遍应用事务。
- 方案里的键位可以少于设备层数（官方降级导入只有 1 层）：只写方案包含的层，其余层不动。
- 应用前作用域校验：VID/PID/矩阵必须一致、方案层数不得超过设备层数；固件分支**不**做硬校验（同一台键盘刷 SignalRGB 固件后仍应能应用同一份方案）。

## 9. 错误语义映射

| 来源 | 分类 | 用户提示 | 可重试 |
|---|---|---|---|
| `0xFF` | Unsupported | “设备不支持该功能” | 否 |
| `0xFE` | DeviceError | “设备拒绝，确认 VIA 未占用键盘后重试” | 仅只读 |
| 超时 | Timeout | “设备无响应，检查连接” | 只读 2 次 |
| 短帧 / 错命令 | ProtocolMismatch | “固件版本不匹配，请更新固件” | 否 |
| HID 被 VIA 占用 | Busy | “VIA 可能正在使用键盘” | 否 |
| 另一进程持租约 | DeviceBusy | “驱动或 CLI 正在使用键盘，请关闭后重试” | 否 |
| 记录 1/2/3 写入 | Forbidden | “只允许写入逐键记录 0（固件渲染用）；1/2/3 仅只读” | 否 |
| 未知 `0x21` 语义 | CapabilityUnavailable | “当前固件未确认该设置” | 否 |
| 校验失败 | VerifyFailed | 展示 diff 摘要 + “恢复备份” | 否 |
| 设备已更新但落盘失败 | PersistFailed | “设备已更新，本地记录失败” | 仅重试落盘 |

## 10. 前后端职责边界

| 方向 | 内容 |
|---|---|
| Rust → JS | `get_snapshot` 返回全量状态 + `revision`；随后订阅 `device-state-changed` / `keymap-updated` / `lighting-updated` / `write-progress` / `write-failed`，事件同样带 `revision` |
| JS → Rust | 只发意图与草稿（`layer` / `selected_key` / `draft` / `profile_id`），不发 HID 字节 |
| 3D 消费 | `KeyLayout` / `KeyVisual` / `DeviceInfo` / `DeviceCapabilities`，不自己算矩阵偏移 |

失败事件必须携带 `stage`（备份 / 写入 / 读回 / 落盘）、`may_have_partially_written` 和 `device_updated`，否则 UI 无法给出“是否可能部分写入”“是否只需重试落盘”的准确提示。

**事件不能作为唯一真相入口**：前端启动或重连时先取快照，再订阅事件；丢弃 `revision` 小于等于当前快照的事件，避免初始化竞态导致旧状态覆盖新状态。`CLI` 直接消费 RuntimeClient，不依赖 Tauri 事件。
