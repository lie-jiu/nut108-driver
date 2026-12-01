//! M1b 收尾：actor 内设备监视与自动重连。
//!
//! 覆盖 `plan.md` §M1b 的最后一条验收：拔线回 `Disconnected`，插回后**同一进程**
//! 自动重连，不崩溃、不重放破坏性写。全部用 fake，不需要硬件。

use std::time::{Duration, Instant};

use nut108_core::types::FirmwareKind;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::fake::{OpenStep, ScriptedProvider, ScriptedTransport, Step};
use nut108_runtime::{DeviceState, ReconnectPolicy, Snapshot};

/// 一次成功握手：协议 12 / 5 层 / 16 宏 / 510 字节 / SignalRgb。
fn handshake_script() -> Vec<Step> {
    vec![
        Step::response(0x01, &[(1, 0), (2, 12)]),
        Step::response(0x11, &[(1, 5)]),
        Step::response(0x0C, &[(1, 16)]),
        Step::response(0x0D, &[(1, 1), (2, 0xFE)]),
        Step::response(0x28, &[(1, 2)]),
        Step::response(0x21, &[(1, 69), (2, 0), (3, 2)]),
    ]
}

fn snapshot(client: &RuntimeClient) -> Snapshot {
    client.snapshot().expect("actor 应始终在运行")
}

