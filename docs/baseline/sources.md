# 基线来源与版本固定

> 采集日期：2026-11-29（UTC+8）。本目录只保存**可验证事实**（命令号、字节布局、控件清单、文案、哈希），
> 不收录官方打包产物。原始输入一律留在仓库外，用哈希锚定。

## 1. 固定版本

| 对象 | 地址 | 固定版本 | 说明 |
|---|---|---|---|
| 官方软件页 | <https://weikav.com/waikv-software/> | 2026-11-29 访问 | 只用来定位 Web Driver 入口 |
| 官方 Web Driver | <https://weikavnut108.hsgaming.cn/> | 2026-11-29 抓取 | Next.js App Router + Chakra UI，WebHID |
| 固件 | `lie-jiu/nut108-signalrgb` | `2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb` | 协议与灯映射的唯一真相来源 |
| VIA 定义 | `lie-jiu/nut108-via` | `6925aee532255d28fcf1c9c1658f61cbac184f71` | `nut108-via-v3.json`，109 键 + 21 锚点 |
| VIA App（3D 移植参考） | `the-via/app` | `75a7275fd4e13b20f6d646583c5b6cbac8a9e92d` | 只作渲染层参考，GPL-3.0 |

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

固件与 VIA 定义（同一 commit）：

| 文件 | SHA-256 |
|---|---|
| `firmware/src/signalrgb/signalrgb.c` | `9fdd0aa8479a6e96e279883d1065edc806da1d191a3b452512546355ec96a22d` |
| `firmware/src/signalrgb/signalrgb.h` | `b54f40574c5ecf8e09fa31350cb2e7c224e480211d8a666257106fec3405127b` |
| `tools/nut108_keyboard.json`（`rgb_matrix.layout`，230 项） | `47c26f9c495993331ef7d66294db0dce9524a7512edb0240eed1affd8e3b00f3` |
| `docs/protocol.md` | `4a8b35c91e471f3fdbf6a93187f083659f4c5370f64dae7e3bd7d7d8eb91483c` |
| `nut108-via-v3.json`（@ `6925aee`） | `38f5227ba72698fc084e660b9dfe731c8605ab0c82753dba4fa2ed20ca22aa3f` |

## 3. 仓库内保留什么

- `docs/baseline/official-web-driver.md`：四个模块的能力清单、命令矩阵、JSON 结构、文案。
- `docs/baseline/trace-format.md`：原始 HID 帧的记录格式（M1b 抓包沿用同一格式）。
- `docs/baseline/layout-derivation.md`：147/130/109/21 索引的推导过程与不变量。
- `fixtures/traces/`、`fixtures/layout/`、`fixtures/via/`：由上述固定版本派生的可离线重放数据。

**不入库**：官方 JS/CSS/图片/字体、WebHID 抓包原文（只在 M1b 采集后按格式摘录），以及任何 `_next/` 产物。

## 4. 复核方法

```bash
# 环境：任意带 curl 的 shell；官方站点无需登录
curl -sS https://weikavnut108.hsgaming.cn/ | sha256sum
# 应与 §2 第一行一致；不一致说明官方前端已更新，需要重新记录基线并更新本文件
```
