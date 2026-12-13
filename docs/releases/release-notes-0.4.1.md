# NUT108 Driver 0.4.1 发布说明

> 0.4.1 接在 0.4.0 之后，版本号按补丁走，但内容不算补丁：新增主机侧**贪吃蛇灯效**
> （core / daemon / CLI / GUI 全链路）、工作台 UI 重构、Linux 托盘，以及 DFU
> 固件向量表校验和 Windows 物理键取数据丢键的修复。
>
> **状态：待打 tag**。三处版本号已 bump 到 `0.4.1`；全平台门禁在手动触发
> （run 49096680856）上跑过一次全绿，`release-linux` 已出过 deb / rpm / AppImage。
> 打 tag 后 CI 会按 `0.4.1` 重新构建并发布。

## 1. 相对 0.4.0 的变化

| 项 | 说明 |
|---|---|
| 贪吃蛇灯效 | 主机侧实现，不走固件：core 按 `KeyLayout` 物理坐标建 101 节点图，BFS + 保尾 AI，宽键与斜跳排除，死亡只闪蛇身不整块熄灯。daemon 全量 130 灯推流 4–10 fps，启动时清 `0x2F` 上色层，停止后交还固件。CLI `nut108 snake`；GUI 新增贪吃蛇上下文、`Ctrl/⌘+5` 与预览联动 |
| 苹果放置 | 苹果不再自动生成：点键帽或**按物理键**放苹果，没有苹果时蛇朝最远空格巡游。CLI 在没有界面点击时自动补苹果，保持演示效果 |
| 物理键输入 | Windows 走 Raw Input（`RIDEV_INPUTSINK`，按 VID/PID 过滤，**不需要装驱动**），Linux 走 evdev。Win32 部分抽成新 crate `nut108-wininput`（唯一不继承 workspace `forbid(unsafe_code)` 的 crate，`#![cfg(windows)]` 门控，非 Windows 编成空 lib） |
| 丢键修复 | `GetRawInputData` 第二次调用的 `pcbSize` 是入参 + 出参，原先传 0 被内核拒绝（`ERROR_INVALID_HANDLE`），表现为 `WM_INPUT` 收到了但一个键都不处理；改为先填缓冲区字节数 |
| 工作台结构 | 顶部 `ModeRail` 移除，底栏改为折叠式模式选择器；内容统一进 1360px 居中容器，配置坞高度收敛为全上下文统一的 224px（画布高度不再变，3D 键盘不缩放）；`Ctrl/⌘+1…8` 切上下文，按 `event.code` 认物理键位（AZERTY 可用），模态框打开时让路 |
| 舞台检查器 | 改键面板与上色面板合并成舞台右侧综合浮层（编辑层 / 选中键特写 / 键码库 / 应用本层）；底栏色块可直接拖拽上色；灯效效果改二级分组菜单，未知效果号归入动态组 |
| 设置迁移 | 方案 / 设备 / 刷机迁入设置抽屉；宏改浮层并新增顶栏入口；方向键装饰灯独立浮层；刷机页改为左教程（⓪–④）右操作面板 |
| 写入提示 | 「写入前关闭官方驱动」从写入时二次确认改为启动弹窗；灯效写入不再二次确认 |
| Linux 托盘 | 新增 StatusNotifierItem + DBusMenu（`ksni`，纯 Rust / zbus，不引 GTK + libappindicator）。左键拉起界面，菜单「显示主窗口 / 状态行 / 退出」与 Windows 同文案同顺序；`--no-tray` 在 Linux 上真正生效；托盘建在 `serve()` bind 之后，第二实例不会留两个图标；会话总线连不上就降级成无图标并提示 `nut108d --stop` |
| 服务重启 | `nut108d.service` 加 `KillMode=process`，`tray_common::spawn_ui` 在 Linux 上 `process_group(0)`。两条缺任一，`systemctl --user stop/restart nut108d` 都会把用户正开着的窗口收掉 |
| DFU 校验 | 刷写前校验固件**向量表**：初始 SP 须落 SRAM、Reset 须落应用区且带 Thumb 位，带芯片上界时再按实际 36 KiB / 256 KiB 收紧。哈希自洽但向量表不符的包在 catalog 里直接标记不可用并写明原因，坏包走不到「确认刷写」，一个 `ERASE` 都不发 |
| 固件同步脚本 | `tools/firmware/sync-firmware.mjs` 的 `curl` 加 `-f`（错误页不再落盘），`SHA256SUMS.txt` 由可选改为强制（缺清单 / 缺条目 / 哈希格式错一律中止），下载、本地复制、`stock.bin` 三处落盘前都查向量表 |
| 权限 | udev 规则补 `input` 子系统的 `uaccess`，贪吃蛇读物理键不再需要 root |

## 2. 版本锚点

