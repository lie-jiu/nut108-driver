# 性能优化候选清单（保持逻辑与显示不变）

> 审计日期：2026-12-04
> 核对日期：2026-12-04（逐条对照源码复核，含 `BASIC_KEYCODES` 199 项 / `EXTENDED_KEYCODES` 432 项升序唯一性脚本校验）
> 范围：前端 `web/`、后端 `crates/`（两个只读子 agent 分别审计并交叉核对）、固件 `nut108-signalrgb`（第三轮补充，见第三节）
> 状态：**三批 P0/P1/P2 均于 2026-12-04 落地**（实施记录见 §6）。前端/后端条目已通过类型检查、测试与 trace 字节对拍；固件 F-P0-1 / F-P2-3 代码已改，**未编译、未刷机**（本机无 QMK 树，构建走 CI），刷机后验证仍待做。
>
> 本文只列「行为/显示完全等价」的性能改动。所有条目必须满足：
>
> - 不改协议字节序列、状态机、错误处理方式与对外 API；
> - 不改视觉参数、动画时序、颜色与文案；
> - 每项都给出等价性论证与验证方法，验证不过即回滚。

优先级说明：

- **P0**：收益极高、改动局部、风险最低，建议先做；
- **P1**：收益中高，需按验证路径逐项核对；
- **P2**：收益中低，可在 P0/P1 完成后按性价比挑选。

---

## 一、前端（`web/`）

### P0-1 律动状态 10Hz 重渲染整个 LightingBar

- **位置**：`web/src/components/LightingBar.tsx:122,207,697-748`
- **触发源**：后端 `crates/nut108-app/src/commands.rs:1387-1405` 每 100 ms emit 一次 21 段电平。
- **现状**：`const rhythm = useApp((state) => state.rhythm)` 让近千行组件连同 Mantine `Slider` / `Select` / `Popover` 以及 `dirtyRhythm = JSON.stringify(...)` 每秒重建 10 次。
- **改法**：
  1. `LightingBar` 只订阅 `rhythm.running` / `rhythm.paused` 两个原始值；
  2. 把 `Spectrum`、状态 Badge、fps/包数统计抽成独立的 `RhythmLivePanel`，由它自行订阅完整 `rhythm`；
  3. 事件 handler 内用 `useApp.getState().rhythm` 读当前值，不把整个对象列入依赖。
- **等价性**：显示值来自同一个 store、同一个 `rhythm` 快照；订阅粒度变细，handler 调用时读到的是同一最新状态；渲染结果不变。
- **收益**：极高（消除 10 Hz 整栏重渲染与两次序列化）。
- **验证**：React Profiler 对比律动开启前后 `LightingBar` commit 次数；截图逐帧比对频谱与统计文本；`pnpm typecheck` / `pnpm test`。

### P0-2 App 的 10fps liveKeyColors 重渲染 3D 整树

- **位置**：`web/src/App.tsx:159-170`、`web/src/store/liveFrame.ts:117-145`
- **现状**：`useLiveKeyColors()` 无条件在 `App` 订阅；3D 模式并不使用它，却每 100 ms 触发整树重渲染，`liveColorOf` 也每 100 ms 变成新函数。
- **改法**：
  1. 把 hook 移入 `LiveKeyColorsProvider`（children 元素由 App 创建，provider 自身 setState 时 children 引用不变）；
  2. 只在 2D 分支挂载 `LiveKeyboard2D` 消费 context，内部复刻「全黑回退 `colorOf`」逻辑；
  3. `App` 改为传 `live={livePreview.active}`，不再创建 `liveColorOf`。
- **等价性**：仍用同一 hook、同一 100 ms 采样与回退规则；3D 分支不受影响，2D 首帧与模式切换时序不变。
- **收益**：高（3D 模式彻底消除 10 Hz 整树 commit）。且收益比「少一次 commit」更大：`App` 每 100 ms 重渲染会造出新的 `toneMapper` 引用，连带 `Board` 的 `entries` 重算，而 `entries` 里对 109 个键各调一次 `gltf.scene.getObjectByName`（`via-keyboard.tsx:1229`，场景递归遍历）。本项把这份查找从 10 Hz 降到 0，与 P1-3 叠加生效。
- **验证**：3D + 律动/回读下用 Profiler 确认 `App` / `Keyboard3D` 不再每 100 ms commit；切到 2D 录屏逐帧对比键色。

### P1-3 Keyboard3D 每次 render 重建 toneMapper

- **位置**：`web/src/components/Keyboard3D.tsx:44-53,61`；`web/src/components/keyboard3d/via-keyboard.tsx:1225-1263`
- **现状**：`toneMapper` 是每次 render 新建的闭包，使 `Board.entries` 依赖变化，109 键的 tone/label/mark 全部重算。
- **改法**：`useMemo(..., [toneOf])`；`labelOf ?? fallback` 提为模块常量（`KeyboardStage.tsx:199` 同样处理）。
- **等价性**：闭包逻辑与入参不变，仅 `toneOf` 真变时重建。
- **收益**：中高。
- **验证**：Profiler 看 `Board.entries` 重算次数；改键/主题切换截图对比。

