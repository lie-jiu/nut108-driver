# M1b 实机 smoke 执行手册

> 目标：用真机证明「probe 正确、写入可恢复、官方 WebHID 与 hidapi 同包一致」。
> 硬件要求：NUT108 **USB 有线模式**（不要用 2.4G/蓝牙，raw HID 不走无线）。
> 实测结论统一记录在 [m1b-results.md](m1b-results.md)，本手册的空白字段由该文件回填；下表「期望」是执行前预设，与实测不符时以 m1b-results.md 为准。

## 0. 准备

```bash
# 1. 构建 CLI（MSVC 工具链，已装 VS Build Tools 2022）
cargo build -p nut108-cli --release

# 2. 确认设备被枚举到（插线后跑）
cargo run -p nut108-cli --release -- probe
```

期望：打印 VID:PID `342D:E554`、`usage_page 0xFF60`、层数与固件分支。
若报「未找到 NUT108」，先确认键盘在**有线模式**且系统设备管理器里有 HID 复合设备。

## 1. probe（M1b 第 1 项）

```bash
cargo run -p nut108-cli --release -- probe --json > m1b-probe.json
```

记录到 `docs/baseline/m1b-results.md`：

| 字段 | 实测值 | 期望 |
|---|---|---|
| VID:PID | | `342D:E554` |
| VIA 协议 | | ≥ 8 才能走批量 keymap |
| 层数 | | 5 |
| 宏条数 / 容量 | | 16 / 1380（`m1b-results.md` 已实测，不再是 510） |
| 固件分支 | | 原厂 = `Stock`；SignalRGB = `SignalRgb` |
| interface / usage | | 1 / 0x61 |

> `0x21` 冲突对照：在官方 Web Driver 的「其他」页点一下厂商开关，再用
> `webhid-capture.html` 的手动发送框发 `21 00`，比对响应。原厂应回整包而非
> `[0x21,0,0,0]`。

## 2. 键位备份 / 写入 / 读回（M1b 第 2 项）

选**休眠时间**或**键位**做一次可恢复写入。键位流程：

```bash
# 备份（先备份再动）
cargo run -p nut108-cli --release -- keymap dump --out keymap-before.json

# 预演：只打印差异，不写设备
cargo run -p nut108-cli --release -- keymap apply keymap-before.json --dry-run

# 写入并读回（内容与备份相同，diff 应为 0，用来验证写路径本身）
cargo run -p nut108-cli --release -- keymap apply keymap-before.json

# 独立比对
cargo run -p nut108-cli --release -- keymap diff keymap-before.json
```

验收：`apply` 输出「已写入并读回一致」，`diff` 输出「全部 N 层与备份一致」。
若 `apply` 报读回差异，**立即**用备份再 apply 一次恢复，并把差异记进结果表。

## 3. 官方 WebHID 同包抓包（M1b 第 3 项）

1. Chrome/Edge 打开 `tools/research/webhid-capture.html`（本地 `file://` 即可）。
2. 点「连接键盘」，选中 `NUT108`（若列表有多个，选 usagePage `0xFF60` 那个）。
3. 依次点：`跑 probe 序列` → `读 keymap 第 0 层` → `读休眠`。
4. 点「下载 JSONL」，存为 `fixtures/traces/webhid-m1b.jsonl`。
5. 再用 hidapi 侧跑同一组命令：

```bash
cargo run -p nut108-cli --release -- probe --json
```

对拍规则：

- 同一命令的 tx 帧必须逐字节相同（前 33 字节：`00` + 命令 + 负载 + 补零）；
- rx 帧按命令号对齐比对，差异必须能解释（例如固件版本号、层数）；
- 把差异写进 `docs/baseline/m1b-results.md`，不允许「看起来差不多」。

## 4. 拔插与占用（M1b 第 4 项）

| 场景 | 期望 |
|---|---|
| 写入过程中拔线 | CLI 报 `transport` 错误，进程退出码 1，不残留半写状态 |
| 拔线后立即 `probe` | 报「未找到设备」，不崩溃 |
| 插回后 `probe` | 正常返回，层数/固件分支与之前一致 |
| 两个 CLI 同时跑 `probe` | 后启动者报 `device-busy`（文件租约生效） |
| 官方 Web Driver 页面开着时跑 CLI | 实测：只读不受干扰，**不报 `device-busy`**（WebHID 不参与文件租约）；写冲突风险保留，见 `m1b-results.md` §8.1 |

> 官方页面与 CLI 共用同一个 raw HID 接口，Windows 允许多个句柄同时打开，
> 但写会互相覆盖。因此**不要**在官方页面打开时做写入验证。

## 5. 记录模板

新建 `docs/baseline/m1b-results.md`：

```markdown
# M1b 实测结果

- 日期：2026-11-30
- 驱动 commit：
- 固件 commit / 版本：
- 连接方式：USB 有线
- 主机：Windows 11 24H2

| 项 | 结果 | 证据 |
|---|---|---|
| probe | 通过 | m1b-probe.json |
| 键位写入读回 | 通过 | 输出粘贴 |
| 官方抓包 | 12 帧，逐字节一致 | fixtures/traces/webhid-m1b.jsonl |
| 拔插 | 通过 | 观察记录 |
| 租约 | 通过 | 第二个进程返回 device-busy |
```

## 6. 已知风险

1. ~~写帧长度~~（已定案）：hidapi 必须写 **33 字节**（首字节 `0x00` 作 report id）。
   只写 32 字节时固件会收到错位负载并回 `0xFF`。见 `docs/baseline/m1b-results.md` §2。
2. **慢速回退**：协议 <8 时逐键读写，147 键 × 5 层会很慢；M1b 只在 fast 路径失败时才试。
3. **官方页面占用**：见 §4 最后一条。
