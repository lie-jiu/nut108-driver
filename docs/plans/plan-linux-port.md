# Linux 适配实施计划（v0.4.0）

> 拟定日期：2026-12-08 · 状态：**实施中** —— S0 已通过（**D0 = A**，见 `docs/baseline/linux-s0-results.md`）；
> S0–S5 全部落地并过了 CI（含三平台出包）；S6 按计划砍掉。
> 仍待真机复验：律动 fps、`0x2D` 回读、2.4G、DFU claim、GUI 3D 与中文字体
> 依据：`docs/plans/linux-port-research.md`（静态审计 + 方案比选）
> 一句话：**先花 1 天证伪「hidraw 33 字节写」，再按「能编译 → 能连键盘 → 能干净退出 → 能听声 → 能装包」推进。**
> 每个阶段独立可交付、独立可回退；Windows 发布线一行都不能退步。

---

## 0. 执行前提（先读这节，否则第 1 步就会卡）

### 0.0 现场状态（2026-12-08 实测）

| 项 | 实测值 |
|---|---|
| 系统 | **Pop!_OS 26.04 LTS**（Debian/Ubuntu 系，`ID_LIKE=ubuntu`），笔记本，`seat0` 有 `liejiu` 的活动会话 → `uaccess` 授权路径可用 |
| `XDG_RUNTIME_DIR` | `/run/user/1000` 已就绪 → §5.3 的端点迁移目标路径可直接验证 |
| 键盘 | **当前处于 DFU 模式**：`lsusb` 显示 `342d:dfa0 Westberry Tech. WB Device in DFU Mode`。S0 第一步必须先把键盘**退回到应用模式**（拔插 / 模式开关 OFF）拿到 `342d:e554` |
| 音频工具 | `pactl` / `parec` / `pw-cat` **三者都在** → 本机复现不出"PipeWire 无 pactl"，§7.3 那条只能靠 Fedora 或临时卸载验证 |
| 用户组 | 无 `plugdev`（`groups` 只有 `liejiu` + `nogroup`）→ 只能走 `TAG+="uaccess"`，不能走组授权 |
| 工具链 | **无** `cargo` / `rustc` / `pnpm` / `pkg-config` → 必须先做 §0.1 |
| `/dev` 可见性 | agent 的 shell 跑在受限 `/dev`（只有 `null/zero/tty/random/urandom/shm/full`），`/dev/hidraw*` 与 `/dev/bus/usb` 都不可见。**S0 的取证必须在烈酒的普通终端里执行**，不要用 agent 的 Bash 结果判断设备状态 |

### 0.1 开发机准备（一次性，约 30 分钟）

```bash
# 构建依赖。ksni 路线不需要 libayatana-appindicator3-dev（那是 tray-icon/GTK 路线）
sudo apt install -y build-essential curl wget file libssl-dev libxdo-dev patchelf \
  pkg-config libgtk-3-dev librsvg2-dev \
  xdg-desktop-portal xdg-desktop-portal-gnome pulseaudio-utils
# webkit 的包名在 4.1 / 6.0 之间有分叉，先搜再装
apt search webkit2gtk | grep -E "^libwebkit2gtk-.*-dev" && sudo apt install -y <上面搜到的那个>

# 工具链（rust-toolchain.toml 声明 stable，workspace rust-version = 1.92）
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
rustup component add rustfmt clippy
corepack enable && corepack prepare pnpm@11.25.0 --activate
```

> 代理：本机外网访问统一走 `http://127.0.0.1:7897`（`~/.bashrc` 已 export）。`rustup`/`corepack` 首次下载若卡住，先确认代理客户端在跑。

自检（五项全绿才开工）：

```bash
cargo --version && rustc --version          # 需 ≥ 1.92（workspace rust-version）
pkg-config --modversion webkit2gtk-4.1      # 应输出 2.4x/2.5x（或搜到的等价包名）
pkg-config --modversion gtk+-3.0            # 应输出 3.24.x
parec --version && pactl --version          # 本机已有，确认版本可读
lsusb | grep 342d                           # 确认键盘当前处于哪个模式
```

### 0.2 分支与发布线

- 工作分支 `feat/linux-port`，按 §10 切成 8 个必做 PR + 1 个可选 PR，**每个 PR 单独可合并、Windows CI 必须全绿**。
- 不打断 `0.3.x` 的 Windows 发版；Linux 产物随 **0.4.0** 首次发布。
- 版本号改动只在 S5 收尾时做一次（三处：`Cargo.toml` / `tauri.conf.json` / `web/package.json`）。

---

## 1. 目标与非目标

### 1.1 完成定义（DoD）

| 能力 | 判据（可观察） |
|---|---|
| 安装 | `sudo dpkg -i` 装上 deb 后，应用菜单出现图标，双击能开窗口；AppImage 能直接双击跑 |
| 连接 | 首次安装无需手工配置即可连上键盘（udev 规则随包安装） |
| 改键 | 5 层键位读取/写入/应用，读回与写前逐字节一致 |
| 灯效/RGB | 预设灯效、逐键上色、前灯条上色，实时预览 30 fps |
| 方案 | 保存/导入/导出/应用，单事务"键位→宏→灯效→RGB→休眠"读回一致 |
| 刷机 | DFU 备份 + 一键刷机，**不用 Zadig**（Linux 天然免） |
| 律动 | 采集 ≥ 96 k 样本/s，推流 fps ≥ 29.5（release） |
| 退出 | `systemctl --user stop` / `nut108d --stop` / 关窗口后，键盘**不**停在最后一帧 |
| 权限失败 | 没装 udev 规则时，界面报"没有设备访问权限"并给出修复指引，**不是**"未找到 NUT108" |

### 1.2 明确不做