### P1-4 CameraRig 每帧 scene.getObjectByName

- **位置**：`web/src/components/keyboard3d/via-keyboard.tsx:1370-1372`
- **现状**：`useFrame` 里按 `nut-key-${selected}` 做一次场景递归查找。只在「已选中键且 `autoFocus` 开启」时执行，空闲全景状态没有这份开销——验证时要在这个状态下才测得出差异。
- **改法**：按 `selected` 缓存 mesh；解析到 `null` 时下一帧重试，Suspense/重挂载时随组件状态重置。
- **等价性**：选中期间同名 mesh 不变，取到的是同一对象；未解析到时行为与原版相同。
- **收益**：中（每帧少一次场景递归遍历）。
- **验证**：Performance 面板对比帧耗时；选中/旋转/换键后镜头轨迹一致。

### P1-5 徽章 400ms 刷新导致全树重渲染

- **位置**：`web/src/App.tsx:160,286-301`；`web/src/store/liveFrame.ts:94-111`
- **改法**：拆 `LivePreviewBadge` 自行订阅完整 info，`App` 只订阅 `active` 布尔；两处共用一个 400 ms 轮询器，避免 `source`/`fps` 与 `active` 失步。
- **等价性**：三者同源 `livePreviewInfo()`，文案不变。
- **收益**：中。
- **验证**：开关预览瞬间徽章与 `liveColorOf` 的生效时机与旧版一致；截图比对。

### P2-6 涂色时灯条纹理重复创建

- **位置**：`web/src/App.tsx:51-64,156`；`web/src/components/keyboard3d/via-keyboard.tsx:1057-1078`
- **现状**：`displayRgb` 每次点击都变，`anchorColorsOf` 返回新数组；即使 21 个颜色字符串完全相同，`Case` 也 dispose 并重建 4 张 `CanvasTexture`。
- **改法**：App 按内容缓存数组（相同内容返回上一引用），或 `Case` 用 `anchorColors.join("\0")` 作为 `barLayout` 的依赖键。
- **等价性**：纹理像素输入相同，输出完全一致。
- **收益**：中低（减少 GPU 纹理上传）。
- **验证**：连续涂非锚点键时统计纹理上传次数；灯条截图对比。

### P2-7 设备状态轮询无条件 set

- **位置**：`web/src/components/WorkspaceBar.tsx:36-47`；`web/src/store/app.ts:508-518`
- **现状**：每 2 s 一次轮询，10 个字段全相同也 `set` 新对象。
- **改法**：逐字段比较后再 `set`。
- **等价性**：值相同即不更新，显示不变。
- **收益**：低-中。
- **验证**：连接后 Profiler 无 0.5 Hz 多余 commit；电量/连接状态变化仍能刷新。

### P2-8 workspace 持久化每次 set 都序列化

- **位置**：`web/src/store/workspace.ts:244-267`
- **改法**：`subscribe` 的 `(state, prev)` 先比对 9 个持久化字段，未变直接 return。
- **等价性**：落盘 JSON 完全一致，只跳过无变化的序列化。
- **收益**：低。
- **验证**：主题/模式仍能落盘；连续点键时 `stringify` 次数降为 0。

### P2-9 3D 每帧纯计算微开销

- **位置**：`web/src/components/keyboard3d/via-keyboard.tsx:133-137,952-1001,974`
- **改法**：`contrastText` 复用模块级 `THREE.Color`；`KeyGlow` 用索引循环替代 `items.entries()`；同一 `frame.seq` 的 `brightest` 缓存（帧不可变）。
- **注意**：不做阈值提前退出，避免改变插值视觉。
- **等价性**：纯计算复用，输出逐位相同。
- **收益**：低。
- **验证**：颜色截图一致，`useFrame` 耗时略降。

### P2-10 KeyboardStage 重复 WebGL 探测

- **位置**：`web/src/components/KeyboardStage.tsx:92-104`
- **现状**：`useState` 初始化已探测一次，effect 又创建第二个 canvas/getContext（StrictMode 下更多）。
- **改法**：删除 effect，由 initializer 同时算出 `webgl` 与 `fallbackReason`。
- **等价性**：挂载时一次探测，最终状态与旧 effect 同步后相同。
- **收益**：低。
- **验证**：禁用 WebGL 仍回退 2D 并显示相同提示。

### 前端构建配置

`web/vite.config.ts` / `web/package.json` 未发现不影响产物的安全优化项。`manualChunks(three)` 已合理；字体子集删减会改变显示，排除。

---

## 二、后端（`crates/`）