/// 轮询快照直到满足条件；超时用最后一次快照报错。
fn wait_for_state(client: &RuntimeClient, state: DeviceState, timeout: Duration) -> Snapshot {
    let deadline = Instant::now() + timeout;
    loop {
        let current = snapshot(client);
        if current.state == state {
            return current;
        }
        assert!(
            Instant::now() < deadline,
            "等待 {state:?} 超时，当前状态 {:?}（revision {}）",
            current.state,
            current.revision.get()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn reconnect_restores_ready_and_does_not_replay_the_failed_write() {
    let mut first = handshake_script();
    first.push(Step::response(0x07, &[])); // 写休眠的回执
    first.push(Step::TransportError("设备没有连接".into())); // 读回时拔线

    let provider = ScriptedProvider::new([
        OpenStep::named("NUT108 #1", first),
        // 第二个句柄只给握手 5 帧：假如 actor 重放了那次写事务，
        // 帧就会错位，握手失败，本用例的 reconnect 也就不可能成功。
        OpenStep::named("NUT108 #2", handshake_script()),
    ]);
    let (client, handle) =
        RuntimeClient::spawn_reconnecting(provider, ReconnectPolicy::on_demand())
            .expect("初始打开");

    client.probe().expect("首次握手");

    let error = client.write_sleep(30).unwrap_err();
    assert_eq!(error.code(), "transport");
    assert_eq!(snapshot(&client).state, DeviceState::Disconnected);

    // 清掉断连事件，只看重连过程
    while client.try_event().is_some() {}

    let handshake = client.reconnect().expect("插回后应重连成功");
    assert_eq!(handshake.capabilities.layers, 5);
    assert_eq!(handshake.info.firmware_kind, FirmwareKind::SignalRgb);

    let after = snapshot(&client);
    assert_eq!(after.state, DeviceState::Ready);
    assert_eq!(
        after.device.as_ref().map(|info| info.product_name.as_str()),
        Some("NUT108 #2"),
        "重连后设备信息必须来自新句柄"
    );

    let states: Vec<DeviceState> = std::iter::from_fn(|| client.try_event())
        .map(|event| event.state)
        .collect();
    assert!(
        states.contains(&DeviceState::Connecting),
        "重连应广播中间态，实际事件：{states:?}"
    );
    assert_eq!(states.last(), Some(&DeviceState::Ready));

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn failed_reconnect_keeps_disconnected_without_bumping_revision() {
    let mut first = handshake_script();
    first.push(Step::TransportError("拔线".into()));

    let provider = ScriptedProvider::new([
        OpenStep::device(first),
        OpenStep::unavailable("未找到 NUT108"),
        OpenStep::unavailable("未找到 NUT108"),
        OpenStep::named("NUT108 #2", handshake_script()),
    ]);
    let (client, handle) =
        RuntimeClient::spawn_reconnecting(provider, ReconnectPolicy::on_demand())
            .expect("初始打开");
    client.probe().expect("首次握手");
    client.write_sleep(30).unwrap_err();

    let before = snapshot(&client);
    assert_eq!(before.state, DeviceState::Disconnected);

    let error = client.reconnect().unwrap_err();
    assert_eq!(error.code(), "transport");
    let same = snapshot(&client);
    assert_eq!(same.state, DeviceState::Disconnected);
    assert_eq!(
        same.revision, before.revision,
        "打不开设备是常态，不该推进 revision 刷事件"
    );

    client
        .reconnect()
        .expect_err("第二次重试也应失败：脚本里还有一个 Unavailable");
    client.reconnect().expect("第三次重试应成功");
    assert_eq!(snapshot(&client).state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn watchdog_reconnects_without_any_command() {
    let mut first = handshake_script();
    first.push(Step::TransportError("拔线".into()));

    let provider = ScriptedProvider::new([
        OpenStep::device(first),
        OpenStep::unavailable("仍未插入"),
        OpenStep::named("NUT108 #2", handshake_script()),
    ]);
    let policy = ReconnectPolicy {
        poll_interval: Duration::from_millis(5),
        heartbeat: None,
    };
    let (client, handle) = RuntimeClient::spawn_reconnecting(provider, policy).expect("初始打开");
    client.probe().expect("首次握手");
    client.write_sleep(30).unwrap_err();
    assert_eq!(snapshot(&client).state, DeviceState::Disconnected);

    // 不调用 reconnect：完全靠 actor 自己的空闲节拍恢复
    let recovered = wait_for_state(&client, DeviceState::Ready, Duration::from_secs(2));
    assert_eq!(
        recovered.device.map(|info| info.product_name),
        Some("NUT108 #2".to_string())
    );

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn heartbeat_transport_error_marks_disconnected() {
    let mut script = handshake_script();
    script.push(Step::response(0x01, &[(1, 0), (2, 12)])); // 第一次心跳正常
    script.push(Step::TransportError("设备没有连接".into())); // 第二次心跳时拔线

    let provider =
        ScriptedProvider::new([OpenStep::device(script), OpenStep::unavailable("未插入")]);
    let policy = ReconnectPolicy {
        poll_interval: Duration::from_millis(2),
        heartbeat: Some(Duration::from_millis(5)),
    };
    let (client, handle) = RuntimeClient::spawn_reconnecting(provider, policy).expect("初始打开");
    client.probe().expect("首次握手");
    assert_eq!(snapshot(&client).state, DeviceState::Ready);

    // 空闲状态下没有任何命令，只能靠心跳发现掉线
    let disconnected = wait_for_state(&client, DeviceState::Disconnected, Duration::from_secs(2));
    assert!(
        disconnected.device.is_some(),
        "断连后仍保留设备信息，便于 UI 显示「刚才连的是哪台」"
    );

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn heartbeat_timeout_does_not_drop_the_link() {
    // 官方页面同时打开时，响应可能被页面读走 —— 超时不能当成掉线
    let mut script = handshake_script();
    script.push(Step::Timeout);

    let provider = ScriptedProvider::new([OpenStep::device(script)]);
    let policy = ReconnectPolicy {
        poll_interval: Duration::from_millis(2),
        heartbeat: Some(Duration::from_millis(5)),
    };
    let (client, handle) = RuntimeClient::spawn_reconnecting(provider, policy).expect("初始打开");
    client.probe().expect("首次握手");

    // 至少跨过多次心跳，期间状态必须保持 Ready
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(snapshot(&client).state, DeviceState::Ready);

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn plain_spawn_reports_that_reconnect_is_unsupported() {
    let mut script = handshake_script();
    script.push(Step::TransportError("拔线".into()));

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("首次握手");
    client.write_sleep(30).unwrap_err();

    let error = client.reconnect().unwrap_err();
    assert_eq!(error.code(), "transport");
    assert_eq!(snapshot(&client).state, DeviceState::Disconnected);

    drop(client);
    handle.join().expect("actor 正常退出");
}