| 不做 | 理由 |
|---|---|
| 改协议层 / `nut108-core` / `actor` / `session` / `apply` | 研究已确认零平台代码，一个字节都不碰（只有 §5 的 `error.rs` 加一个变体） |
| Windows 侧把 WASAPI 换成跨平台 crate | 现路径实测 30 fps 稳定，跨平台 crate 2026-11 才建、单作者，不能拿已验证的换 |
| `cpal` 做 Linux 回环 | Linux 无 loopback/monitor 能力，会把律动做没 |
| `MODE="0666"` 的 udev 规则 | `TAG+="uaccess"` 已够用，不动系统安全基线 |
| 把 GTK3 拖进 `nut108d` | 常驻进程内存与依赖代价不划算；托盘走 `ksni` 或不做 |
| Wayland 原生输入注入 / 全局快捷键 | 本产品不需要，且 Wayland 下没有稳定方案 |
| 自动更新、包签名、Flatpak/Snap | 属独立议题，S6 之后再议 |

---

## 2. 阶段总览与决策点

| 阶段 | 内容 | 人天 | 硬判据（不过就停） |
|---|---|---|---|
| **S0 探针** | hidraw 33 字节写 + 权限矩阵取证 | 1 | 写成功并收到协议版本回包 |
| **S1 构建骨架** | 去 `.exe`、dialog `xdg-portal`、bundle 配置、CI Linux job | 2 | `cargo build --features tauri,custom-protocol` 通过，窗口能开，3D 键盘渲染 |
| **S2 设备通路** | udev + 降级枚举 + 权限错误码 + IPC 端点 | 2 | GUI 连上键盘，读取 5 层键位 + 灯效 |
| **S3 生命周期与自启** | shutdown 序列抽取、信号、systemd unit、XDG autostart、平台文案 | 2.5 | `systemctl --user stop` 后键盘不亮 |
| **S4 律动** | `parec` 后端 + 源枚举 + cfg 放开 | 3.5 | 96 k 样本/s、fps ≥ 29.5 |
| **S5 打包分发** | deb/rpm/AppImage + 规则随包 + 文档 | 2.5 | `dpkg -i` 后开箱可用 |
| **S6 托盘（可选）** | `ksni` StatusNotifierItem | 1.5 | KDE/XFCE 出图标，能退出 |
| 真机联调余量 | 各阶段的复验与返工 | 2 | — |

**合计 17–21 人天**（不做 S6、不做 AppImage 则 13–16）。

### 决策点

| 点 | 时机 | 判据 | 不通过怎么办 |
|---|---|---|---|
| **D0** | S0 结束（第 1 天末） | 33 字节写成功 + 回包正确 | 走 §3.3 的降级分支；三条分支都不通 → **立项否决**，转"建议用户用 VIA 网页版 + 只做守护进程" |
| **D1** | S2 结束（约第 5 天） | GUI 能读写键盘全量数据 | 若卡在 hidraw 形态（如 2.4G 接收器不通），缩范围：只支持 USB 有线，UI 标注，继续 S3–S5 |
| **D2** | S4 结束（约第 9 天） | 律动稳定 29.5+ fps | 律动不通不阻断发布：`rhythm_devices` 返回 `audio` 错误码，UI 置灰（现有路径），发 0.4.0 其余功能 |
| **D3** | S5 结束 | deb 开箱可用 | AppImage 可延后，deb 优先 |

---

## 3. S0 探针（全案 go/no-go，1 人天）

### 3.1 环境与最小代码

在 Linux 机上，**不依赖本项目任何 crate**，单独建一个 30 行 spike（可以放 `crates/nut108-runtime/examples/linux_probe.rs`，也可以 `/tmp/probe`）：

```rust
// Cargo.toml: hidapi = "2"  （与本项目同版本，默认 linux-static-hidraw）
use hidapi::HidApi;

fn main() {
    let api = HidApi::new().expect("hidapi 初始化");
    let mut path = None;
    for d in api.device_list() {
        println!(
            "{} {:04x}:{:04x} usage_page={:#06x} usage={:#06x} iface={} path={}",
            d.product_string().unwrap_or("-"), d.vendor_id(), d.product_id(),
            d.usage_page(), d.usage(), d.interface_number(),
            d.path().to_string_lossy()
        );
        if d.vendor_id() == 0x342d && d.product_id() == 0xe554 && d.usage_page() == 0xff60 {
            path = Some(d.path().to_owned());
        }
    }
    let path = path.expect("没找到 0xFF60 接口 —— 见 §3.3 结果 C");

    let dev = api.open_path(&path).expect("打开 hidraw");
    // 33 字节 = 0x00 (report id) + 32 字节负载；命令 0x01 = GetProtocolVersion
    let mut frame = [0u8; 33];
    frame[1] = 0x01;
    let n = dev.write(&frame).expect("写 33 字节");
    println!("write -> {n} 字节");

    let mut buf = [0u8; 33];
    let n = dev.read_timeout(&mut buf, 1000).expect("读");
    println!("read -> {n} 字节: {:02x?}", &buf[..n]);
    // 期望：n == 32（或 33 带前缀），buf[0] == 0x01，buf[1..3] 是协议版本
}
```

### 3.2 执行顺序（每条都留证据，写进 `docs/baseline/linux-s0-results.md`）

```bash
# 0) 先确认键盘在哪个模式（2026-12-08 本机实测处于 DFU：342d:dfa0）
lsusb | grep -i 342d        # 期望 342d:e554（应用模式）；若是 dfa0，拔插/把模式开关拨回 OFF
# 1) 看接口与 usage
sudo udevadm info -q all -n /dev/hidraw* | grep -Ei "ID_VENDOR_ID|ID_MODEL_ID|HID_NAME"
# 2) 看默认权限（预期 root:root 0600）
ls -l /dev/hidraw*
# 3) 跑 spike（先不动 udev，直接确认"失败方式"）
cargo run --example linux_probe
# 4) 装临时规则再跑一遍（规则内容见 §5.1；文件在 S5 才进仓库，这里先手工建）
sudo install -m 644 packaging/linux/70-nut108.rules /usr/lib/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
# 拔插键盘，回到本机桌面会话（不是 ssh）再跑
cargo run --example linux_probe
```

> **顺手白捡的取证**：研究 §6 第 5 条（DFU）已被今天的 `lsusb` 证实一半——`342d:dfa0` 在
> Linux 上确实以纯 usbfs 形态出现，不需要驱动绑定。等 S0 的工具链就位后，补跑
> `nusb` claim interface 0 + 整片备份 SHA-256 与 Windows 结果比对即可闭环。

### 3.3 结果判读与分支决策

