# 官方 Web Driver 事实清单（2026-11-29）

> 来源：<https://weikavnut108.hsgaming.cn/>，Next.js App Router + Chakra UI，WebHID。
> 全部结论来自对 `_next` 前端 chunk 的只读分析（文件与哈希见 [sources.md](sources.md)）。
> 本文只记录事实与差异，不复制官方代码或资源。

## 1. 设备接入

| 项 | 观测值 |
|---|---|
| 过滤条件 | `navigator.hid.requestDevice({ filters: [{ usagePage: 65376, usage: 97 }] })`，即 `0xFF60` / `0x61` |
| 内部标识 | `usage: 97, usagePage: 65376, interface: 1, vendorId, productId, productName` |
| path | 优先 `crypto.randomUUID()`，否则 `kb-path:<随机数>`（不是系统路径，仅供前端缓存键） |
| 打开 | `open()` 后注册 `inputreport` 监听；写用 `sendReport(0, payload[1..])`，即 32 字节无 report ID |
| 断连 | `onDisconnect` 里清监听并广播，页面提示重新连接 |

内部发出的一帧始终先拼 `[0, cmd, ...payload]`、补零到 33 字节，再 `sendReport(0, frame.slice(1))`；
与固件侧「主机写 33 字节 / 读 32 字节」一致。

## 2. 四个主模块

导航项为 `{name, lable, mode}` 结构，`lable` 是 i18n key（`cn/common.json`、`en/common.json`）：

| 顺序 | name | 文案 key | 页面职责 |
|---|---|---|---|
| 1 | `key` | 300 | 改键：层切换、键码库、3D/2D 键盘、配置写入 |
| 2 | `light` | 301 | 灯效：效果卡片、亮度、速度、颜色、逐键上色、休眠 |
| 3 | `macro` | 302 | 宏：16 条宏（`getMacroCount` 为准）、录制、导入导出、写入缓冲 |
| 4 | `config` | 305 | 配置方案：3 默认 + 自定义、重命名/复制/删除/导入/导出/应用 |

配置页还有“其他”入口：固件版本、EEPROM 重置（`0x0A`）、厂商 `0x21` 开关、`jumpToBootloader()`。

## 3. 命令矩阵（前端封装 → VIA 命令）

响应下标是 32 字节数组的下标；所有响应 `response[0]` 回填命令号。

| 前端方法 | 命令 | 请求载荷 | 取值 |
|---|---|---|---|
| `getProtocolVersion` | `0x01` | `[]` | `resp[1..2]` 大端 |
| `getKeyboardValue` | `0x02` | `[id, ...]` | `resp[1+len ..]` |
| `setKeyboardValue` | `0x03` | `[id, ...]` | — |
| `getKey` | `0x04` | `[layer, row, col]` | `resp[4..5]` 大端 |
| `setKey` | `0x05` | `[layer, row, col, hi, lo]` | `resp[4..5]` 回显 |
| `setCustomMenuValue` | `0x07` | 任意 | — |
| `getCustomMenuValue` | `0x08` | 任意 | `resp[len..]` |
| `commitCustomMenu` | `0x09` | `[channel]` | — |
| `resetEEPROM` | `0x0A` | `[]` | — |
| `jumpToBootloader` | `0x0B` | `[]` | — |
| `getMacroCount` | `0x0C` | `[]` | `resp[1]` |
| `getMacroBufferSize` | `0x0D` | `[]` | `resp[1..2]` 大端 |
| `getMacroBytes` | `0x0E` | `[offsetHi, offsetLo, 28]` | `resp[4..]` |
| `setMacroBytes` | `0x0F` | `[offsetHi, offsetLo, len, ...bytes]` | — |
| `resetMacros` | `0x10` | `[]` | — |
| `getLayerCount` | `0x11` | `[]` | `resp[1]`；协议 <8 时前端硬编码 4 |
| `getKeymapBuffer` | `0x12` | `[offsetHi, offsetLo, len]`，`len ≤ 28` | `resp[4..4+len]` |
| `fastWriteRawMatrix` | `0x13` | `[offsetHi, offsetLo, len, ...]`，步长 28 | — |
| `getEncoderValue` | `0x14` | `[layer, idx, 0]` | `resp[4..5]` |
| `setEncoderValue` | `0x15` | `[layer, idx, 0, hi, lo]` | — |
| `getConflict` | `0x21` | `[0]` | 整包 |
| `setConflict` | `0x21` | `[1, on]` | — |

