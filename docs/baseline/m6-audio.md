# M6 音频引擎与推流：落地与实测（2026-12-01）

> 结论：**代码完成，离线 fixture 全过，release 实机 60 s 通过；30 分钟连续门禁与音频设备拔插/老固件回退未验。**
> 固件基线：`lie-jiu/nut108-signalrgb@710da0d5`（69.0.2-rc1）。算法唯一真源：
> `tools/nut108_stream.py::eff_audio()` 第六版 + `docs/audio.md`。

## 1. GitHub 复用取舍

| 需求 | 结论 |
|---|---|
| WASAPI 回环 | 直接用 `wasapi` 0.28（MIT，HEnquist/wasapi-rs）。参考其 `examples/loopback.rs`、`examples/record.rs`：`Direction::Render` 端点 + `Direction::Capture` 初始化为 loopback，`PollingShared`。未复制代码。 |
| 重采样 | 直接用 `rubato` 5.1（MIT）。`Async::new_poly(48k/input, 1.1, Septic, hop, 1, FixedAsync::Output)`。 |
| FFT | 直接用 `realfft` 3.5。 |
| 21 段/配色/帧序 | **无现成仓库可复用**。`cpal`、Cap、screenpipe 只有采集层；算法按固件第六版自研。 |
| 不采用 | 小型可视化器仓库（如 `selara`）样本太少、维护弱；不引入整套音频框架。 |

## 2. 代码落点

| 层 | 文件 | 内容 |
|---|---|---|
| core | `protocol.rs` | `0x2A FrameCommit`、`0x2B SetLevels`、`encode_stream_packet` / `encode_levels` / `encode_frame_commit` |
| core | `types.rs` | `FirmwareVersion`、`supports_compact/frame_commit/levels`；69.0.1 / 69.0.2 分界 |
| audio | `analysis.rs` | 55–16 kHz 21 段、tilt、85 分位参考、空间平滑、时间平滑、**平滑后桥接**、HSV 配色、21 段电平 |
| audio | `engine.rs` | `Capture` trait、单声道混音、rubato 重采样、`Processor` |
| audio | `wasapi.rs` | 默认/指定输出回环，混合格式 → f32 原采样率 → rubato 到 48 kHz |
| runtime | `session.rs` | `write_stream_frame`：`0x24`×N → `0x2B` → `0x2A`；非阻塞错误帧解析 |
| runtime | `stream.rs` | compact/full 规划、老固件回退、full 10 fps 上限 |
| runtime | `actor.rs` | `StartStream` / `StreamFrame` / `StopStream`；停止与关进程都发 `0x26` |
| cli | `main.rs` | `nut108 rhythm`；采集线程与 HID 发送解耦；Ctrl-C 交还灯效 |
| app | `state.rs` / `commands.rs` / `LightingBar.tsx`（律动模式） | 单页工作台底栏律动开关；后台线程每秒回 `rhythm-status-changed`；断开连接与托盘退出才停律动并发 `0x26`，关窗只隐藏到托盘、律动继续 |

## 3. fixture（不是运行时自产）

- `fixtures/audio/engine-vectors.f32le`：5600 帧、48 kHz、双声道固定 PCM（44 KB）。
- `fixtures/audio/engine-vectors.json`：3 帧期望 `bands/levels/colors`，由 `tools/gen/gen_audio_fixture.py` 的 numpy 实现生成。
- 参考实现独立于 Rust：同一份第六版公式、`np.fft.rfft`、`np.hanning`、`np.percentile`、`colorsys`。
- 测试按 10 ms 块喂入，覆盖攒窗 + 1600 hop；容差 `0.01 + 2%`，电平 ±1，RGB 每通道 ≤1。

## 4. 门禁与实机结果

| 项 | 结果 |
|---|---|
| `cargo test -p nut108-audio` | 11 单测 + 2 fixture/重采样集成测试全过（2026-12-05 用 `-- --list` 复核：11 + 2，共 13） |
| `0x24×3 → 0x2B → 0x2A` | 单测逐字节断言；full = 15 包 + commit |
| 异步错误帧 `[0x24,253]` | 被识别为 protocol 错误并带错误码 |
| 老固件 | 68.x 规划为 full，`commit=false levels=false`；69.0.1 只有 commit；69.0.2 两者都有 |
| 真机固件 | `probe --json`：69.0.2 / compact true / 0x2A true / 0x2B true |
| 3 s / 2 s 短跑 | compact 与 full 均正常退出，灯效恢复（`light status` 可读） |
| release 60 s（测试音循环） | **1775 帧 / 8875 HID 帧 / 29.6 fps / 148 包/s / 队列丢 0**；采集 94.6 k 样本/s（≈48 kHz × 2ch） |
| Tauri release GUI | 灯效页开关启动：29.9 fps / 149 包/s；关闭后「已停止」，`light status` 恢复 |
| 播放中切换输出 | DTC 480 → High Definition：500 ms 内检测到端点变化，先黑帧再重开；设备名切到新端点，fps 恢复 30.0 / 150 包/s |
| 无活动音频 | 1 s 无数据主动发全黑帧，清掉前灯残留；静音时状态 0 包/s |
| 静音桌面 30 s | **0 帧 / 0 包**（无活动音频会话时 WASAPI 不产包；不是采集挂死） |
| full 保护 | `--full --fps 30` 在推流前拒绝，退出码 1 |
| 30 分钟 | ☐ 未跑 |
| 音频设备拔出/切换 | ☐ 未跑；`WasapiLoopback::open` / `read_block` 已返回 `AudioError::Capture`，由 CLI 转 `Error::Audio` |
| 老固件真机 | ☐ 未跑（需要回刷 68.x 或 mock 设备；离线规划测试已过） |

测试环境：Windows 11 x64，输出设备 `扬声器 (DTC 480)`，48 kHz / 2ch；固件 69.0.2-rc1。

## 5. 已知坑

1. **debug 构建不能作为帧率依据**：2048 FFT 在 debug 下拖慢采集，实测 4–27 fps；release 29.6–29.9 fps。
2. **采集与 HID 必须分线程**：回环缓冲只有几十 ms，主线程发送一忙就覆盖丢样。
3. **`PollingShared` 缓冲至少 50 ms**：默认 10 ms 会被调度抖动打穿；代价是约 50 ms 律动延迟。
4. **静音不产包**：不要把它当错误，也不要在静音时轮询重开设备；M7 已把「暂停」实现为停发 HID 但继续排空回环缓冲，静音仍保持 0 包/s。
5. **`0x2A`/`0x2B` 没有成功响应**：推送后只做一次非阻塞错误检查；每帧最多解析一包，避免吞下一帧响应。
6. **不要把 full 30 fps 当默认**：actor 规划上限 10 fps，CLI 在推流前拒绝。