| 结果 | 现象 | 判断 | 下一步 |
|---|---|---|---|
| **A 通过** | `write -> 33`，`read -> 32`，`buf[0]==0x01`，版本号合理 | 协议层零改动成立 | 全案继续，直接进 S1 |
| **B 写失败 `EINVAL`/`EIO`** | write 返回 errno 22 | 内核按 32 字节裁剪报告 —— 去掉前缀字节，改用 32 字节写 + 读 32 字节 | `hid.rs` 只改 `WRITE_SIZE`，**不要**动 `read` 的两种分支；把结论写回研究文档 §2.1 |
| **C 枚举为空但 `lsusb` 能看到** | spike 打不出 `0xff60` 那行 | 权限不足 → hidapi 读不到报告描述符，usage_page 退化为 0（研究 §2.2 预判的真实形态） | 正常现象：先解决权限（装规则 + 本机会话）再判 A/B；**这条同时证明了 §5 "降级枚举" 的必要性** |
| **D 连 32 字节写也失败** | 两种帧长都 `EINVAL` | 固件 output report 长度与 hidapi 默认不符 | 用 `hidraw` ioctl 直查 `HIDIOCGRAWINFO` + 报告描述符，量出真实的 output report 长度再定；这是唯一需要改协议层的情形，需单独评审 |
| **E 设备在 2.4G dongle 下形态不同** | dongle 的 VID/PID 不是 `342d:e554` | 接收器走私有协议或不同 usage | 记录形态；v0.4 只支持 USB 有线，UI 标注（研究 §4 已列为低影响） |

> **必须同一次采集的旁证**：`cat /sys/class/hidraw/hidraw*/device/uevent`（拿 `HID_ID=0003:0000342D:0000E554` 与 `HID_NAME`，§5 的降级枚举要用这个数据源）、`dmesg | tail -20`（看有没有 `hid-generic` 抢占接口）。

---

## 4. S1 构建骨架（2 人天）

目标：**在 Linux 上能编、能开窗、能渲染**。此时设备还不通，但整条工具链与打包骨架已经就位。

### 4.1 改动清单

| 文件 | 改法 | 要点 |
|---|---|---|
| `crates/nut108-app/build.rs`（~48–50 行） | `"nut108d.exe"` → `format!("nut108d{}", std::env::consts::EXE_SUFFIX)`；dest 同样拼后缀 | sidecar 名保持 `nut108d-{target}{EXE_SUFFIX}`，tauri 的命名规则不变；`panic!` 文案里的路径同步改 |
| `crates/nut108-app/src/daemon.rs:26` | `const DAEMON_EXE: &str = "nut108d.exe";` → `const DAEMON_EXE: &str = if cfg!(windows) { "nut108d.exe" } else { "nut108d" };` | `concat!` 不能用（`std::env::consts::EXE_SUFFIX` 不是字面量），`cfg!` 在 const 里合法 |
| `crates/nut108-daemon/src/autostart.rs:35` | 同上 | 与上一处保持同一写法，避免两套风格 |
| `crates/nut108-app/Cargo.toml` | `tauri-plugin-dialog = { version = "2", default-features = false, features = ["xdg-portal"], optional = true }` | **必须**：默认 `gtk3` 与 tauri 2.13 的 gtk 0.19 撞 `links="gtk-3"`（`HANDOFF.md:453` 已记录）；只需要 `xdg-desktop-portal` 在运行期存在，GNOME/KDE 自带 |
| `crates/nut108-app/Cargo.toml` | `tauri` features 补 `["x11", "wayland"]`（仅 Linux 生效无副作用，Windows 忽略） | 不确认就编，缺哪个加哪个；两个都开最省心 |
| `crates/nut108-app/tauri.conf.json` | `bundle.targets` → `["msi","nsis","deb","rpm","appimage"]`；补 `"linux": { "deb": { "depends": [...] } }` 段（依赖在 S5 细化） | 先加 target，`depends` 留空也能出包 |
| `crates/nut108-app/icons/` | 已有 `icon.png` / `icon-256.png`，deb 需要 ≥ 128；够用 | 若 `dpkg` 报图标尺寸不足，补 512×512 |
| `.github/workflows/ci.yml` | 新增 `linux` job（`ubuntu-22.04`，`cargo fmt --check` / `clippy --features tauri` / `test` / `cargo check --features tauri,custom-protocol`） | 与 `rust` job 步骤一一对应，只换 `runs-on` 与 apt 依赖；**不加打包与真机测试** |

### 4.2 验收

```bash
cargo fmt --check
cargo build -p nut108-daemon                      # 先出 sidecar
cargo build -p nut108-app --features tauri,custom-protocol
./target/debug/nut108-app                          # 期望：窗口打开，无白屏
```

> **本地结果（2026-12-08）**：`cargo check/build -p nut108-app --features tauri,custom-protocol`
> 与 `clippy --all-features -D warnings` 全部通过，判据 1、4 已达成；
> 判据 2、3（字体与 3D 渲染）要人在桌面上看一眼，agent 无 GPU。

判据：
1. 无 `links = "gtk-3"` 依赖冲突；无 `.exe` 相关 panic；
2. 窗口标题、字体、中文字体不掉字（WebKitGTK 字体渲染与 WebView2 有差异，**顺手截一张图对比**）；
3. 3D 键盘能渲染（WebGL 可用）；若 `webglcontextlost`，确认 2D 回退生效——**这条在 S1 就验，别拖到最后**；
4. `cargo test` 全绿（含既有 46 处 `cfg` 分支的单元测试）。

### 4.3 坑

- **`custom-protocol` 不能省**：只开 `tauri` 时 `is_dev()` 恒 true，产物去连 `localhost:1420`，换机器就是白屏。验收里的 `./target/debug/nut108-app` 必须带这个 feature 编译，否则验的是假象。
- **`web/dist` 必须先存在**：`generate_context!` 在编译期嵌入前端产物。先 `pnpm --dir web build`。
- **不要顺手把 `tauri-plugin-dialog` 升级或换 `rfd`**：S1 只开 feature，不换版本。

### 4.4 实施修正（2026-12-08，已落地）

三处与上表不同，照上表做会直接失败或白做工：