**`0x21` 冲突已实证**：官方“其他”页用它做厂商开关，而 SignalRGB 基线同号命令是 `GET_QMK_VERSION`（返回 `[0x21,0,0,0]`）。
主机必须按 `firmware_kind` 分流；v0.1 只做只读识别，不提供写开关（与 plan.md §4 D13、§6.2 一致）。

### 3.1 灯效与逐键颜色（custom channel 语义）

| 前端方法 | 命令 | 载荷 | 响应 |
|---|---|---|---|
| `setRGBMode` | `0x07` | `[3, 2, mode]` | — |
| `getRGBMode` | `0x08` | `[10]` | `resp[2]` |
| `setEffectBrightness` | `0x07` | `[3, 1, v]` | — |
| `getEffectBrightness` | `0x08` | `[3, 1]` | `resp[3]` |
| `setEffectSpeed` | `0x07` | `[3, 3, v]` | — |
| `getEffectSpeed` | `0x08` | `[3, 3]` | `resp[3]` |
| `setEffectColor` | `0x07` | `[3, 4, hue, sat]` | — |
| `saveLighting` | `0x09` | `[3]` | — |
| `getSleepTimeout` | `0x08` | `[0, 1]` | `resp[3]` |
| `setSleepTimeout` | `0x07` | `[0, 1, v]` | — |
| `getKeyColor` | `0x08` | `[0, 3, 0, row, col]` | `resp[6]=sat, resp[7]=hue` |
| `setKeyColor` | `0x07` | `[0, 3, 0, row, col, hue, sat]` | — |
| `saveKeyColor` | `0x07` | `[0, 2, 0]` | — |

与 plan.md §6.5 的差异与补充：

1. 官方逐键读色是**逐格串行**（`getKeyColors` 双层循环，每次一个 `0x08`），7×21 就是一帧 147 次往返。
   原生实现优先走批量（`[0x08, 0x00, 0x02, 0x00]` 取通道 / value 4 取连续块），官方路径只作对照，不照抄。
   **真机限定**：value 4 批量读只对记录 0 生效（见 `m1b-results.md` §7），记录 1/2/3 必须逐格读 `0x08 00 03`，每次 147 次往返；备份 4 通道时不可只用批量路径。
2. `setKeyColor` 对 **`(row=5, col=6)` 特判**：连续写 `(4..8, 6)` 五格后立即 `saveKeyColor()`。
   这与固件侧 99 颗侧灯从灯共享矩阵单元的处理相关，v0.1 必须实测确认后再决定是否照做。
3. **2026-11-29 更正**：`setKeyColor = 07 00 03 00 <row> <col> <S> <H>` 中 `00` 是**记录 0**（固件渲染用），`03` 是 `setCustomMenuValue` 的子命令号。旧表述「官方只写 channel 3」把子命令号误当成通道/记录号，据此把本项目 `WRITABLE_RECORD` 定成 3，导致写 3 读 3 自洽但物理灯效不变。真机验证后已改为记录 0。
4. 官方写键位只写 `layer 0..layerCount-1` 且**按层顺序整层写**，没有 diff；原生实现要写后读回比对。

### 3.2 宏字节编码（已实机播放验证）

宏缓冲逐字节对应 QMK `send_string` 的 NVM 解析（`quantum/send_string/send_string.c`）。
**每个控制码前必须有前缀 `0x01`（`SS_QMK_PREFIX`）**，这是最容易漏的一字节：

| 字节序列 | 含义 | 后随 |
|---|---|---|
| `01 01` | 点按 | 1 字节键码 |
| `01 02` | 按下 | 1 字节键码 |
| `01 03` | 抬起 | 1 字节键码 |
| `01 04` | 延迟 | ASCII 数字（`0x30`–`0x39`），以 `0x7C`（`|`）结束 |
| `00` | 该条宏结束 | — |

没有前缀时，`0x04` 会退化成普通 ASCII 字符（EOT，不产生按键），后面的数字被原样打出。
实机第一次测试就是因为漏了前缀，输出成了 `120|`。

