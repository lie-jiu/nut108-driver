//! M2 键位读写验收：整层读、整层写、读回比对。
//!
//! 用 fake transport 复现固件侧 `0x12`/`0x13` 的分块语义（28 字节一包），
//! 期望字节全部由 `nut108-core::keymap` 的**独立**编码函数给出。

use nut108_core::keycode::Keycode;
use nut108_core::keymap::{self, Chunk};
use nut108_core::protocol::{MATRIX_COLS, MATRIX_ROWS};
use nut108_runtime::DeviceState;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::fake::{ScriptedTransport, Step};

fn handshake() -> Vec<Step> {
    vec![
        Step::response(0x01, &[(1, 0), (2, 12)]),
        Step::response(0x11, &[(1, 2)]),
        Step::response(0x0C, &[(1, 16)]),
        Step::response(0x0D, &[(1, 1), (2, 0xFE)]),
        Step::response(0x28, &[(1, 2)]),
        Step::response(0x21, &[(1, 69), (2, 0), (3, 2)]),
    ]
}

fn chunk_reply(cmd: u8, payload: &[u8]) -> Step {
    let mut bytes = vec![0u8; 32];
    bytes[0] = cmd;
    for (index, byte) in payload.iter().enumerate() {
        if let Some(slot) = bytes.get_mut(4 + index) {
            *slot = *byte;
        }
    }
    Step::Response(bytes)
}

/// 一层 147 个键码的样本：`KC_A + i`，含 0 与 1 两个特殊值。
fn sample_layer(layer: u8) -> Vec<Keycode> {
    (0..nut108_core::keymap::nut108_cells_per_layer() as u16)
        .map(|cell| match cell {
            0 => Keycode::NO,
            1 => Keycode::TRANSPARENT,
            _ => Keycode::new(0x0004 + cell + u16::from(layer) * 100),
        })
        .collect()
}

fn chunk_steps(layer: u8, keys: &[Keycode]) -> Vec<Step> {
    let bytes = keymap::encode(keys);
    let base = keymap::layer_offset(layer, MATRIX_ROWS, MATRIX_COLS);
    keymap::plan_chunks(base, bytes.len())
        .into_iter()
        .map(|Chunk { offset, len }| {
            let start = (offset - base) as usize;
            chunk_reply(0x12, &bytes[start..start + len as usize])
        })
        .collect()
}

#[test]
fn reads_both_layers_in_28_byte_chunks() {
    let mut script = handshake();
    script.extend(chunk_steps(0, &sample_layer(0)));
    script.extend(chunk_steps(1, &sample_layer(1)));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let map = client.read_keymap().expect("读键位");
    assert_eq!(map.layers, 2);
    assert_eq!(map.rows, MATRIX_ROWS);
    assert_eq!(map.cols, MATRIX_COLS);
    assert_eq!(map.keycodes.len(), 147 * 2);
    assert_eq!(map.keycodes[0], 0);
    assert_eq!(map.keycodes[1], 1);
    assert_eq!(map.keycodes[2], 0x0006);
    // 第二层的 cell 0 同样是 KC_NO，cell 2 才带层偏移
    assert_eq!(map.keycodes[147], 0);
    assert_eq!(map.keycodes[149], 0x0004 + 2 + 100);

    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn write_then_readback_reports_no_diff() {
    let layer = sample_layer(0);
    let mut script = handshake();
    // 写：11 包
    for chunk in keymap::plan_chunks(0, keymap::bytes_per_layer(MATRIX_ROWS, MATRIX_COLS)) {
        script.push(Step::response(0x13, &[(3, chunk.len)]));
    }
    // 读回：11 包
    script.extend(chunk_steps(0, &layer));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let diffs = client.write_layer(0, layer).expect("写事务");
    assert!(diffs.is_empty(), "读回应与写入一致: {diffs:?}");
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn readback_mismatch_is_reported_and_state_returns_to_ready() {
    let layer = sample_layer(0);
    let mut script = handshake();
    for chunk in keymap::plan_chunks(0, keymap::bytes_per_layer(MATRIX_ROWS, MATRIX_COLS)) {
        script.push(Step::response(0x13, &[(3, chunk.len)]));
    }
    // 读回时把第一个单元改成别的键
    let mut tampered = layer.clone();
    tampered[0] = Keycode::new(0x0029);
    script.extend(chunk_steps(0, &tampered));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let diffs = client.write_layer(0, layer).expect("写事务本身成功");
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].cell, 0);
    assert_eq!(diffs[0].actual.raw(), 0x0029);
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn writing_a_missing_layer_is_rejected_without_touching_device() {
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake()));
    client.probe().expect("握手");

    let error = client
        .write_layer(9, sample_layer(0))
        .expect_err("层 9 超出设备层数 2");
    assert_eq!(error.code(), "protocol");
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 退出");
}

#[test]
fn short_keymap_response_is_rejected() {
    let mut script = handshake();
    // 第一包故意少于 32 字节
    script.push(Step::Malformed(vec![0x12, 0, 0, 0, 0x00, 0x04]));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let error = client.read_keymap().unwrap_err();
    assert_eq!(error.code(), "protocol");

    drop(client);
    handle.join().expect("actor 退出");
}