`Cargo.toml`（workspace）、`crates/nut108-app/tauri.conf.json`、`web/package.json`
三处都是 `0.4.1`（`ci.yml` 的 release job 会逐字校验）。`Cargo.lock` 里 9 个
工作区成员的版本已同步，`cargo metadata --locked` 通过。
内置固件未变：`firmware/manifest.json` 仍是 `update=69.2.1` / `stock`。

## 3. 产物

| 文件 | 说明 |
|---|---|
| `NUT108-Driver_0.4.1_x64_en-US.msi` | Windows 安装版（含守护进程） |
| `NUT108-Driver_0.4.1_x64-portable.zip` | Windows 便携版（`nut108-app.exe` + `nut108d.exe` 同目录） |
| `nut108-app_0.4.1_x64.exe` / `nut108d_0.4.1_x64.exe` | 便携版的两个文件，必须放在同一目录 |
| `NUT108-Driver_0.4.1_amd64.deb` | Debian/Ubuntu 系；udev 规则随包，`postinst` 自动 `udevadm trigger` |
| `NUT108-Driver-0.4.1-1.x86_64.rpm` | Fedora 系 |
| `NUT108-Driver_0.4.1_amd64.AppImage` | 免安装；udev 规则需手工装一次，首次连不上时界面会给指引 |
| `SHA256SUMS.txt` | 全平台统一，`sha256sum -c SHA256SUMS.txt` |

MSI 每次打包哈希都会变（WiX 写时间戳），以本次 `SHA256SUMS.txt` 为准。

## 4. 验证

| 项 | 结果 |
|---|---|
| 门禁（手动触发 run 49096680856） | ✅ `rust (stable)` / `rust (1.92.0)` / `linux` / `web` / `fixtures` 全绿；`release` job 按设计跳过 |
| Linux 出包 | ✅ `release-linux` 成功，artifact `driver-linux` 97.3 MB（deb / rpm / AppImage） |
| 前端（0.4.0 之后提交记录） | ✅ tsc 0 错、oxlint 0 警告、vitest 86 通过、`tools/ui/ui-smoke.mjs` 73/73 |
| Rust（Linux 本机） | ✅ `cargo test --workspace` 339 passed（托盘新增 8 条）、clippy workspace ✅、fmt ✅ |
| 托盘（Arch + 会话总线） | ✅ 启动日志出现 `RegisteredStatusNotifierItem`；`dbusmenu.GetLayout` 5 项标签/顺序/灰色属性正确；`Activate` 拉起界面并握手；点「退出」走 `lifecycle::shutdown`，进程 exit 0、总线名消失 |
| 真机（Windows） | ⚠️ 0.4.0 之后新增的贪吃蛇逐项复验尚未做 —— 见 `HANDOFF.md`，需要装 0.4.1 后手工点一遍 |

## 5. 已知限制

- **贪吃蛇只在主机侧**：走的是上色推送通道，不写固件；停止后固件原有灯效恢复。
- **物理键（贪吃蛇放苹果）在 Linux 需要 evdev 权限**：deb / rpm 的 udev 规则已含
  `input` 子系统 `uaccess`，AppImage 需手工装规则。Wayland 下未做 `xdg_activation_token`。
- **GNOME 托盘**：需要 AppIndicator 扩展，否则看不到图标（DBus 菜单本身可用）。
  KDE 面板视觉、HiDPI 未逐项验证。
- **2.4G 接收器未验**：仍只承诺 USB 有线。
- **Wayland 下的 WebGL**：WebKitGTK 偶发 `webglcontextlost`，会自动回退 2D；
  3D 舞台空白请报 issue，附 `GDK_BACKEND` 与显卡驱动。
- **AppImage 不能装 udev 规则**：首次启动会自检权限并给出复制命令。
- **律动在纯 PipeWire 且未装 `pulseaudio-utils` 的发行版**会报缺依赖，装包即可；
  deb 已把它列进 `depends`。
- **宏**：仍限 16 条，写入需官方驱动关闭（启动弹窗提示）。

## 6. 升级注意

- **Windows**：覆盖安装即可。便携版替换时两个 exe 必须同时换 —— 只换
  `nut108-app.exe` 会与旧 `nut108d.exe` 协议不匹配（贪吃蛇的 RPC 端点、`set_snake_food`
  都是 0.4.1 新增）。
- **Linux**：`dpkg -i` / `dnf upgrade` 后 udev 规则会自动 reload；从源码跑过旧版的
  先 `pkill nut108d` 再起，避免旧托盘对象留在总线上。
- **装了 0.4.0 的用户**：0.4.0 不含贪吃蛇与 Linux 托盘，这两项必须升级到 0.4.1 才有。
- 三处版本号、`Cargo.lock` 与 tag 必须一致，否则 release job 在「解析并校验版本」
  就退出，不会出包。