1. **`tauri` 没有 `wayland` feature**。tauri 2.13 的 features 只有 `x11` / `dbus`（都在 default 里），
   wayland 后端由 tao 0.38 在 Linux 上**无条件编译**、运行期靠 `GDK_BACKEND` 选。
   写 `features = ["x11", "wayland"]` 会报 `tauri does not have these features`。
   → `crates/nut108-app/Cargo.toml` 的 tauri 行保持 `features = []`（default 已够），并加注释锁死这条结论。
2. **bundle 配置走平台专属文件，不改进 `tauri.conf.json`**。新增
   `crates/nut108-app/tauri.linux.conf.json`（tauri 会自动与主配置合并），里面放
   `bundle.targets = ["deb","rpm","appimage"]` 与 `bundle.linux.{deb,rpm}`。
   好处是 **Windows 的打包配置逐字节不变**——比在同一个 `targets` 里堆五个目标更安全
   （CLI 见到无关平台的目标会怎样，取决于版本，不值得赌）。
3. **`postinst` 不用另做子命令**。`bundle.linux.deb.postInstallScript` 与 `.rpm` 同名字段
   就是官方给的"追加脚本"口子，`packaging/linux/hidraw-postinst.sh` 里跑
   `udevadm control --reload` + `trigger`，装包即刻生效。§8.2 的两条备选可以作废。
4. **S1 被 S4 的 cfg 卡住**：`service/rhythm.rs` 直接引用 `nut108_audio::wasapi::*`，
   Linux 上连 `cargo build -p nut108-daemon` 都过不去，而 S1 的验收第一条就是它。
   → 已把「`Backend` 类型别名 + `pulse.rs`（parec 后端） + `send_blank` 的 cfg 放开」
   提前到 S1 一起做（`crates/nut108-audio/src/pulse.rs`）。S4 剩下的只是真机调参与
   三类错误文案打磨。

---

## 5. S2 设备通路与权限（2 人天）

目标：**GUI 能连上键盘并读到全量数据**。这是"能不能用"的分水岭。

### 5.1 udev 规则（新增 `packaging/linux/70-nut108.rules`）

```udev
# NUT108 应用模式（WB32，raw HID 接口）——自包含：按 VID/PID 直匹配，不查 HID 描述符
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="342d", ATTRS{idProduct}=="e554", TAG+="uaccess", MODE="0660"
# DFU 模式（bootloader）。与 QMK 官方 50-qmk.rules 幂等，重复安装无害
SUBSYSTEM=="usb", ATTRS{idVendor}=="342d", ATTRS{idProduct}=="dfa0", TAG+="uaccess", MODE="0660"
```

要点：
- **属性名全小写**（udev 的 `idVendor` 是 udev 从 sysfs 规范化的，写成 `342D` 匹配不到 —— 这是最常见的"规则写了不生效"）。
- 文件名用 `70-` 而不是 `99-`：在 `50-qmk.rules` 之后、在桌面环境的规则之前，两边都跑得上。
- 不查描述符（不用 `IMPORT{program}="qmk_id"`），因此不依赖 `qmk` Python 包。

### 5.2 代码：降级枚举 + 权限错误码

`crates/nut108-runtime/src/devices.rs` 增加一条**旁路**（原逻辑与 Windows 行为完全保留）：

```
enumerate_nut108()
 ├─ 正常：hidapi 按 VID/PID/usage_page 三重过滤（现状不变）
 ├─ 若结果为空：扫 /sys/class/hidraw/hidraw*/device/uevent
 │    ├─ 找到 HID_ID=...0000342D:...0000E554 → Error::Permission("设备已插入但当前用户无权访问")
 │    └─ 没找到 → 空列表（真的没插）
 └─ 若 open() 返回 PermissionDenied → 同样 Error::Permission
```

> **2026-12-08 实测修正**：Linux 上「没权限」的表现**不是**枚举为空。hidapi 的 usage
> 来自 `/sys/class/hidraw/*/device/report_descriptor`（世界可读），所以无权限时仍能完整
> 枚举出 `usage_page=0xff60 usage=0x61`，**只有 `open()` 报 `EACCES`**。
> 因此 §5.2 的主判据是 `open()` 的 errno，`/sys` 扫描降为"枚举不到时的交叉验证"
> （2.4G 接收器、DFU、hidapi 静态版本差异）。详见 `docs/baseline/linux-s0-results.md` §4。

配套：
- `crates/nut108-core/src/error.rs` 新增 `Permission(String)`，`code() => "permission"`，`is_retryable()` 返回 **false**（权限问题重试无用）。
- `nut108-ipc` 的 `ApiError` 映射自动带上新 code；前端把它映射成一条专门文案（含 `sudo udevadm control --reload` 指引），**不要**复用 `not-found` 文案。
- 这条改动在 Windows 上也更准（USB 权限/独占场景有同样困惑），**建议无条件做**，但 Windows 侧降级路径走"设备管理器提示"，不照抄 `/sys` 逻辑。

### 5.3 代码：IPC 端点迁出 `/tmp`

`crates/nut108-ipc/src/transport.rs:50` 的 unix 分支：

```
现状：temp_dir()/nut108-<hash>.sock
改为：$XDG_RUNTIME_DIR/nut108/ipc.sock（缺省回落 /tmp 并只打警告）
     目录 create_dir_all + 0700，bind 后 chmod 0600
```

`server.rs` 的 unix 分支（探活→删残留→bind）逻辑不动。`SESSIONNAME` 为空导致哈希退化可以接受，不改。

### 5.4 验收

```bash
sudo install -m 644 packaging/linux/70-nut108.rules /usr/lib/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
# 拔插键盘，在桌面会话里
ls -l /dev/hidraw*                                  # 期望 crw-rw----+ root root，+ 表示 ACL
getfacl /dev/hidrawN | grep user                    # 期望有当前用户名的 ACL 条目
cargo run -p nut108-cli -- device list
cargo run -p nut108-cli -- keymap read
```

判据（对应研究 §6 第 2、3、6 条）：
1. 无规则时：报 **`permission`** 且文案指向 udev，**不是** "未找到 NUT108"；
2. 有规则时：`device list` 列出接口，`keymap read` 拿到 5 层；
3. 拔插后不用重登即恢复（`uaccess` 会话绑定，验证：注销重登再拔插一次）；
4. `0x2D` 130 灯 30 fps 回读稳定（观察 CLI 的 fps 计数 30 s）。

