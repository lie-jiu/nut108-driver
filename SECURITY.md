# 安全策略

## 报告漏洞

请**不要**通过公开 Issue 报告安全问题。请使用本仓库的 GitHub 私密漏洞报告：

<https://github.com/lie-jiu/nut108-driver/security/advisories/new>

报告里尽量包含：受影响版本（程序版本与固件版本）、影响范围、复现步骤，以及最小化的概念验证。收到后会在确认问题前尽量少地扩散细节。

## 支持范围

- 仅最新 GitHub Release 的 Windows / Linux 产物在支持范围内。
- 固件侧问题（`0x21`–`0x2F` 协议实现）属于 [nut108-signalrgb](https://github.com/lie-jiu/nut108-signalrgb)，请到对应仓库报告。
- 上游 VIA / QMK / 依赖 crate 的漏洞请同时通知对应上游。

## 重点关注

- **刷机与固件校验**：WB32 私有 DFU、镜像 SHA-256 校验、内置固件目录与 `NUT108_FIRMWARE_DIR` 覆盖路径。
- **IPC**：Windows 命名管道与 Linux Unix socket 的访问控制、RPC 帧解析与版本协商。
- **文件写入**：配置方案、备份、便携模式目录与文件租约。
- **供应链**：发布资产完整性、`SHA256SUMS.txt` 与实际产物的一致性。

## 已知边界

- 发布包目前没有 Windows 代码签名，请以 Release 附带的 `SHA256SUMS.txt` 校验文件来源与完整性。
- 刷机前请自行做整片备份；`nut108 dfu` 的高风险命令要求显式 `--yes`。
