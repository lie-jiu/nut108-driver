# 固件扩展调研：读色 / 连接方式 / 电量

> 状态：**调研完成；固件 69.1.0-rc1 已刷机，USB 与 2.4G 双链路真机验证通过（2026-12-02）**。
> 线格式见 §3、固件实现见 §4、真机结果见 §7；驱动侧可以开始接入。

调研日期 2026-12-02。事实来源全部是可读源码，不靠记忆：

| 来源 | 位置 |
|---|---|
| 固件扩展层 | `lie-jiu/nut108-signalrgb@4b53c51`：`firmware/src/signalrgb/signalrgb.c` / `.h`、`docs/protocol.md` |
| 板级 | `banroku/qmk_firmware@8e8ae40`：`keyboards/leku/nut108/{config.h,nut108.c,wls/wls.c}` |
| 无线模块 | 同上：`keyboards/linker/wireless/{wireless.c,module.c,module.h,md_raw.c,transport.h}` |
| QMK 灯缓冲 | 同上：`quantum/rgb_matrix/rgb_matrix_drivers.c`（`rgb_matrix_ws2812_array`） |
| 驱动现状 | 本仓库 `crates/nut108-core/src/{protocol.rs,types.rs,error.rs}`、`docs/design.md` §3 |

---

## 1. 结论

| 功能 | 可行性 | 依据 | 新增命令 | 风险 |
|---|---|---|---|---|
| **读色**（读当前实际显示颜色） | **可做，零新增 RAM** | `rgb_matrix_ws2812_array[230]` 是 QMK 全局符号，`nut108.c` 已 `extern` 并用它做镜像；`signalrgb_led_map[130]` 现成 | `0x2D GET_LED_COLORS` | 依赖 QMK 内部符号；2.4G 下 15 包较慢 |
| **连接方式** | **可做** | `wireless_get_current_devs()` 返回 `DEVS_USB/BT1..5/2G4`；`get_transport()` 返回 `TRANSPORT_USB/WLS`；`md_getp_state()` 返回模块连接态 | `0x2E GET_DEVICE_STATUS` | 蓝牙模式无 raw HID 通道，驱动本身连不上，UI 要按「不支持」处理 |
| **电量** | **可做**（推翻 design.md 旧结论） | `module.h` 导出 `md_getp_bat()`（0–100）与 `md_inquire_bat()`；模块经 `MD_REV_CMD_BATVOL(0x5C)` 回报；`nut108.c` 原本每 1 s 发一次 `INQVOL` | 同上 `0x2E` | **SignalRGB 接管期间 `housekeeping_task_user` 被短路**，电量/充电脚都不会刷新，新命令必须自己补查询 |

三条合成**两条命令**：读色单独一条（要分包），电量与连接方式合成一条状态查询（省往返，也省命令号）。

---

## 2. 命令号：为什么必须重分配

### 2.1 现状（全部占用）

| 段 | 用途 | 状态 |
|---|---|---|
| `0x01`–`0x15` | VIA 标准（协议版本、键位、宏、层、编码器） | 已用，**不得占用** |
| `0x16`–`0x20` | VIA 保留 / 未定义 | 空档，**不建议**（未来 VIA 扩展可能落这里） |
| `0x21` | **冲突**：VIA `VendorConfig` 与 SignalRGB `GET_QMK_VERSION` 同号 | 已用，靠响应内容分流 |
| `0x22`–`0x28` | SignalRGB 标准（协议版本、UID、推流、接管、灯数、固件类型） | 已用 |
| `0x29`–`0x2C` | 本项目扩展（compact / 帧提交 / 21 段电平 / 装饰灯脉冲） | 已用（69.0.1–69.0.3） |
| `0xFE` / `0xFF` | VIA 错误 / 未处理 | 保留，**不得占用** |

`0x2A`/`0x2B` 已分别被 `SIGNALRGB_FRAME_COMMIT` 与 `SET_SIGNALRGB_LEVELS` 占用，不可复用；`0x2C` 也已被装饰灯占用。**新命令只能从 `0x2D` 起。**

### 2.2 可用性与冲突面