---

## 6. S3 生命周期与自启（2.5 人天）

> **实施时修正（相对研究 §2.8）**：`SHUTDOWN` RPC 路径**已经**做了正确清理
> （`rpc.rs:66-89`：`announce_quit` → `rhythm::stop` → `stop_led_preview` → `request_shutdown`）。
> 所以本阶段不是"新增清理"，而是**把已有清理序列抽成平台中立函数，再给信号入口接上**，
> 并补幂等与看门狗。真正会出问题的只有 `SIGTERM`（`systemctl stop` / 关会话）。

### 6.1 抽取 `service::lifecycle::shutdown()`

新增 `crates/nut108-daemon/src/service/lifecycle.rs`：

```
pub fn shutdown(daemon: &Arc<Daemon>, reason: &str)   // 幂等：AtomicBool::swap 守卫
  1. announce_quit()                         // 让界面一起退，避免 500 ms 重连把守护拉回来
  2. rhythm::stop()                          // join 采集线程 + 补发 0x26 交还灯效
  3. rhythm::stop_led_preview()
  4. 3 s 看门狗线程：到点直接 process::exit  // actor 卡在阻塞 HID 读时清理可能走不完
  5. exit(0)
```

四个调用点全部改为调它：
`tray.rs::shutdown_and_exit`（Windows）、`rpc.rs` 的 `SHUTDOWN` 分支、`main.rs::stop` 子命令路径、**新增的信号入口**。
`tray.rs` 内联的清理逻辑删掉，避免两份。

### 6.2 信号处理

`main.rs` 的 `#[cfg(not(windows))]` 分支：

```rust
let daemon = build_daemon(..., Box::new(|| {}));   // 关掉"直接 exit"的空壳
spawn_runtime(daemon.clone(), endpoint, args.autostart);
park_until_shutdown(&daemon);                       // 不再无条件 park_forever()
```

- 在 `spawn_runtime` 的 tokio runtime 里加一路 `tokio::signal::unix::signal(SignalKind::terminate())` 与 `interrupt()`，收到 → `lifecycle::shutdown(&daemon, "SIGTERM")`。
- `crates/nut108-daemon/Cargo.toml` 的 tokio features **补 `signal`**（否则编译失败，现有是 `["rt-multi-thread","net","io-util","sync","time","macros"]`）。
- `park_forever()` 保留给 Windows 的 `--no-tray` 路径，新增 `park_until_shutdown()` 只给 Linux 用；**不要把 `park_forever` 直接改掉**，Windows 路径不依赖它退出的语义。

### 6.3 XDG autostart

`autostart.rs` 的 `#[cfg(not(windows))]` 分支从"恒 false / no-op"改成真实现：

- 写 `~/.config/autostart/nut108d.desktop`（`Exec` 用 `$APPIMAGE` 环境变量优先，其次程序目录绝对路径 + `--autostart`）；
- `is_enabled()` = 文件存在 **且** `Exec=` 含 `--autostart`（与 Windows"值里含 exe 名"的口径对齐）；
- `migrate()` 在 Linux 上仍然是 no-op（返回 false），保留空实现；
- `service/settings.rs::daemon_exe()` 已通过 `autostart::DAEMON_EXE` 拼接，跟着 S1 的常量改动自动正确——**只需加一个单元测试**锁住"平台后缀"。

### 6.4 前端：平台文案（不是三处硬编码，是"加一个字段"）

现状：前端**完全拿不到平台信息**（`web/src` 里没有任何 platform 判断）。最省事的做法不是引 `plugin-os`，而是：

- `service/bootstrap.rs::BootstrapReply` 增加 `pub platform: String`（`std::env::consts::OS`），随启动一次性返回；
- `web/src/types`（或 `store/app.ts` 里 `Bootstrap` 类型定义）补字段；`web/src/api/mock.ts:442` 的 `get_bootstrap` **必须同步补** `platform`，否则 `tools/ui/ui-smoke.mjs` 的 59 项冒烟会因字段缺失走错分支；
- `web/src` 在 bootstrap 响应里读 `platform`，`SettingsDrawer.tsx` 的 `:256` / `:329` / `:334` 三处文案按 `platform === "windows"` 切；
- 权限说明块 Linux 版改写为"规则文件路径 + 重新加载命令"。

> **落地记录（2026-12-08）**：`service::lifecycle::shutdown` 已抽出并接管四个入口
> （托盘 / RPC / `--stop` / 信号），带 `AtomicBool` 幂等与 3 s 看门狗；Linux 的
> `park_forever` 换成 `park_until_shutdown`，信号在 `serve()` 里用
> `tokio::signal::unix` 注册。`bootstrap` 增加 `platform` 字段，前端只有设置抽屉的
> 自启说明按平台切。systemd unit 见 `packaging/linux/nut108d.service`。
> **本机实测**：`timeout -s TERM/-s INT` 均走完清理，退出后
> `$XDG_RUNTIME_DIR/nut108/` 无残留 socket。

### 6.5 验收

```bash
# 终端 A
cargo run -p nut108-cli -- rhythm start     &   # 让键盘在闪
systemctl --user start nut108d              # 或直接跑二进制
# 终端 B
systemctl --user stop nut108d
# 观察：键盘灯停在最后一帧？ → 失败
kill -TERM <pid>                             # 同上
nut108d --stop                               # 这条现状已 OK，作为对照组
```

判据（研究 §6 第 8 条）：
1. 三种退出方式后键盘都**不**停在最后一帧（前灯与键灯都黑）；
2. 退出后 `ls $XDG_RUNTIME_DIR/nut108/` 无残留 socket；再次启动不报"端点被占用"；
3. 双击退出与 `--stop` 同时发生时（幂等测试）：不 panic、不双写 `0x26`、退出码 0；
4. `~/.config/systemd/user/nut108d.service` 按 §8.3 模板装上后 `systemctl --user enable` 生效，`Restart=on-failure` 在 crash 后 3 s 内拉起。

---

## 7. S4 律动（3.5 人天）

