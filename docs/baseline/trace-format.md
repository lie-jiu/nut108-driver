# 原始 HID 帧记录格式

M0 用固件与官方前端推导的帧填满格式；M1b 用同一格式补齐真机抓包。两者混在同一目录，
每条记录用 `source` 区分，**派生的期望值不能冒充抓包**。

## 1. 文件与命名

```text
fixtures/traces/
  signalrgb-probe.jsonl      # 固件侧推导：0x21–0x29 握手与推流
  via-baseline.jsonl         # VIA 命令骨架；期望值待 M1b 实测填充
  webhid-m1b.jsonl           # M1b：官方 WebHID 真机抓包（已采，17 tx + 17 rx）
  hidapi-m1b.jsonl           # M1b：本项目 hidapi 抓包（NUT108_TRACE 产出），用于对拍
```

一行一个 JSON 对象，UTF-8，LF 结尾。文件第一行是 `meta`，其余是 `frame`。

## 2. meta 行

```json
{
  "type": "meta",
  "schema_version": 1,
  "created_at": "2026-11-29T07:20:00Z",
  "source": "firmware-derived",
  "device": {
    "vendor_id": 13357,
    "product_id": 58708,
    "usage_page": 65376,
    "usage": 97,
    "interface": 1,
    "report_size": 32,
    "no_report_id": true
  },
  "firmware": {
    "kind": "signalrgb",
    "commit": "2d28bf83743bb3ecb5e7dadb08036d64ff59b6eb",
    "srgb_protocol": "1.0.6",
    "firmware_type": 2
  },
  "derivation": "firmware/src/signalrgb/signalrgb.c + docs/protocol.md",
  "notes": "派生帧，未经真机验证；期望响应取自固件源码分支"
}
```

`source` 取值：`firmware-derived` / `official-webhid-capture` / `hidapi-capture`。
抓包文件额外带 `captured_by`、`host`（OS 版本）、`driver_commit`。

## 3. frame 行

```json
{
  "type": "frame",
  "seq": 1,
  "dir": "tx",
  "cmd": 33,
  "hex": "00 21 00 00 ... 00",
  "expect_hex": "21 00 00 00 ... 00",
  "expect_source": "firmware",
  "note": "GET_QMK_VERSION"
}
```

| 字段 | 约束 |
|---|---|
| `dir` | `tx` 主机→键盘（33 字节），`rx` 键盘→主机（32 字节） |
| `hex` | 小写十六进制，空格分隔，**完整长度**；tx 必须 33 字节（首字节 `00`），rx 必须 32 字节 |
| `expect_hex` | 仅在 `dir == "tx"` 时给，表示该请求的期望响应，长度 32 |
| `expect_source` | `firmware` / `official` / `measured`；`measured` 才可当验收依据 |
| `cmd` | 命令号十进制；推流等无响应帧可为 `null` |
| `note` | 人读说明 |

约定：

1. 超时无响应时 `expect_hex` 写 `null` 并给 `expect_timeout_ms`。
2. 一次事务的多帧按 `seq` 递增，跨文件不复用 seq。
3. 校验失败（短帧、错命令、`0xFE`/`0xFF`）也照原样记录，并在 `note` 里标 `error-case`。
4. 派生文件**不得**由被测代码生成；生成脚本只能读固件源码或官方前端，且必须提交到 `scripts/`。

## 3.1 对拍

```bash
python tools/gen/compare_traces.py fixtures/traces/webhid-m1b.jsonl \
  fixtures/traces/hidapi-m1b.jsonl --ignore-cmd 0x21
```

按「tx + rx」事务对齐（`0x12`/`0x13` 再按偏移），只比对同一事务的字节；
结果与解读见 `m1b-results.md` §5。

## 4. 重放

Rust 侧（M1a）用 fake transport 直接按 `hex` 出站、按 `expect_hex` 入站：

- tx 长度 ≠ 33、rx 长度 ≠ 32 → 测试失败；
- `response[0] != cmd` → 测试失败；
- `expect_timeout_ms` 存在时注入超时，断言错误分类为 `Timeout`。

M1a 的 fake transport 落地前，M0 只用 `nut108-core` 的解析测试保证这些约束成立。