### P0-1 trace 每帧逐字节格式化与反复开关文件

- **位置**：`crates/nut108-runtime/src/trace.rs:32-53`
- **适用条件**：开启 `NUT108_TRACE` 时。
- **现状**：每帧 32 次 `format!("{byte:02x}")` + `Vec` + `join` + 整行 `format!`；`write_meta` 与写行各 open/close 一次文件。
- **改法**：`OnceLock<Mutex<Option<File>>>` 常驻追加句柄，首次写入按原顺序先 meta 后该行；hex 用 `String::with_capacity(256)` + `write!` 直接生成，错误继续静默忽略。
- **等价性**：写入内容/顺序/格式逐字节相同，meta 仍只写一次。
- **收益**：高（trace 开启时）。
- **验证**：同一脚本抓 tx/rx，diff 新旧 JSONL 完全一致。

### P1-2 回读分页计划每次新建 Vec

- **位置**：`crates/nut108-runtime/src/session.rs:550-605,819-829`
- **现状**：每次 `read_all_led_colors*` 都调用 `color_read_plan()` 新建 15 项 `Vec`。
- **改法**：改为 `const COLOR_READ_PLAN: [(u8, u8); 15]`，循环用数组。
- **等价性**：分页数据固定，错误/校验路径不变。
- **收益**：中高（回读预览 30 fps）。
- **验证**：`pipelined_read_issues_fifteen_queries_in_order` 等既有测试。

### P1-3 推流帧每包分配并二次拷贝

- **位置**：`crates/nut108-runtime/src/session.rs:405-434`、`crates/nut108-core/src/protocol.rs:317-345`
- **现状**：每帧每包 `encode_stream_packet` 分配 Vec，`encode_levels` 也分配，再由 `encode_write` 二次拷贝。
- **改法**：在 `write_stream_frame` 内用 `[0u8; WRITE_SIZE]` 栈缓冲，把 `0x24, start, count, RGB…` 直接写到 `frame[1..]`，然后 `self.transport.write(&frame)`。**注意不要转手调 `write_no_response`**——它内部就是 `encode_write(payload)`，仍会拷一次，等于没去掉第二次拷贝；同时必须复刻它的失败处理 `self.alive = false`，否则断连语义会变。保留公共 `encode_*` 函数不变。
- **等价性**：本路径 `colors ≤ 130`、每块 ≤ 9，`start + count ≤ 130`、payload ≤ 30 ≤ `REPORT_SIZE`，原函数所有错误分支（`try_from` / `validate_stream_packet` / `is_empty` / `encode_write` 的长度与空负载检查）均不可达，生成字节完全相同。
- **收益**：中高（推流 30 fps）。
- **验证**：`compact_stream_frame_is_stream_levels_commit_in_order`、`full_stream_frame_uses_fifteen_packets` + trace 对拍。

### P1-4 keycode 大表线性查找

- **位置**：`crates/nut108-core/src/keycode.rs:189-255,400-405,251,313-331`
- **现状**：`basic_name` 线性扫 199 项；`kind` 的扩展键码线性扫 432 项。
- **前提**：已核对两张表按数值升序且唯一。
- **改法**：`binary_search_by_key(&usage/raw, |(v, _)| *v)`。按名字解析可另加生成表 / `OnceLock<HashMap>`，但须保持 `BASIC → ALIAS → EXTENDED` 优先级。
- **等价性**：命中项唯一，返回 name/raw 不变。
- **收益**：中（改键页批量渲染）。
- **验证**：现有 keycode 测试 + `0..=0xFFFF` 全量比对 `kind` / `name`。

### P1-5 键码目录每次构造

- **位置**：`crates/nut108-app/src/commands.rs:775-858,244-270,284-286`
- **现状**：每次构造约 700 项（`BASIC` 199 + `EXTENDED` 432 + 固定 2 项已 633，再加参数化层/宏/自定义条目，去重后约 700；`Vec::with_capacity(600)` 只是预分配提示），含 `replace` / `format!` / `Keycode::parse`（又走线性查表）。
- **改法**：`static OnceLock<Vec<KeycodeEntry>>` 缓存，调用方 `clone` 返回（`KeycodeEntry` 已 `Clone`）。
- **等价性**：内容、顺序、去重覆盖规则不变。
- **收益**：中（启动与键码目录）。
- **验证**：`keycode_catalog_has_no_duplicate_raw_values` + 前后 JSON 快照 diff。

### P1-6 律动镜像帧多次拷贝

