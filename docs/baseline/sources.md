# 基线来源与版本固定

> 采集日期：2026-11-29（UTC+8）。本目录只保存**可验证事实**（命令号、字节布局、控件清单、文案、哈希），
> 不收录官方打包产物。原始输入一律留在仓库外，用哈希锚定。

## 1. 固定版本

| 对象 | 地址 | 固定版本 | 说明 |
|---|---|---|---|
| 官方软件页 | <https://weikav.com/waikv-software/> | 2026-11-29 访问 | 只用来定位 Web Driver 入口 |
| 官方 Web Driver | <https://weikavnut108.hsgaming.cn/> | 2026-11-29 抓取 | Next.js App Router + Chakra UI，WebHID |
| 固件 | `lie-jiu/nut108-signalrgb` | `710da0d5efb251740d2389f0e546ade2d1a5be0d` | 协议与灯映射的唯一真相来源；固件 69.0.2-rc1（`0x2A` 帧提交 + `0x2B` 频段电平 + 从下往上亮）。旧基线 `2d28bf8` 仅作历史追溯 |
| VIA 定义 | `lie-jiu/nut108-via` | `6925aee532255d28fcf1c9c1658f61cbac184f71` | `nut108-via-v3.json`，109 键 + 21 锚点 |
| VIA App（3D 移植参考） | `the-via/app` | `75a7275fd4e13b20f6d646583c5b6cbac8a9e92d` | 只作渲染层参考，GPL-3.0 |
| WB32 DFU 协议（M8） | `WestberryTech/wb32-dfu-updater` | `656f6a56354de86a8213b0d2dc8349b0aeb4b67e`（2025-08-05） | Apache-2.0；`src_common/dfufwdevice.c`、`dfufw.c`、`config.h`、`main.c` 是 `nut108-dfu` 命令层与页码布局的唯一来源 |

固件仓库 `docs/protocol.md` 与本目录的事实冲突时，以固件源码（`firmware/src/signalrgb/`）为准。

## 2. 哈希锚点

官方 Web Driver（2026-11-29）：

| 文件 | SHA-256 |
|---|---|
| `index.html`（`/`） | `f25ff7f47cabc58d28ffd9c2d9a5fd66db0778f05d06b59820a3b04937fd98a1` |
| `_next/static/chunks/webpack-8cb8e658c7d82e9d.js` | `e4fbd1932b5fca0d521ebea7632ec9d0dd90552bd9a883b37fa7a73dbbef2694` |
| `_next/static/chunks/app/page-00822a949781304b.js` | `cbf33a400a49d5a65b82c6f837b417ffa68e377a73539aa599c5031ba6737c57` |
| `_next/static/chunks/884-31ecc4aeddc7cdbb.js` | `ad2ed23826a3e57931411491af8acb4832809b2c34a74a7d75aa5077de9c7d5e` |
| `_next/static/chunks/538-8bcc3f205c8947e2.js` | `c6023656aaeb3d52e9835d2b3d1cad03e8019745411b42ead3be567bc240cc78` |
| `_next/static/chunks/224-76ce02aaeddd84ab.js` | `0d304279fa829a16df9fa4ba2b88c89aec5074b02cf1ef89e599705c36e598b9` |
| `_next/static/chunks/e37a0b60-a16799973091145a.js` | `55f9b507fda66b0b3da50a80b2a5d7d924b41fd1b8c7e4af8d0bbbccfd66e71f` |
| `_next/static/css/379880aa5aeeb203.css` | `7a3ecb340fd0a5c2c95e388333c52c61021cfc0b8f1359d58de003a957f3b724` |
| 布局数据 chunk（webpack id 386：`static/chunks/386.99feaf8a65c56fe0.js`） | `536f5a67874f93a6f90a0280f9835b37e7b07b9cc63830705614ffeed368a5a1` |

`app/page-00822a949781304b.js` 里是全部协议实现（WebHID 适配 + VIA 命令封装 + 四个页面）；
`386.*.js` 是 `0x342D:0xE554` 的 VIA 布局 JSON（`le ku NUT108 3M`，matrix 7×21）。
App Router 不暴露显式 buildId，上面这组 chunk 名 + 哈希即为构建指纹。

固件（@ `710da0d5`，2026-12-01）：

