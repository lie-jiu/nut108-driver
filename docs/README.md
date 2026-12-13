# 文档索引

本目录分三层：**根目录放还在维护的活文档**，`baseline/` 放协议基线与真机验收，`plans/` 放已执行的计划与调研（只作决策溯源），`releases/` 按版本收发布说明。

> 2026-12-13 重新分目录：原先平铺在 `docs/` 下的 `plan.md`、`plan-*.md`、`ui-rebuild-plan.md`、`design-refresh-*.md`、`performance-optimization-plan.md`、`linux-port-research.md` 移入 `plans/`，`release-notes-*.md` 移入 `releases/`。活文档正文里仍直接写成 `plan.md`、`release-notes-0.x.y.md` 的引用，按这个对应关系去找即可；所有相对链接已改到新位置。同一批整理里删除了早期的 Python 原型，见文末。

## 活文档（改代码时同步改）

| 文档 | 用途 |
|---|---|
| [HANDOFF.md](HANDOFF.md) | **现状入口**：已验 / 未验、真机事实、门禁命令、坑清单 |
| [design.md](design.md) | 能力矩阵、协议边界、crate 选型与不做的理由 |
| [business-logic.md](business-logic.md) | 写事务、actor、索引映射、方案应用与错误语义 |
| [ui-skeleton.md](ui-skeleton.md) | 单页工作台结构与交互约定（§9 为当前形态，§0–§8 是历史多页口径） |
| [fonts.md](fonts.md) | 字体子集：字符清单、抽取与 `pyftsubset` 流程 |
| [firmware-update.md](firmware-update.md) | 内置固件的来源、同步方式与一键更新 / 还原 |
| [verification-runbook.md](verification-runbook.md) | 真机验证流程与逐项清单 |

## baseline/ — 协议基线与真机验收

| 文档 | 内容 |
|---|---|
| [official-web-driver.md](baseline/official-web-driver.md) | 官方 WebHID 驱动的命令矩阵、灯效表、宏编码与错误文案 |
| [layout-derivation.md](baseline/layout-derivation.md) | 147 矩阵槽位 / 230 / 130 逻辑灯 / 109 键 / 21 锚点的推导 |
| [trace-format.md](baseline/trace-format.md) | 抓包 JSONL 格式与三方对拍方法 |
| [sources.md](baseline/sources.md) | 上游 URL、commit 与 SHA256 的固定记录 |
| [m1b-results.md](baseline/m1b-results.md) | M1b 真机逐项实测结论与未决项 |
| [m1b-runbook.md](baseline/m1b-runbook.md) | 新设备接入的操作手册（含 WebHID 抓包步骤） |
| [m6-audio.md](baseline/m6-audio.md) | M6 音频复用取舍、算法落点与实测 |
| [m7-rhythm-page.md](baseline/m7-rhythm-page.md) | M7 律动页交互与实现记录 |
| [m8-dfu.md](baseline/m8-dfu.md) | WB32 私有 DFU：备份 / 刷写 / 回滚与真机验收 |
| [m8-firmware-ext.md](baseline/m8-firmware-ext.md) | 读色（`0x2D`）/ 状态（`0x2E`）/ 上色层（`0x2F`）的调研与线格式 |
| [linux-verification.md](baseline/linux-verification.md) | Linux S0–S6 逐条真机证据（udev / `XDG_RUNTIME_DIR` / `parec`） |
| [linux-s0-results.md](baseline/linux-s0-results.md) | Linux S0 探针结果（hidraw 33 字节写的前提验证） |
| [battery-health-research.md](baseline/battery-health-research.md) | 充电上限可行性调研：硬件事实与「不可行」结论 |

## plans/ — 已执行的计划与调研

这些文档记录**当时的判断和理由**，功能落地后不再更新；现状以代码和 `HANDOFF.md` 为准。

