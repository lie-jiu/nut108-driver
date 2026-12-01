//! M2 宏缓冲验收：容量来自设备、写入顺序、读回一致。
//!
//! 用 fake transport 把设备容量压到 56 字节，保证用例覆盖「分块 + 哨兵 + 收尾」
//! 的完整路径，又不必写 50 个响应。

use nut108_core::keycode::Keycode;
use nut108_core::macros::{MacroAction, MacroSet};
use nut108_runtime::DeviceState;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::fake::{ScriptedTransport, Step};

const CAPACITY: u16 = 56;

fn handshake() -> Vec<Step> {
    vec![
        Step::response(0x01, &[(1, 0), (2, 12)]),
        Step::response(0x11, &[(1, 5)]),
        Step::response(0x0C, &[(1, 16)]),
        Step::response(0x0D, &[(1, 0), (2, CAPACITY as u8)]),
        Step::response(0x28, &[(1, 2)]),
        Step::response(0x21, &[(1, 69), (2, 0), (3, 2)]),
    ]
}

fn key(name: &str) -> Keycode {
    Keycode::parse(name).unwrap()
}

fn sample() -> MacroSet {
    MacroSet::new(vec![
        vec![
            MacroAction::Tap(key("KC_H")),
            MacroAction::Tap(key("KC_I")),
            MacroAction::Delay(120),
            MacroAction::Tap(key("KC_ENTER")),
        ],
        vec![
            MacroAction::Down(key("KC_LEFT_SHIFT")),
            MacroAction::Tap(key("KC_1")),
            MacroAction::Up(key("KC_LEFT_SHIFT")),
        ],
    ])
}

/// 读回缓冲应答：把 `bytes` 按 28 字节切块，每块填进响应 `[4..]`。
fn readback_steps(bytes: &[u8]) -> Vec<Step> {
    bytes
        .chunks(28)
        .map(|chunk| {
            let mut response = vec![0u8; 32];
            response[0] = 0x0E;
            response[4..4 + chunk.len()].copy_from_slice(chunk);
            Step::Response(response)
        })
        .collect()
}

/// 写路径的应答：reset、哨兵、正文分块、收尾。
fn write_steps(content_len: usize) -> Vec<Step> {
    let mut steps = vec![
        Step::response(0x10, &[]),       // reset
        Step::response(0x0F, &[(3, 1)]), // 哨兵：1 字节
    ];
    for len in chunk_lengths(content_len) {
        steps.push(Step::response(0x0F, &[(3, len)]));
    }
    steps.push(Step::response(0x0F, &[(3, 1)])); // 收尾
    steps
}

fn chunk_lengths(total: usize) -> Vec<u8> {
    let mut lengths = Vec::new();
    let mut consumed = 0;
    while consumed < total {
        let len = (total - consumed).min(28);
        lengths.push(len as u8);
        consumed += len;
    }
    lengths
}

#[test]
fn macro_capacity_comes_from_device() {
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake()));
    let handshake = client.probe().expect("握手");
    assert_eq!(handshake.capabilities.macro_capacity, CAPACITY);
    assert_eq!(handshake.macro_count, 16);
    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn read_macros_uses_device_capacity_in_28_byte_chunks() {
    let set = sample();
    let mut padded = set.encode();
    padded.resize(CAPACITY as usize, 0);

    let mut script = handshake();
    script.extend(readback_steps(&padded));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let bytes = client.read_macros().expect("读宏");
    assert_eq!(bytes.len(), CAPACITY as usize);
    assert_eq!(MacroSet::decode(&bytes).unwrap(), set);

    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn write_macros_resets_writes_sentinel_and_verifies() {
    let set = sample();
    let content = set.encode();
    let mut padded = content.clone();
    padded.resize(CAPACITY as usize, 0);

    let mut script = handshake();
    script.extend(write_steps(content.len()));
    script.extend(readback_steps(&padded));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let verified = client.write_macros(content).expect("写宏");
    assert!(verified, "读回应一致");
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn readback_mismatch_reports_false_and_returns_ready() {
    let set = sample();
    let content = set.encode();
    let zeros = vec![0u8; CAPACITY as usize];

    let mut script = handshake();
    script.extend(write_steps(content.len()));
    script.extend(readback_steps(&zeros));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let verified = client.write_macros(content).expect("写宏本身成功");
    assert!(!verified, "读回不一致必须返回 false");
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn oversize_macro_is_rejected_before_touching_device() {
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake()));
    client.probe().expect("握手");

    let error = client
        .write_macros(vec![0u8; CAPACITY as usize + 1])
        .expect_err("超出容量");
    assert_eq!(error.code(), "profile");

    drop(client);
    handle.join().expect("actor 退出");
}
