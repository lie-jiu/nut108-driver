# NUT108 Driver 0.4.0 发布说明

> 0.4.0 是第一个带 **Linux 产物**的版本：同一个代码库同时出 MSI / 便携 exe 与
> deb / rpm / AppImage。Windows 侧行为不变（协议层与打包线一个字节没动）。
>
> **状态：待打 tag**。三处版本号已 bump 到 `0.4.0`；deb / rpm / AppImage
> 已在 CI 的 `release-linux` job 上各出过一次包（手动触发，run 48289967391）。

## 1. 相对 0.3.3 的变化

| 项 | 说明 |
|---|---|
| Linux 产物 | 新增 `NUT108-Driver_0.4.0_amd64.deb`、`.rpm`、`.AppImage`。deb/rpm **随包安装 udev 规则**，`postinst` 自动 `udevadm trigger`，装完开箱即用，不需要手工配权限 |
| 权限错误 | 新增稳定错误码 `permission`。设备插着但当前用户无权访问时，报"没有设备访问权限"并给出 `udevadm` 修复步骤，**不再**误报"未找到 NUT108"（Windows 上也更准） |
| IPC 端点 | Linux 侧从 `/tmp` 迁到 `$XDG_RUNTIME_DIR/nut108/`（目录 0700 / socket 0600）。`/tmp` 是全机可读的 1777，同机其他用户能连上守护进程 |
| 退出干净性 | 退出序列收敛成 `service::lifecycle::shutdown`（幂等 + 3 s 看门狗）。Linux 原来不接信号，`systemctl stop` 会直接杀进程，键盘停在最后一帧；现在 SIGTERM / SIGINT / `--stop` / 托盘都走同一条清理 |
| 开机自启 | Linux 用 XDG autostart（`~/.config/autostart/nut108d.desktop`），另附 systemd 用户单元；Windows 行为不变 |
| 音乐律动 | Linux 用 `parec` 抓 monitor source 回环（Windows 仍是 WASAPI，未改）。CLI `nut108 rhythm` 两平台都能用 |
| 平台感知 | 界面随启动拿到 `platform`，自启说明按平台切文案（不再拿 Windows 的注册表说明给 Linux 用户看） |

## 2. 版本锚点

`Cargo.toml`（workspace）、`crates/nut108-app/tauri.conf.json`、`web/package.json`
三处都要是 `0.4.0`（`ci.yml` 的 release job 会校验）。内置固件版本见
`firmware/manifest.json`（未变，`update=69.2.1`）。

## 3. 产物

| 文件 | 说明 |
|---|---|
| `NUT108-Driver_0.4.0_x64_en-US.msi` | Windows 安装版（不变） |
| `NUT108-Driver_0.4.0_x64-portable.zip` | Windows 便携版（`nut108-app.exe` + `nut108d.exe` 同目录） |
| `NUT108-Driver_0.4.0_amd64.deb` | Debian/Ubuntu 系；装 `libwebkit2gtk-4.1-0` 等运行库 |
| `NUT108-Driver-0.4.0-1.x86_64.rpm` | Fedora 系 |
| `NUT108-Driver_0.4.0_amd64.AppImage` | 免安装；**udev 规则需手工装一次**（AppImage 写不了 `/usr/lib`），首次连不上时界面会给指引 |
| `SHA256SUMS.txt` | 全平台统一，`sha256sum -c` |

## 4. 验证

| 项 | 结果 |
|---|---|
| Rust（Windows CI） | ✅ `rust (stable)` 与 `rust (1.92.0)` 双工具链，含 clippy `-D warnings`、`cargo test`、`custom-protocol` 组合 |
| Rust（Linux CI） | ✅ 新增 `linux` job：fmt / clippy / test / `--features tauri` / `custom-protocol` / S0 探针 |
| 前端 | ✅ `tsc` / oxlint 0 warning / vitest 82 / `vite build`（含 dist 体积门禁） |
| 出包（三平台） | ✅ `release-linux` 手动触发跑通：deb / rpm / AppImage 三件进 artifact `driver-linux`（98.5 MB） |
| 真机（Linux） | ✅ `probe` 全量能力（协议 12 / SignalRgb 69.2.1 / 5 层 / 宏 16 条）、5 层键位写回环一致、SIGTERM 清理无残留 —— 见 `baseline/linux-verification.md` |
| deb 装包 | ✅ `sudo dpkg -i` 后菜单图标、开窗、连键盘均正常（debug 包子集验证，S5 收尾时做） |

## 5. 已知限制

- **2.4G 接收器未验**：v0.4 只承诺 USB 有线。接收器若走不同 usage 形态，界面会
  报"未找到设备"。
- **GNOME 无托盘**：Linux 侧不做托盘（S6 可选，默认砍）。退出用
  `systemctl --user stop nut108d` 或 `nut108d --stop`。
- **Wayland 下的 WebGL**：WebKitGTK 偶发 `webglcontextlost`，会自动回退 2D；
  若 3D 舞台空白请报 issue，附 `GDK_BACKEND` 与显卡驱动。
- **AppImage 不能装 udev 规则**：首次启动会自检权限并给出复制规则文件的命令。
- **律动在纯 PipeWire 且未装 `pulseaudio-utils` 的发行版**（如最小化 Fedora）
  会报"未安装 pulseaudio-utils"，装包即可；deb 已把它列进 `depends`。

## 6. 升级注意

- **Linux 用户**：0.3.x 没有 Linux 产物，属首次安装。装完后如果设备还是连不上，
  先确认规则是否落地：`ls /usr/lib/udev/rules.d/70-nut108.rules`。
- **Windows 用户**：覆盖安装即可，无行为变化。若之前在 0.3.x 开过开机自启，
  启动项会自动迁移到 `nut108d.exe`（0.4.0 未改动这段逻辑）。
- 从源码跑过旧版 Linux 构建的用户：IPC 端点从 `/tmp/nut108-*.sock` 换到了
  `$XDG_RUNTIME_DIR/nut108/`，旧进程需要手动 `pkill nut108d` 一次。
