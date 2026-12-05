# NUT108 Driver 0.3.1 发布说明

> 0.3.1 是 CI tag 出包链路（`docs/plan-github-actions.md`）启用后的第一个版本。
> 功能范围沿用 0.3.0，已知限制见 [release-notes-0.3.0.md](release-notes-0.3.0.md) §5。

## 1. 相对 0.3.0 的变化

| 项 | 说明 |
|---|---|
| 关闭实时预览不再卡窗口 | 回读线程在 2.4G 的 1 s 睡眠里改为 50 ms 分段，停止后不再补一帧；停止命令 detach 线程 |
| 切灯效不再误关预览 | 只有进入「单键上色」才确认并关闭实时预览，切其他固件灯效保持帧色 |
| Esc 光晕闪色 | 预览按固件镜像关系读逻辑灯 0（`~` 键），不再逐帧借「最亮键」颜色 |
| tag 出包 | push `v0.3.1-rc1` 触发 `.github/workflows/ci.yml` 的 `release` job：三门禁全绿后出 MSI + 便携 exe + `SHA256SUMS.txt` 并发布 prerelease |

前三项的离线门禁与 mock 验证记录见 `release-notes-0.3.0.md` §9；真机复核仍由烈酒手动完成。

## 2. 版本锚点

`Cargo.toml`（workspace）、`crates/nut108-app/tauri.conf.json`、`web/package.json` 均为 `0.3.1`。
CI 的 `release` job 会把 tag 的基准版本与这三处逐一比对，不一致直接失败；`-rcN` 只出现在 tag / Release 名称 / 便携 exe 文件名，不写进版本文件，MSI 内部版本仍是 `0.3.1`。

## 3. CI 产物

tag `v0.3.1-rc1` 的产物由 GitHub Actions 发布到对应 prerelease 的 assets，以及同名 workflow artifact `driver-v0.3.1-rc1`：

| 文件 | 说明 |
|---|---|
| `NUT108 Driver_0.3.1_x64_en-US.msi` | WiX MSI，`en-US`，perMachine，`UpgradeCode` 与 0.3.0 相同，覆盖安装会升级 |
| `nut108-app_0.3.1-rc1_x64.exe` | 便携版，内嵌 `web/dist`（`tauri,custom-protocol`） |
| `SHA256SUMS.txt` | 上面两项的哈希；下载后先 `sha256sum -c SHA256SUMS.txt` |

MSI 的 SHA256 每次打包都会变（WiX 写时间戳），以当次 `SHA256SUMS.txt` 为准，不在此固化哈希。

## 4. 仍需人工验证

干净 Windows 安装/卸载、双击 GUI 与 WebView2、真机键位/RGB/DFU、托盘退出与 30 分钟律动门禁都不进 CI，继续走 `docs/verification-runbook.md`。