- **位置**：`crates/nut108-app/src/commands.rs:1519,1529-1546`；`crates/nut108-audio/src/analysis.rs:114-119`
- **现状**：compact 镜像 `expand_stream(...).to_vec()`，full 镜像 `colors.clone()`；`full_colors` 每帧新 Vec；`emit_led_frame`（`:967-970`）再扁平化一次。
- **改法**：镜像直接传数组/切片引用给 `emit_led_frame`（免 `to_vec` / `clone`）；循环外复用一个 Vec，clear 后按 `KEY_BAND` 顺序 extend 实现 full 颜色填充。
- **等价性**：发往前端与 HID 的颜色序列逐字节相同。
- **收益**：中（律动 30 fps）。
- **验证**：既有镜像/帧序测试 + 事件 JSON 对比。

### P2-7 宏读回比对的多余 clone

- **位置**：`crates/nut108-runtime/src/actor.rs:326-328`；`crates/nut108-runtime/src/apply.rs:234-237`
- **现状**：`bytes.clone()` 再 `resize` 到容量后整体比较。
- **改法**：直接判断 `readback.len() == capacity && readback[..len] == bytes[..] && 余下全 0`。
- **等价性**：与构造 padded expected 后整体相等完全同义，错误文本不变。
- **收益**：中低（应用方案）。
- **验证**：`m4_apply` 与宏写回测试。

### P2-8 Keycode Display 先分配 String

- **位置**：`crates/nut108-core/src/keycode.rs:394-398,259-287,409-429`
- **现状**：`Display` 走 `self.name()` 先分配 String；`mods_name` 用 Vec+join；`parse` 无条件 `to_ascii_uppercase`。
- **改法**：抽 `fmt_name(&self, impl fmt::Write)` 供 `Display` 直接写格式化器，`name()` 仍返回同样的 String；`parse` 改为 `eq_ignore_ascii_case(text)` 比较，仅在错误分支大写化。
- **等价性**：输出字符串与错误文本不变。
- **收益**：中低。
- **验证**：keycode 全部 round-trip 测试。

### P2-9 keymap/宏分块 payload 栈数组

- **位置**：`crates/nut108-runtime/src/session.rs:638-651,786-802`
- **现状**：每分块 `vec![header; 4]` + `extend`，再经 `transact` 复制到 33 字节帧。
- **改法**：用 `[0u8; 32]` 栈数组拼 payload，传切片给 `transact`。
- **等价性**：payload 长度 ≤ 32、字节相同。
- **收益**：低。
- **验证**：`m2_keymap`、`m2_macros`。

### P2-10 重采样 chunk 复用

- **位置**：`crates/nut108-audio/src/engine.rs:101-123`
- **现状**：每个重采样迭代 `vec![0.0; capacity]`。
- **改法**：`StreamResampler` 增加可复用 `chunk` 字段，process 前 `resize(capacity, 0.0)`。
- **等价性**：只读取 `produced` 个新写入值，数值不变。
- **收益**：低（非 48 kHz 采集）。
- **验证**：`m6_engine` 与捕获探针输出对比。

### P2-11 release profile

- **位置**：根 `Cargo.toml`（当前**没有任何** `[profile]` 段，需新增）
- **改法**：新增 `[profile.release] lto = "thin"`、`codegen-units = 1`。
- **注意**：不设 `panic = "abort"`，避免改变展开行为。
- **等价性**：仅编译期配置，运行语义不变。
- **收益**：低。
- **验证**：跑全套测试 + 性能基准。

---

## 三、固件（`nut108-signalrgb`）

> 固件侧的前置事实（`docs/protocol.md:73`、`docs/audio.md:140-141` 实测）：
>
> - 物理灯链 **230 颗 WS2812**，SPI 输出，一整轮线上时间约 **6.9 ms**；
> - QMK 每 **16 ms**（`RGB_MATRIX_LED_FLUSH_LIMIT`）快照一次帧缓冲，**62.5 次/秒**；
> - `ws2812_dirty` 脏门控保证「内容不变时不发 SPI」，内容变化时 flush 边界阻塞主循环 **~7 ms**（原厂固件同样存在，已定案**不碰**）。
>
> 因此固件侧能动的只有「每帧喂给 framebuffer 的那部分 CPU」，以及「是否真的需要喂」。SPI 与 flush 周期不在可优化范围。

### F-P0-1 接管期每帧无条件全量重绘

- **位置**：`firmware/src/signalrgb/signalrgb.c:131-167`（`signalrgb_expand_compact`）、`firmware/patch_nut108.py:65-83`（`nut108_mirror_leds`）、注入点 `patch_nut108.py:101-114`（`rgb_matrix_indicators_advanced_kb` 的 guard）
- **现状**：guard 每帧调用 `signalrgb_expand_compact()`（compact 下 130 次 `rgb_matrix_set_color`）再 `nut108_mirror_leds()`（99 次），合计 **229 次/帧 × 62.5 帧/s ≈ 14.3k 次/s**，与「主机有没有发新帧」完全无关。主机 30 fps 推流时一半是纯重复；暂停、静音黑帧、甚至主机进程退出后仍在空转。
- **改法**：加一个 `signalrgb_repaint_needed()` 静态脏位，guard 里变成「需要才重绘」。置位来源必须穷举：
  1. `0x24`（`led_streaming`，compact 写 shadow / full 直写）
  2. `0x2A`（`signalrgb_frame_commit`）
  3. `0x2B`（`signalrgb_set_levels`）
  4. `0x29`（`signalrgb_set_compact`）
  5. `0x25`（`signalrgb_mode_enable`）与 `0x26`（`signalrgb_mode_disable` 里的 `rgb_matrix_reload_from_eeprom`）
  6. `signalrgb_sync_mode()` 由 false → true 的重新接管