- `0x2D` 起在 VIA 顶层命令表里没有定义，`via_command_kb` 会先被 `srgb_raw_hid_rx()` 拦截并 `return true`，VIA 不会看到这一包。
- 上游 `bhctsntrk/nut65-signalrgb` 只发 bin/hex，无源码；本项目的命令表已经独立扩到 `0x2C`，`0x2D+` 属本项目自留段。
- 老固件（≤ 69.0.3）不认识新命令：`srgb_raw_hid_rx()` 返回 `false` → 落到 VIA 默认分支 → 回 `0xFF`（`id_unhandled`）。**这天然就是能力探测**，比版本号更可靠，驱动要按「收到 0xFF = 不支持」处理而不是当协议错误。

**实测（2026-12-02 本轮，69.0.3，USB 有线，`nut108 raw`）**：

```
> nut108 raw "2D 00 01"  →  ff 00 01 00 …   // 第 0 字节 0xFF，第 1/2 字节原样回显请求
> nut108 raw "2E"        →  ff 00 00 00 …
> nut108 raw "2F"        →  ff 00 00 00 …   // 对照组
```

三个号一律回 `0xFF`，与 `quantum/via.c` 的 `default: *command_id = id_unhandled; raw_hid_send(...)` 完全一致。结论：**当前固件上 `0x2D`/`0x2E`/`0x2F` 均未被占用**，且「0xFF = 不支持」的探测路径已实机成立。注意响应第 1/2 字节是**请求回显**而不是状态，探测时只看第 0 字节。

### 2.3 提案

| 命令 | 名称 | 起始版本 | 说明 |
|---|---|---|---|
| `0x2D` | `GET_LED_COLORS` | 69.1.0 | 读当前 ws2812 缓冲，最多 9 颗/包 |
| `0x2E` | `GET_DEVICE_STATUS` | 69.1.0 | 电量 + 连接方式 + 充电 + 接管状态，一包返回 |
| `0x2F` | — | — | **预留不分配**（后续无线模块版本 / 信号强度等） |

版本号建议 **69.1.0**（minor +1）：`0x29`–`0x2C` 是同一推流能力线的补丁级修正，读色与状态是全新能力线。驱动侧用 `>= 69.1.0` 判定，同时保留 `0xFF` 探测兜底。

---

## 3. 线格式

### 3.1 `0x2D GET_LED_COLORS`

```
请求: [0x2D, start, count, 0 × 29]
响应: [0x2D, start, count, status, r0,g0,b0, r1,g1,b1, ..., r8,g8,b8]   // 5 + 27 = 32
```

| 字段 | 取值 | 说明 |
|---|---|---|
| `start` | 0–129 | **逻辑灯索引，固定语义，不随 compact 变化** |
| `count` | 0–9 | 与 `0x24` 推流同上限，复用 `MAX_LEDS_PER_PACKET` |
| `status` | 0 / 253 / 254 | 0 = OK；253 = `start+count > 130`；254 = `count > 9` |

要点：

- **索引固定 130 语义**，与 `0x24` 在 compact 下只吃 0–20 不同。读色是「读实际」，统一索引驱动侧最简单；compact 下未点亮的键区灯就是 0，如实反映。
- 实现直接读 `rgb_matrix_ws2812_array[signalrgb_led_map[start + i]]`，**不新增任何静态缓冲**。
- 读到的是 flush 之前的当前帧缓冲，最多落后一帧（`RGB_MATRIX_LED_FLUSH_LIMIT` = 16 ms），预览用途足够。
- 全量 130 颗 = 15 包；compact 想快可以只读 `109..129`（21 锚点，3 包），铺开逻辑用驱动侧现成的 `KEY_BAND`。

### 3.2 `0x2E GET_DEVICE_STATUS`

```
请求: [0x2E, 0 × 31]
响应: [0x2E, status, battery, devs, transport, md_state, flags, 0 × 25]
```

