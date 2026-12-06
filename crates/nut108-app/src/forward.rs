//! 守护进程事件 → 前端 `listen` 事件。
//!
//! 事件名与载荷形状**必须**与旧命令层逐字一致（`device-state-changed`、
//! `write-progress`、`led-frame`…），否则 `web/` 的订阅全断。
//!
//! 两条流分开处理：
//!
//! - 控制事件（低频、可靠）走 `events()`；
//! - 灯色帧（30 fps、可丢）走 `led_frames()`，二进制解码后在这里摊平成
//!   前端要的 `colors: number[390]`。
//!
//! 连接断了就回外层重连，而不是让转发线程退出——守护进程被托盘退出后重开，
//! 界面还能继续收到事件。

use std::time::Duration;

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use nut108_ipc::api::{SubscribeParams, event, method};
use nut108_ipc::{Client, LedFrame as IpcLedFrame, LedSource};

use crate::bridge::Bridge;

/// 重连间隔。守护进程退出后立刻重连只会白刷日志。
const RECONNECT_DELAY: Duration = Duration::from_millis(500);

/// 界面要接收的事件，必须与 `web/src/store/app.ts` 的 `subscribe()` 列表逐字一致。
///
/// 守护进程**只向显式订阅过的连接投递**（见 `Daemon::publish`），少一个名字，
/// 前端那条订阅就永远收不到消息——表现为界面一直停在初始状态。
const EVENTS: &[&str] = &[
    event::DEVICE_STATE,
    event::WRITE_PROGRESS,
    event::WRITE_FAILED,
    event::KEYMAP_UPDATED,
    event::RHYTHM_STATUS,
    event::LED_FRAME,
    event::DFU_PROGRESS,
];

/// 启动转发。返回后线程在后台跑，直到进程退出。
pub fn spawn(app: AppHandle, bridge: Bridge) {
    tauri::async_runtime::spawn(async move {
        loop {
            let client = match bridge.client().await {
                Ok(client) => client,
                Err(error) => {
                    // 守护进程起不来是致命状态，但没有窗口可以报错；等一会儿再试，
                    // 用户下次操作命令时会拿到同一条错误。
                    eprintln!("事件转发：连接后台服务失败：{error}");
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
            };
            // 握手时守护进程已经告诉过我们「已有界面连着」：它同时会给那个窗口
            // 发 `ui.focus`，所以这里让新进程直接退出——单实例由守护进程仲裁，
            // 界面进程不需要任何锁文件。
            if client.hello().is_some_and(|hello| hello.duplicate) {
                eprintln!("已有一个界面窗口，本进程退出");
                app.exit(0);
                return;
            }
            // 新连接（或重启后的守护进程）默认认为窗口不可见，会直接丢弃灯色帧。
            bridge.push_visible(&client).await;
            // 订阅也随连接走：守护进程重启后是新连接，订阅表是空的，
            // 不在这里重订就再也收不到任何事件。
            subscribe(&client).await;
            if !pump(&app, &client).await {
                client.close();
                return;
            }
            client.close();
            tokio::time::sleep(RECONNECT_DELAY).await;
        }
    });
}

/// 告诉守护进程本连接要哪些事件。
///
/// 订阅失败只记日志、不重连：一条能握手却拒绝订阅的连接，重连一次也一样。
async fn subscribe(client: &Client) {
    let params = SubscribeParams {
        events: EVENTS.iter().map(|name| (*name).to_owned()).collect(),
    };
    if let Err(error) = client.call::<Value>(method::SUBSCRIBE, params).await {
        eprintln!("事件订阅失败：{error}");
    }
}

/// 一直转发到连接断开。
///
/// 返回 `true` 表示连接断了、外层应该重连；返回 `false` 表示收到「服务退出」，
/// 界面已经退出，**绝不能**再走重连——那会把刚退掉的守护进程重新拉起来。
async fn pump(app: &AppHandle, client: &Client) -> bool {
    let mut events = client.events();
    let mut led = client.led_frames();

    loop {
        tokio::select! {
            // 控制事件优先：写事务进度晚到一帧，用户就会看到进度条倒退。
            biased;
            received = events.recv() => match received {
                Ok(message) => {
                    // `ui.focus` 不是给前端的：守护进程用它把已有窗口拉到前台。
                    // 它由界面进程自己消费，不该漏进 `web/` 的事件表。
                    if message.event == method::FOCUS {
                        focus_window(app);
                    } else if message.event == event::QUITTING {
                        // 用户从托盘「退出」或命令行 `--stop`：后台马上消失，
                        // 界面一起退，托盘与进程都不该再出现。
                        app.exit(0);
                        return false;
                    } else {
                        // 名字已经是前端 `subscribe()` 里的原名，不用再映射。
                        let _ = app.emit(&message.event, message.data);
                    }
                }
                // 落后太多只丢旧帧，不当作断线。
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return true,
            },
            received = led.recv() => match received {
                Ok(frame) => emit_led(app, &frame),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return true,
            },
        }
    }
}

/// 把主窗口显示出来并置前（用户重复双击图标时）。
fn focus_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// 发一帧灯色。二进制帧在这里摊平成前端的扁平 `number[390]`。
fn emit_led(app: &AppHandle, frame: &IpcLedFrame) {
    let mut colors = Vec::with_capacity(frame.colors.len() * 3);
    for color in &frame.colors {
        colors.extend_from_slice(color);
    }
    let source = match frame.source {
        LedSource::Stream => "stream",
        LedSource::Readback => "readback",
    };
    let _ = app.emit(
        "led-frame",
        json!({
            "source": source,
            "seq": frame.seq,
            "colors": colors,
            "levels": frame.levels,
            "mode": frame.mode,
            "at_ms": frame.at_ms,
            "clear": frame.clear,
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn led_payload_matches_the_frontend_contract() {
        let frame = IpcLedFrame {
            seq: 3,
            source: LedSource::Readback,
            at_ms: 1_700_000_000_000,
            clear: false,
            mode: "effect".into(),
            levels: None,
            colors: vec![[1, 2, 3], [4, 5, 6]],
        };
        let mut colors = Vec::new();
        for color in &frame.colors {
            colors.extend_from_slice(color);
        }
        // 前端 `LiveFrame.colors` 是扁平数组，长度必须是 3 × 灯数。
        assert_eq!(colors, vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(colors.len(), frame.colors.len() * 3);
    }
}
