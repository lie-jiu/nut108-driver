# 参与贡献

欢迎提 Issue 和 Pull Request。参与前请先看 [HANDOFF.md](docs/HANDOFF.md) 的现状块与 [docs/development.md](docs/development.md)。

## 报告问题

- 先搜一遍已有 Issue，避免重复。
- 附上：系统版本（Windows / Linux 发行版）、连接方式（USB / 2.4G）、固件版本（`nut108 probe` 或界面「设备」分区）、复现步骤与完整报错。
- 涉及写设备或刷机的，请注明是否已备份键位；日志里请先去掉序列号等隐私信息。
- 安全漏洞**不要**公开提 Issue，按 [SECURITY.md](SECURITY.md) 私下报告。

## 提交改动

1. 从 `main` 开分支，范围尽量单一；不要混入格式化无关文件。
2. 改代码时同步改文档：活文档清单与对应关系见 [docs/README.md](docs/README.md)（例如 `docs/HANDOFF.md` 的坑清单、`docs/business-logic.md` 的写事务语义）。
3. 提交前在本地跑完 [门禁](docs/development.md#门禁)；涉及协议或设备行为的改动请说明验证方式（离线 fixture / 假设备 / 真机）。
4. 不要提交生成物：`target/`、`web/dist/`、`crates/nut108-app/binaries/`、`firmware/*.bin` 只通过 `tools/firmware/sync-firmware.mjs` 更新、`crates/nut108-app/gen/`。
5. 提交信息沿用仓库风格（`feat(scope):` / `fix(scope):` / `docs:` / `chore(ci):` 等），说明改了什么、为什么。
6. PR 描述里写清验证结果；未做真机验证的部分请明确标注。

## 许可

提交代码即表示同意以 GPL-3.0-or-later 授权；新增第三方代码或资产请同步更新 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 并确认许可证兼容。