| 字节 | 字段 | 取值 |
|---|---|---|
| 1 | `status` | 0 = OK；1 = 不支持（非无线构建没有 `md_*` 模块） |
| 2 | `battery` | 0–100，直接读 `md_info.bat`（**初值 100**，固件不区分「未知」）。产品口径：驱动只在 `transport == WLS` 时展示，USB 有线一律显示「有线供电」 |
| 3 | `devs` | `DEVS_*`：0 = USB，1–5 = BT1–BT5，6 = 2.4G |
| 4 | `transport` | `transport_t`：0 = NONE，1 = USB，2 = WLS |
| 5 | `md_state` | `MD_STATE_*`：0 = NONE，1 = PAIRING，2 = CONNECTED，3 = DISCONNECTED，4 = REJECT |
| 6 | `flags` | bit0 充电中；bit1 充满；bit2 SignalRGB 接管中；bit3 compact；bit4 电平有效 |

组合语义（驱动侧展示口径）：

| `devs` | `transport` | `md_state` | 结论 |
|---|---|---|---|
| USB | USB | — | **USB 有线**（正常工作） |
| 2.4G | WLS | CONNECTED | **2.4G 已连接** |
| 2.4G | WLS | PAIRING / DISCONNECTED | 2.4G 配对中 / 未连（dongle 不在） |
| BT1–5 | WLS | CONNECTED | 蓝牙已连，但**驱动没有 raw HID 通道**，UI 显示「蓝牙模式不支持」 |

> 蓝牙为什么做不到：`replaced_hid_send()` 在 `TRANSPORT_WLS` 下走 `md_send_raw()` → UART → 无线模块，只有 **2.4G dongle** 会把 raw 包转回 USB HID。蓝牙链路上没有这个转接，主机的查询到不了键盘。驱动能连上的只有 USB 与 2.4G 两种物理路径。

---

## 4. 固件侧实现要点（已落地，commit `ed39be9`）

### 4.1 读色：不需要新缓冲

`nut108.c` 已经证明符号可用（`patch_nut108.py` 第 2 步就是把它提到文件作用域）：

```c
extern LED_TYPE rgb_matrix_ws2812_array[RGB_MATRIX_LED_COUNT];
```

`signalrgb.c` 里加同样的 extern 即可。**建议把读色函数直接放在 `signalrgb.c`**——`signalrgb_led_map` 本来就是这个文件的 `static` 表，`nut108.c` 一行都不用改：

```c
// signalrgb.c（推荐；映射表与 response 都在本文件，零 patch 改动）
static void signalrgb_read_led_colors(uint8_t *data) {
    const uint8_t start = data[1];
    const uint8_t count = data[2];

    signalrgb_reset_response(GET_LED_COLORS);
    response[1] = start;
    response[2] = count;
    if (count > SIGNALRGB_READ_LEDS_PER_PACKET) {
        response[3] = DEVICE_ERROR_LED_COUNT;
    } else if ((uint16_t)start + count > SIGNALRGB_LOGICAL_LED_COUNT) {
        response[3] = DEVICE_ERROR_LED_BOUNDS;
    } else {
        response[3] = 0;
        for (uint8_t i = 0; i < count; i++) {
            const uint8_t phys = signalrgb_led_map[start + i];
            const uint8_t off  = 4 + i * 3;
            response[off]     = rgb_matrix_ws2812_array[phys].r;
            response[off + 1] = rgb_matrix_ws2812_array[phys].g;
            response[off + 2] = rgb_matrix_ws2812_array[phys].b;
        }
    }
    signalrgb_send_current_response();
}
```

错误分支也回填 `start`/`count`，主机不用猜是哪一段失败。

（备选）若坚持把 wrapper 放 `nut108.c`（把 QMK 内部符号收敛到一处），必须先把 `signalrgb_led_map` 的 `static` 去掉再加 `extern`，**不要两边各抄一份映射表**。

### 4.2 状态：必须自己补查询（本调研最关键的一条）

`patch_nut108.py` 第 5 步把 `housekeeping_task_user()` 整段短路：

```c
if (signalrgb_sync_mode()) {
    return;      // ← 接管期间，下面这些全部不跑
}
```

而 `nut108.c` 的电量与充电状态全在这个函数里：

