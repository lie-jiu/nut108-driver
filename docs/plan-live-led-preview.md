# 实时灯效预览实现计划（3D 本地渲染 + 底部漫反射）

> 状态：**计划，未实现**。基线提交 `e521b51`（2026-12-02）。
> 新会话从这里开始：先读 [HANDOFF.md](HANDOFF.md) 的 §0.4 与 §9，再读本文，然后从 §6 的 P1 开工。
> 关联：`baseline/m8-firmware-ext.md`（`0x2D`/`0x2E` 协议）、`ui-skeleton.md` §9（单页工作台结构）。

## 0. 一句话结论

分两条数据源、一套渲染：

1. **我们自己推的动态**（律动 / 未来 SignalRGB 推流）→ 镜像发出的帧，本地 30 fps 渲染，**不读设备**。
2. **固件自己算的灯效**（QMK 16 种效果、逐键记录）→ 用 `0x2D` 回读（USB 8–10 Hz / 2.4G 2–3 Hz），前端插值。
3. 装饰灯没有读回通道，只能示意；前灯条由 21 个锚点驱动，回读/镜像都覆盖。
4. 视觉上不做"给键帽贴彩色贴图"，而是**键帽下方发光 + 底部漫反射**（用户要的"从键帽底部漫反色上来"）。

## 1. 现状：为什么 3D 不像真机

| 事实 | 代码位置 | 后果 |
|---|---|---|
| 3D 颜色来自 `displayRgb`（记录 0 的 HS 值），不是设备实际输出 | `web/src/App.tsx:132` `colorOf`、`:148` `anchorColors` | 灯效模式/亮度/律动帧都不体现 |
| 非涂色模式传的是中性灰 `toneOf`，键帽根本不吃 RGB | `web/src/App.tsx:245`、`lib/keycapTheme.ts:32` | 灯效页只有前灯条和（涂色模式下的）键帽有颜色 |
| 涂色模式才用 `colorOfHsl` 把颜色烤进键帽纹理 | `via-keyboard.tsx:1015-1023`、`:266` `Keycap` | 每键一张 canvas 纹理；**不能**按帧重建 |
| 装饰灯固定示意色 | `via-keyboard.tsx:1043` | 与固件事实一致：D2 外部芯片，无读回 |
| 律动只把 21 段电平推给 UI | `crates/nut108-app/src/commands.rs:1189` `emit_levels`（100 ms 节流） | 颜色从未出过后端 |

## 2. 带宽与帧率（实测，决定"实时"能做到多少）

| 路径 | 数据量 | 实测耗时 | 可用帧率 |
|---|---|---|---|
| `0x2D` 读 130 颗（USB 有线） | 15 包 × 32 B | 连接后约 **64 ms** | 上限 ~15 Hz，实用 8–10 Hz |
| `0x2D` 读 130 颗（2.4G dongle） | 15 包 | **305 ms**（20 ms/包是 dongle 轮询） | 2–3 Hz，会顿 |
| `0x2D` 只读 21 锚点 | 3 包 | 2.4G 约 63 ms | 只能画前灯条，画不了键区 |
| 律动 compact 推流 | 3×`0x24` + `0x2B` + `0x2A` | 30 fps / 148 包/s | 不能再插 15 包读色（会吃掉整帧预算） |
| 镜像自己推的帧（新增） | 130×3 B = 390 B/帧 | IPC 约 12 KB/s @30fps | 30 fps，零 HID 成本 |

结论：**律动必须镜像，不能回读**；回读只用于固件效果。

## 3. GitHub 调研（无现成可抄的完整方案）

