//! 主机侧贪吃蛇灯效：AI 在 109 键图上自动玩，按全量 130 灯推流。
//!
//! 与律动同构：会话槽位在 `Daemon` 里，线程用 `AtomicBool` 停止；停止顺序固定
//! 为 join → `0x26` → 清屏，避免线程在清屏后又补一帧。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nut108_core::snake::{SnakeConfig, SnakeEffect};
use nut108_ipc::api::event;
use nut108_ipc::{ApiError, LedSource};
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::stream::StreamMode;
use serde::Serialize;

use crate::app::Daemon;

use super::rhythm::{emit_led, publish_clear_frame};

/// 默认帧率；全量模式上限 10 fps。4 fps 一步约 250 ms，观感不赶。
pub const DEFAULT_FPS: u8 = 4;

/// 贪吃蛇会话状态。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SnakeStatus {
    /// 是否有会话在跑。
    pub running: bool,
    /// 推流模式；固定 `full`。
    pub mode: String,
    /// 目标帧率。
    pub target_fps: u8,
    /// 最近一秒实际帧率。
    pub fps: f32,
    /// 当前蛇身长度。
    pub length: usize,
    /// 累计步数。
    pub steps_total: u64,
    /// 累计推流帧数。
    pub frames_total: u64,
    /// 累计 HID 包数。
    pub packets_total: u64,
    /// 停止原因；正常停止为 `None`。
    pub error: Option<String>,
}

impl Default for SnakeStatus {
    fn default() -> Self {
        Self {
            running: false,
            mode: "full".into(),
            target_fps: DEFAULT_FPS,
            fps: 0.0,
            length: 0,
            steps_total: 0,
            frames_total: 0,
            packets_total: 0,
            error: None,
        }
    }
}

/// 一个正在跑的贪吃蛇会话。
#[derive(Debug)]
pub struct SnakeSession {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    status: Arc<Mutex<SnakeStatus>>,
}

impl SnakeSession {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// 当前状态；没有会话时返回空闲值。
pub fn status(daemon: &Daemon) -> SnakeStatus {
    let Ok(guard) = daemon.snake().lock() else {
        return SnakeStatus::default();
    };
    guard
        .as_ref()
        .map_or_else(SnakeStatus::default, |session| read_status(&session.status))
}

/// 是否有贪吃蛇会话（用于与律动/回读互斥）。
pub fn running(daemon: &Daemon) -> bool {
    daemon
        .snake()
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false)
}

/// 启动贪吃蛇。已在跑时直接返回当前状态。
pub fn start(daemon: &Arc<Daemon>, fps: u8, config: SnakeConfig) -> Result<SnakeStatus, ApiError> {
    let max_fps = StreamMode::Full.max_fps();
    if !(1..=max_fps).contains(&fps) {
        return Err(ApiError::new(
            "effect",
            format!("fps 必须在 1..={max_fps}，收到 {fps}"),
        ));
    }

    let mut guard = lock_snake(daemon);
    if let Some(existing) = guard.as_ref() {
        let current = read_status(&existing.status);
        if current.running {
            return Ok(current);
        }
    }
    // 线程可能已因 HID 错误退出，但会话还在；先回收再重启。
    if let Some(mut stale) = guard.take() {
        stale.stop();
    }

    if super::rhythm::rhythm_running(daemon) {
        return Err(ApiError::new("device-busy", "律动运行中不能启动贪吃蛇"));
    }
    if super::rhythm::led_preview_running(daemon) {
        return Err(ApiError::new("device-busy", "灯色回读运行中不能启动贪吃蛇"));
    }

    let client = daemon.client()?;
    let plan = client.start_stream(false).map_err(ApiError::from)?;
    if plan.mode != StreamMode::Full {
        let _ = client.stop_stream();
        return Err(ApiError::new("effect", "贪吃蛇需要全量 130 灯模式"));
    }
    // 上色层（0x2F）会盖在 0x24 推流帧上，锁定的键会挡住蛇；推流建立后先清掉。
    // 旧固件没有 0x2F：`clear_paint_layer` 在能力检查处直接返回错误，不会发 HID。
    // 停止后由界面用本地草稿重新下发，这里不负责恢复。
    let _ = client.clear_paint_layer(false);

    let config = SnakeConfig {
        seed: if config.seed == 0 {
            time_seed()
        } else {
            config.seed
        },
        ..config
    };
    let engine = SnakeEffect::new(daemon.layout(), config);
    let initial = SnakeStatus {
        running: true,
        target_fps: fps,
        length: engine.length(),
        ..SnakeStatus::default()
    };
    let status = Arc::new(Mutex::new(initial.clone()));
    let stop = Arc::new(AtomicBool::new(false));
    let args = LoopArgs {
        daemon: daemon.clone(),
        client: client.clone(),
        fps,
        stop: stop.clone(),
        status: status.clone(),
        engine,
    };
    let spawned = thread::Builder::new()
        .name("nut108-snake".into())
        .spawn(move || snake_loop(args));
    let thread = match spawned {
        Ok(thread) => thread,
        Err(error) => {
            let _ = client.stop_stream();
            return Err(ApiError::new(
                "internal",
                format!("启动贪吃蛇线程失败：{error}"),
            ));
        }
    };

    *guard = Some(SnakeSession {
        stop,
        thread: Some(thread),
        status,
    });
    publish(daemon, &initial);
    Ok(initial)
}