| 文档 | 主题 |
|---|---|
| [plan.md](plans/plan.md) | 总实施计划：里程碑 M0–M8、状态看板、决策与工程默认 |
| [plan-dual-process.md](plans/plan-dual-process.md) | 双进程架构：`nut108d` + 界面壳、IPC 协议、托盘归属 |
| [plan-linux-port.md](plans/plan-linux-port.md) | Linux 移植 S0–S6 阶段与决策点 |
| [linux-port-research.md](plans/linux-port-research.md) | Linux 移植的前期调研（hidraw、音频、打包形态） |
| [plan-live-led-preview.md](plans/plan-live-led-preview.md) | 实时灯效预览：帧镜像与 `0x2D` 回读方案 |
| [plan-github-actions.md](plans/plan-github-actions.md) | tag 驱动出包与发布：门禁、版本校验、产物约定 |
| [performance-optimization-plan.md](plans/performance-optimization-plan.md) | 性能候选清单与三批实施记录 |
| [ui-rebuild-plan.md](plans/ui-rebuild-plan.md) | 工作台重构：结构、组件边界与迁移步骤 |
| [design-refresh-brief.md](plans/design-refresh-brief.md) | 视觉改造需求（拍板结论） |
| [design-refresh-plan.md](plans/design-refresh-plan.md) | 视觉改造实施记录与偏差 |

## releases/ — 发布说明

| 文档 | 版本 |
|---|---|
| [release-notes-0.4.1.md](releases/release-notes-0.4.1.md) | 0.4.1（当前） |
| [release-notes-0.4.0.md](releases/release-notes-0.4.0.md) | 0.4.0：Linux 产物（deb / rpm / AppImage） |
| [release-notes-0.3.3.md](releases/release-notes-0.3.3.md) | 0.3.3 |
| [release-notes-0.3.2.md](releases/release-notes-0.3.2.md) | 0.3.2 |
| [release-notes-0.3.1.md](releases/release-notes-0.3.1.md) | 0.3.1 |
| [release-notes-0.3.0.md](releases/release-notes-0.3.0.md) | 0.3.0 |
| [release-notes-0.1.0.md](releases/release-notes-0.1.0.md) | 0.1.0 |

## 图与线框

| 资源 | 用途 |
|---|---|
| [diagrams/profile-apply.svg](diagrams/profile-apply.svg) | 方案应用的单事务分阶段流程 |
| [diagrams/write-transaction.svg](diagrams/write-transaction.svg) | 写事务状态机 |
| [mockups/keymap.html](mockups/keymap.html) | 改键页线框（浏览器直接打开） |

## 已删除的历史代码：Python 原型

驱动最早期的 Python 骨架（`main.py`、`proto/via.py`、`proto/srgb.py`、`engine/audio.py`、`web/index.html`）已于 2026-12-13 删除：它**跑不起来**（`main.py` 的 import 从改名后失效、`engine/audio.py` 的 `_run()` 未实现），也已被 Rust 实现完全取代。需要原文时从 git 历史取回（`git show 9741d12^:prototypes/python/`，或删除前的任一提交）。

其中仍值得记住的事实，现行落点如下：

| 内容 | 现在看哪里 |
|---|---|
| HID 传输：raw HID、usage page `0xFF60` / usage `0x61`、32 字节报告**无 report id**，主机写 33 字节（`0x00`+负载）、读 32 字节 | `crates/nut108-core/src/protocol.rs`、[baseline/m1b-runbook.md](baseline/m1b-runbook.md) |
| 流式上色每包 9 颗灯（`led_count >= 10` 固件直接回错误码），130 逻辑灯 = 109 键 + 21 侧灯锚点，compact 只推 21 个锚点 | [nut108-signalrgb 的 protocol.md](https://github.com/lie-jiu/nut108-signalrgb/blob/main/docs/protocol.md)、`crates/nut108-core/src/protocol.rs` |
| 律动默认参数：`gain 1.0`、`desat 0.25`、`fps 30`、`attack 0.42`、`ref_fall 0.60`，参考电平取 85 分位 | `crates/nut108-audio/src/analysis.rs`、[nut108-signalrgb 的 audio.md](https://github.com/lie-jiu/nut108-signalrgb/blob/main/docs/audio.md) |
| VIA 顶层命令、custom channel 编号（`rgb_matrix = 3`，私有 `0x01`–`0x04`）、5 层 7×21 矩阵 | [baseline/official-web-driver.md](baseline/official-web-driver.md)、`crates/nut108-runtime` |
