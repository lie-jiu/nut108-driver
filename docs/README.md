# 文档索引

根目录是**还在维护的活文档**，`baseline/` 是协议基线与真机验收，`plans/` 只保留总计划。

> 2026-12-13 收拢过一轮：执行期计划与非必要的发布说明已清理，原文都在 git 历史里（见 [plans/README.md](plans/README.md)）。活文档里仍写着 `plan.md` 之类旧名字的地方，按那个索引找。

## 活文档（改代码时同步改）

| 文档 | 用途 |
|---|---|
| [HANDOFF.md](HANDOFF.md) | **现状入口**：已验 / 未验、真机事实、门禁命令、坑清单 |
| [design.md](design.md) | 能力矩阵、协议边界、crate 选型与不做的理由 |
| [business-logic.md](business-logic.md) | 写事务、actor、索引映射、方案应用与错误语义 |
| [ui-skeleton.md](ui-skeleton.md) | 单页工作台结构与交互约定（§11 为当前形态，§0–§10 是历史口径） |
| [fonts.md](fonts.md) | 字体子集：字符清单、抽取与 `pyftsubset` 流程 |
| [firmware-update.md](firmware-update.md) | 内置固件的来源、同步方式与一键更新 / 还原 |
| [verification-runbook.md](verification-runbook.md) | 真机验证流程与逐项清单 |
| [ci-hardening.md](ci-hardening.md) | CI 加固与旁路工作流（audit / CodeQL / Dependabot）说明 |
| [development.md](development.md) | 门禁、GUI 开发、发布构建（`custom-protocol` / `binaries/`）与 CI 发布流程 |
| [plans/plan.md](plans/plan.md) | 决策记录（D1–D16）与里程碑口径；其他文档引用「plan.md §X」即指此文件 |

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

## 图与线框

| 资源 | 用途 |
|---|---|
| [images/hero.jpg](images/hero.jpg) | README 首屏截图：灯效上下文与实时回读（31 fps） |
| [diagrams/profile-apply.svg](diagrams/profile-apply.svg) | 方案应用的单事务分阶段流程 |
| [diagrams/write-transaction.svg](diagrams/write-transaction.svg) | 写事务状态机 |
| [mockups/keymap.html](mockups/keymap.html) | 改键页线框（浏览器直接打开） |

## 发布内容不进仓库

版本更新说明**只写在 GitHub Release 正文**（由 `.github/workflows/ci.yml` 从 tag 生成），仓库里不再有 `docs/release-notes-*.md`。历史上的 0.1.0–0.4.1 记录已清理，需要对照时看各 Release 页面或 git 历史。

## 已删除的历史代码：Python 原型

驱动最早期的 Python 骨架（`main.py`、`proto/via.py`、`proto/srgb.py`、`engine/audio.py`、`web/index.html`）已于 2026-12-13 删除：它**跑不起来**（`main.py` 的 import 从改名后失效、`engine/audio.py` 的 `_run()` 未实现），也已被 Rust 实现完全取代。需要原文时从 git 历史取回（`git show 9741d12^:prototypes/python/`，或删除前的任一提交）。

其中仍值得记住的事实，现行落点如下：

| 内容 | 现在看哪里 |
|---|---|
| HID 传输：raw HID、usage page `0xFF60` / usage `0x61`、32 字节报告**无 report id**，主机写 33 字节（`0x00`+负载）、读 32 字节 | `crates/nut108-core/src/protocol.rs`、[baseline/m1b-runbook.md](baseline/m1b-runbook.md) |
| 流式上色每包 9 颗灯（`led_count >= 10` 固件直接回错误码），130 逻辑灯 = 109 键 + 21 侧灯锚点，compact 只推 21 个锚点 | [nut108-signalrgb 的 protocol.md](https://github.com/lie-jiu/nut108-signalrgb/blob/main/docs/protocol.md)、`crates/nut108-core/src/protocol.rs` |
| 律动默认参数：`gain 1.0`、`desat 0.25`、`fps 30`、`attack 0.42`、`ref_fall 0.60`，参考电平取 85 分位 | `crates/nut108-audio/src/analysis.rs`、[nut108-signalrgb 的 audio.md](https://github.com/lie-jiu/nut108-signalrgb/blob/main/docs/audio.md) |
| VIA 顶层命令、custom channel 编号（`rgb_matrix = 3`，私有 `0x01`–`0x04`）、5 层 7×21 矩阵 | [baseline/official-web-driver.md](baseline/official-web-driver.md)、`crates/nut108-runtime` |
