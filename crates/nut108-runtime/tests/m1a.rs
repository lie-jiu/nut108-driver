//! M1a 验收：fake transport + actor 写事务 + 租约。
//!
//! 全部用例都不需要硬件；期望响应由固件/官方前端定义推导（见 `docs/baseline/`）。

use nut108_core::types::FirmwareKind;
use nut108_runtime::DeviceState;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::fake::{ScriptedTransport, Step};
use nut108_runtime::lease::{FileLease, LeaseKind};

/// 一次成功握手的脚本。
fn handshake_script() -> Vec<Step> {
    vec![
        Step::response(0x01, &[(1, 0), (2, 12)]),   // protocol 12
        Step::response(0x11, &[(1, 5)]),            // 5 层
        Step::response(0x0C, &[(1, 16)]),           // 16 条宏
        Step::response(0x0D, &[(1, 1), (2, 0xFE)]), // 510 字节
        Step::response(0x28, &[(1, 2)]),            // SignalRGB 固件
        Step::response(0x21, &[(1, 69), (2, 0), (3, 2)]),
    ]
}

#[test]
fn probe_reaches_ready_and_emits_monotonic_events() {
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake_script()));

    let handshake = client.probe().expect("握手成功");
    assert_eq!(handshake.capabilities.layers, 5);
    assert_eq!(handshake.capabilities.macro_capacity, 510);
    assert_eq!(handshake.info.firmware_kind, FirmwareKind::SignalRgb);

    let snapshot = client.snapshot().unwrap();
    assert_eq!(snapshot.state, DeviceState::Ready);
    assert!(snapshot.device.is_some());
    assert!(snapshot.revision.get() >= 1);

    let event = client.try_event().expect("状态变化应广播");
    assert_eq!(event.state, DeviceState::Ready);
    assert_eq!(event.revision, snapshot.revision);

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn dropping_a_cloned_client_does_not_shut_down_actor() {
    // 回归：律动线程持有 RuntimeClient 克隆，它结束时不能把 GUI 的 actor 关掉。
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake_script()));
    let clone = client.clone();
    drop(clone);

    assert_eq!(client.snapshot().unwrap().state, DeviceState::Disconnected);
    assert!(client.probe().is_ok(), "actor 应仍活着，能继续握手");

    drop(client);
    handle.join().expect("最后一个客户端退出后 actor 正常退出");
}

#[test]
fn write_transaction_writes_then_reads_back() {
    let mut script = handshake_script();
    script.push(Step::response(0x07, &[])); // 写回执
    script.push(Step::response(0x08, &[(3, 30)])); // 读回 30 秒

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    client.write_sleep(30).expect("写事务应成功");
    let snapshot = client.snapshot().unwrap();
    assert_eq!(snapshot.state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn readback_mismatch_leaves_ready_not_servicing() {
    let mut script = handshake_script();
    script.push(Step::response(0x07, &[]));
    script.push(Step::response(0x08, &[(3, 10)])); // 读回 10 ≠ 写入 30

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let error = client.write_sleep(30).unwrap_err();
    assert_eq!(error.code(), "protocol");
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn transport_failure_during_readback_lands_on_disconnected() {
    let mut script = handshake_script();
    script.push(Step::response(0x07, &[]));
    script.push(Step::TransportError("拔线".into()));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let error = client.write_sleep(30).unwrap_err();
    assert_eq!(error.code(), "transport");
    let snapshot = client.snapshot().unwrap();
    assert_eq!(snapshot.state, DeviceState::Disconnected);
    // 断开后 device 信息仍保留，便于 UI 显示「刚才连的是哪台」
    assert!(snapshot.device.is_some());

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn write_on_disconnected_client_is_rejected() {
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake_script()));
    // 没握手就写
    let error = client.write_sleep(5).unwrap_err();
    assert_eq!(error.code(), "device-busy");
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Disconnected);

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn handshake_failure_marks_disconnected() {
    let (client, handle) =
        RuntimeClient::spawn(ScriptedTransport::new([Step::response(0x99, &[])]));
    let error = client.probe().unwrap_err();
    assert_eq!(error.code(), "protocol");
    assert_eq!(client.snapshot().unwrap().state, DeviceState::Disconnected);

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn revision_is_strictly_increasing_across_events() {
    let mut script = handshake_script();
    script.push(Step::response(0x07, &[]));
    script.push(Step::response(0x08, &[(3, 45)]));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");
    client.write_sleep(45).expect("写事务");

    let mut revisions = Vec::new();
    while let Some(event) = client.try_event() {
        revisions.push(event.revision.get());
    }
    assert!(
        revisions.len() >= 3,
        "至少 Disconnected→Ready→Servicing→Ready：{revisions:?}"
    );
    assert!(
        revisions.windows(2).all(|pair| pair[1] > pair[0]),
        "revision 必须严格递增：{revisions:?}"
    );

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn lease_contention_returns_device_busy() {
    let dir = std::env::temp_dir().join(format!("nut108-m1a-lease-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let held = FileLease::acquire(&dir, LeaseKind::Device, "0x342D:0xE554").expect("首个租约");
    let error = FileLease::acquire(&dir, LeaseKind::Device, "0x342D:0xE554").unwrap_err();
    assert_eq!(error.code(), "device-busy");
    drop(held);

    let again = FileLease::acquire(&dir, LeaseKind::Device, "0x342D:0xE554").expect("释放后可取得");
    assert!(again.path().exists());
    let _ = std::fs::remove_dir_all(&dir);
}
