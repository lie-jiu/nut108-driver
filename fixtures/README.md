# fixtures

离线可重放数据。**期望值来自固件源码或官方前端**，不由被测代码生成（见 `docs/baseline/trace-format.md`）。

| 目录 | 内容 | 来源 |
|---|---|---|
| `layout/` | `nut108-layout.json`：147 矩阵槽位 / 230 物理灯 / 130 逻辑灯 / 109 键 / 21 锚点 的映射与不变量 | `tools/gen/gen_layout_fixture.py` |
| `traces/` | `signalrgb-probe.jsonl`（固件派生 14 帧）、`via-baseline.jsonl`（VIA 骨架 15 帧）、真机抓包 `webhid-m1b.jsonl` / `hidapi-m1b.jsonl` | `tools/gen/gen_traces.py`、CDP / `NUT108_TRACE` |
| `via/` | 键位/宏/灯效的派生样本（M2 起填充） | — |
| `macros/` | `sample-2-macros.json`：两条宏的备份样本（用于写入回归） | 手工构造 / 实机验证 |
| `rgb/` | `record0-live.json`：真机记录 0 的 147 格 HS 样本 | `nut108 rgb dump --record 0` |
| `profiles/` | `official-keycode-profile.sample.json`：官方 `keycode-profile.json` 的**结构样例**——147 项扁平 `{key}` 数组（单层），内容是合成的（主键区前 10 个为 A–J，其余 `KC_NO`），不是任何设备的真实导出；格式依据 `docs/baseline/official-web-driver.md` §4 | 手工构造 |
| `audio/` | `engine-vectors.json` + `engine-vectors.f32le`：5600 帧 48 kHz 双声道固定 PCM，3 帧 21 段 `bands/levels/colors` 期望值 | `tools/gen/gen_audio_fixture.py`（numpy 独立实现固件第六版） |

约定：

1. 原始输入（上游 JSON/源码）不入库，只在 `docs/baseline/sources.md` 记录 URL + commit + SHA256。
2. `fixtures/` 里的文件要么是可逐字节复核的派生数据，要么是明确的“待实测”占位；不允许“跑一遍实现把输出存下来”。
3. 改 fixture 必须同时改生成脚本与 `nut108-core` 里的不变量测试。
