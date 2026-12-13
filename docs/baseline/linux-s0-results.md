# Linux S0 探针结果（D0 决策依据）

> 对应原 Linux 移植计划 §3（计划已清理，见 [../plans/README.md](../plans/README.md)）。**S0 是 go/no-go**：33 字节写不通，协议层就要动，
> 整个 0.4.0 的时间表跟着变。所以这一页的每一步都要留下可复查的输出。
>
> 状态：**已取证 · D0 = A（通过）** · 2026-12-08 22:19（烈酒，本机桌面会话）
>
> 结论：`write -> 33` / `read -> 32` / 首字节 `0x01` / 协议版本 `12`。
> **hidraw 接受 33 字节写，协议层零改动**，可以按计划进 S1（已完成）与 S2。

---

## 0. 为什么必须由人在终端里跑

agent 的 shell 跑在受限 `/dev` 里（只有 `null/zero/tty/random/urandom/shm/full`），
`/dev/hidraw*` 与 `/dev/bus/usb` 都不可见。2026-12-08 在 agent 会话里实测到的现象是：

```
[失败] 打开 /dev/hidraw5：hidapi error: Failed to open a device with path '/dev/hidraw5': No such file or directory
RESULT: C
```

`ENOENT` 是**沙箱造成的**，不是权限问题。真机上没装 udev 规则时报的是 `EACCES`。
两者必须分开看，否则会把"沙箱里跑不了"误判成"Linux 不支持"。

---

## 1. 前置：键盘必须在**应用模式**

```bash
lsusb | grep -i 342d
# 期望 342d:e554  LEKU NUT108        → 应用模式，继续
# 若是 342d:dfa0  … DFU Mode         → 先退出：拔掉 USB 再插回（DFU 不持久），
#                                       或把键盘背面模式开关拨到 OFF 再拨回
```

> 进 DFU 是热键 `Fn + 右Shift + Esc`（不用拔电）；退出来最省事就是**拔插一次**。

---

## 2. 取证步骤（逐条留输出）

```bash
# 2.1 接口与 usage（确认 iface 1 是 0xFF60/0x61）
cat /sys/class/hidraw/hidraw*/device/uevent | grep -E "HID_ID|HID_NAME"
lsusb -d 342d:e554 -v 2>/dev/null | grep -iE "bInterfaceNumber|bInterfaceClass"

# 2.2 默认权限（预期 root:root 0600，且没有 ACL）
ls -l /dev/hidraw*
getfacl /dev/hidraw* 2>/dev/null | grep -E "file:|user:"

# 2.3 跑探针（先不动 udev，看"失败方式"）
cargo run -p nut108-runtime --example linux_probe; echo "exit=$?"

# 2.4 装临时规则，重新加载，回到**桌面会话**再跑
sudo install -m 644 packaging/linux/70-nut108.rules /usr/lib/udev/rules.d/
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=hidraw
# 保险起见拔插一次键盘，然后重开一个**本机**终端（不是 ssh）
cargo run -p nut108-runtime --example linux_probe; echo "exit=$?"

# 2.5 旁证
cat /sys/class/hidraw/hidraw*/device/uevent | grep -E "HID_ID|HID_NAME"
dmesg | tail -20            # 看 hid-generic 有没有抢占 iface 1
```

### 退出码 → §3.3 结果

| exit | 结果 | 含义 | 下一步 |
|---|---|---|---|
| 0 | **A** | `write -> 33`、`read -> 32`、首字节 `0x01` | 全案继续，进 S1 |
| 2 | **B** | 33 失败、32 成功 | 改 `WRITE_SIZE` 为 32，`read` 分支不动 |
| 3 | **C** | 拿不到 0xFF60 接口 / 打不开 | 先解决权限（规则 + 本机会话），再判 A/B |
| 4 | **D** | 两种帧长都失败 | 量 `HIDIOCGRAWINFO` 与报告描述符，需单独评审 |

---

## 3. 结果登记（2026-12-08 22:19 实测）

