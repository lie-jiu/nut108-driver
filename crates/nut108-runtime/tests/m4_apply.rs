//! M4 验收：Profile 应用的阶段语义（单事务、失败即停、进度上报）。

use std::sync::mpsc::channel;

use nut108_core::keycode::Keycode;
use nut108_core::protocol::MATRIX_CELLS;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::apply::{ApplyPlan, ApplyProgress, StageStatus, WriteStage};
use nut108_runtime::fake::{ScriptedTransport, Step};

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

#[test]
fn apply_sleep_stage_reports_progress_and_leaves_ready() {
    let mut script = handshake_script();
    script.push(Step::response(0x07, &[])); // 写回执
    script.push(Step::response(0x08, &[(3, 30)])); // 读回 30 分钟

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let (tx, rx) = channel();
    let plan = ApplyPlan {
        sleep_minutes: Some(30),
        ..ApplyPlan::default()
    };
    let report = client
        .apply_profile(plan, tx)
        .expect("应用不应返回致命错误");

    assert!(report.complete, "{report:?}");
    assert!(report.failed_stage.is_none());
    assert!(!report.may_have_partially_written);
    assert_eq!(report.stages.len(), 1);
    assert_eq!(report.stages[0].stage, WriteStage::Sleep);
    assert!(report.stages[0].ok);

    let events: Vec<ApplyProgress> = rx.try_iter().collect();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0].status, StageStatus::Started);
    assert_eq!(events[0].stage, WriteStage::Sleep);
    assert_eq!(events[1].status, StageStatus::Finished);
    assert_eq!(
        client.snapshot().unwrap().state,
        nut108_runtime::DeviceState::Ready
    );

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn apply_stops_at_the_failing_stage_and_keeps_earlier_ones() {
    let mut script = handshake_script();
    script.push(Step::response(0x07, &[]));
    script.push(Step::response(0x08, &[(3, 10)])); // 读回 10 ≠ 30

    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(script));
    client.probe().expect("握手");

    let (tx, _rx) = channel();
    let plan = ApplyPlan {
        sleep_minutes: Some(30),
        ..ApplyPlan::default()
    };
    let report = client.apply_profile(plan, tx).unwrap();

    assert!(!report.complete);
    assert_eq!(report.failed_stage, Some(WriteStage::Sleep));
    assert!(report.may_have_partially_written);
    assert_eq!(report.stages.len(), 1);
    assert!(!report.stages[0].ok);
    assert!(
        report.stages[0]
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("读回")),
        "{report:?}"
    );
    // 失败后仍必须离开 Servicing
    assert_eq!(
        client.snapshot().unwrap().state,
        nut108_runtime::DeviceState::Ready
    );

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn layer_count_above_device_is_rejected_before_any_write() {
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake_script()));
    client.probe().expect("握手");

    // 设备只有 5 层（握手脚本），方案给 6 层
    let plan = ApplyPlan {
        keymap: Some(vec![vec![Keycode::NO; MATRIX_CELLS as usize]; 6]),
        ..ApplyPlan::default()
    };

    let (tx, _rx) = channel();
    let report = client.apply_profile(plan, tx).unwrap();
    assert!(!report.complete);
    assert_eq!(report.failed_stage, Some(WriteStage::Keymap));
    assert!(
        report.stages[0]
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("5 层")),
        "{report:?}"
    );

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn empty_plan_completes_without_touching_the_device() {
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake_script()));
    client.probe().expect("握手");

    let (tx, rx) = channel();
    let report = client.apply_profile(ApplyPlan::default(), tx).unwrap();
    assert!(report.complete);
    assert!(report.stages.is_empty());
    assert!(rx.try_iter().next().is_none(), "空方案不应产生进度事件");

    drop(client);
    handle.join().expect("actor 正常退出");
}

#[test]
fn apply_on_disconnected_device_is_busy_not_a_panic() {
    // 不 probe：actor 还是 Disconnected
    let (client, handle) = RuntimeClient::spawn(ScriptedTransport::new(handshake_script()));
    let (tx, _rx) = channel();
    let error = client
        .apply_profile(
            ApplyPlan {
                sleep_minutes: Some(7),
                ..ApplyPlan::default()
            },
            tx,
        )
        .unwrap_err();
    assert_eq!(error.code(), "device-busy");

    drop(client);
    handle.join().expect("actor 正常退出");
}
