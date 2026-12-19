# plans/ — 计划与决策留痕

仓库里只留 [plan.md](plan.md)：它是**决策记录（D1–D16）与里程碑口径**，现役文档还在一处一处引用它（`plan.md §6.6`、`§10 M4` 之类）。

其余执行期计划与调研是过程记录，落地后价值递减，2026-12-13 已清理。需要原文时从 git 历史取回：

```bash
git show 64cc313:docs/plans/plan-dual-process.md
```

| 已清理 | 主题 | 结论落点 |
|---|---|---|
| `plan-dual-process.md` | 双进程（`nut108d` + 界面壳）职责、IPC、托盘归属与迁移阶段 | `crates/nut108-ipc`、`crates/nut108-daemon`、[business-logic.md](../business-logic.md) |
| `plan-linux-port.md` | Linux S0–S6 移植阶段与决策点 | [baseline/linux-verification.md](../baseline/linux-verification.md) 逐条证据 |
| `linux-port-research.md` | Linux 移植前期调研（hidraw / 音频 / 打包形态） | 同上 |
| `plan-live-led-preview.md` | 实时灯色预览：`0x2D` 回读、窗口与 30 fps | `crates/nut108-runtime` 的分窗口回读、[baseline/m7-rhythm-page.md](../baseline/m7-rhythm-page.md) |
| `ui-rebuild-plan.md` | 工作台重构：结构、组件边界、迁移步骤 | [ui-skeleton.md](../ui-skeleton.md) §11（现行 3 模式）、`web/src/layout` |
| `design-refresh-brief.md`、`design-refresh-plan.md` | 视觉改造需求与实施记录 | `web/src/styles/tokens.css`、[ui-skeleton.md](../ui-skeleton.md) §10–§11 |
| `performance-optimization-plan.md` | 性能候选清单与三批实施 | [HANDOFF.md](../HANDOFF.md) 的性能条目 |
| `plan-github-actions.md` | tag 驱动出包、版本校验与产物约定 | `.github/workflows/ci.yml` 本身 |

**发布说明不以文档形式入库**：更新内容只写在 GitHub Release 正文，0.1.0–0.4.1 的历史记录同样在 git 历史里。
