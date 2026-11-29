//! trace fixture 的离线校验。
//!
//! 这些帧来自固件源码与官方前端（见 `docs/baseline/trace-format.md`），
//! 不是运行时编码器生成的：测试只做「读回并校验」，不重新推导期望值。

use nut108_core::protocol::{
    PRODUCT_ID, REPORT_SIZE, USAGE, USAGE_PAGE, VENDOR_ID, WRITE_SIZE, encode_write,
    validate_response,
};

const SRGB_PROBE: &str = include_str!("../../../fixtures/traces/signalrgb-probe.jsonl");
const VIA_BASELINE: &str = include_str!("../../../fixtures/traces/via-baseline.jsonl");

fn parse_hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).expect("合法十六进制"))
        .collect()
}

fn frames(text: &'static str) -> (serde_json::Value, Vec<serde_json::Value>) {
    let mut meta = None;
    let mut frames = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let value: serde_json::Value = serde_json::from_str(line).expect("合法 JSON");
        match value["type"].as_str() {
            Some("meta") => meta = Some(value),
            Some("frame") => frames.push(value),
            other => panic!("未知行类型 {other:?}"),
        }
    }
    (meta.expect("必须有 meta 行"), frames)
}

fn check_meta(meta: &serde_json::Value) {
    assert_eq!(meta["schema_version"], 1);
    assert!(meta["source"].is_string());
    let device = &meta["device"];
    assert_eq!(device["vendor_id"], VENDOR_ID);
    assert_eq!(device["product_id"], PRODUCT_ID);
    assert_eq!(device["usage_page"], USAGE_PAGE);
    assert_eq!(device["usage"], USAGE);
    assert_eq!(device["report_size"], REPORT_SIZE);
    assert_eq!(device["no_report_id"], true);
}

/// 逐帧检查长度、编码可复现、响应命令号匹配。
fn check_frames(frames: &[serde_json::Value]) -> usize {
    let mut seen_seq = Vec::new();
    for frame in frames {
        let seq = frame["seq"].as_u64().expect("seq 是整数");
        assert!(!seen_seq.contains(&seq), "seq {seq} 重复");
        seen_seq.push(seq);

        let tx = parse_hex(frame["hex"].as_str().expect("hex 字符串"));
        assert_eq!(tx.len(), WRITE_SIZE, "seq {seq} 写帧长度");
        assert_eq!(tx[0], 0x00, "seq {seq} 写帧首字节必须是 0");

        // 去掉尾部补零后必须能被 encode_write 原样还原
        let mut payload = tx[1..].to_vec();
        while payload.last() == Some(&0) {
            payload.pop();
        }
        let encoded = encode_write(&payload).expect("可编码");
        assert_eq!(encoded.as_slice(), tx.as_slice(), "seq {seq} 帧不可复现");

        let cmd = frame["cmd"].as_u64();
        if let Some(cmd) = cmd {
            assert_eq!(
                u8::try_from(cmd).expect("cmd 是 u8"),
                payload[0],
                "seq {seq} cmd 与首字节不一致"
            );
        }

        match frame["expect_hex"].as_str() {
            Some(resp_hex) => {
                let resp = parse_hex(resp_hex);
                assert_eq!(resp.len(), REPORT_SIZE, "seq {seq} 响应长度");
                if let Some(cmd) = cmd {
                    validate_response(u8::try_from(cmd).expect("cmd"), &resp)
                        .unwrap_or_else(|error| panic!("seq {seq} 响应非法：{error}"));
                }
            }
            None => {
                let status = frame["expect_status"]
                    .as_str()
                    .unwrap_or("pending-measurement");
                assert!(
                    status == "no-response" || status == "pending-measurement",
                    "seq {seq} 缺少期望值时必须标注状态"
                );
            }
        }
    }
    frames.len()
}

#[test]
fn signalrgb_probe_matches_firmware_facts() {
    let (meta, frames) = frames(SRGB_PROBE);
    check_meta(&meta);
    assert_eq!(meta["source"], "firmware-derived");
    assert_eq!(check_frames(&frames), 14);
    assert_eq!(meta["firmware"]["logical_leds"], 130);
    assert_eq!(meta["firmware"]["key_leds"], 109);
    assert_eq!(meta["firmware"]["anchor_leds"], 21);
}

#[test]
fn via_baseline_is_pending_and_well_formed() {
    let (meta, frames) = frames(VIA_BASELINE);
    check_meta(&meta);
    assert_eq!(check_frames(&frames), 15);
    for frame in &frames {
        assert_eq!(frame["expect_source"], serde_json::Value::Null);
        assert_eq!(frame["expect_status"], "pending-measurement");
    }
}

#[test]
fn command_numbers_cover_the_srgb_handshake() {
    let (_, frames) = frames(SRGB_PROBE);
    let cmds: Vec<u8> = frames
        .iter()
        .filter_map(|frame| frame["cmd"].as_u64())
        .map(|cmd| u8::try_from(cmd).unwrap())
        .collect();
    for expected in [0x21u8, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29] {
        assert!(cmds.contains(&expected), "缺少命令 {expected:#04x}");
    }
}