写入顺序（`0x10` 清空 → 哨兵 → 分块 → 收尾）：

1. 读 `0x0D` 取**设备实际容量**（这台 1380 字节，不是 QMK 默认 510）；
2. `0x10` 清空；
3. `0x0F [cap-1, 1, 0xFF]` 写哨兵——缓冲末字节非 0 时固件拒绝播放任何宏；
4. 按 28 字节分块 `0x0F [offsetHi, offsetLo, len, ...]` 写正文；
5. `0x0F [cap-1, 1, 0x00]` 收尾。

实机验证（2026-11-29，M0 临时映射到 `KC_PAUSE`）：

```text
01 01 0b  01 01 0c  01 04 31 32 30 7c  01 01 28  00   # tap H, tap I, delay 120, tap Enter
01 02 e1  01 01 1e  01 03 e1           00               # down LShift, tap 1, up LShift
```

按键后输出 `hi` 与换行；`tap A → tap ENTER → tap B` 输出两行，播放路径成立。

> **输入法注意**：中文输入法状态下会吞掉宏里的 Enter（表现为有 `hi` 但不换行），
> 切到英文输入法即可。这与字节格式无关，是 IME 抢了回车。
>
> 官方前端 JS 编码器对每条动作都发 `01 02|03 <键码>` 再加 `01 04 <延时>|`，
> 即「按下/抬起 + 延时」的组合；本项目按动作语义编码，两者都能被同一解析器接受。

## 4. 配置方案（主机侧）

- 存储：`localStorage.keycode_profiles` = `[{ name: string, config: string|null }]`，默认 `配置1/2/3`，`config` 是二次编码的 JSON 字符串。
- 当前选中：`localStorage.selected_profile_index`（整数，越界自动夹到 `length-1`）。
- 损坏处理：解析失败或校验不过 → `removeItem` 并回到默认三项，控制台 `配置方案数据无效，已重置为默认值`。
- 删除限制：索引 `<3` 拒绝（`默认配置（配置1/2/3）不允许删除`）；数组长度 `≤3` 时 `没有可删除的自定义配置`。
- 导出：`JSON.stringify(config, null, 2)` → 文件名固定 `keycode-profile.json`。
- 导入：读文件 → `JSON.parse` → 校验器只要求 `Array.isArray(e) && e.length > 0`，几乎不校验结构（原生版必须更严格，见 plan.md §9.1）。
- 应用：`e.slice(layer*rows*cols, (layer+1)*rows*cols).map(item => item.key)` 拼出每层键码，再 `writeRawMatrix`。
  即**导出格式是扁平键位数组，元素带 `key` 字段**；不含层名称、宏、灯效。
- 宏单独存 `localStorage.macro_arr` = `[{ name, list: action[] }]`，当前动作列表另存 `macro_action_list`。

结论：官方“配置方案”只覆盖键位，不含宏/灯效/休眠；原生版 Profile 结构需要**扩展**而不是照抄，
导入官方 `keycode-profile.json` 时必须做一次结构识别（扁平数组 → 仅键位）。

## 5. 灯效清单

前端 `lable`/`effect` 表共 16 项（`effect` 是 QMK 效果编号，`nightness`/`speed` 为是否显示对应滑条）：

| 中文名 | effect | 亮度滑条 | 速度滑条 |
|---|---:|---|---|
| 单色常亮 | 2 | 有 | 无 |
| 单色呼吸 | 5 | 有 | 无 |
| 红尘滚滚 | 6 | 有 | 无 |
| 吉祥风火轮 | 9 | 有 | 无 |
| 风吹麦浪 | 13 | 有 | 无 |
| 勇往直前 | 15 | 无 | 有 |
| 顶峰相聚 | 16 | 有 | 无 |
| 璀璨星河 | 24 | 有 | 无 |
| 万家灯火 | 25 | 有 | 无 |
| 左右逢源 | 26 | 有 | 无 |
| 星河灿烂 | 29 | 有 | 无 |
| 星火燎原 | 30 | 有 | 无 |
| 点石成金 | 33 | 有 | 无 |
| 锦上添花 | 34 | 有 | 无 |
| 昙花一现 | 35 | 有 | 无 |
| 一呼百应 | 43 | 有 | 无 |