```c
charging_state = readPin(HS_BAT_CABLE_PIN);
bat_full_flag  = readPin(BAT_FULL_PIN);
...
md_send_devctrl(hs_now_mode);                        // CHARGING / CHARGING_STOP / CHARGING_DONE
md_send_devctrl(MD_SND_CMD_DEVCTRL_INQVOL);          // 每 1 s 查一次电量
```

**后果**：只要 SignalRGB 接管（用户正在用灯效/律动），`md_info.bat` 就停止刷新、`charging_state` 冻结、键盘自己的电池指示灯也不更新。`0x2E` 若直接读缓存，会返回一个永不变化的值。

所以固件侧必须：

```c
#include "wireless.h"        // md_getp_bat / md_getp_state / wireless_get_current_devs

static void signalrgb_get_device_status(void) {
    static uint32_t last_inquiry = 0;
    // 接管期间 housekeeping 被短路，电量轮询要在这里补；
    // md_inquire_bat() 是异步的，本包返回的是上一次缓存。
    if (!last_inquiry || timer_elapsed32(last_inquiry) >= 1000) {
        last_inquiry = timer_read32();
        md_inquire_bat();
    }

    uint8_t flags = 0;
#ifdef HS_BAT_CABLE_PIN
    if (readPin(HS_BAT_CABLE_PIN)) flags |= 0x01;
#endif
#ifdef BAT_FULL_PIN
    if (readPin(BAT_FULL_PIN)) flags |= 0x02;
#endif
    if (signalrgb_enabled)      flags |= 0x04;
    if (signalrgb_compact)      flags |= 0x08;
    if (signalrgb_levels_valid) flags |= 0x10;

    signalrgb_reset_response(GET_DEVICE_STATUS);
    response[1] = 0;
    response[2] = *md_getp_bat();
    response[3] = wireless_get_current_devs();
    response[4] = (uint8_t)get_transport();
    response[5] = *md_getp_state();
    response[6] = flags;
    signalrgb_send_current_response();
}
```

非无线构建（如 nut65 移植，没有 `WIRELESS_ENABLE`）要整段 `#ifdef` 包住，`0x2E` 回 `status = 1`（不支持）而不是编不过；`0x2D` 读色与无线无关，两端都能用。

### 4.3 改动清单（固件仓库）

| 文件 | 改动 |
|---|---|
| `firmware/src/signalrgb/signalrgb.h` | `SIGNALRGB_FW_VERSION_MINOR` 0 → 1；enum 加 `GET_LED_COLORS = 0x2D`、`GET_DEVICE_STATUS = 0x2E`；`SIGNALRGB_READ_LEDS_PER_PACKET 9` |
| `firmware/src/signalrgb/signalrgb.c` | 两个 case + 两个函数；`#include "wireless.h"`（`WIRELESS_ENABLE` 内） |
| `firmware/patch_nut108.py` | 推荐方案无需改；若走 `nut108.c` wrapper，需去 `signalrgb_led_map` 的 `static` 并追加函数 |
| `docs/protocol.md` | 新增两节；命令表补两行；注明 `0x2E` 的接管期语义 |
| `.github/workflows/build-firmware.yml` | `nm` 符号检查只在走 `nut108.c` wrapper 时需要加 |

### 4.4 时序与代价

| 项 | 数值 | 影响 |
|---|---|---|
| `0x2D` 单包处理 | 9 次数组访问 + 27 字节拷贝 | 可忽略 |
| `0x2D` 全量 130 颗 | 15 次 HID 往返 | USB ~15 ms；2.4G 待实测（估 75–225 ms） |
| `0x2E` 单次 | 2 次 `readPin` + 1 次 `md_inquire_bat()`（节流 1 s） | 可忽略；`md_inquire_bat()` 在 `smsg` 忙时直接返回 false |
| 新增 RAM | **0 字节** | 读色复用 QMK 缓冲，状态只用栈 |

**不要在 30 fps 推流路径里读色**：一帧 90 包/s 已占满节奏，再插 15 包查询会打乱 `0x24`→`0x2A` 的帧序。驱动侧规则：律动运行时禁用读色；读色只在用户停留在灯效页时以 ≤ 1 Hz 轮询。

