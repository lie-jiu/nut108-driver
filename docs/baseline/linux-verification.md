# Linux 真机复验记录

> 对应原 Linux 移植计划 §11 的十条验收项（计划已清理，见 [../plans/README.md](../plans/README.md)）。每条只记**可复查的输出**，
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
| 10 | 打包产物可装可用 | ✅ | §2.7（三件都出了包，deb 实装过） |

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

### 2.6 S1：GUI 在 Linux 上编译通过

```text
$ cargo check -p nut108-app --features tauri                 → Finished（1m 11s）
$ cargo build -p nut108-app --features tauri,custom-protocol  → Finished（1m 22s）
$ cargo clippy --workspace --all-targets --all-features -- -D warnings → Finished（53.8s）
```

结论：**`.exe` 硬编码、`links="gtk-3"` 冲突、`xdg-portal` 特性、bundle 配置这几条
都不再是风险**——整条 GUI 依赖树（gtk 0.19 / webkit2gtk 3.0 / tao 0.38 / wry 0.58）
在 Linux 上编得过，而且 `-D warnings` 干净。

> 之前记的"本机缺 GTK dev"是**误判**：那个结论来自一个把 `/tmp/apt-root/usr/bin`
> 放在 PATH 前面的构建脚本，它自带的 `pkgconf` 看不到系统的
> `gtk+-3.0.pc`（实际已装 3.24.52，`webkit2gtk-4.1` 2.52.6、`libudev` 259 也都在）。

### 2.7 S5：deb 出包（`--debug` 快速验证）

```text
$ node @tauri-apps/cli/tauri.js build --debug --bundles deb -f tauri,custom-protocol
    Finished 1 bundle at: .../target/debug/bundle/deb/NUT108 Driver_0.3.3_amd64.deb (76.18 MiB)
```

包内容（`dpkg-deb -c`）：

```text
/usr/bin/nut108-app           ← 界面
/usr/bin/nut108d              ← 守护进程（同目录，界面才找得到）
/usr/lib/udev/rules.d/70-nut108.rules
/usr/share/applications/NUT108 Driver.desktop
/usr/share/icons/hicolor/{32x32,128x128,256x256@2}/apps/nut108-app.png
```

控制信息（`dpkg-deb -I`）：

```text
Package: nut108-driver          Version: 0.3.3
Depends: xdg-desktop-portal, pulseaudio-utils, libwebkit2gtk-4.1-0, libgtk-3-0
postinst: 22 行（我们追加的那份，`udevadm control --reload` + `trigger`）
```

两点确认：

1. **`Depends` 不再重复**：webkit/gtk 由 tauri 自动追加，配置里只写
   `xdg-desktop-portal` + `pulseaudio-utils` 即可（原先两处都写，control 里出现两遍）。
2. **`postInstallScript` 生效**：`postinst` 里能看到我们的注释与 `udevadm` 命令，
   装包那一刻规则就激活 —— 计划 §8.2 的「加 `--install-udev` 子命令」确实可以作废。

**装包（2026-12-08 实测）**：`sudo dpkg -i` 装上后简单验证通过 —— 菜单图标、开窗、
连键盘都正常（debug 包，232 MB 的界面 + 88 MB 守护进程，仅供冒烟）。

**rpm / AppImage（2026-12-09 CI）**：`release-linux` 手动触发跑通，
`打包 deb / rpm / AppImage` 与 `收集产物` 两步均成功，artifact `driver-linux`
共 98.5 MB（三件打包在一起）。本机跑不了这两条：无 `rpmbuild`，
linuxdeploy 的下载被限速到 ~18 KB/s（直连还会 TLS 断），只能靠 CI。

**仍待**：`dpkg -r` 后规则文件是否被清掉（一条命令的事，见 §4）。

---

## 3. 未验项与为什么

| 项 | 卡在哪 | 怎么解 |
|---|---|---|
| GUI 3D 渲染 / 中文字体 | **编译已通过**（见 §2.6）；渲染只能目视，agent 拿不到 GPU（`amdgpu_get_auth failed`）与窗口截图 | 在桌面会话里直接 `./target/debug/nut108-app`，看 3D 键盘与中文是否正常 |
| `0x2D` 130 灯 fps | 需要 GUI 或长时间 CLI 计时 | 装好 GTK 后由界面「灯效」页验，或用 `nut108 rgb` 连续读 |
| 律动 fps | 需要放音乐 + 键盘 | 同上 |
| 2.4G 接收器 | 没有接收器 | 计划已按「v0.4 只支持有线」处理 |
| DFU claim / 备份哈希 | `nusb` 侧未在 Linux 上跑过 | S5 前补 `nut108 dfu info` |
| deb 真装一次 | 需要 sudo；本轮只做到"出包内容正确" | `sudo dpkg -i 'target/debug/bundle/deb/NUT108 Driver_0.3.3_amd64.deb'`（debug 包，验完 `sudo dpkg -r nut108-driver` 卸掉） |
| rpm / AppImage 出包 | 本机没有 `rpmbuild`；AppImage 要 linuxdeploy + FUSE | 装 `rpm` 包后 `--bundles rpm`；AppImage 在 CI 里做 |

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