- **等价性**：framebuffer 是唯一显示来源，且接管期间没有任何东西会覆盖它——`SIGNALRGB` effect 体为空（`patch_nut108.py:130-148` 注入的 `SIGNALRGB()` 只做 `RGB_MATRIX_USE_LIMITS` + `rgb_matrix_check_finished_leds`，不重绘），厂商 indicators 层被 guard 的 `return true` 短路，`rgb_matrix_config.mode` 锁在 `RGB_MATRIX_CUSTOM_SIGNALRGB`。跳过重写 = 缓冲区内容不变 = 显示不变。
- **收益**：高。主机停推时从 14.3k 次/s 降到 0；30 fps 推流时降到 **30 次/秒**（每来一帧重绘一次，而不是每 16 ms 一次）。若该 QMK 版本的 `ws2812_set_color` 不含值比较，本项还顺带消掉每帧 ~7 ms 的 SPI 阻塞（`protocol.md` 记「内容不变则 0」，**需在 QMK 树确认** `quantum/rgb_matrix/rgb_matrix_drivers.c` 的实现）。
- **风险**：任何「别处清 buffer」的路径漏掉失效都会让画面卡住。验证必须覆盖：推 10 帧后停 5 s（画面保持）→ `Fn` 切走灯效再切回（恢复接管）→ 拔插 USB / 从休眠唤醒 → 切 2.4G。
- **验证**：`GPIO` 打点统计 `rgb_matrix_flush` 次数；录屏逐帧比对 idle 与 30 fps 两种状态下的灯态；`SIGNALRGB_RISING_ENABLE=0/1` 各跑一遍。

### F-P1-2 旧主机路径的 21 段电平每帧重算

- **位置**：`firmware/src/signalrgb/signalrgb.c:132-148`、`116-127`（`anchor_value`）
- **现状**：未收到过 `0x2B` 的旧主机（含 SignalRGB 本体）走 fallback：每帧算一次峰值 + 21 次归一化，`anchor_value` 因此被调用 **42 次**、含 **21 次整数除法**。
- **改法**：把 `level[21]` 提为静态缓存，仅在 `anchor_rgb` 变化（`0x24` / `0x2A`）时重算；`levels_valid` 为真时本来就直接 `memcpy`，不受影响。
- **等价性**：`level` 是 `anchor_rgb` 的纯函数（峰值归一化，无时间/随机量），输入不变则输出逐字节相同。
- **收益**：中低，且**与 F-P0-1 互斥**：做了 F-P0-1 之后，`expand_compact` 只在数据变化时才跑，fallback 重算的时机本来就对了，本项只剩「主机重发同色帧」这一小部分收益。若暂时不动 F-P0-1，它就是独立收益（62.5 次/s × 42 次 `anchor_value`）。本驱动一直发 `0x2B`，实际只影响兼容路径（SignalRGB 本体、旧工具）。
- **验证**：不发 `0x2B`、只发 `0x24` 的脚本，逐帧对比 21 列点亮高度。

### F-P2-3 `signalrgb_sync_mode()` 每帧两次

- **位置**：`firmware/src/signalrgb/signalrgb.c:171-180`；调用点 `patch_nut108.py:104`（每帧）与 `:121`（housekeeping）
- **现状**：两处各读一次 `rgb_matrix_config.mode` 并分支。单次开销极小，但它是接管期唯一还活着的厂商钩子。
- **改法**：合并为一个静态 `signalrgb_active` 位，由 `0x25` / `0x26` 与 mode 变化共同维护。
- **等价性**：判断条件仍是「mode 是否等于 `RGB_MATRIX_CUSTOM_SIGNALRGB`」，只是把重复读缓存。
- **注意**：两处语义不能简单合并删除——`indicators` 那处决定「这一帧要不要接管绘制」，`housekeeping` 那处决定「要不要短路厂商的电池/heartbeat 逻辑」，用户按 `Fn` 切走时必须立刻同时失效。
- **收益**：低。

---

## 四、明确排除与暂缓项