目标：Linux 上"系统正在播放什么"能拿到，且 30 fps 稳定。

> **进度（2026-12-08）**：后端已落地为 `crates/nut108-audio/src/pulse.rs`，接口与
> `WasapiLoopback` 同名同形，`service/rhythm.rs` 的 `Backend` 别名已经接好；本机 `parec` 抓 monitor
> source 的冒烟测试通过（`cargo test -p nut108-audio -- --ignored live_capture`）。
> 待验的只剩 §7.5 的 96k 样本/s 与 release 下 fps。

### 7.1 后端接口面（比研究 §2.5 多两个函数）

`Capture` trait 只有四个方法，但 `rhythm.rs` 实际还用到 WASAPI 的**两个关联静态函数**：

| 现有调用 | 位置 | Linux 等价物 |
|---|---|---|
| `WasapiLoopback::list_render_devices()` | `rhythm.rs:355` | `pactl list short sources` 过滤 `.monitor` → `RhythmDeviceInfo { id, name, is_default }` |
| `WasapiLoopback::default_render_device_id()` | `rhythm.rs:650` | `pactl info` 里的 `Default Sink:` + `.monitor`（**不是** `pactl get-default-sink`，兼容性更好） |
| `WasapiLoopback::open(name)` | `rhythm.rs:619` | 起 `parec` 子进程 |

所以新增 `crates/nut108-audio/src/pulse.rs`，导出 `PulseLoopback`，提供**同名同形**的 `open` / `list_monitor_sources` / `default_monitor_id`，让 `rhythm.rs` 只换类型名不换逻辑。

### 7.2 `parec` 细节（照抄 `kolbenhans/audio-visualizer-gui`，别自己摸）

```bash
parec -d "$(<pactl info | sed -n 's/^Default Sink: //p').monitor" \
      --format=float32le --rate=48000 --channels=2 --latency-msec=20
```

- 读线程按 `channels * 4 * N` 定长读 stdout，**独立线程持续排空**（沿用 `rhythm.rs` 现有队列/丢帧策略，不要抄上游的"阻塞读完再算"模型）；
- `Drop` 里 `child.kill()` + `wait()` 防僵尸；
- 默认源每 500 ms 比对一次，变了就：先发全黑帧 → 重开 `parec`（复用现有 `send_blank`）。

### 7.3 三类错误必须分开（Fedora 坑）

| 场景 | 探测 | 错误码 / 文案 |
|---|---|---|
| `pactl`/`parec` 不存在 | `which pactl` / spawn 返回 `NotFound` | `audio` + "未安装 pulseaudio-utils（PipeWire 环境需手动装）" |
| 有 `pactl` 但无 `.monitor` 源 | `list short sources` 为空 | `audio` + "当前音频服务未提供回环源" |
| `parec` 起来了但读不到数据 | 3 s 无字节 | `audio` + "采集无数据，检查默认输出是否静音/被独占" |

> 本机（Pop!_OS 26.04）`pactl`/`parec`/`pw-cat` 都在，第一类错误**在本机复现不出来**。
> 验证方式二选一：借一台 Fedora 跑一次，或在测试用户下临时 `chmod -x /usr/bin/pactl` 模拟。

### 7.4 cfg 放开

把所有 `#[cfg(windows)]`（`rhythm.rs:353/411`、`cli/main.rs:527`）改成 `#[cfg(any(windows, target_os = "linux"))]`，后端选择用 `#[cfg]` 别名：

```rust
#[cfg(windows)] use nut108_audio::wasapi::WasapiLoopback as Backend;
#[cfg(target_os = "linux")] use nut108_audio::pulse::PulseLoopback as Backend;
```

**不要**把 `#[cfg(not(windows))]` 的"仅支持 Windows"分支删掉——那是 macOS/BSD 的兜底，留着。

### 7.5 验收（研究 §6 第 7 条）

```bash
# 先放循环音频，否则静音不产包是产品语义，不是 bug
paplay /usr/share/sounds/alsa/Noise.wav --loop &
nut108d &  nut108 rhythm start
# 观察 CLI 的"采集样本/s"与 fps
```

判据：采集 ≈ 96 000 样本/s；release 下 fps ≥ 29.5 持续 60 s；切默认输出后 1 s 内恢复且前灯无残留；`Ctrl-C` 后 `pgrep parec` 为空（无僵尸）。

---

## 8. S5 打包与分发（2.5 人天）

### 8.1 bundle 配置

| 项 | 值 |
|---|---|
| `bundle.targets` | `["msi","nsis","deb","rpm","appimage"]`（Windows 目标在 Linux 上被忽略，反之亦然，可共存） |
| `bundle.linux.deb.depends` | `libwebkit2gtk-4.1-0`, `libgtk-3-0`, `xdg-desktop-portal`, `pulseaudio-utils`（律动可选，但缺了用户会看到空列表，建议直接依赖） |
| `bundle.linux.deb.files` | `/usr/lib/udev/rules.d/70-nut108.rules` ← `packaging/linux/70-nut108.rules` |
| `bundle.linux.desktopTemplate` 或 `bundle.linux.deb.desktopTemplate` | `Categories=Utility;`，`StartupWMClass` 与 tauri 生成的 class 对齐 |

### 8.2 udev 规则怎么随包生效

udev 规则装到 `/usr/lib/udev/rules.d/` 后**不会立刻对已插入设备生效**，需要 `udevadm trigger`。deb 的 `postinst` 由 tauri 生成，不能直接改，两个选择：

1. **首选**：在 S3/S5 里给 `nut108d` 加 `--install-udev` 子命令（或首次启动自检时提示），由应用侧引导执行 `sudo udevadm control --reload && sudo udevadm trigger`；
2. 次选：单独提供一个 `nut108-setup` 小脚本随包安装。

> AppImage 不能写系统目录。AppImage 首次启动必须**自检 `/dev/hidraw*` 权限**，失败时给一条明确的 `sudo install ...` 指引（把规则文件随 AppImage 打包成资源，复制出来给用户）。

### 8.3 systemd user unit（新增 `packaging/linux/nut108d.service`）

