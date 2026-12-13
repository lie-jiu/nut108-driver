# 实时灯效预览实现计划（3D 本地渲染 + 底部漫反射）

> 状态：**P1 + P2 已实现（2026-12-02 晚）**；离线门禁全绿，USB 真机已初步验证回读/前灯/键下光晕/装饰灯色板/Esc，律动同步性与 2.4G 仍待验；P3 未做。基线提交 `e521b51`（2026-12-02）。
> 新会话从这里开始：先读 [HANDOFF.md](../HANDOFF.md) 的 §0.4 与 §0.5，再读本文；P1/P2 的实现落点与验收记录见 §6，真机待办见附录 B。
> 关联：`baseline/m8-firmware-ext.md`（`0x2D`/`0x2E` 协议）、`ui-skeleton.md` §9（单页工作台结构）。

## 0. 一句话结论

分两条数据源、一套渲染：

1. **我们自己推的动态**（律动 / 未来 SignalRGB 推流）→ 镜像发出的帧，本地 30 fps 渲染，**不读设备**。
2. **固件自己算的灯效**（QMK 16 种效果、逐键记录）→ 用 `0x2D` 回读（USB 流水线窗口 8 实测 **30 fps** / 2.4G 约 **1 Hz**），前端插值。一发一收的旧口径见 §2。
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
| `0x2D` 读 130 颗（USB 有线） | 15 包 × 32 B | 一发一收约 **64 ms**；流水线窗口 8 中位 **25 ms**（§P2 实测） | 一发一收上限 ~15 Hz；流水线 **30 fps** |
| `0x2D` 读 130 颗（2.4G dongle） | 15 包 | **305 ms**（20 ms/包是 dongle 轮询） | 一发一收 2–3 Hz；当前实现约 **1 Hz** |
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
│   read_all_led_colors() @30fps / 1Hz ──────┼────────►│   additive 径向渐变          │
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
  "at_ms": 1733212345678,
  "clear": false              // true = 停止/断连的清空信号，不是可显示帧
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

**只适用于 compact 推流**。full 模式主机一次推 130 色（整列同亮），镜像帧直接用这 130 色，不套 rising 遮罩；否则预览会比真机暗。实现见 `nut108_core::preview::PreviewLayout::expand_stream()`。

需要的三张表（都由 `fixtures/layout/nut108-layout.json` 的 `key_anchor` + 行号推导）：

| 表 | 长度 | 来源 |
|---|---|---|
| `key_anchor[109]` | 109 | fixture `key_anchor`（已存在） |
| `anchor_key_count[21]` | 21 | 每锚点按键数，可由 `key_anchor` 统计 |
| `key_rank[109]` | 109 | 每键在所属锚点列里"从下往上"的序号（行从上到下，行内从左到右） |

**实测更正（2026-12-02）**：上表「由 key_anchor + 行号推导」不成立——按矩阵 row/col 推导有 **10 颗**与固件不符，按 VIA 的 y/x 推导仍差 **2 颗**（键 78/80），因为固件按物理灯坐标排序且 KLE 的 row 与视觉顺序不一致。`gen_layout_fixture.py` 改为**直接从 `signalrgb.c` 解析两张表**写进 fixture，只校验 `count` 与统计一致、`rank` 是 `0..count-1` 的排列；Rust 侧再与固件常量逐字节对拍。

**要求**：在 `tools/gen/gen_layout_fixture.py` 里生成并写进 fixture，再加一条测试对拍固件常量（`signalrgb_anchor_key_count` / `signalrgb_key_rank`），固化"主机展开 == 固件展开"。
把它们放进 `nut108_core::layout`（`KeyLayout` 增加 `key_anchor`/`key_rank`/`anchor_key_count`，或独立 `nut108_core::preview` 模块），不要在前端重算。

### 5.3 回读数据

`read_all_led_colors()` 已存在（`crates/nut108-runtime/src/session.rs`，15 包分页），返回 130 个 `[u8;3]`，索引语义与 `led-frame.colors` 完全一致 —— 前端两条源共用一套渲染。

## 6. 实施阶段

### P1（先做）：律动帧镜像 + 底部漫反射