| 位置 | 排除原因 |
|---|---|
| `crates/nut108-runtime/src/hid.rs:73-89` | `read().to_vec()` 与 `transact` 的 Vec 返回受公共 `HidTransport` trait 限制（`transport.rs:58` 签名即 `Result<Vec<u8>>`） |
| `commands.rs:84-91`（`with_client`）、`actor.rs:950`（`call`） | 持锁调用阻塞命令是防断开竞态的语义保证 |
| `profile_store.rs:434` | `count()` → `list()` 全解析带有隔离损坏文件的副作用，改为数文件名会改变行为 |
| 固件：直接写 `rgb_matrix_ws2812_array` 代替 `rgb_matrix_set_color`（`signalrgb.c:152-166,269`、`patch:73-81`） | **会冻结画面**：`ws2812_dirty` 是在 `ws2812_set_color` 里置位的，绕过它就永远不置脏，`rgb_matrix_flush` 不再触发，缓冲区改了也推不到灯珠。省下的函数调用远小于这个风险 |
| 固件：全量模式（15 包）做原子提交 | `signalrgb_frame_commit` 里 `if (!signalrgb_compact) return;`（`signalrgb.c:427-430`），要支持就得扩协议语义；且 audio 默认走 compact，收益只落在全量预览 |
| 固件：`0x2C` 的 `wait_ms(50/100)` 阻塞（`signalrgb.c:311-327`） | 与用户按住 `Fn+[` / `Fn+]` 等价，且只在主机显式点击时发生，不进入周期路径 |
| 字体子集删减（`web/`） | 会改变显示，违反约束 |

### 固件侧「非等价但已定案」的候选（不属本清单，需产品决策）

| 项 | 说明 |
|---|---|
| 锚点错峰刷出 | `handoff.md:45,57`：电流声已定案为灯珠 di/dt 型，把 21 个锚点的提交时刻错开几 ms 可削峰。会改变显示时序，非等价 |
| housekeeping 进一步收窄 | `handoff.md:58`：接管期电池/heartbeat 已停，`RL1_*` 可能把 D2 卡高。属行为修正，非性能等价 |
| `ws2812` SPI 阻塞 / flush 周期 | `protocol.md:73`、`audio.md:141`：WB32 LLD 行为，原厂固件同样存在，**已定案不碰** |

---

## 五、建议实施顺序

1. **第一批（P0，4 项）**：前端 P0-1、P0-2；后端 P0-1；固件 F-P0-1。风险最低、收益最大。
2. **第二批（P1，约 6~7 项）**：前端 P1-3~5；后端 P1-2~6；固件 F-P1-2（若 F-P0-1 已落地则可跳过，两者互斥）。逐项跑验证，不批量合并。
3. **第三批（P2，按性价比挑选）**：界面微开销、编译期配置与固件 F-P2-3。

每批完成后执行：前端 `pnpm typecheck && pnpm test` + Profiler/截图；后端 `cargo test --workspace` + trace JSONL 对拍；固件 `make leku/nut108:default` + 刷机后按各条目验证清单过一遍（`probe` 版本号不变、5 层键位 diff 为 0）。任一验证不过即单项回滚，不影响其他条目。

> 固件条目的验证门槛比前后端高一档：改的是设备端行为，回滚成本是「重新刷机」。建议 F-P0-1 单独出一版 rc，先只在 `SIGNALRGB_RISING_ENABLE=1` 的 compact 路径验证通过，再考虑合并其他条目。

---

## 六、第一批实施记录（2026-12-04）

| 条目 | 改动 | 已验证 | 待验证 |
|---|---|---|---|
| 前端 P0-1 | `LightingBar.tsx`：整栏只订阅 `rhythm.running`；新增 `RhythmLivePanel`（Badge / `Spectrum` / 统计 / 启停按钮）自行订阅完整 `rhythm`，只在律动模式挂载；事件回调用 `useApp.getState().rhythm` | `tsc -b --noEmit`、`vitest run`（33 passed）、`oxlint` 0 告警 | React Profiler 对比律动开启前后 `LightingBar` commit 次数；频谱/统计截图逐帧比对 |
| 前端 P0-2 | `Keyboard2D.tsx` 拆出 `LiveKeyboard2D`（内部 `useLiveKeyColors()` + 全黑回退），`Keyboard2D` 仅在 `live` 时挂载它；`KeyboardStage` 的 `liveColorOf` 换成 `live` 布尔；`App.tsx` 不再调用 `useLiveKeyColors`、不再创建 `liveColorOf` | 同上 | 3D + 回读下 Profiler 确认 `App` 不再每 100 ms commit；2D 键色录屏对比 |
| 后端 P0-1 | `trace.rs`：`OnceLock<Mutex<Sink>>` 常驻追加句柄（打开失败仍每帧重试），meta 只在首次写一次；hex 用 `String::with_capacity(len*3)` + `write!` 生成 | `cargo test --workspace` 全绿；独立对拍程序比对新旧实现的 meta + 3 帧（tx/rx/空帧）输出，**632 字节完全一致** | 真机抓 tx/rx，diff 新旧 JSONL |
| 固件 F-P0-1 | `signalrgb.c` 新增 `signalrgb_repaint_pending` 与 `signalrgb_repaint_needed()`；`0x24`（compact 非原子 / full 直写）、`0x2A`、`0x2B`（非原子）、`0x29`、`0x25`、`0x26` 置位；`patch_nut108.py` 的 guard 改成 `if (signalrgb_repaint_needed()) { … }` 后再 `return true` | 仅代码评审（本机无 QMK 树） | CI 构建 + 刷机：推 10 帧停 5 s 画面保持 → `Fn` 切走再切回恢复 → 拔插 USB / 休眠唤醒 → 切 2.4G；`GPIO` 打点统计 flush 次数；`SIGNALRGB_RISING_ENABLE=0/1` 各跑一遍 |

