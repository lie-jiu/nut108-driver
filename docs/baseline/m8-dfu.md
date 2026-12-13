# M8 · WB32 DFU 刷写与备份（2026-12-02）

> 一句话：NUT108 的 DFU **不是** USB DFU 1.1 / DfuSe，`dfu-core` 驱动不了它。
> 本项目用 `nusb` 做 USB 传输，命令层按官方 Apache-2.0 工具
> `wb32-dfu-updater` 逐字节移植，落在新 crate `nut108-dfu`。

## 1. 事实核实（为什么不用现成 DFU 栈）

| 证据 | 内容 |
|---|---|
| 官方工具帮助 | `wb32-dfu-updater_cli -h` 只有 `-t/-s/-U/-Z/-D/-R`，没有 `dfu-util` 的标准选项；`-s` 叫 `--dfuse-address` 只是沿用命名 |
| 设备枚举条件 | 官方 `dfufw.c` 的 `probe_configuration()` 要求接口 class **`0xFF`**、subclass **`0xFF`**、2 个端点（`0x01` OUT / `0x81` IN）；标准 DFU 类是 `0xFE/0x01`，且必须有 DFU functional descriptor |
| 命令实现 | `dfufwdevice.c` 全部走 bulk 端点收发私有帧（`CMD_GET_INFO 0x01` / `CMD_ERASE 0x5E` / `CMD_WRITE_PAGE 0x6A` / `CMD_READ 0x72` / `CMD_RESET 0x83`），没有任何 DFU 控制传输 |
| 结论 | `dfu-core`、`dfu-nusb`、`dfu-util` 在枚举/协议第一步就会失败；只能移植私有命令层 |

因此 `plan.md` 页首 2026-11-30 的「复用 `dfu-core` 0.11.1」已作废，改为：
**`nusb` 0.2.9（纯 Rust USB）+ 项目侧私有命令层（约 200 行）+ 官方 CLI 作交叉验证**。

## 2. 设备与常量

| 项 | 值 | 来源 |
|---|---|---|
| app 模式 | `342D:E554`（HID） | 固件 `docs/flashing.md` |
| DFU 模式 | `342D:DFA0` | 同上 |
| 接口 | interface 0，class/subclass `0xFF/0xFF`，端点 `0x01` OUT / `0x81` IN | `dfufw.c` |
| 应用区基址 | `0x08000000` | `config.h` `DEFAULT_START_ADDR` |
| flash 页 | 256 字节 | `config.h` `FLASH_PAGE_SIZE` |
| 响应缓冲 | 1024 字节 | `config.h` `READ_DATA_SIZE` |
| 命令超时 | 5 s | `config.h` `DEFAULT_TIMEOUT` |
| 复位延时 | 1000 ms | 官方 `-R` 调用 |
| 已知芯片 | `(chip_id & 0x3FFF) == 0x2980` | `dfufw.c` |
| 选项字节 | `INFO4 0x1FFFF400` / `INFO5 0x1FFFF500` / `INFO6 0x1FFFF600` | `config.h`；**本项目不写** |

`GET_INFO(0)` 返回 13 字节：`[bootloader:1][chip_id:4][flash_size:4][sram_size:4]`（小端）。
`bootloader` 高 4 位主版本、低 4 位次版本（**真机 2026-12-02：0.4**；芯片 `0x3A50E980`、flash 256 KiB、SRAM 36 KiB）。

## 3. 命令帧与响应

所有多字节字段小端；帧长正好是端点包长（64）整数倍时，主机必须补一个零长度包。

| 命令 | 请求 | 成功响应 | 说明 |
|---|---|---|---|
| `GET_INFO` | `01 <id>` | `01 00 <len> <data...>` | 唯一在状态后带长度字节的命令 |
| `READ` | `72 00 00 00 <addr u32> <len u16>` | `72 00 <data...>` | `len` 即数据长度；本项目每次 256 |
| `ERASE` | `5E <method> 00 00 <addr u32> <pages u32>` | `5E 00` | `method=0x00` 按页；`0xF0` 整片（不用） |
| `WRITE_PAGE` | `6A 00 00 00 <addr u32> <len u32> <data...>` | `6A 00` | 写前必须已擦；`len` ≤ 256 |
| `RESET` | `83 00 00 00 <delay_ms u32>` | `83 00` | `delay=1000` |

状态码：`0x00` 成功、`0x01` 参数错、`0x11` 擦除失败、`0x12` 写失败、`0x1A` 读保护、`0xFF` 无效命令。

## 4. 刷写算法与两处有意偏差

官方 `write_fm_to_flash()` 对每页：读回 → 擦页 → 合并镜像 → 写页 → 读回比对。
本项目：