**已实现（2026-12-02 晚）**：core 的 `preview.rs` + fixture 两张固件表；app 的 `led-frame`（33 ms 节流、暂停保留、停止/断连 clear 帧、窗口隐藏不发）；web 的模块级 `liveFrame` store、3D `KeyGlow`（instanced，逐帧 lerp）+ 前灯条 10 fps canvas 重画、2D 10 fps 回退与状态徽章。mock 按同一固件表发帧，冒烟 59/59。USB 真机已看到键下光晕与前灯条跟随回读色；律动同步性/帧率/CPU 增量仍未验。

**真机修正（2026-12-02 深夜，用户报「一呼百应」方向反了）**：两条都在 `Case` 的前灯条。① 四段 `z` 原来从 `-totalBar/2` 递增，而 group 绕 Y 转 -90° 后 internal z 增大 = 屏幕左移，锚点 0 被排到最右；改为从 `+totalBar/2` 递减。② 纹理原来按 canvas 横轴（256×8）画渐变，但 box 的 ±y 面 u 沿 6 mm 高、v 沿灯条长度，颜色全挤在高度上，正面看每段只是纯色块；改成 8×256 竖条，按 21 锚点等宽分格（段内 5/5/5/6，格间 1–2 px 羽化）。USB 真机复验：`0x2D` 的 109/110 先亮、波形向右推进，与屏幕同步 —— **109–129 就是物理左→右，前端不要翻转锚点**。

**目标**：律动一开，3D 键帽底部、前灯条、侧灯条与键盘肉眼同步，30 fps，不增加任何 HID 流量。

| 层 | 文件 | 改动 |
|---|---|---|
| core | `layout.rs` / `tools/gen/gen_layout_fixture.py` | 生成 `key_anchor` / `key_rank` / `anchor_key_count`；`KeyLayout` 或 `preview` 模块暴露；单测对拍固件表 |
| core | 新增 `preview.rs`（建议） | `pub fn expand_stream(levels: &[u8;21], anchors: &[[u8;3];21]) -> [[u8;3];130]`，严格按 §5.2；边界单测 level 0/1/127/128/255 |
| app | `crates/nut108-app/src/commands.rs` | `rhythm_loop` 里每帧算 130 色并节流 33 ms `app.emit("led-frame", …)`；暂停/停止/断连发一帧全黑或 `source` 清空事件；窗口最小化不发（见 §8） |
| app | `state.rs` | 新增 `LedFrame` 结构（serde，字段见 §5.1）；不塞进 `RhythmStatus`，避免 30 fps 抢事件 |
| web | `api/types.ts` | `LedFrame` 类型 |
| web | 新增 `store/liveFrame.ts` | 模块级 `{ frame, seq, at }` + `setLiveFrame()` + `subscribeLiveFrame(cb)`；带 500 ms 过期判断 |
| web | `store/app.ts` | bootstrap 时 `subscribe<LedFrame>("led-frame", …)` 写 liveFrame；1 Hz 更新 `livePreview: { source, fps }` |
| web | `App.tsx` | 计算 `liveKeyColor(key)` / `liveAnchors()`；传给 `KeyboardStage`；涂色态仍用草稿 |
| web | `components/keyboard3d/via-keyboard.tsx` | 新增 `<KeyGlow>`（InstancedMesh 109 片，additive，径向渐变，per-instance color）；`Case` 的灯条纹理改吃 live 锚点；**不改** `Keycap` 纹理 |
| web | `components/Keyboard2D.tsx` | 2D 回退用 live 色（10 fps 节流即可） |
| test | `tools/ui/ui-smoke.mjs` + `api/mock.ts` | mock 在 `start_rhythm` 后按 10 Hz 发 `led-frame`；断言出现 `[data-testid="live-preview-badge"]`、色层节点存在、停止后消失 |

**验收**

- 真机：律动播放音乐，3D 与键盘"同一拍"（允许 ≤1 帧延迟）；暂停保持最后一帧；停止回固件灯效；以下情况无残影：切歌、断连、窗口最小化再回来。
- 性能：release 下 3D 场景 ≥50 fps（dev 机），关闭预览无明显差值；CPU 增量 <5%。
- HID：`0x24` 包/s 与改动前一致（30 fps / 148 包/s），不出现额外 `0x2D`。

### P2：固件效果回读预览

**已实现（2026-12-02 晚）**：`start_led_preview` / `stop_led_preview` / `led_preview_status` 三个 Tauri 命令 + `nut108-led-preview` 线程（USB 33 ms / 2.4G 1000 ms，按 `0x2E.transport` 选），律动启动/断连自动停，非 Ready 与服务中让路；「灯色」弹层加实时预览开关与频率提示；3D 光晕逐帧 lerp 抹平帧间抖动。默认**关闭**，不自动回读。2.4G 真机/写事务并发仍未验。