| 项 | 实测 | 备注 |
|---|---|---|
| `lsusb` 模式 | `342d:e554` | 应用模式，无需拔插 |
| iface 1 usage_page / usage | `0xff60` / `0x61`（`/dev/hidraw5`） | 与 QMK/VIA 约定一致 |
| 三个 hidraw 节点 | hidraw3(iface0) / hidraw5(iface1 raw) / hidraw6(iface2) | 三个 `HID_ID` 都是 `0003:0000342D:0000E554`，`HID_NAME=LEKU NUT108` |
| 装规则前 `/dev/hidrawN` 权限 | `0600` | root:root，无 ACL |
| 装规则前探针输出 | **exit=3**，`open /dev/hidraw5: Permission denied` | 结果 C（权限），不是"没插" |
| **装规则后 `/dev/hidrawN` 权限** | **`0660`**（144–146 三个节点） | 规则命中，其余设备仍 0600 |
| `udevadm trigger` 之后那一瞬间 | sysfs 里 342D 节点短暂消失，hidapi 也枚举不到 | **预期现象**（设备被重新 add），重跑即恢复；探针已加提示 |
| **装规则后探针输出** | **exit=0** | **D0 判据通过** |
| `write` 返回值 | **33** | `0x00 + 32 负载`，内核没有裁剪 |
| `read` 返回值与首字节 | **32**，首字节 `0x01` | 与 Windows 同形态 |
| 协议版本回包 | `01 00 0c 00 …` → **u16 BE = 12** | 探针早期版本把它印成 "0.12"，已在代码里改成 u16 BE（与 `session.rs::handshake` 同口径） |
| `dmesg` hid-generic 抢占 | 未观察到（`iface1` 能被 hidraw 打开即证明没被抢） | — |

### D0 结论

- [x] **A 通过** → 协议层零改动，`WRITE_SIZE = 33` 与 `read` 的两种分支都保持原样
- [ ] B / C / D —— 不适用

**因此成立的三件事**：

1. `nut108-core` / `runtime` 的帧长、命令号、读写口径在 Linux 上**一个字节都不用改**；
2. 计划 §3.3 的降级分支（B/C/D）不会被触发，S1 的"能编"就是纯粹的构建问题；
3. `TAG+="uaccess"` + `udevadm trigger` 这条路可行 → S2 的权限方案与 S5 的
   `postinstall` 脚本方向都对（deb 装完即生效）。

---

## 4. 本轮已确认的事实（不需要重复验）

2026-12-08 在 agent 会话内、键盘处于应用模式时实测（受限于 `/dev`，只到 open 为止）：

1. **键盘在应用模式下确实有 3 个 hidraw 节点**，`/sys` 里三个 `HID_ID` 都是
   `0003:0000342D:0000E554`、`HID_NAME=LEKU NUT108`（hidraw3/5/6）。
2. **`usage_page` 不需要权限也能读出来**：`hidapi` 在装规则之前就完整枚举出
   `342d:e554 usage_page=0xff60 usage=0x61 iface=1 path=/dev/hidraw5`。
   原因：hidraw 后端的 usage 来自 `/sys/class/hidraw/*/device/report_descriptor`，
   这个文件世界可读。

   > **这是对调研 §2.2 的一处修正**：Linux 上"没权限"的表现**不是**"枚举为空、
   > usage_page 退化为 0"，而是"**枚举完整、open 报 EACCES**"。
   > 影响 S2 的实现取舍：
   > - 主判据改为 `open()` 的 errno（`EACCES` → `Error::Permission`），这条**必须**做；
   > - `/sys/class/hidraw/*/device/uevent` 扫描仍保留，但降为"设备已插入但枚举不到时的
   >   交叉验证"（例如 2.4G 接收器形态、DFU 模式、或 hidapi 静态链接版本差异），
   >   不再是"没权限"的唯一证据来源。
3. **DFU 模式（`342d:dfa0`）没有 hidraw 节点**，只在 `/sys/bus/usb/devices` 出现。
   探针已把这条做成提示（`!! 键盘处于 DFU 模式`），避免"什么都没输出"。
4. 本机 `pactl` / `parec` / `pw-cat` 齐全，`plugdev` 不存在 → 只能走 `TAG+="uaccess"`。

---

## 5. 一键留证（把整段输出贴回本文件「结果登记」）

```bash
{
  echo "## date: $(date -Is)"
  echo "## lsusb"; lsusb | grep -i 342d
  echo "## uevent"; cat /sys/class/hidraw/hidraw*/device/uevent | grep -E "HID_ID|HID_NAME"
  echo "## perms"; ls -l /dev/hidraw*
  echo "## acl"; getfacl /dev/hidraw* 2>/dev/null | grep -E "file:|^user:"
  echo "## probe"; cargo run -q -p nut108-runtime --example linux_probe; echo "exit=$?"
} 2>&1 | tee /tmp/linux-s0.log
```