---

## 5. 固件侧结论（2026-12-02 已定，commit `ed39be9`）

| # | 问题 | 结论 |
|---|---|---|
| 1 | `0x2D` / `0x2E` 是否空闲 | **空闲**：69.0.3 实测三个号一律回 `0xFF`；已分配 |
| 2 | `0x2E` 是否允许触发 `INQVOL` | **允许**：接管期由命令自己补查询，节流 1 s；`smsg` 忙时 `md_inquire_bat()` 自行放弃 |
| 3 | 读色函数放哪 | **`signalrgb.c`**：映射表与 response 都在本文件，`patch_nut108.py` 零改动 |
| 4 | 版本号 | **69.1.0**（minor：新增能力线） |
| 5 | `0x2F` | **留白不分配** |

已生效：**固件 69.1.0-rc1 已刷机并通过真机用例（见 §7）**，驱动侧已于 2026-12-02 按 §6 接入 core / runtime / CLI / GUI（落点见 §6 表末注）。

已落地的固件改动：`signalrgb.h`（版本 + 两号 + flags 位）、`signalrgb.c`（extern + 两个命令 + 两个 case）、`docs/protocol.md`（两节 + 命令表）、`docs/handoff.md`、`README.md`、CI release notes。本地用桩头跑了 `gcc -fsyntax-only -Wall -Wextra`，无线与非无线两个分支均零警告；**真编译仍靠 GitHub Actions**（本机无 QMK 树）。

---

## 6. 驱动侧改动（2026-12-02 已落地）

| 层 | 文件 | 改动 |
|---|---|---|
| core | `protocol.rs` | `SrgbCommand` 加两号；`encode_led_colors_query()`；`decode_led_colors()` / `decode_device_status()`；单包上限复用 `MAX_LEDS_PER_PACKET` |
| core | `types.rs` | `DeviceCapabilities` 加 `supports_led_readback` / `supports_device_status`；`apply_signalrgb_version` 加 `>= 69.1.0`；新增 `ConnectionKind` / `Transport` / `ModuleState` / `DeviceStatus`（`battery_display()` 封装「只在 WLS+CONNECTED 可信」口径） |
| runtime | `session.rs` / `actor.rs` | `device_status` / `read_led_colors` / `read_all_led_colors`（15 包分页）走普通命令通道，不进 `Servicing`；读色在律动推流中被拒绝，状态查询允许；握手前 `drain_pending()` 清 2.4G dongle 残留响应 |
| cli | `main.rs` | `nut108 status`（电量/连接/接管状态，`--json`）；`nut108 colors --start --count`（默认 130 颗，`--json`）；`probe` 增两行能力位 |
| app | `commands.rs` | `device_status` / `read_led_colors` 两个 Tauri command |
| web | 顶栏 | 连接徽章：`USB 有线` / `2.4G · 78%` / `蓝牙模式（不支持）`，2 s 轮询、失败静默 |
| web | 灯效页 | 「单键上色」新增「读取灯色」→ 130 格只读色条，只读不写；律动运行时禁用 |
| 测试 | fake/mock | 会话分页读色、状态解码与能力位单测；浏览器 mock 两命令 + 当时冒烟 52/52（新增徽章与读色断言） |

与预案的差异：**没有新增 `Error::Unhandled(u8)`**——驱动不做 `0xFF` 探测，能力一律按版本位判定，保留原来的 `Protocol` 分类即可，避免动 `validate_response` 的错误文案。产品口径三条（USB 不显示电量 / 蓝牙永不算已连接 / 读色只读）已按表实现。

产品口径三条：

1. **USB 有线不显示电量**——实测 USB 下 `md_state = DISCONNECTED`、`bat` 恒 100（见 §7.1），显示「有线供电」比显示假数字好；2.4G 下才显示百分比。
2. **蓝牙永不显示为「已连接」**——驱动根本没有通道，只能提示切到 USB 或 2.4G。
3. **读色是只读预览**，不写设备、不进 Profile、不触发 EEPROM。

