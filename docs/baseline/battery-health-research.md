# 电池健康 / 充电上限可行性调研

> 调研日期 2026-12-05。问题：能否在 NUT108 上提供类似手机/笔记本的「充电上限」（例如充到 80% 自动停）？
> 结论先行：**不能做真正的阈值充电上限**。缺的不是协议命令，而是硬件执行器和可信电量——两个必要条件都不满足。可做「满电提醒 / 2.4G 电量看板 / 长时间满电提示」，以及一条需要真机实测的有限路径（详见 §5）。

事实来源（全部可读源码，不靠推测）：

| 来源 | 位置 |
|---|---|
| 我们改版固件 | `lie-jiu/nut108-signalrgb`：`firmware/src/signalrgb/{signalrgb.c,signalrgb.h}`、`docs/protocol.md` §0x2E |
| 板级配置 | `banroku/qmk_firmware@master`：`keyboards/leku/nut108/{config.h,nut108.c,wls/wls.c}` |
| 无线模块协议 | 同上：`keyboards/linker/wireless/{module.c,module.h}` |
| 驱动现状 | 本仓库 `docs/baseline/m8-firmware-ext.md` §7、`crates/nut108-core/src/types.rs` |

---

## 1. 结论

| 功能 | 可行性 | 依据 | 代价 |
|---|---|---|---|
| **阈值充电上限**（80%/90% 自动停） | ❌ 不可行 | 无充电控制执行器；且充电场景恰好读不到可信电量（§3） | — |
| **充满提醒 / 建议拔线** | ✅ 可做 | `0x2E` flags bit0/bit1 来自 GPIO 直读，USB 下也真实 | 纯软件，0 固件改动 |
| **2.4G 模式电量看板 / 低电告警** | ✅ 可做 | 2.4G 下 `md_state=CONNECTED`，电量可信；已有 `nut108 status` | 纯软件 |
| **长时间满电提示**（插着不拔） | ✅ 可做 | 记录 `charging && full` 持续时间，超阈值弹提醒 | 纯软件 |
| **循环次数 / SOH 健康度** | ❌ 不可行 | 没有电量计 IC，只有模块的粗粒度百分比，无电压/循环数据 | — |
| **2.4G 纯充电场景断电**（有限路径） | ⚠️ 待实测 | `USB_POWER_EN_PIN (B1)` 是唯一可控供电脚，但语义与效果未知（§5） | 需改板级钩子 + 真机验证 |

---

## 2. 硬件事实

### 2.1 充电相关的引脚（`config.h`）

| 宏 | 引脚 | 方向 | 语义 |
|---|---|---|---|
| `HS_BAT_CABLE_PIN` | A7 | 输入 | USB 线插入检测，`readPin()==true` 表示插线 |
| `BAT_FULL_PIN` | A15 | 上拉输入 | 充电 IC 的满电指示，`readPin()==true` 表示满电 |
| `USB_POWER_EN_PIN` | B1 | 输出 | 注释 "USB ENABLE pin"；`usb_power_connect()` 拉低、`usb_power_disconnect()` 拉高 |
| `BATTERY_CAPACITY_LOW / STOP` | — | — | 15% / 5%，固件原有低电保护阈值 |
| `BAT_FULL_STATE` | — | — | 定义为 1；板级当前逻辑直接读 `readPin()`，未使用此宏 |

**关键点：没有任何充电 IC 的使能脚（CE/EN）或 I2C 控制接口接到 MCU。** MCU 只能「读」插线与满电两个状态，不能「写」充电电流、终止电压或启停。I2C1 在 `config.h` 里虽已配置（100 kHz），但用途不是充电管理。

### 2.2 充电状态机（`nut108.c` 的 `housekeeping_task_user()`）

```c
charging_state = readPin(HS_BAT_CABLE_PIN);
bat_full_flag  = readPin(BAT_FULL_PIN);
if (charging_state && bat_full_flag)      hs_now_mode = MD_SND_CMD_DEVCTRL_CHARGING_DONE;
else if (charging_state)                  hs_now_mode = MD_SND_CMD_DEVCTRL_CHARGING;
else                                      hs_now_mode = MD_SND_CMD_DEVCTRL_CHARGING_STOP;
// 每 1 s：
md_send_devctrl(hs_now_mode);                    // 0x64/0x65/0x66
md_send_devctrl(MD_SND_CMD_DEVCTRL_INQVOL);      // 0x53，查电量
```

`md_send_devctrl()` 在 `module.c` 里只是把命令字节经 UART 发给无线模块（115200 baud，带校验和）。三个 CHARGING 命令的注释是 "battery power control"，但**方向是 MCU → 模块的状态上报**：命令值完全由 `HS_BAT_CABLE_PIN` 决定（拔线才发 STOP），不是「MCU 命令充电停止」。模块固件闭源，收到后是否切断充电不可见；也没有任何从模块回来的「已断电」确认。

### 2.3 电量从哪来

`md_info.bat` 初值 100，由无线模块经 `MD_REV_CMD_BATVOL (0x5C)` 异步回报；主控每 1 s 发 `INQVOL` 查询。没有电压 ADC、没有库仑计，只有一个 0–100 的粗值。

驱动侧已经实机确认的口径（`m8-firmware-ext.md` §7）：