`nightness`/`speed` 在压缩代码里就是 `!0`/`!1` 两个布尔，原样记录；真实含义需与 QMK 效果能力表核对（M3）。

布局 JSON（`0x342D:0xE554`）里另有 25 项 QMK 英文效果名，顺序值即 `name` 字段：
`Alphas Mods(2)`、`Gradient Left Right(4)`、`Breathing(5)`、`Band Sat(6)`、`Band Val(7)`、
`Band Pinwheel Val(9)`、`Band Spiral Val(11)`、`Cycle All(12)`、`Cycle Left Right(13)`、`Cycle Up Down(14)`、
`Rainbow Moving Chevron(15)`、`Cycle Out In(16)`、`Cycle Out In Dual(17)`、`Cycle Pinwheel(18)`、`Cycle Spiral(19)`、
`Dual Beacon(20)`、`Rainbow Beacon(21)`、`Rainbow Pinwheels(22)`、`Raindrops(23)`、`Jellybean Raindrops(24)`、
`Pixel Flow(25)`、`Digital Rain(26)`、`Solid Reactive Simple(27)`、`Solid Reactive Cross(28)`、`Splash(29)`。

> 中文列表里的 `effect` 值（2/5/6/…/43）与本英文表的下标值并不构成同一套编号：中文表用的是 QMK `rgb_matrix` 效果 ID。
> 原生版以**固定版本 JSON + 数值 ID** 双写进数据文件，不硬编码中文名。

滑条参数（布局 JSON `lighting.speed` / `lighting.lightness`）：速度 `min 51 / max 255 / step 51`，亮度 `min 0 / max 180 / step 36`。

## 6. 界面文案（错误与提示）

原生版按语义对齐，不逐字复制（英文/中文都要有）：

| 场景 | 官方文案 |
|---|---|
| 未连接 | 未连接到设备，请点击左上角连接键盘 |
| 浏览器不支持 | 提示：仅支持Chrome和Edge浏览器 |
| 写键位失败 | 写入键盘失败 / 无法将配置写入键盘 |
| 写配置成功 | 配置已写入键盘 |
| 未连接时写 | 键盘未连接，无法写入配置 |
| 导入格式错 | 配置文件格式无效 / 配置文件格式无效，请检查文件内容 |
| 导入成功 | 配置文件导入成功 |
| 导出失败 | 导出配置文件失败 |
| 配置数据坏 | 配置数据无效，使用键盘默认数据 / 目标配置数据无效，使用当前数据 |
| 方案坏 | 配置方案数据无效，已重置为默认值 |
| 校验器坏 | 配置文件格式无效 |
| 方案上限 | 配置方案数量已达上限 |
| 删除限制 | 默认配置（配置1/2/3）不允许删除 / 没有可删除的自定义配置 |
| 索引非法 | 无效的配置索引 |
| 解析失败 | 解析失败 / JSON 解析失败 |
| 通用 | 操作失败 / 操作成功 |

## 7. 与现有文档的差异（M0 校正结论）

| # | 文档原表述 | 实测/源码事实 | 处理 |
|---|---|---|---|
| 1 | `0x21` 语义冲突待确认 | 官方确实用它做 `[0]/[1,on]` 厂商开关，SignalRGB 同号是 `GET_QMK_VERSION` | 保持 v0.1 只读识别，plan.md §6.2 不改 |
| 2 | 宏写入「写结束符」未细化 | 哨兵写在 `cap-1`，先 255 后 0，正文 28 字节分块 | 已记入 §3.2，M2 对拍 |
| 3 | 逐键上色按「批量 13 格」规划 | 官方是逐格串行；批量命令存在但官方未用 | 原生版用批量并读回，plan.md §6.5 不改 |
| 4 | 布局 109 键 + 21 锚点 | `nut108-via` 与固件一致；官方 3D 渲染层自带 130 项（108 有名 + 22 装饰）口径不同 | 以固件/via 定义为准，见 [layout-derivation.md](layout-derivation.md) |
| 5 | 官方配置方案字段未定 | 扁平 `{key}` 数组，只含键位 | 原生 Profile 扩展，导入时识别并降级 |