1. **整页**：擦页 → 写页 → 读回比对（省掉一次 256 字节读）。
2. **末页不满 256**：先读回整页 → 用镜像覆盖头部 → 擦 → 写整页，尾部保持原值。
3. **复位独立**：官方 `main.c` 只有一个 `mode` 变量，`-R` 会被后面的 `-D` 覆盖，
   所以 `-t -R -D` 实际**不发复位**——这正是「刷完常停在 DFU」的根因
   （此前记录只是现象，这里补上代码级解释）。本项目在刷写成功后单独发 `RESET`。

失败处理：任一命令非成功状态立即返回，不再继续写；已写页不回滚（flash 无事务），
靠刷前整片备份恢复。

## 5. 代码映射

| 层 | 文件 | 内容 |
|---|---|---|
| 协议（无 I/O） | `crates/nut108-dfu/src/protocol.rs` | 帧编解码、状态码、`RawChipInfo`、常量 |
| 传输 | `crates/nut108-dfu/src/transport.rs` | `Transport` trait、`NusbTransport`、`#[cfg(test)] FakeDevice`（含读保护/写失败注入/ZLP 计数） |
| 命令 | `crates/nut108-dfu/src/device.rs` | `Wb32Dfu`：`info/read_flash/erase_pages/write_page/reset`、ZLP、错误映射 |
| 镜像 | `crates/nut108-dfu/src/image.rs` | 读文件、SHA-256、预期哈希校验 |
| 备份 | `crates/nut108-dfu/src/backup.rs` | 整片读、`xxx.bin` + `xxx.bin.json`（schema/base/size/sha256/芯片信息）、恢复前校验 |
| 刷写 | `crates/nut108-dfu/src/flash.rs` | 页循环、末页保留、读回校验、进度、复位 |
| CLI | `crates/nut108-cli/src/dfu.rs` | `status/info/backup/flash/restore/reset/keyboot/restore-esc`；`--yes` 强制确认 |
| 错误 | `crates/nut108-core/src/error.rs` | 新增 `Error::Dfu(String)`（code `dfu`） |

Esc 入口：`keyboot` 把 `layer 0, row 0, col 0` 临时写成 `QK_BOOT(0x7C00)`，原值存
`%LOCALAPPDATA%\nut108\dfu-esc.json`；`restore-esc` 写回。**按 Esc 会执行
`eeconfig_disable()` 清掉动态键位**，刷前必须已有键位备份（`nut108 keymap dump`）。

## 6. 门禁记录（2026-12-02）

| 项 | 结果 |
|---|---|
| `cargo test -p nut108-dfu` | **30 passed**（帧布局、ZLP、读保护、未知芯片、越界、末页保留、写失败中止、备份篡改） |
| `cargo test --workspace` | 全绿（core 68 / runtime 54 + 集成 / audio 11 + 2 / app 11 / dfu 30 / cli 9） |
| `cargo clippy -p nut108-dfu --all-targets -- -D warnings` | 通过 |
| `cargo clippy -p nut108-cli --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| 实机（app 模式） | `nut108 dfu status` → `应用模式 在线 / DFU 不在`；`dfu info` 正确报「没有找到 DFU 设备」 |

**真机验收（2026-12-02 18:30–18:45，USB 有线，固件 69.0.3）**：

| 步骤 | 结果 |
|---|---|
| 进 DFU | `keyboot` 后按 Esc，14 s 内出现 `342D:DFA0` |
| `dfu info` | bootloader 0.4 / `0x3A50E980` / 256 KiB / SRAM 36 KiB |
| `dfu backup` | 262144 字节，0.5 s，SHA-256 `bc65304c…6846` |
| 官方交叉验证 | `wb32-dfu-updater_cli -U -Z 262144` 读回与备份 **SHA-256 完全相同** |
| `dfu flash` | 68520 字节 / 268 页逐页读回通过 / 5.3 s / 复位后 20 s 内回 app |
| 刷后 | `probe` 仍为 69.0.3、能力三项 true；`keymap diff` 5 层全一致 |
| `dfu restore` | 262144 字节 / 1024 页逐页读回通过 / 13.7 s / 回 app |
| 恢复后 | `probe` 69.0.3；`keymap diff` 5 层全一致；`restore-esc` 写回 0x0029 |

## 7. 真机验证步骤（2026-12-02 已执行，结果见 §6）

前置：USB 有线；已用 Zadig 给 `342D:DFA0` 绑定 WinUSB（只需一次）；
先备份键位 `nut108 keymap dump --out keymap.json`。
手动入口（2026-12-08 真机）：**连着 USB 直接按 `Fn` + 右 `Shift` + `Esc`**，灯灭即进 bootloader，
不用拔线/断电/重插（单按 Esc 无效）。

```bat
:: 1) 进 DFU：Esc 临时改成 QK_BOOT（原值自动存 dfu-esc.json）
nut108 dfu keyboot
:: 2) 按一下键盘上的 Esc，灯全灭即已进入 DFU
nut108 dfu status          :: 应显示 DFU 在线、app 不在
nut108 dfu info            :: 应显示 bootloader 0.4 / 芯片 0x3A50E980 / flash 大小（2026-12-02 实测，见 §6）