| 文件 | SHA-256 |
|---|---|
| `firmware/src/signalrgb/signalrgb.c` | `ccef7e23bf97701bc94779d891674f92ba5705eaffce63ae171c4a77be34a761` |
| `firmware/src/signalrgb/signalrgb.h` | `62a9735ada5475d115d0fec04a8bd075266f511af7d81fb197311b43297a776f` |
| `docs/protocol.md` | `edf44853a3c66377c20b6852611d882b9d128046746d878e185bc7f4d3612538` |
| `docs/audio.md` | `f02260742049cc0c0b02ad8a181ef8fcd5846ad0281b0da1e6f8c9467cb048fe` |
| `docs/handoff.md` | `1f3bb0823ba2be47b77357eb2d106fd0bdbf5313b91ff7a70cee81a994ddf8dd` |
| `tools/nut108_stream.py` | `2a3a75c8d259e885e8ce287b19a6736ca211526682b6d7a9ec3f9f6feea77ebf` |

VIA 定义（@ `6925aee`，未变）：

| 文件 | SHA-256 |
|---|---|
| `tools/nut108_keyboard.json`（`rgb_matrix.layout`，230 项） | `47c26f9c495993331ef7d66294db0dce9524a7512edb0240eed1affd8e3b00f3` |
| `nut108-via-v3.json` | `38f5227ba72698fc084e660b9dfe731c8605ab0c82753dba4fa2ed20ca22aa3f` |

旧固件基线（@ `2d28bf8`，2026-11-27）：`signalrgb.c` = `9fdd0aa8479a6e96e279883d1065edc806da1d191a3b452512546355ec96a22d`、`signalrgb.h` = `b54f40574c5ecf8e09fa31350cb2e7c224e480211d8a666257106fec3405127b`、`docs/protocol.md` = `4a8b35c91e471f3fdbf6a93187f083659f4c5370f64dae7e3bd7d7d8eb91483c`。

## 2.1 M6 音频依赖与参考实现

| 对象 | 地址 | 版本 | 用法 |
|---|---|---|---|
| `wasapi` crate | [HEnquist/wasapi-rs](https://github.com/HEnquist/wasapi-rs) | 0.28.0（MIT） | 直接依赖；回环/设备枚举参考 `examples/loopback.rs`、`examples/record.rs`，本项目重写为 `Capture` 实现 |
| `rubato` | crates.io `rubato` | 5.1.0（MIT） | 直接依赖；`Async::new_poly` + `FixedAsync::Output`，输出块 = 分析 hop |
| `realfft` | crates.io `realfft` | 3.5.1（MIT OR Apache-2.0） | 直接依赖；2048 点 Hann 窗实数 FFT |
| 算法基准 | 固件 `tools/nut108_stream.py::eff_audio()` @ `710da0d5` | — | 第六版参数与顺序；Rust 实现见 `crates/nut108-audio/src/analysis.rs` |
| fixture 参考 | `tools/gen/gen_audio_fixture.py` | 2026-12-01 | numpy 独立实现，输出 `fixtures/audio/engine-vectors.{json,f32le}`；不由 Rust 生成 |

GitHub 搜索结论：没有可直接复用的「NUT108 21 段 + 0x2A/0x2B」现成仓库；可复用的是底层
WASAPI 绑定、重采样与 FFT 库。`cpal` / Cap / screenpipe 的 loopback 代码仅作错误处理与
设备生命周期的参考，未复制。

## 3. 仓库内保留什么

- `docs/baseline/official-web-driver.md`：四个模块的能力清单、命令矩阵、JSON 结构、文案。
- `docs/baseline/trace-format.md`：原始 HID 帧的记录格式（M1b 抓包沿用同一格式）。
- `docs/baseline/layout-derivation.md`：147/130/109/21 索引的推导过程与不变量。
- `fixtures/traces/`、`fixtures/layout/`、`fixtures/via/`、`fixtures/audio/`：由上述固定版本派生的可离线重放数据。

**不入库**：官方 JS/CSS/图片/字体、WebHID 抓包原文（只在 M1b 采集后按格式摘录），以及任何 `_next/` 产物。

## 4. 复核方法

```bash
# 环境：任意带 curl 的 shell；官方站点无需登录
curl -sS https://weikavnut108.hsgaming.cn/ | sha256sum
# 应与 §2 第一行一致；不一致说明官方前端已更新，需要重新记录基线并更新本文件
```