固件注意点：`0x24` 在 compact + 原子模式下**不**置脏（只写 shadow，画面要等 `0x2A`），否则 30 fps 推流会退化成每 16 ms 重铺一次；`0x2B` 同理只在非原子分支置脏。其余入口都置脏，宁可多铺一次也不能漏。

### 第二批 P1 实施记录（2026-12-04）

| 条目 | 改动 | 已验证 | 待验证 |
|---|---|---|---|
| 前端 P1-3 | `Keyboard3D.tsx`：`toneMapper` 改 `useMemo(..., [toneOf])`；`labelOf` 的兜底提为模块常量 `FALLBACK_LABEL`，`KeyboardStage.tsx` 不再每次 render 造内联闭包 | `tsc`、`vitest` 33 passed、`oxlint` 0 告警 | Profiler 看 `Board.entries` 重算次数；改键/主题切换截图 |
| 前端 P1-4 | `via-keyboard.tsx`：CameraRig 新增 `focusCache`（按 `selected` 缓存 mesh），解析不到或 `parent === null`（键帽重挂载）时下一帧重查 | 同上 | 选中/旋转/换键的镜头轨迹一致；Performance 面板帧耗时 |
| 前端 P1-5 | `liveFrame.ts`：改成模块级共享 400 ms 轮询器 + `useSyncExternalStore`，拆出 `useLivePreviewActive()`（App 只订阅布尔）与 `useLivePreviewInfo()`（`LivePreviewBadge` 自行订阅）；`App.tsx` 内联徽章改为组件 | 同上 | 开关预览瞬间徽章与 `live` 生效时机一致；截图比对 |
| 后端 P1-2 | `session.rs`：`color_read_plan()` 改 `const COLOR_READ_PLAN: [(u8,u8);15]`，加编译期断言（分页 ≤9、总和 = 130） | `cargo test --workspace` 全绿（含回读流水线测试） | — |
| 后端 P1-3 | `session.rs`：`write_stream_frame` 直接写 `[0u8; WRITE_SIZE]` 栈帧（`0x24`×N / `0x2B` / `0x2A`），新增 `write_frame` 复刻 `alive = false` 语义，删除 `write_no_response` | 新增 `stream_frames_match_public_encoders`：15 个颜色包 + 电平 + 提交逐帧与 `encode_write(encode_stream_packet(..))` 对拍 | trace JSONL 对拍 |
| 后端 P1-4 | `keycode.rs`：`basic_name` 与 `kind` 的扩展表改 `binary_search_by_key` | 新增 `keycode_tables_are_sorted_and_unique`、`binary_lookup_matches_linear_scan_for_every_value`（`0..=0xFFFF` 全量与线性扫描一致） | — |
| 后端 P1-5 | `commands.rs`：`catalog_entries()` 改 `OnceLock<Vec<KeycodeEntry>>` 缓存 + `clone` 返回，构造逻辑移到 `build_catalog()` | 全量测试（含 `keycode_catalog_has_no_duplicate_raw_values`） | 前后 JSON 快照 diff |
| 后端 P1-6 | `commands.rs`：compact 镜像直接借用 `expand_stream` 返回的栈数组（去 `to_vec`）；full 镜像用循环外复用的 `mirror_buf`（去 `colors.clone()`），填充顺序与 `full_colors` 一致 | 全量测试 | 事件 JSON 对比（帧颜色序列一致） |

P1 未做项：前端 P1-4 的「空闲全景状态无此开销」与 P1-5 的截图类验证需要浏览器实测；后端 P1-3 的 trace 对拍需要真机。

### 第三批 P2 实施记录（2026-12-04）

