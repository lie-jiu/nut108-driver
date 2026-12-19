# tools/

开发期脚本，按用途分目录。所有脚本都假设**从仓库根运行**，并自己按 `__file__` / `import.meta.url` 定位仓库根，换个目录也能跑。

| 目录 | 内容 | 典型命令 |
|---|---|---|
| `ui/` | 前端交互冒烟与 CDP 截图（`ui-smoke.mjs`、`ui-shot.mjs`、`cdp-shot.mjs`、`font-coverage.mjs`；断言数以脚本实际输出为准） | `node tools/ui/ui-smoke.mjs 9224 .workbuddy` |
| `gen/` | 派生数据生成：布局 fixture、trace、音频向量、键码表、图标 | `python tools/gen/gen_traces.py` |
| `research/` | M1b 阶段的 WebHID 抓包取证工具（`webhid-capture.html`、CDP 抓包、诊断） | 见 [docs/baseline/m1b-runbook.md](../docs/baseline/m1b-runbook.md) |
| `firmware/` | `sync-firmware.mjs`：从固件仓库同步 `firmware/*.bin` 与清单 | `node tools/firmware/sync-firmware.mjs --check` |

`gen/` 下的脚本只读上游固定 commit 的输入、只写派生数据（`fixtures/`、`crates/nut108-core/src/keycode_table.rs`、`crates/nut108-app/icons/`），**不要手改生成物**。字体子集相关脚本跟着前端走，在 `web/scripts/`。