**帧率优化（2026-12-02 晚，USB 真机验证）**：原实现每帧 `sleep(120 ms)` 再叠上整帧读色 64–73 ms，实测只有 5–7 fps。两处改动把它拉到 **30 fps**：

1. **节拍改绝对时间**（`led_preview_loop`）：目标周期 33 ms，读帧耗时算在周期里，超了立刻进下一帧；读失败时周期翻倍退让到 500 ms，成功一帧回目标帧率。
2. **先发后收（流水线）**：新增 `Session::read_all_led_colors_pipelined(window)`，先把最多 8 个 `0x2D` 查询发出去，再按发帧顺序收响应；每包校验回显的 `start`/`count`，对不上就丢掉剩余在途响应并整帧作废，不会把错位颜色拼进同一帧。窗口 1 等于原行为（CLI `colors` 仍走这条）。

| 测法（USB 有线，69.1.0） | 一包一发一收 | 先发后收（窗口 8） |
|---|---|---|
| 整帧 130 颗，中位数 | 73 ms（13.7 fps 上限） | 25 ms（40 fps 上限） |
| 20 s 按 33 ms 节拍连跑 | — | **607 帧 / 20.0 s = 30.3 fps，0 失败**，单帧中位 25.6 ms / 最慢 31.9 ms |

复测入口：`cargo run --release -p nut108-cli --example readback_bench`（只读，不写设备）。窗口上限来自真机压测：8 与 15 等价（26 ms），再大没有收益；600 帧连续跑零掉包。

**尚未验**：连续数小时 30 fps 回读对固件主循环的影响（20 s 无异常，但长时间未跑）；2.4G 仍走窗口 1 + 1 Hz；GUI 内 3D 渲染帧率与 CPU 增量未复测。

**目标**：非律动（QMK 灯效、原厂动画）也能看到实际灯色。

| 层 | 文件 | 改动 |
|---|---|---|
| app | `commands.rs` + `state.rs` | `start_led_preview` / `stop_led_preview`；后台线程：`ready` 且非律动、非 `Servicing` 时 `read_all_led_colors_pipelined(8)`，绝对节拍 USB 33 ms / 2.4G 1000 ms；读失败周期翻倍退让到 500 ms |
| app | `commands.rs` | 传输方式来自 `device_status.transport`；2.4G 默认间隔 1 s，事件里带 `source=readback` |
| web | 灯色弹层 | 「实时预览」开关 + 当前源/频率徽章；2.4G 显示「约 1 Hz，可能顿挫」 |
| web | liveFrame | 两源共用；readback 帧之间用线性插值（rAF lerp）到 30 fps，避免一跳一跳 |
| test | Rust | 预览线程启停、律动时自动停、写事务时跳过；`cargo test` |
| test | smoke | 开关能开/关、停止后不再发 `read_led_colors`、律动开始时自动切换 `source=stream` |

**验收**

- USB：开关打开后，改灯效/亮度，3D 在 ≤2 帧（约 66 ms）内跟随；关闭后回记录色。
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
- 位置：键中心，尺寸 `w×1.2 / h×1.2`（光晕外扩）。**真机实测 z=-2 完全看不见**：键帽几何中心化后厚度跨 z≈±5，光片被键帽本体遮住；改为 z=6（键帽顶面上方一点）才可见，视觉上仍是"从键底漫上来"的背光。
- 颜色/强度：**不能直接用设备 sRGB 值**。真机暗效果下锚点只有 ~10–20/255，按 sRGB→linear 后接近全黑；改为 gamma 0.45 × 可调预览增益（默认 2.5×、范围 1–4×，「灯色」弹层可改，本地持久化），前灯条同样处理，全黑仍乘 0。这是**预览增益**，不改设备数据，也不声称亮度与真机一致。
- 颜色/强度（原始方案）：`instanceColor` 每帧写 `color * (0.25 + 0.75 * luminance)`；黑键直接透明（避免 109 片全屏 overdraw）。
- 全部在 `useFrame` 里写 buffer，**不要 setState**。
- **Esc 特例**：物理 LED 10 是孤儿灯，不在 130 颗逻辑灯里，`0x2D` 没有它的字段。固件补丁把物理 10 镜像到物理 11（= 逻辑灯 0，`~` 键），所以 **Esc 的灯显示的就是 0 号灯的颜色**，预览直接读 0 号灯即与真机同源。**2026-12-05 修正**：原先 3D 光晕「逐帧借当前最亮的键」，灯效一动最亮键就换人，Esc 跟着一颗一颗跳，用户报成「锁定后开实时预览，UI 里 Esc 一直闪绿、真机并没有闪」；改为固定走 `liveLedIndex()`（`logicalLed < 0` → 0 号灯），2D/3D 同一口径，且 lerp 按去重后的光源做，Esc 与 `~` 同源不会重复插值。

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
cargo clippy -p nut108-app --features tauri --all-targets   # commands.rs 只在 tauri feature 下编译
cargo test -p nut108-app --features tauri
cargo test --workspace