| 项目 | 做法 | 可用结论 |
|---|---|---|
| [WLED · Peek/liveview](https://github.com/wled/WLED/blob/main/wled00/data/liveview.htm) | 控制器把 LED 数组经 `/json/live` + WebSocket 推给前端，页面只负责画 | 与"镜像自己推的帧"同构，照搬数据流 |
| [Artemis · DeviceVisualizer](https://github.com/Artemis-RGB/Artemis/blob/master/src/Artemis.UI.Shared/Controls/DeviceVisualizer.cs) | 从自己的图层栈实时渲染设备 LED，60 fps，带插值，不回读设备 | "本地渲染"路线成熟；插值思路可借用 |
| [QMK RgbSimulator](https://github.com/Azarattum/RgbSimulator) | 把 QMK 动画代码编译到本地 SDL2 跑，预览效果不刷机 | 是"没有读色命令"时的另一条路：重实现效果；维护成本高，**不采用** |
| the-via/app | 3D 键盘，无实时灯色（VIA 协议没有读色） | 确认没有现成 QMK 实时回读预览 |
| KeyboardVisualizer / OpenRGB | 音频/效果输出，不回读设备 | 不适用 |

## 4. 架构

```
┌─────────────── Rust（真值） ───────────────┐        ┌──────── Web（渲染） ────────┐
│ rhythm_loop                                │        │ liveFrame（模块级，非 React）│
│   frame.colors(21) + levels(21)            │        │  ├─ rAF/useFrame 读取        │
│   ├─ 推流：0x24×3 + 0x2B + 0x2A ──────────►│ 键盘   │  ├─ 130 色 → 键 0–108        │
│   └─ full_colors() + rank/lit 展开 → 130   │        │  ├─ 锚点 109–129 → 前灯条    │
│        └─ emit "led-frame" (390 B) ────────┼─ IPC ─►│  └─ 低于阈值直接丢弃旧帧      │
│                                            │        │                              │
│ 固件效果：led_preview 线程                  │        │  <KeyGlow> 109 instanced     │
│   read_all_led_colors() @8–10Hz / 2–3Hz ───┼────────►│   additive 径向渐变          │
│   emit "led-frame" (source=readback)       │        │  <PlateLight> 低分辨率灯板    │
└────────────────────────────────────────────┘        └──────────────────────────────┘
```

数据源优先级（前端决定）：

| 场景 | 数据源 | 说明 |
|---|---|---|
| 律动运行 | `stream` 帧 | 30 fps，与键盘逐帧一致；暂停时保留最后一帧 |
| 灯效模式 / 原厂动画 | `readback` | 可选开关；2.4G 自动降频并提示 |
| 逐键上色编辑 | `draft`（现状） | 编辑态优先草稿，避免被实时帧盖掉 |
| 未连接 | `record`（现状） | 记录 0 的 HS 色 |

## 5. 数据契约

### 5.1 Rust → 前端事件 `led-frame`

```jsonc
{
  "source": "stream" | "readback",  // 谁产生的
  "seq": 12345,                     // 单调递增，前端丢旧帧
  "colors": [0,0,0, 12,0,4, ...],   // 130 逻辑灯 × 3，扁平 u8；0–108 键，109–129 锚点
  "levels": [0,0,...],              // 21 段，仅 stream 有；readback 传 null
  "mode": "compact" | "full" | "effect",
  "at_ms": 1733212345678
}
```

- 用**扁平数组**而不是嵌套数组：serde/JSON 体积小一半，前端直接 `Uint8Array.from()`。
- `level` 不参与上色（颜色已在 Rust 展开），只给 UI 频谱/调试用。
- 前端收到后写进模块级 `liveFrame`，**不 setState**；仅 1 Hz 更新一次"预览状态"给 UI 徽章。

### 5.2 展开规则（必须与固件一致，否则律动会"对不上拍"）

固件 `signalrgb.c:131-166`：

```c
lit[a] = (level[a] * anchor_key_count[a] + 127) / 255;   // 四舍五入
key i 属于 anchor a：rank[i] < lit[a] 才亮，否则黑
```

需要的三张表（都由 `fixtures/layout/nut108-layout.json` 的 `key_anchor` + 行号推导）：

| 表 | 长度 | 来源 |
|---|---|---|
| `key_anchor[109]` | 109 | fixture `key_anchor`（已存在） |
| `anchor_key_count[21]` | 21 | 每锚点按键数，可由 `key_anchor` 统计 |
| `key_rank[109]` | 109 | 每键在所属锚点列里"从下往上"的序号（行从上到下，行内从左到右） |

**要求**：在 `scripts/gen_layout_fixture.py` 里生成并写进 fixture，再加一条测试对拍固件常量（`signalrgb_anchor_key_count` / `signalrgb_key_rank`），固化"主机展开 == 固件展开"。
把它们放进 `nut108_core::layout`（`KeyLayout` 增加 `key_anchor`/`key_rank`/`anchor_key_count`，或独立 `nut108_core::preview` 模块），不要在前端重算。

### 5.3 回读数据

`read_all_led_colors()` 已存在（`crates/nut108-runtime/src/session.rs`，15 包分页），返回 130 个 `[u8;3]`，索引语义与 `led-frame.colors` 完全一致 —— 前端两条源共用一套渲染。

## 6. 实施阶段

### P1（先做）：律动帧镜像 + 底部漫反射

**目标**：律动一开，3D 键帽底部、前灯条、侧灯条与键盘肉眼同步，30 fps，不增加任何 HID 流量。

| 层 | 文件 | 改动 |
|---|---|---|
| core | `layout.rs` / `scripts/gen_layout_fixture.py` | 生成 `key_anchor` / `key_rank` / `anchor_key_count`；`KeyLayout` 或 `preview` 模块暴露；单测对拍固件表 |
| core | 新增 `preview.rs`（建议） | `pub fn expand_stream(levels: &[u8;21], anchors: &[[u8;3];21]) -> [[u8;3];130]`，严格按 §5.2；边界单测 level 0/1/127/128/255 |
| app | `crates/nut108-app/src/commands.rs` | `rhythm_loop` 里每帧算 130 色并节流 33 ms `app.emit("led-frame", …)`；暂停/停止/断连发一帧全黑或 `source` 清空事件；窗口最小化不发（见 §8） |
| app | `state.rs` | 新增 `LedFrame` 结构（serde，字段见 §5.1）；不塞进 `RhythmStatus`，避免 30 fps 抢事件 |
| web | `api/types.ts` | `LedFrame` 类型 |
| web | 新增 `store/liveFrame.ts` | 模块级 `{ frame, seq, at }` + `setLiveFrame()` + `subscribeLiveFrame(cb)`；带 500 ms 过期判断 |
| web | `store/app.ts` | bootstrap 时 `subscribe<LedFrame>("led-frame", …)` 写 liveFrame；1 Hz 更新 `livePreview: { source, fps }` |
| web | `App.tsx` | 计算 `liveKeyColor(key)` / `liveAnchors()`；传给 `KeyboardStage`；涂色态仍用草稿 |
| web | `components/keyboard3d/via-keyboard.tsx` | 新增 `<KeyGlow>`（InstancedMesh 109 片，additive，径向渐变，per-instance color）；`Case` 的灯条纹理改吃 live 锚点；**不改** `Keycap` 纹理 |
| web | `components/Keyboard2D.tsx` | 2D 回退用 live 色（10 fps 节流即可） |
| test | `tools/ui-smoke.mjs` + `api/mock.ts` | mock 在 `start_rhythm` 后按 10 Hz 发 `led-frame`；断言出现 `[data-testid="live-preview-badge"]`、色层节点存在、停止后消失 |

**验收**

- 真机：律动播放音乐，3D 与键盘"同一拍"（允许 ≤1 帧延迟）；暂停保持最后一帧；停止回固件灯效；以下情况无残影：切歌、断连、窗口最小化再回来。
- 性能：release 下 3D 场景 ≥50 fps（dev 机），关闭预览无明显差值；CPU 增量 <5%。
- HID：`0x24` 包/s 与改动前一致（30 fps / 148 包/s），不出现额外 `0x2D`。

### P2：固件效果回读预览

**目标**：非律动（QMK 灯效、原厂动画）也能看到实际灯色。

| 层 | 文件 | 改动 |
|---|---|---|
| app | `commands.rs` + `state.rs` | `start_led_preview` / `stop_led_preview`；后台线程：`ready` 且非律动、非 `Servicing` 时 `read_all_led_colors()`，间隔 USB 120 ms / 2.4G 1000 ms；`snapshot.state` 变化即退避 |
| app | `commands.rs` | 传输方式来自 `device_status.transport`；2.4G 默认间隔 1 s，事件里带 `source=readback` |
| web | 灯色弹层 | 「实时预览」开关 + 当前源/频率徽章；2.4G 显示「约 1 Hz，可能顿挫」 |
| web | liveFrame | 两源共用；readback 帧之间用线性插值（rAF lerp）到 30 fps，避免一跳一跳 |
| test | Rust | 预览线程启停、律动时自动停、写事务时跳过；`cargo test` |
| test | smoke | 开关能开/关、停止后不再发 `read_led_colors`、律动开始时自动切换 `source=stream` |

**验收**

- USB：开关打开后，改灯效/亮度，3D 在 ~150 ms 内跟随；关闭后回记录色。
- 2.4G：可开关，更新约 1 Hz 且 UI 明示；连续读 60 s 不丢命令、不影响写键位。
- 写事务（应用灯效/键位）期间预览自动让路，写延迟无可感增加。

### P3：视觉打磨（可选）

- 键帽**字透**：给每个键帽加 `emissiveMap`（字形遮罩），`material.emissive` 用 LED 色；避免重建 canvas。
- 灯板 `CanvasTexture`（256×128，130 个径向渐变）叠在定位板上，做更软的"漫反射"，只在 ≤10 Hz 更新，避免每帧纹理上传。
- 可选 Bloom（`@react-three/postprocessing`）：先测集显帧率，掉到 45 fps 以下就不加。
- 装饰灯：按 `0x2C` 脉冲本地播一个"近似预设"动画，UI 标注"示意，非读回"。

## 7. 渲染细节（P1 就要定）

**坐标系**

- 键：`layout.keys[i].x/y/w/h`，单位键位（0–22.75 × 0–5.5）。
- 锚点：fixture `anchors[i]` 是固件坐标 `x 0–224 / y=64`，**除以 10** 才是键位单位（0–22.4 / 6.4），落在键区下方一排。
- 现有 `Case` 的前灯条是 4 段贴图（`via-keyboard.tsx:850-884`），把 21 个锚点按 5–6 个一组映射到 4 段，保持现有几何。

**颜色空间**

- 设备值是 sRGB 8-bit；`THREE.Color().setRGB(r/255, g/255, b/255, THREE.SRGBColorSpace)`，不要直接 `setRGB`（会偏亮/偏灰）。

**KeyGlow（建议实现）**

- 109 个 `PlaneGeometry(1,1)` 合一个 `InstancedMesh`，radial-gradient 贴图，`blending: AdditiveBlending`、`depthWrite: false`、`toneMapped: false`。
- 位置：键中心，z 略高于定位板、低于键帽；尺寸 `w×1.2 / h×1.2`（光晕外扩）。
- 颜色/强度：`instanceColor` 每帧写 `color * (0.25 + 0.75 * luminance)`；黑键直接透明（避免 109 片全屏 overdraw）。
- 全部在 `useFrame` 里写 buffer，**不要 setState**。

**为什么不用贴图重绘键帽**

`Keycap` 现在每键持有一张 `CanvasTexture`（`paintKeycap`），颜色变了要重建 109 张 canvas：30 fps 下必然卡。底部漫反射 + 可选 emissiveMap 是唯一能跑满帧的路线。

## 8. 资源与边界

- **窗口隐藏**：`document.visibilityState !== "visible"` 时停发事件、停回读；恢复时补一帧。
- **事件节流**：stream 33 ms（30 fps），readback 按链路；队列里只保留最新一帧（`try_send` 丢弃旧帧）。
- **写事务优先**：`busy` 或 `state === "servicing"` 时 readback 线程 sleep；stream 本来就在推流，不需要读。
- **2.4G**：15 包 = 305 ms，读的时候会占住 actor；所以只允许 1 Hz，并且写操作前前端先 `stop_led_preview`（或后端在 `begin_write` 时置标志）。
- **蓝牙**：驱动连不上，UI 已提示切 USB / 2.4G，预览自然没有数据。

## 9. 测试与验收命令

```bash
# Rust
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 前端
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build

# 冒烟（一次调用里起 vite + headless chrome，见 tools/ui-smoke.mjs 头注释）
node tools/ui-smoke.mjs 9224 .workbuddy/tmp
```

真机 GUI 验收（本仓库已用过，值得复用）：

```bash
# WebView2 远程调试 + 现成 tools/cdp.mjs
set WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333
target\release\nut108-app.exe
# 页面里可直接打后端：
# window.__TAURI_INTERNALS__.invoke("get_snapshot")
# 截图：Page.captureScreenshot（不受窗口遮挡影响）
```

注意：`cargo build --release --features tauri` 出来的包仍指向 devUrl(1420)，要看内嵌前端必须用
`node ../../web/node_modules/@tauri-apps/cli/tauri.js build --no-bundle --ci`。

## 10. 明确不做

- 不用"重实现 QMK 灯效"来预览（RgbSimulator 路线）：16 种效果 + 亮度/速度语义，维护成本远超收益，且会与固件漂移。
- 不给装饰灯做读回（硬件没有通道）。
- P1 不动键帽贴图、不引入后处理依赖。
- 不做远程/跨机预览。

## 11. 待定（开工前拍板）

| # | 问题 | 建议 |
|---|---|---|
| 1 | 回读预览默认开还是关 | USB 默认开、2.4G 默认关（或 1 Hz 且明示） |
| 2 | 键帽字透要不要一起做 | P1 只做底部漫反射；字透放 P3 |
| 3 | Bloom 依赖是否接受 | 先不加；P3 实测再定（+~150 KB，集显风险） |
| 4 | 2D 回退要不要同帧率 | 10 fps 足够，别为 DOM 追 30 fps |
| 5 | 装饰灯示意动画 | 默认不做；要的话明确标注"示意" |

## 附录 A：关键代码位置（基线 `e521b51`）

| 内容 | 位置 |
|---|---|
| 律动帧循环 / 电平节流 | `crates/nut108-app/src/commands.rs:1189`（电平）、`:1309`（帧循环） |
| `RhythmStatus` | `crates/nut108-app/src/state.rs:53` |
| 全量展开（现有，未做 rank 遮罩） | `crates/nut108-audio/src/analysis.rs:114` `full_colors` |
| 固件展开真值 | `nut108-signalrgb/firmware/src/signalrgb/signalrgb.c:131-166`（`anchor_key_count` / `key_rank`） |
| 布局类型 | `crates/nut108-core/src/layout.rs:300` |
| fixture（键 + 锚点 + key_anchor） | `fixtures/layout/nut108-layout.json` |
| 3D 颜色入口 | `web/src/App.tsx:132/148/238` |
| 键帽 / 前灯条 / 装饰灯 | `web/src/components/keyboard3d/via-keyboard.tsx:266/850/1043` |
| 2D 回退 | `web/src/components/Keyboard2D.tsx:22` |
| 前端事件订阅 | `web/src/store/app.ts:347-390` |
| mock 命令分发 | `web/src/api/mock.ts:406`（`start_rhythm`） |

## 附录 B：下一步（新会话直接照做）

1. 读 `HANDOFF.md` §0.4、本文 §5–§7。
2. 先做 §6 P1 的 core 部分：fixture 生成 `key_rank`/`anchor_key_count`，单测对拍固件常量。
3. 再做 app 的 `led-frame` 事件（含暂停/停止/隐藏三种收尾）。
4. 最后做前端 `liveFrame` + `KeyGlow` + 前灯条，跑冒烟与真机 CDP 截图对比。
5. P1 验收通过后再开 P2，不要一口气把回读线程也塞进来。
