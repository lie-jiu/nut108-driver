# Python 原型（仅供参考）

这是驱动在 Python 阶段搭的骨架，**不是要发布的实现**。保留原因只有一个：里面有几样东西是花时间调出来、值得在 Rust 里逐项复刻的。

## 值得参考的部分

| 文件 | 参考价值 |
|---|---|
| `engine/audio.py` | `DEFAULT_PARAMS` 里的律动参数（85 分位参考电平、attack/fall 等）与 `_run()` 注释里的处理顺序。**注意：算法主体尚未实现，`_run()` 直接抛 `NotImplementedError`**；真正的逐字节基准是固件仓库固定 commit 的 `eff_audio()` |
| `proto/srgb.py` | `0x21`–`0x29` 的命令字、包结构、每包 9 颗灯的分包规则。**注意**：旧「200 包/s 带宽上限」已被 2026-11-30 实测推翻（1000 包/s 零丢包）；新协议 `0x2A`/`0x2B` 见 `docs/plans/plan.md` §6.2 |
| `proto/via.py` | VIA 顶层命令、custom channel 编号（`rgb_matrix = 3`、wls 自定义 `0x01`–`0x04`）、7×21 矩阵与 5 层 |
| `web/index.html` | 五页签交互骨架，仅参考布局与控件组织。**该页签划分已过时**：最新定案是改键/灯效/宏/配置四模块全部在 v0.1 原生实现，VIA 退为高级排障工具，见 [../../docs/plans/plan.md](../../docs/plans/plan.md) |

## 怎么跑

```bat
pip install -r requirements.txt
python main.py
```

**当前不可直接运行**：目录从 `app/` 改名为 `prototypes/python/` 后，`main.py` 里的 `from app.proto import ...` 已失效；`engine/audio.py::_run()` 也未实现。这里只做静态参考，不投入修复成本。

依赖 `hidapi`、`numpy`、`soundcard`、`pywebview`。注意 `soundcard` 在部分声卡上抓回环会失败，Rust 版改用 `wasapi` 0.28 系统回环 + `rubato` 重采样；`flexaudio` 只留 feature spike，不进 v0.2 主路径。

## 不要做的事

- 不要在这个目录继续加功能 —— 主线已迁到 Rust，见 [../../docs/plans/plan.md](../../docs/plans/plan.md)
- 不要把它当 fixture 以外的真相来源：协议行为以 [../../docs/design.md](../../docs/design.md) 和固件仓库的 `docs/protocol.md` 为准

Rust 侧的音频 fixture **不能**由 `engine/audio.py` 生成：算法主体尚未实现，拿它跑期望值等于用坏实现校准坏实现。应以固件固定 commit 的 `eff_audio()` 和独立固定 PCM trace 为准；这里只复刻 `DEFAULT_PARAMS` 中的参数，且记录来源。

同样，`proto/via.py` 只能作为包长和命令号的线索，不能替代 `fixtures/traces/` 里的原始 HID 请求/响应。147 个 RGB 矩阵槽位、130 颗逻辑灯、109 个键帽是不同索引，参考代码时不要混用。