| 链路 | `md_state` | 电量 | 结论 |
|---|---|---|---|
| USB 直连 | DISCONNECTED | 恒 100 | **不可信**，实际是初值 |
| 2.4G dongle | CONNECTED | 真实值 | 可信，`nut108 status` 已展示 |
| 蓝牙 | — | — | 无 raw HID 通道，驱动连不上 |

### 2.4 `USB_POWER_EN_PIN` 是什么

`nut108.c` 里只有三处写它：初始化拉低、`usb_power_connect()` 拉低、`usb_power_disconnect()` 拉高；低功耗唤醒且当前为 USB 时也会调用 `usb_power_connect()`。语义是 LOW = USB 连接/使能，HIGH = USB 断开/关闭。

它控制的是**整板 USB 连接**，不是「只断充电、保持通信」的充电使能。在 USB 有线模式下把它拉高 = 键盘与主机失联，raw HID 通道一起断掉，代价不可接受。

---

## 3. 为什么做不到真正的充电上限

阈值充电上限（像手机/笔记本那样）需要两个必要条件，NUT108 都不满足：

1. **没有执行器。** MCU 侧没有任何可控的充电启停/截止电压接口。`USB_POWER_EN_PIN` 是 USB 总开关，拉高会让有线模式失联；`MD_SND_CMD_DEVCTRL_CHARGING_STOP` 是状态上报，不是可确认的断电命令，且模块固件闭源。
2. **没有可信电量。** 「80% 停」必须知道当前电量，而**唯一需要充电上限的场景就是插着 USB**——此时无线模块 DISCONNECTED，电量恒 100，恰好读不到真实值。2.4G 模式下电量虽可信，但那不是主要充电场景。
3. **没有电量计。** 模块只给 0–100 粗值，没有电压/电流/循环次数，做不了 SOH 健康度估算。

即使通过新增 `0x2F SET_CHARGE_LIMIT` 命令（`0x2F` 在固件里预留未分配）把阈值写进固件 EEPROM，固件也没有东西可以执行——阈值存了也没用。

---

## 4. 可落地的替代方案

| 方案 | 实现位置 | 固件改动 | 说明 |
|---|---|---|---|
| **充满提醒** | 驱动/GUI，轮询 `0x2E` flags bit1 | 无 | 检测 `full` 从 false→true，弹「已充满，建议拔线」。flags 来自 GPIO 直读，USB 下也真实 |
| **长时间满电提示** | 驱动/GUI | 无 | 累计 `charging && full` 时长，超过 N 小时（如 12 h）提示。贴合「长期插电办公」的真实痛点 |
| **2.4G 电量看板** | 驱动/GUI | 无 | 2.4G 下展示电量与低电告警；已有 CLI `nut108 status`，GUI 顶栏可加详情页 |
| **充电时段建议** | 纯文案 | 无 | 「尽量用 2.4G/电池，减少长期满电」的科普提示，不写设备、不误报 |

这四条都不碰硬件、不进写事务、不改变设备行为，属于「陪伴式健康提示」，符合驱动现有的只读状态口径。

---

## 5. 唯一值得实测的探索路径（有限、有风险）

**假设**：在 2.4G 模式下插 USB 只是为了充电（不走 USB 数据），此时拉高 `USB_POWER_EN_PIN` 可能只切断充电输入而不影响 2.4G 通信。若成立，可实现「2.4G 纯充电场景下，电量≥阈值时断电、≤阈值时复电」的伪上限。

**验证步骤**（需真机 + 改固件钩子）：

1. 固件加一条调试命令（如 `0x2F`）读写 `USB_POWER_EN_PIN`，仅在 `get_transport() == TRANSPORT_WLS` 时允许。
2. 开关拨到 2.4G、插 USB，确认 `0x2E` 显示 `charging=1`、`battery` 可信。
3. 连续读 `0x2E`：拉高 B1 后观察 `charging` 是否变 0、电量是否停止上升；同时确认 dongle 打字不断连。
4. 若 `charging` 不变 0 → B1 不在充电路径上，此路封死，只保留 §4 方案。

**风险**：B1 拉高可能触发 USB 断开/低功耗状态机（`usb_power_disconnect()` 与唤醒逻辑耦合），导致需要重新插线才能恢复。必须先整片备份固件，且只在实验分支做。

**结论预期**：即便实测成立，也只覆盖 2.4G+插线充电这一种场景，USB 有线模式（最常见的长期插电场景）仍然做不了——因为那会断掉键盘与主机的连接。因此它不适合作为产品功能宣传。

---

## 6. 明确不做

- 不做 `0x2F SET_CHARGE_LIMIT` 之类的写命令：没有执行器，写了等于骗用户。
- 不做 SOH / 循环次数：数据源不存在。
- 不做 USB 有线模式的任何充电干预：会断主机连接。
- 不把 `CHARGING_STOP` 当作可控断电命令：它是状态上报，语义未验证。

---

## 7. 下一步建议

如果目标是「电池健康」这个功能卖点，性价比最高的组合是 §4 的前三条：**满电提醒 + 长期满电提示 + 2.4G 电量看板**。三者都可以在纯驱动/GUI 层落地，不需要重刷固件，也没有误报风险。

如果确实要硬件级的充电上限，只能走硬件改造：在充电 IC 的 CE/EN 脚引出到 MCU 空闲 GPIO（或换成带 I2C 的充电 IC），再配合 2.4G 电量闭环。这已经超出固件/驱动范围，且需要拆机、改板、重新验证电池安全。