| 条目 | 改动 | 已验证 | 待验证 |
|---|---|---|---|
| 前端 P2-6 | `App.tsx`：`anchorColors` 改为按内容 key（21 色 `join("\u0000")` + `split`）记忆，涂非锚点键不再让 `Case` dispose/重建 4 张 `CanvasTexture` | `tsc`、`vitest` 33 passed、`oxlint` 0 告警 | 连续涂色时统计纹理上传次数；灯条截图对比 |
| 前端 P2-7 | `app.ts`：新增 `sameDeviceStatus()` 逐字段比对，2 s 轮询结果不变就不 `set` | 同上 | 连接后 Profiler 无 0.5 Hz 多余 commit；电量/连接变化仍能刷新 |
| 前端 P2-8 | `workspace.ts`：持久化订阅先比 9 个字段，全等直接 return，不再每次 `stringify` | 同上 | 主题/模式仍能落盘；连点键时 `stringify` 次数为 0 |
| 前端 P2-9 | `via-keyboard.tsx`：`contrastText` 复用模块级 `THREE.Color`；`KeyGlow` 改索引循环；`brightest` 按 `frame.seq` 缓存 | 同上 | 颜色截图一致；`useFrame` 耗时略降 |
| 前端 P2-10 | `KeyboardStage.tsx`：WebGL 只探测一次，initializer 同时给出 `webgl` 与 `fallbackReason`，删除重复探测的 effect | 同上 | 禁用 WebGL 仍回退 2D 并显示同样提示 |
| 后端 P2-7 | `macros::readback_matches()` 取代 `clone + resize + eq`，actor 与 apply 两处调用 | 新增 `readback_matches_padded_compare`：容量 0/1/4/28/1380 × 各长度与 `pad_to_capacity` 结果全组合对拍 | `m4_apply` 与宏写回测试（已随全量跑） |
| 后端 P2-8 | `Keycode`：新增 `fmt_name()` 供 `Display` 直写，`name()` 走 `Display`；嵌套键不再先 `name()`；`mods_name` 直拼字符串；`parse` 去掉无条件 `to_ascii_uppercase`（只有带参数形式大写 head） | 全量 keycode 测试（含 round-trip、别名、错误分支） | — |
| 后端 P2-9 | `session.rs`：`write_keymap_chunk` / `write_macro_chunk` 用 `[0u8; 4 + MAX_CHUNK_BYTES]` 栈数组拼 payload | `m2_keymap`、`m2_macros` | — |
| 后端 P2-10 | `engine.rs`：`StreamResampler` 增加复用 `chunk`，每次迭代 `clear + resize` 代替 `vec![0.0; capacity]` | `m6_engine` 与全量测试 | 非 48 kHz 采集时与旧输出逐样本对比 |
| 后端 P2-11 | 根 `Cargo.toml` 新增 `[profile.release] lto = "thin"`、`codegen-units = 1`；未设 `panic = "abort"` | `cargo build --release -p nut108-runtime` 通过 | 正式出包后跑一遍性能基准 |
| 固件 F-P2-3 | `signalrgb_active` 静态位：indicators 的 `sync_mode()` 是唯一读 `rgb_matrix_config.mode` 的地方（每帧刷新），housekeeping 改读 `signalrgb_is_active()`；`0x25`/`0x26` 直接写位 | 桩头文件 `-fsyntax-only -Wall -Wextra` 三种宏组合通过 | 刷机后确认 `Fn` 切走灯效仍在 ≤1 帧内交还（电池/心跳恢复） |

固件 F-P2-3 的取舍：housekeeping 跑得比 flush 频繁得多，缓存只由每帧的 indicators 钩子刷新，因此用户切走灯效后最多滞后一帧（16 ms）失效；这期间只可能少跑一次电池/心跳查询，肉眼无感。若要求零滞后，就得两处各读一次 mode，等于回到改动前。

### 验证口径修正（2026-12-04 22:00）

`crates/nut108-app/src/commands.rs` 整个模块被 `#[cfg(feature = "tauri")]` 门控，默认的 `cargo test --workspace` / `cargo clippy --workspace` **完全不编译它**。因此第一批 P1-5、第二批 P1-5/P1-6 以及本批 app 侧改动，此前只被「无 feature」的构建检查过（等于没检查）。

复验命令（全部通过）：

```bash
cargo test -p nut108-app --features tauri            # 12 passed（含 keycode_catalog_has_no_duplicate_raw_values）
cargo clippy -p nut108-app --features tauri --all-targets   # 0 告警
# 出可双击运行的产物必须同时开 custom-protocol，否则 release 的 exe 仍连 localhost:1420（白屏）
cargo build --release -p nut108-app --features tauri,custom-protocol
```

复验中修掉一个真实类型错误：`Vec::with_capacity(nut108_core::protocol::LOGICAL_LED_COUNT)` —— 该常量是 `u16`，需要 `usize::from(..)`。**后续改 `commands.rs` 必须带 `--features tauri` 验证。**

另记一条打包陷阱：只开 `tauri` feature 打出来的 release exe 体积 13.0 MB、`web/dist` 根本没嵌进去，双击是白屏；加上 `custom-protocol` 后体积 26.8 MB 才是可运行产物。`Cargo.toml` 的 feature 注释里早有这条说明，验证命令漏了它。
