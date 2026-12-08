# Linux 真机复验记录

> 对应 `docs/plan-linux-port.md` §11 的十条验收项。每条只记**可复查的输出**，
> 不写"应该没问题"。取证环境：Pop!_OS 26.04 LTS · 内核 6.x · 键盘 `342D:E554`
> （固件 69.2.1 SignalRgb）· seat0 上的 `liejiu` 桌面会话。
>
> 状态：**S0 / S2 已闭环**；S3 的"键盘不卡帧"、S4 的 fps、S5 的打包待验。

---

## 1. 结论矩阵

| # | 计划 §11 条目 | 状态 | 证据 |
|---|---|---|---|
| 1 | 裸 hidapi 33 字节写 | ✅ **A** | §2.1 |
| 2 | 权限矩阵（无规则 / uaccess / 拔插） | ✅ 部分 | §2.2（拔插与重登待补） |
| 3 | `0x2D` 130 灯 30 fps 回读 | ⬜ 待验 | 需 GUI 或 `nut108 rgb` 逐帧计时 |
| 4 | 2.4G 接收器形态 | ⬜ 未验 | 手上只有 USB 有线 |
| 5 | DFU `342d:dfa0` + claim + 备份哈希 | ⬜ 待验 | 需 `nusb` 侧 claim（S5） |
| 6 | 单事务全流程读回一致 | ✅ 键位层 | §2.3（灯效/宏/RGB 待补） |
| 7 | 律动 96 k/s + fps ≥ 29.5 | ⬜ 待验 | 后端已通（§2.4），需放音乐计时 |
| 8 | 退出干净性 | ✅ 信号路径 | §2.5（`systemctl --user stop` 待验） |
| 9 | 两进程互斥 `device-busy` | ⬜ 待验 | 需 GUI 持租约时跑 CLI |
| 10 | 打包产物可装可用 | ⬜ 待验 | S5 |

---

## 2. 逐条证据

### 2.1 S0：hidraw 接受 33 字节写（结果 A）

```text
-- 写 33 字节（0x00 + 32 负载），命令 0x01 --
write -> 33 字节
read -> 32 字节: [01, 00, 0c, 00, 00, ... ]
[通过] 协议版本 12（u16 BE，命令回显 0x01 正确）
RESULT: A
```

协议版本按 `u16::from_be_bytes([payload[1], payload[2]])` 解，与
`session.rs::handshake` 同口径。结论：**`WRITE_SIZE = 33` 与 `read` 的两种分支原样保留**，
`nut108-core` 一个字节都不用改。

### 2.2 S2：权限矩阵

装规则前：

```text
hidraw3/5/6  HID_ID=0003:0000342D:0000E554  /dev 权限=0600
[失败] 打开 /dev/hidraw5：Failed to open ... Permission denied
RESULT: C   exit=3
```

装 `70-nut108.rules` + `udevadm control --reload && udevadm trigger` 后：

```text
>> hidraw6: ... /dev 权限=0660
>> hidraw5: ... /dev 权限=0660
>> hidraw3: ... /dev 权限=0660
（其余设备仍 0600）
```

中间那一次 `udevadm trigger` 会让节点短暂消失（设备被重新 add），
探针已把这条写进提示，避免误判成掉设备。

> **对调研的修正**：无权限时 hidapi **仍能完整枚举**出 `usage_page=0xff60 usage=0x61`
> ——usage 读自世界可读的 `/sys/.../report_descriptor`。所以"没权限"的信号是
> `open()` 的 `EACCES`，不是"枚举为空"。S2 的主判据按这个改。

### 2.3 S2：设备全量读 + 5 层写回环

`nut108 probe`（真机）：

```text
路径        /dev/hidraw5
产品        NUT108
VID:PID     342D:E554
VIA 协议    12
固件分支    SignalRgb
固件版本    69.2.1
律动能力    compact true / 0x2A true / 0x2B true
装饰灯      0x2C true
读色        0x2D true
状态        0x2E true
上色层      0x2F true
层数        5
宏          16 条 / 1380 字节
RGB 通道    读 4 / 写 1
```

写回环（`dump → diff → apply --force → diff`）：

```text
nut108 keymap diff /tmp/k.json           → 全部 5 层与备份一致
nut108 keymap apply /tmp/k.json --force  → 层 0..4「已写入并读回一致」/ 完成：写入 5 层
nut108 keymap diff /tmp/k.json           → 仍全部一致
```

这条同时证明了：CLI 侧的租约、事务、逐层读回在 Linux 上与 Windows 行为一致。

### 2.4 律动后端（`parec`）

```text
$ cargo test -p nut108-audio -- --ignored
test pulse::tests::live_capture_returns_samples ... ok      # 1920 样本 / chunk
```

`pactl list short sources` 里有 `alsa_output...Speaker__sink.monitor`，
`parec --format=float32le --rate=48000 --channels=2 --latency-msec=20 --raw` 能稳定出流。
**待验**：96 k 样本/s 与 release 下 fps ≥ 29.5（要放着音乐计时）。

### 2.5 S3：退出序列

本机（无键盘、独立 `XDG_RUNTIME_DIR=/tmp/nut108-rt`）：

```text
$ timeout -s TERM 4 ./target/debug/nut108d
INFO  IPC 就绪：/tmp/nut108-rt/nut108/nut108-3def-9173e479.sock
INFO  收到 SIGTERM
INFO  开始退出：SIGTERM
INFO  清理完成，退出
$ ls /tmp/nut108-rt/nut108/     → 0 个文件（socket 已删）
```

`-s INT` 同。**待验**：真机上先让键盘在闪（`nut108 rhythm` 或界面点律动），
再 `systemctl --user stop nut108d` / `kill -TERM`，看键盘是否熄灭而不是停在最后一帧。

---

## 3. 未验项与为什么

| 项 | 卡在哪 | 怎么解 |
|---|---|---|
| GUI 编译与 3D 渲染 | 本机没有 GTK/WebKit dev 头（`gdk-3.0.pc` 缺失），agent 无 sudo | `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev` 后 `cargo build -p nut108-app --features tauri,custom-protocol` |
| `0x2D` 130 灯 fps | 需要 GUI 或长时间 CLI 计时 | 装好 GTK 后由界面「灯效」页验，或用 `nut108 rgb` 连续读 |
| 律动 fps | 需要放音乐 + 键盘 | 同上 |
| 2.4G 接收器 | 没有接收器 | 计划已按「v0.4 只支持有线」处理 |
| DFU claim / 备份哈希 | `nusb` 侧未在 Linux 上跑过 | S5 前补 `nut108 dfu info` |
| deb 装包开箱可用 | 产物还没打出来 | S5 |

---

## 4. 复验命令速查

```bash
# 探针（D0 判据）
cargo run -p nut108-runtime --example linux_probe; echo "exit=$?"

# 设备全量
cargo run -p nut108-cli -- probe
cargo run -p nut108-cli -- keymap dump --out /tmp/k.json
cargo run -p nut108-cli -- keymap diff /tmp/k.json
cargo run -p nut108-cli -- keymap apply /tmp/k.json --force   # 写路径
cargo run -p nut108-cli -- keymap diff /tmp/k.json

# 权限矩阵（摘规则）
sudo mv /usr/lib/udev/rules.d/70-nut108.rules /tmp/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
cargo run -p nut108-cli -- probe     # 期望：没有设备访问权限（不是"未找到"）
sudo mv /tmp/70-nut108.rules /usr/lib/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw

# 退出干净性
cargo run -p nut108-cli -- rhythm &
kill -TERM $(pgrep -x nut108)        # 键盘应熄灭
```