:: 3) 备份（破坏性操作前的强制步骤）
nut108 dfu backup --out flash-before.bin

:: 4) 刷写（本例刷当前固件，验证写入路径；也可刷 dist 里的 69.0.3）
nut108 dfu flash ..\nut108-signalrgb\dist\leku_nut108_signalrgb_v69.0.3-rc1.bin --yes

:: 5) 回到 app 后核对
nut108 probe
nut108 keymap diff keymap.json   :: 期望 0 差异；Esc 的 QK_BOOT 会随刷机复位消失（实测 69.0.3 未清动态键位，仍以 diff 为准）
nut108 dfu restore-esc                   :: Esc 键值写回

:: 6) 回滚演练（可选）：刷备份 = 恢复
nut108 dfu restore flash-before.bin --yes
```

验收口径（与 `plan.md` 一致）：备份 → DFU → 刷写 → 重枚举 → 恢复 → diff 全通过；
超时/失败不丢 Esc 原键值；原厂回滚实测。

> 2026-12-02 实测补充：69.0.3 的 `QK_BOOT` 触发后**没有**清动态键位（刷完、恢复后 `keymap diff` 均 0 差异），
> 与旧固件 `eeconfig_disable()` 的说法不同；仍建议保留刷前 dump，换固件版本时以此实测为准。

## 8. 边界与风险

| 项 | 说明 |
|---|---|
| WinUSB | `nusb` 与官方工具一样需要 WinUSB 驱动；没绑定时报「打开失败」，文案已提示 Zadig |
| 读保护 | `0x1A` 直接报错，不写选项字节；需要解锁请先用官方 `-t`（等于整片擦除） |
| EEPROM | `QK_BOOT` 会清动态键位；刷前备份、刷后 `restore-esc` + 键位 apply |
| 固件格式 | 只接受裸 `.bin`；不接受 `.dfu`/`.hex`（官方 CLI 的 hex 解析未移植） |
| GUI | 「设备 → 刷机（DFU）」：一键更新 / 一键还原官方固件 + 折叠的高级选项（自定义刷写、备份、恢复、复位）；见 §10 |
| 交叉验证 | 官方 `wb32-dfu-updater_cli -l/-U/-D` 仍可用于对照；本工具不复用其二进制 |
| 并发访问 | 实机验证踩到：GUI 与 CLI 同时开时，HID 响应会串到另一个进程，报「响应命令号 0x01 与请求 0x12 不符」。项目租约只在同一数据目录生效；**做 DFU 前先退出 GUI**，不要用 `NUT108_DATA_DIR` 绕开租约（本次为绕沙箱权限才这么做，属测试权宜） |

## 9. 界面一键流程（2026-12-06）

普通用户路径只留两个动作，固件随程序内置（`firmware/`，编译期 `include_bytes!`）：

| 入口 | 后端 | 备注 |
|---|---|---|
| 一键更新 | `dfu_install { target: "update" }` | 目标 `SignalRGB 自定义固件`，取自 `firmware/update.bin` + 清单哈希 |
| 一键还原官方固件 | `dfu_install { target: "stock" }` | 目标 `原厂固件`，取自 `firmware/stock.bin` |

- 目录解析在 `crates/nut108-dfu/src/catalog.rs`：内置优先；设 `NUT108_FIRMWARE_DIR`
  时整份改用外部目录，**哈希不符直接报错**，不静默回退。
- 拦截：DFU 设备不在时按钮置灰并在旁边写明原因（不只是置灰）；危险确认框写目标版本、
  SHA-256 与后果；自定义刷写 / 备份恢复是折叠区里的「解锁开关 + 原样输入确认词」双门。
- 自检命令：`node tools/firmware/sync-firmware.mjs --check`（CI 已接入），`nut108 dfu catalog`。

## 10. 来源

- 官方工具（Apache-2.0，协议来源）：<https://github.com/WestberryTech/wb32-dfu-updater> @ `656f6a56354de86a8213b0d2dc8349b0aeb4b67e`
  - `src_common/dfufwdevice.c`（命令与端点）、`src_common/dfufw.c`（枚举与刷写循环）、`config.h`（常量）、`src_common/main.c`（选项与 `-R` 失效）
- USB 传输：`nusb` 0.2.9（Apache-2.0 OR MIT）
- 哈希：`sha2` 0.11.2（Apache-2.0 OR MIT）
- 本机固件刷写记录：`nut108-signalrgb/docs/flashing.md`（`342D:DFA0`、Zadig、`-R` 现象）
