# CI 加固说明（2026-12-13）

对 `ci.yml` 与固件仓库 `build-firmware.yml` 做同一批硬化，**产品门禁结构（job 划分、`needs`、命令）一律不动**；另外新增两个不进发布链路的旁路工作流。

## 1. 现有工作流改了什么

| 项 | 改动 | 理由 |
|---|---|---|
| 权限 | 顶层 `permissions: contents: read`；`release` 保留 job 级 `contents: write` | 默认 `GITHUB_TOKEN` 过大，写权限只给真正发布的那一个 job |
| 并发 | 顶层 `concurrency`，`cancel-in-progress: !startsWith(ref, 'refs/tags/v')` | 同分支新推送取消旧运行；tag 出包不取消，避免两个 release 抢同一个 tag |
| 超时 | 每个 job 显式 `timeout-minutes`（rust 90 / linux 90 / web 30 / fixtures 15 / release-linux 120 / release 120） | 默认 360 分钟，挂住的 job 会一直占 runner |
| 固定版本 | 所有 `uses:` 从 `@vN` / `@master` 改为 40 位 commit SHA，行内保留可读注释（如 `# v4`；`dtolnay/rust-toolchain` 为 `# master @ 日期`） | 浮动 tag 与 `@master` 不可复现；注释供人读，Dependabot 按 `# vX` 同步 SHA，因此注释必须与实际主版本一致（2026-12-19 已把 CodeQL 的 `# v3` 改为 `# v4`） |
| 凭据 | `actions/checkout` 统一 `persist-credentials: false` | 没有 push 步骤，不必把 token 留在 `.git/config` |
| 出网审计 | 各 job 首步 `step-security/harden-runner`（`egress-policy: audit`，只记录不拦截） | 固件仓库 `build` 是 job 容器，harden-runner 不支持容器 job，故只加在 `release` |
| 产物保留 | `upload-artifact` 显式 `retention-days: 14` | 默认 90 天，白占额度 |
| 镜像 | `qmkfm/qmk_cli:latest` → `1.2.0@sha256:b7d7fa8f…` | 浮动 `latest` 不可复现 |

两处等价改写（为了过 actionlint 的 shellcheck 检查，行为不变）：

- web job 的字体计数：`ls dist/assets/*.woff2 … | wc -l` → `find dist/assets -maxdepth 1 -type f \( -name '*.woff2' -o -name '*.woff' \) | wc -l`（SC2012）。
- release job 的版本步骤：三处 `echo … >> "$GITHUB_ENV"` 合并为一个 `{ … } >> "$GITHUB_ENV"` 块（SC2129）。

## 2. 新增的旁路工作流

| 文件 | 作用 | 触发 |
|---|---|---|
| `.github/workflows/audit.yml` | actionlint（含 run 块的 shellcheck，二进制固定 1.7.7 并核对官方 checksums）+ yamllint（`-c .yamllint`）+ zizmor（`--min-severity high --min-confidence high`） | `.github/**` 变更的 push / PR、手动 |
| `.github/workflows/codeql.yml` | CodeQL：`actions` 工作流扫描 + `javascript-typescript`（固件仓库为 `python`） | push main、每周三 04:37、手动 |
| `.github/dependabot.yml` | cargo（根）/ npm（`web/`，忽略 `@fontsource/*`）/ github-actions 三套，按生态分组 | 每周 |

**与「单门禁源」不冲突**：`ci.yml` 仍是唯一产品门禁（`release` 的 `needs` 只依赖 rust / web / fixtures / release-linux）；audit 与 codeql 是旁路，不参与发布判定，也不改任何打包命令。

## 3. zizmor 只拦高危高置信度

zizmor 默认会把低置信度提示（cache-poisoning 之类）也算失败，历史包袱会一直挡 PR。这里用 `--min-severity high --min-confidence high` 过滤阈值，低于阈值的提示仍打印在日志里，只是不阻断。

## 4. 本地复现

```bash
actionlint .github/workflows/*.yml          # 需要 shellcheck 在 PATH 上
yamllint -c .yamllint .github/
zizmor --offline --min-severity high --min-confidence high .github/
```

三个命令在提交前都跑过，均为零告警。