/// 停止并交还固件灯效。重复调用是幂等的。
pub fn stop(daemon: &Arc<Daemon>) -> SnakeStatus {
    let taken = {
        let mut guard = lock_snake(daemon);
        guard.take()
    };
    let mut idle = SnakeStatus::default();
    if let Some(mut session) = taken {
        let previous = read_status(&session.status);
        session.stop();
        if let Ok(client) = daemon.client() {
            // 线程已 join；重复调用 `0x26` 是幂等的。
            let _ = client.stop_stream();
        }
        publish_clear_frame(daemon);
        idle = SnakeStatus {
            running: false,
            fps: 0.0,
            ..previous
        };
    }
    publish(daemon, &idle);
    idle
}

struct LoopArgs {
    daemon: Arc<Daemon>,
    client: RuntimeClient,
    fps: u8,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<SnakeStatus>>,
    engine: SnakeEffect,
}

fn snake_loop(args: LoopArgs) {
    let LoopArgs {
        daemon,
        client,
        fps,
        stop,
        status,
        mut engine,
    } = args;
    let period = Duration::from_millis(1000 / u64::from(fps));
    let mut next = Instant::now();
    let mut window = Instant::now();
    let mut window_frames = 0u64;
    let mut window_packets = 0u64;

    while !stop.load(Ordering::Acquire) {
        engine.step();
        let colors = engine.render();
        match client.stream_frame(colors.to_vec(), None) {
            Ok(writes) => {
                window_frames += 1;
                window_packets += writes as u64;
            }
            Err(error) => {
                let snapshot = status.lock().map(|mut guard| {
                    guard.running = false;
                    guard.error = Some(error.to_string());
                    guard.clone()
                });
                if let Ok(snapshot) = snapshot {
                    publish(&daemon, &snapshot);
                }
                let _ = client.stop_stream();
                return;
            }
        }

        if daemon.ui_visible() {
            emit_led(&daemon, LedSource::Stream, &colors, None, "snake", false);
        }

        if window.elapsed() >= Duration::from_secs(1) {
            let seconds = window.elapsed().as_secs_f32().max(0.001);
            let snapshot = status.lock().map(|mut guard| {
                guard.fps = window_frames as f32 / seconds;
                guard.length = engine.length();
                guard.steps_total += window_frames;
                guard.frames_total += window_frames;
                guard.packets_total += window_packets;
                guard.clone()
            });
            if let Ok(snapshot) = snapshot {
                publish(&daemon, &snapshot);
            }
            window = Instant::now();
            window_frames = 0;
            window_packets = 0;
        }

        next += period;
        let now = Instant::now();
        if next > now {
            thread::sleep(next - now);
        } else {
            next = now;
        }
    }

    let _ = client.stop_stream();
}

fn publish(daemon: &Daemon, status: &SnakeStatus) {
    daemon.publish(event::SNAKE_STATUS, status);
}

fn lock_snake(daemon: &Daemon) -> MutexGuard<'_, Option<SnakeSession>> {
    daemon
        .snake()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn read_status(status: &Mutex<SnakeStatus>) -> SnakeStatus {
    status
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

fn time_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    fn config() -> SnakeConfig {
        SnakeConfig {
            hue: 100,
            saturation: 255,
            initial_len: 3,
            seed: 1,
        }
    }

    #[test]
    fn idle_status_carries_the_default_fps() {
        let daemon = daemon();
        let status = status(&daemon);
        assert!(!status.running);
        assert_eq!(status.target_fps, DEFAULT_FPS);
        assert_eq!(status.mode, "full");
    }

    #[test]
    fn stop_without_a_session_is_harmless() {
        let daemon = daemon();
        assert!(!stop(&daemon).running);
        assert!(!running(&daemon));
    }

    #[test]
    fn fps_above_full_mode_is_rejected_before_touching_the_device() {
        let daemon = daemon();
        let error = start(&daemon, StreamMode::Full.max_fps() + 1, config()).expect_err("超上限");
        assert_eq!(error.code, "effect");
    }

    #[test]
    fn start_without_a_device_is_disconnected() {
        let daemon = daemon();
        let error = start(&daemon, DEFAULT_FPS, config()).expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }
}
