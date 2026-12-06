//! 端到端：`conn::serve` + `Client` 跑在 `tokio::io::duplex` 上。
//!
//! 这些用例不需要键盘、不需要 Windows 会话，`cargo test -p nut108-ipc` 就能全绿——
//! 这是 P0 的门禁。

use std::time::Duration;

use nut108_ipc::api::{DaemonInfo, HelloReply, Role, SessionSnapshot};
use nut108_ipc::{ApiError, Client, Frame, IpcError, Outbox, Request, conn};

fn hello_reply(boot_id: &str) -> HelloReply {
    HelloReply {
        protocol: nut108_ipc::PROTOCOL_VERSION,
        server_version: "0.4.0-test".into(),
        pid: 1234,
        boot_id: boot_id.into(),
        duplicate: false,
        session: SessionSnapshot {
            boot_id: boot_id.into(),
            protocol: nut108_ipc::PROTOCOL_VERSION,
            version: "0.4.0-test".into(),
            pid: 1234,
            portable: false,
            data_dir: "C:\\tmp".into(),
            device_state: "disconnected".into(),
            device: None,
            revision: 0,
            mirror_rev: 0,
            rhythm_running: false,
            led_preview: false,
            led_seq: 0,
            ui_attached: true,
            recovering: false,
            last_error: None,
        },
    }
}

fn info() -> DaemonInfo {
    DaemonInfo {
        boot_id: "boot-1".into(),
        pid: 1234,
        version: "0.4.0-test".into(),
        uptime_ms: 42,
        clients: 1,
        portable: false,
        data_dir: "C:\\tmp".into(),
        endpoint: "\\\\.\\pipe\\test".into(),
    }
}

/// 起一对连接，返回客户端与服务端的出站端（测试用来主动推事件）。
async fn pair() -> (Client, Outbox) {
    let (client_side, server_side) = tokio::io::duplex(256 * 1024);
    let (outbox, reader) = Outbox::pair();
    let server_outbox = outbox.clone();

    tokio::spawn(async move {
        conn::serve(
            server_side,
            server_outbox,
            reader,
            |request: Request| async move {
                match request.method.as_str() {
                    "session.hello" => Frame::ok(request.id, &hello_reply("boot-1")).unwrap(),
                    "daemon.info" => Frame::ok(request.id, &info()).unwrap(),
                    other => Frame::err(
                        request.id,
                        &ApiError::protocol(format!("未知方法：{other}")),
                    ),
                }
            },
        )
        .await;
    });

    let client = Client::from_stream(client_side, Role::Cli, "0.4.0-test", false)
        .await
        .expect("握手应成功");
    (client, outbox)
}

#[tokio::test]
async fn handshake_reports_boot_id() {
    let (client, _outbox) = pair().await;
    assert_eq!(client.boot_id(), Some("boot-1"));
    assert!(!client.is_closed());
}

#[tokio::test]
async fn call_returns_typed_result() {
    let (client, _outbox) = pair().await;
    let info: DaemonInfo = client
        .call("daemon.info", ())
        .await
        .expect("应拿到诊断信息");
    assert_eq!(info.pid, 1234);
    assert_eq!(info.uptime_ms, 42);
}

#[tokio::test]
async fn remote_error_keeps_the_code() {
    let (client, _outbox) = pair().await;
    let error = client
        .call::<DaemonInfo>("nope", ())
        .await
        .expect_err("未知方法必须失败");
    match error {
        IpcError::Remote(api) => assert_eq!(api.code, "protocol"),
        other => panic!("期望 Remote，实际 {other:?}"),
    }
}

#[tokio::test]
async fn events_reach_subscribers() {
    let (client, outbox) = pair().await;
    let mut events = client.events();

    outbox.send_event(Frame::event("device-state-changed", 1, &"ready").unwrap());
    let event = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("等事件超时")
        .expect("事件通道应可用");
    assert_eq!(event.event, "device-state-changed");
    assert_eq!(event.data, "ready");
}

#[tokio::test]
async fn led_frames_stay_binary_and_ordered() {
    let (client, outbox) = pair().await;
    let mut frames = client.led_frames();

    let sent = nut108_ipc::LedFrame {
        seq: 7,
        source: nut108_ipc::LedSource::Stream,
        at_ms: 1,
        clear: false,
        mode: "compact".into(),
        levels: Some([9; 21]),
        colors: vec![[1, 2, 3]; 130],
    };
    outbox.send_led(Frame::led(&sent));

    let received = tokio::time::timeout(Duration::from_secs(2), frames.recv())
        .await
        .expect("等灯色帧超时")
        .expect("灯色通道应可用");
    assert_eq!(received.colors.len(), 130);
    assert_eq!(received.levels, Some([9; 21]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn slow_request_times_out_without_killing_the_connection() {
    let (client_side, server_side) = tokio::io::duplex(64 * 1024);
    let (outbox, reader) = Outbox::pair();

    tokio::spawn(async move {
        conn::serve(server_side, outbox, reader, |request: Request| async move {
            match request.method.as_str() {
                "session.hello" => Frame::ok(request.id, &hello_reply("boot-2")).unwrap(),
                _ => {
                    // 模拟卡在阻塞式 HID 读上的写事务。
                    std::thread::sleep(Duration::from_millis(300));
                    Frame::ok(request.id, &info()).unwrap()
                }
            }
        })
        .await;
    });

    let client = Client::from_stream(client_side, Role::Cli, "0.4.0-test", false)
        .await
        .expect("握手应成功");

    let error = client
        .call_with_timeout::<DaemonInfo, _>("daemon.info", (), Duration::from_millis(50))
        .await
        .expect_err("应当超时");
    assert!(matches!(error, IpcError::Timeout), "{error:?}");

    // 超时只是客户端放弃等待；连接本身还在，后续请求照常工作。
    let info: DaemonInfo = client
        .call_with_timeout("daemon.info", (), Duration::from_secs(5))
        .await
        .expect("连接应仍然可用");
    assert_eq!(info.pid, 1234);
}

#[tokio::test]
async fn dropping_the_last_client_closes_the_connection() {
    let (client, outbox) = pair().await;
    let mut events = client.events();
    drop(client);
    drop(outbox);

    // 连接关掉后广播发送端会全部消失，接收端返回 Closed。
    let result = tokio::time::timeout(Duration::from_secs(2), events.recv()).await;
    assert!(matches!(
        result,
        Ok(Err(tokio::sync::broadcast::error::RecvError::Closed))
    ));
}