# 前端
cd web && pnpm typecheck && pnpm lint && pnpm test && pnpm build

# 冒烟（一次调用里起 vite + headless chrome，见 tools/ui/ui-smoke.mjs 头注释）
node tools/ui/ui-smoke.mjs 9224 .workbuddy/tmp
```

真机 GUI 验收（本仓库已用过，值得复用）：

```bash
# WebView2 远程调试 + 现成 tools/ui/cdp.mjs
set WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333
target\release\nut108-app.exe
# 页面里可直接打后端：
# window.__TAURI_INTERNALS__.invoke("get_snapshot")
# 截图：Page.captureScreenshot（不受窗口遮挡影响）
```

注意：`cargo build --release --features tauri` 不会嵌入 `web/dist`，双击仍连 devUrl(1420) 白屏；
出可运行产物必须带 `custom-protocol`：`cargo build --release -p nut108-app --features tauri,custom-protocol`，
或在 `crates/nut108-app` 下执行 `node ../../web/node_modules/@tauri-apps/cli/tauri.js build --no-bundle --ci`（CLI 自动带上该 feature）。

## 10. 明确不做

- 不用"重实现 QMK 灯效"来预览（RgbSimulator 路线）：16 种效果 + 亮度/速度语义，维护成本远超收益，且会与固件漂移。
- 不给装饰灯做读回（硬件没有通道）；3D 里只提供**手动预览色板**（青/红/绿/蓝/紫/白/关，本地偏好，不写设备）。
- P1 不动键帽贴图、不引入后处理依赖。
- 不做远程/跨机预览。

## 11. 决策记录（2026-12-02 拍板）

| # | 问题 | 决定 |
|---|---|---|
| 1 | 回读预览默认开还是关 | **默认关**，用户从「灯色」弹层手动开；2.4G 明示约 1 Hz。原因：默认回读会持续占 HID 链路，收益不如按需开启 |
| 2 | 键帽字透要不要一起做 | P1/P2 只做底部漫反射；字透放 P3 |
| 3 | Bloom 依赖是否接受 | 不加；P3 实测再定（+~150 KB，集显风险） |
| 4 | 2D 回退要不要同帧率 | 10 fps；DOM 不追 30 fps |
| 5 | 装饰灯示意动画 | 不做；硬件无读回通道。改为**固定颜色 + 手动切换预览色**（青/红/绿/蓝/紫/白/关），明确不写设备 |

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

## 附录 B：下一步（P1/P2 已落地）

1. **真机验收（USB 优先）**：律动播放音乐，肉眼比对 3D 键帽底部光晕/前灯条与键盘同一拍；暂停保留、停止回固件色；切歌、断连、最小化再回来无残影。`0x24` 包/s 与改动前一致、无额外 `0x2D`。
2. **回读真机**：开「灯色 → 实时预览」，改灯效/亮度后 ~150 ms 跟随；2.4G 下约 1 Hz 且写键位无卡顿；写事务期间预览让路。
3. **真机 GUI 手段**：`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` + `tools/ui/cdp.mjs`，截图用 `Page.captureScreenshot`；必须用 `tauri build --no-bundle` 内嵌最新 `web/dist`。
4. P3（字透 / 灯板 CanvasTexture / Bloom）在真机帧率确认后再决定，别先加依赖。
5. 门禁命令见 §9；当前结果：`cargo fmt/clippy/test --workspace` 全绿、`cargo check -p nut108-app --features tauri` 通过、前端 typecheck/oxlint/vitest 35/build 通过、UI 冒烟 **59/59**（mock）。
