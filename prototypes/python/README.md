# Python 原型（仅供参考）

这是驱动在 Python 阶段搭的骨架，**不是要发布的实现**。保留原因只有一个：里面有几样东西是花时间调出来、值得在 Rust 里逐项复刻的。

## 值得参考的部分

| 文件 | 参考价值 |
|---|---|
| `engine/audio.py` | 律动信号的参数与处理顺序（85 分位参考电平、attack/fall、三点平滑、凹陷填补、位置固定色相）—— 这版参数是踩了四轮坑才对上的 |
| `proto/srgb.py` | `0x21`–`0x29` 的命令字、包结构、每包 9 颗灯的分包规则、200 包/s 的带宽上限来源 |
| `proto/via.py` | VIA 顶层命令、custom channel 编号（`rgb_matrix = 3`、wls 自定义 `0x01`–`0x04`）、7×21 矩阵与 5 层 |
| `web/index.html` | 五页签骨架 —— 其中三页（键位/灯效/设置）已判定交给 VIA，只剩"律动"和"设备"两页要在 Rust 侧重写 |

## 怎么跑

```bat
pip install -r requirements.txt
python main.py
```

依赖 `hidapi`、`numpy`、`soundcard`、`pywebview`。注意 `soundcard` 在部分声卡上抓回环会失败，Rust 版改用 `flexaudio`（WASAPI 原生回环）。

## 不要做的事

- 不要在这个目录继续加功能 —— 主线已迁到 Rust，见 [../../docs/plan.md](../../docs/plan.md)
- 不要把它当 fixture 以外的真相来源：协议行为以 [../../docs/design.md](../../docs/design.md) 和固件仓库的 `docs/protocol.md` 为准

Rust 侧的对拍方式：用 `engine/audio.py` 对固定合成信号跑一遍，把 21 段数列存成 JSON，作为 `nut108-audio` 的测试输入与期望输出（容差 2%）。