```ini
[Unit]
Description=NUT108 keyboard driver daemon
After=graphical-session.target

[Service]
ExecStart=/usr/bin/nut108d
Restart=on-failure
RestartSec=3
# 给 SIGTERM 留出补发 0x26 的时间，别让 systemd 直接 SIGKILL
TimeoutStopSec=5

[Install]
WantedBy=default.target
```

`TimeoutStopSec=5` 是**关键**：默认 90 s 太长，但若配 `KillSignal=SIGTERM` + 看门狗 3 s，5 s 足够，且不会出现"stop 卡 90 秒"的观感问题。

> **本地结果（2026-12-08）**：`--debug --bundles deb` 出包成功，内容与
> `Depends: xdg-desktop-portal, pulseaudio-utils, libwebkit2gtk-4.1-0, libgtk-3-0`
> 均符合预期，`postinst` 里能看到我们追加的 `udevadm` 两条命令。
> 差别只在"没真 `dpkg -i`"（需 sudo）与 rpm/AppImage 未出包。
> **坑**：webkit/gtk 由 tauri 自动追加，配置里不要再写一遍，否则 control 里重复。

### 8.4 验收

```bash
cd crates/nut108-app
pnpm --dir ../../web build
cargo build --release -p nut108-daemon
node ../../web/node_modules/@tauri-apps/cli/tauri.js build --bundles deb,rpm,appimage -f tauri,custom-protocol
sudo dpkg -i target/release/bundle/deb/*.deb
sudo apt-get -f install          # 检查依赖是否可解析
which nut108d && ls /usr/lib/udev/rules.d/70-nut108.rules
nut108d --stop; systemctl --user start nut108d && systemctl --user stop nut108d
```

判据（研究 §6 第 10 条）：`dpkg -i` 后无缺依赖报错；菜单有图标且能开；**首次装入后不需要手工配 udev 就能连键盘**（含 `udevadm trigger` 引导）；AppImage 双击可跑；`dpkg -r` 后规则文件被清掉、用户数据保留。

---

## 9. S6 托盘（可选，1.5 人天）

> **已落地（2026-12-09）**，见 [HANDOFF §0.10](../HANDOFF.md)。与计划的差异：
>
> - `ksni` 用 `tokio` feature（守护进程本来就是 tokio 运行时），不需要 `blocking`；
> - 菜单按 **Windows 托盘对齐**：显示主窗口 / 状态行 / 退出。计划的「暂停律动」没做——
>   两个平台的菜单必须一致，律动开关留在界面里；
> - 状态行用 `Disposition::Informative` + `enabled=false`，与 Windows 的灰项同义；
> - `--no-tray` 现在真的生效（`spawn_runtime_tray(..., !args.no_tray)`）；
> - 托盘在 IPC **bind 之后**创建，第二实例不会留下第二个图标；`ksni::Handle` 挂在
>   `serve()` 的局部变量上，活到进程结束；
> - 见不到 `StatusNotifierWatcher` 时 `assume_sni_available(true)` 先占位等宿主回来，
>   连不上会话总线才 WARN 并提示 `nut108d --stop`，**不退出进程**。

- crate：`ksni`（纯 Rust、同步、DBus `org.kde.StatusNotifierItem` + dbusmenu、不拉 GTK/tokio）。
- 菜单三项：打开界面 / 暂停律动 / 退出（退出调 `lifecycle::shutdown`）。
- `--no-tray` 在 Linux 上要真的禁用（现有代码 `let _ = args.no_tray;` 是丢弃）。
- 只在检测不到 StatusNotifierWatcher 时静默降级（GNOME 无扩展时属正常），**不能**因此报错或拖慢启动。
- 若 S5 结束预算不足，**直接砍掉**：`systemd --user` + `nut108d --stop` 已覆盖 Linux 用户习惯，这是研究 §2.6 的推荐 v1。

---

## 10. PR 切分与「Windows 不回退」硬约束

