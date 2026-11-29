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
| RGB | 读 4 通道 / 写 1 通道（通道 3） |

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

## 5. 尚未完成

| 项 | 状态 |
|---|---|
| 官方 WebHID 同包抓包 | ⏳ 待用 `tools/webhid-capture.html` 采集，落 `fixtures/traces/webhid-m1b.jsonl` |
| 拔插恢复 | ⏳ 待测 |
| 双进程租约（真机） | ⏳ 待测（单元测试已覆盖） |
| 官方页面同时打开的占用冲突 | ⏳ 待测 |
| 休眠读写 | ⏳ 未测（避免改动设备状态，M3 前做） |

## 6. 附注

- 宏容量 1380 字节说明当前固件的 `DYNAMIC_KEYMAP_MACRO_BUFFER_SIZE` 大于 QMK 默认 510；
  M2 写宏时必须先读 `0x0D` 取实际容量，不能硬编码。
- `probe` 的 `RGB 通道 读 4 / 写 1` 是驱动自己的能力声明，不是设备读数；
  设备侧通道仍在 M3 用 `0x08 [0,3,0,row,col]` 验证。