---

## 7. 真机结果与未验项

### 7.1 USB 有线（2026-12-02 19:20）

固件 69.1.0-rc1（tag `v69.1.0-rc1`，CI `46869530296`，bin 68736 B / SHA256 `450d35b3…8543`；刷前整片备份 `bc65304c…6846`，刷后 `keymap diff` 5 层 0 差异）：

| 用例 | 结果 |
|---|---|
| `0x2E` 基本 | `2e 00 64 00 01 00 03`：bat 100 / devs USB / transport USB / md_state 3（DISCONNECTED）/ flags 0x03（充电 + 充满） |
| `0x2D` 9 灯 | 正常返回原厂渐变；`count=10` → `fe`(254)，`127+9` → `fd`(253)，`121+9`（130 边界）通过，`count=0` 通过 |
| compact | `29 01` 后 `27` 回 21，读 `109–117` 锚点正常；`122+9` → 253；`29 00` 后 `27` 回 130 |
| 接管 | `25` 后 flags `0x07`（多 bit2），`26` 后回 `0x03` |

**由此确认的产品口径**：USB 直连时 `md_state = DISCONNECTED`（无线模块不在线），`md_info.bat` 恒为 100，**USB 下不能显示电量**——与 §6 的第 1 条一致，现在有实测依据。

### 7.2 2.4G dongle（2026-12-02 19:30）

设备：`NUT108 2.4G WIRELESS`，路径 `MI_02`，固件 69.1.0。单连接连续发 30 次（hidapi 直连，不经 CLI 进程重开）：

| 用例 | 结果 |
|---|---|
| `0x2E` | `2e 00 64 06 02 02 02`：devs=6(2.4G) / transport=2(WLS) / md_state=2(CONNECTED) / flags=0x02（充满，未充电）——**三字段组合语义成立** |
| `0x21` / `0x2E` / `0x2D` 单包 | 各 **30/30**，p50 **20 ms**，max 28 ms |
| 全量读色 130 颗 | 15 包 / **305 ms** / 全成功 |
| compact 21 锚点 | 3 包 / **63 ms** / 全成功 |

**延迟口径**：20 ms/包 = dongle 50 Hz 轮询周期，不是固件开销。UI 轮询建议：全量读色 1 Hz、compact 2 Hz，均远低于链路能力。

**短连接陷阱**：CLI 每次新开进程且不做 drain 时，20 次 `2E` 约有 3 次拿到上一条的迟到响应（报「响应命令号 0xXX 与请求 0xYY 不符」）。根因是 dongle 会缓存进程退出前未被消费的 raw 响应。**长连接（GUI、`nut108 watch`）不受影响**；驱动侧已在 `Session::handshake()` 开头加 `drain_pending()`（最多 8 帧 / 1 ms），CLI 短连接也一并覆盖。

### 7.3 剩余未验项

| # | 未验项 | 验证方法 |
|---|---|---|
| 1 | 接管期间电量是否随时间变化 | 2.4G 下开 `25` 接管，几分钟内反复读 `0x2E`，看 `battery` 是否单调变化 |
| 2 | `rgb_matrix_ws2812_array` 跨 QMK 版本稳定性 | 升级 `banroku` 树时 `nm` 检查符号 |
| 3 | 读色与 30 fps 推流并发 | 推流中插 1 Hz 读色，统计 `0x24` 错误帧与丢帧 |
| 4 | 蓝牙模式下主机能否枚举到 raw HID | 蓝牙配对后 `nut108 probe`（预期枚举不到，确认「蓝牙不支持」为最终结论） |

---

## 8. 明确不做

- 不做「写连接方式」（切 transport 会断连，属固件/硬件开关职责）。
- 不做「读装饰灯档位」——`0x2C` 已定案：外部灯控芯片没有读回通道。
- 不做电量告警/自动休眠联动——固件已有 `BATTERY_CAPACITY_LOW(15)` / `STOP(5)` 逻辑，驱动不重复实现。
- 不占用 `0x16`–`0x20`（VIA 保留段）、`0xFE`/`0xFF`。