| # | PR | 阶段 | 范围 | 行数估计 |
|---|---|---|---|---|
| 1 | `chore(build): EXE_SUFFIX 与 Linux bundle 骨架` | S1 | build.rs / 两处 DAEMON_EXE / tauri.conf / dialog feature / tauri features | ~60 |
| 2 | `ci: 新增 Linux 门禁 job` | S1 | ci.yml | ~50 |
| 3 | `feat(runtime): 权限错误分类 + 降级枚举` | S2 | devices.rs / error.rs / ipc 映射 | ~120 |
| 4 | `feat(ipc): 端点迁到 XDG_RUNTIME_DIR` | S2 | transport.rs / server.rs | ~60 |
| 5 | `refactor(daemon): 抽 lifecycle::shutdown，接 SIGTERM` | S3 | lifecycle.rs / main.rs / rpc.rs / tray.rs / Cargo.toml | ~150 |
| 6 | `feat(daemon): XDG autostart + 平台字段` | S3 | autostart.rs / settings.rs / bootstrap.rs / store/app.ts / api/mock.ts / SettingsDrawer.tsx | ~160 |
| 7 | `feat(audio): parec 后端` | S4 | pulse.rs / lib.rs / rhythm.rs / cli | ~350 |
| 8 | `chore(packaging): udev / systemd / desktop + 文档` | S5 | packaging/linux/* / docs | ~200 |
| 9 | `feat(daemon): ksni 托盘`（可选） | S6 | tray_linux.rs | ~200 |

**三条硬规则**（每个 PR 的 review 自查项）：

1. **不得替换 Windows 分支**：新增平台行为一律 `#[cfg(any(windows, target_os = "linux"))]` 或新增 `#[cfg(target_os = "linux")]` 模块；**禁止**把 `#[cfg(windows)]` 直接改成 `#[cfg(not(windows))]`（会把 macOS/BSD 一起拖进来）。
2. **Windows CI 必绿**：PR 1–7 每次都要看到 `rust (stable)` 与 `rust (1.92.0)` 两个 job 通过；任何"只在 Linux 上编得过"的提交视为未完成。
3. **单一事实**：`nut108d` 的可执行名只在 `autostart::DAEMON_EXE` 与 `nut108-app` 的常量两处定义，其他地方引用，不新增第三份字符串。

---

## 11. 验收矩阵（研究 §6 十条 → 落点）

| # | 研究 §6 条目 | 落在 | 阶段判据 |
|---|---|---|---|
| 1 | 裸 hidapi 33 字节写 | S0 | §3.3 结果 A |
| 2 | 权限矩阵（无规则/uaccess/拔插） | S2 | §5.4 判据 1–3 |
| 3 | `0x2D` 130 灯 30 fps 回读 | S2 | §5.4 判据 4 |
| 4 | 2.4G 接收器形态 | S0 顺带 | §3.3 结果 E |
| 5 | DFU：`342d:dfa0` + claim + 备份哈希 | S5 | 与 Windows 备份 SHA-256 一致 |
| 6 | 单事务全流程读回一致 | S2 | `nut108 profile apply` 后逐项读回 |
| 7 | 律动 96 k/s + fps | S4 | §7.5 |
| 8 | 退出干净性 | S3 | §6.5 判据 1–3 |
| 9 | 两进程互斥 `device-busy` | S2 | GUI 持租约时 CLI 报错 |
| 10 | 打包产物可装可用 | S5 | §8.4 |

> 第 5、9 条在 Windows 上已有基线记录（`docs/baseline/`），Linux 侧只需**对照同一条记录**，不必从零设计测试。

---

## 12. 风险与消解时点

| 风险 | 概率 | 影响 | 在哪个阶段被消掉 | 具体动作 |
|---|---|---|---|---|
| hidraw 拒绝 33 字节写 | 低 | 致命 | **S0，第 1 天** | §3.3 分支 B/C/D |
| 权限失败误报"设备未找到" | 高 | 高 | S2 | §5.2 降级枚举 + `permission` 错误码 |
| WebKitGTK WebGL 不可用 | 中 | 中 | **S1（提前到骨架阶段）** | 窗口一开就验 3D/2D 回退 |
| SIGTERM 未处理导致卡帧 | 高（必现） | 中高 | S3 | §6.1–6.2 |
| `pactl` 在纯 PipeWire 缺失 | 中 | 低 | S4 | §7.3 三类错误分开 |
| `udev` 规则"写了不生效" | 中 | 高 | S0 顺带 | 小写属性名 + 本机会话验证 + `udevadm trigger` |
| AppImage 无法装 udev | 高 | 中 | S5 | 首次启动自检 + 内嵌指引；deb 为主推 |
| tauri 2.x Linux 缺 `x11`/`wayland` | 中 | 中 | S1 | 两个 feature 都开 |
| 2.4G 接收器形态不同 | 中 | 低 | S0 | 只支持有线，UI 标注 |
| 中文字体在 WebKitGTK 上掉字 | 中 | 低 | S1 | 截图对比，必要时调 `font-family` 回退 |

---

## 13. 日程

### 单人（约 4 周 / 20 个工作日）

| 周 | 内容 | 出口 |
|---|---|---|
| W1 | S0（1d）+ S1（2d）+ S2 起步（2d） | **D1 决策**：能连键盘 |
| W2 | S2 收尾（1d）+ S3（2.5d）+ PR 评审返工（1.5d） | 能干净退出 |
| W3 | S4（3.5d）+ S5 打包起步（1.5d） | **D2 决策**：律动 fps |
| W4 | S5 收尾（2d）+ S6 或砍（1.5d）+ 文档与 0.4.0 收尾（1.5d） | **D3**：deb 开箱可用 |

### 双人（约 2.5 周）

| 泳道 | 内容 | 汇合点 |
|---|---|---|
| 甲（构建/设备/生命周期/打包） | S0 → S1 → S2 → S3 → S5 | 第 5 天与乙合并 S2 联调 |
| 乙（律动/前端/文档） | S1 前端文案 + `pulse.rs` 独立开发（不依赖设备） → S4 → 文档 | 第 8 天做 S4 真机联调 |

> 并行前提：`pulse.rs` 只依赖 `Capture` trait 与 `pactl`/`parec`，**不需要键盘**，可由乙在无硬件机上先写完单测（用 `fixtures` 里的音频样本喂 `Processor`）。

---

## 14. 改动禁区

| 区域 | 禁区 |
|---|---|
| `nut108-core`（除 `error.rs` 加一个变体） | 协议常量、帧长、命令号、序列化口径 |
| `nut108-runtime` 的 actor / session / apply | 状态机与事务边界 |
| `nut108-audio` 的 `analysis.rs` / `engine.rs` | 21 段算法（固件 `eff_audio()` 是唯一基准） |
| `nut108-app/web` 的构建产物约定 | `custom-protocol`、`generate_context!`、内嵌路径 |
| Windows 发版流程 | `.exe` 命名、MSI 属性、`SHA256SUMS.txt` 口径 |
| `fixtures/` | 任何 golden 数据（改了要重生成全部对比基线） |

---

## 15. 收尾（0.4.0 发布前）

1. ✅ `docs/HANDOFF.md` 增 "Linux" 章节（§9）：udev、`XDG_RUNTIME_DIR`、`parec` 三类错误、WebKitGTK 渲染坑、S0 的写帧结论。
2. ✅ Linux 版复验改成独立文档 `docs/baseline/linux-verification.md`（不塞进
   `verification-runbook.md`：那份是 2026-11-30 修复轮的一次性记录，混进去两头都不好查）。
3. ✅ `README.md` 安装段增加 deb/rpm/AppImage 与 `udevadm trigger` 说明；文档表加两行。
4. ✅ `docs/releases/release-notes-0.4.0.md` 草稿：产物表、已知限制、升级注意。**产物表与验证矩阵待 S5 回填。**
5. ✅ 新增独立 `release-linux` job（tag 触发）出 deb/rpm/AppImage 并上传 artifact，
   由 Windows 的 `release` job 取回后并入同一个 Release（一个 tag 只能有一个发布者）。
   标了 `continue-on-error` + `fail_on_unmatched_files: false`：Linux 出包失败不阻断
   Windows 发版，与"Windows 发布线不能退步"一致。
6. ✅ 三处版本号 → `0.4.0`（rpm / AppImage 已在 CI 各出过一次包之后才做，`3757072` 之后第一轮）。
   连带 `Cargo.lock` 里 8 个 workspace crate 的版本一起刷新（`--locked` 才不会红）。
