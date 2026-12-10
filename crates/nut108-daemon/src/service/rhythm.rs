//! 音乐律动与固件灯效回读。
//!
//! 线程模型：每个会话一条 OS 线程。WASAPI 的 `read_block` 是阻塞的，放进
//! tokio 会占死 worker（守护进程只开两个），所以线程与 RPC 完全解耦：
//!
//! ```text
//! RPC ── start/pause/resume/stop ──► Mutex<Option<RhythmSession>>
//!                                        │  stop/pause 两个 AtomicBool
//!                                        ▼
//!                                   nut108-rhythm 线程
//!                                   采集 → 分析 → stream_frame → 镜像帧
//! ```
//!
//! 状态变化经 `publish(RHYTHM_STATUS)` 广播，灯色帧走 `publish_led`（二进制帧，
//! 30 fps 用 JSON 会把 390 B 撑到 1.6 KB）。窗口不可见时 `publish_led` 直接丢弃，
//! 前端看不见就没必要付 IPC 与 GPU 的代价。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nut108_ipc::api::event;
use nut108_ipc::{ApiError, LedFrame, LedSource};
use serde::Serialize;

use crate::app::Daemon;

#[cfg(target_os = "linux")]
use nut108_audio::pulse::PulseLoopback as Backend;
/// 采集后端。
///
/// 两个平台的接口面**同名同形**（`open` / `list_render_devices` /
/// `default_render_device_id` / `device_id` / `Capture`），所以下面整条采集循环
/// 只认这个别名，一行平台判断都不用写。macOS 没有后端（`Backend` 未定义），
/// 与 v0.3 的现状一致：律动只在 Windows / Linux 可用。
#[cfg(windows)]
use nut108_audio::wasapi::WasapiLoopback as Backend;

/// 律动状态（前端 `RhythmStatus` 的逐字段契约）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RhythmStatus {
    /// 是否有一路律动会话（暂停时仍为 `true`）。
    pub running: bool,
    /// 暂停保持：采集线程继续排空缓冲，但不发 HID 帧。
    pub paused: bool,
    /// `compact` / `full`。
    pub mode: String,
    /// 目标帧率（来自设置）。
    pub target_fps: u8,
    /// 最近一秒实际发送帧率；暂停/停止为 0。
    pub fps: f32,
    /// 最近一秒 HID 包率；暂停/停止为 0。
    pub packets_per_second: f32,
    /// 当前采集的输出设备描述。
    pub device: Option<String>,
    /// 最近一帧的 21 段电平（0–255，与 `0x2B` 同口径）。
    pub levels: [u8; 21],
    /// 本次会话累计发送的帧数。
    pub frames_total: u64,
    /// 本次会话累计发送的 HID 帧数。
    pub packets_total: u64,
    /// 停止原因；正常停止为 `None`。
    pub error: Option<String>,
}

impl Default for RhythmStatus {
    fn default() -> Self {
        Self {
            running: false,
            paused: false,
            mode: "compact".into(),
            target_fps: 30,
            fps: 0.0,
            packets_per_second: 0.0,
            device: None,
            levels: [0; 21],
            frames_total: 0,
            packets_total: 0,
            error: None,
        }
    }
}

/// 可选的输出回环设备。
#[derive(Debug, Clone, Serialize)]
pub struct RhythmDeviceInfo {
    /// 友好名，按名字精确匹配打开。
    pub name: String,
    /// 端点 ID。
    pub id: String,
    /// 是否为系统默认输出。
    pub is_default: bool,
}

/// 一个正在运行的律动线程。
#[derive(Debug)]
pub struct RhythmSession {
    /// 停止标志。
    stop: Arc<AtomicBool>,
    /// 暂停标志：线程仍排空 WASAPI，但不发 HID 帧。
    pause: Arc<AtomicBool>,
    /// 采集 + 推流线程。
    thread: Option<JoinHandle<()>>,
    /// 线程回写、RPC 读取的状态。
    status: Arc<Mutex<RhythmStatus>>,
}

impl RhythmSession {
    /// 通知线程停止并等待退出（不负责 `0x26`，由调用方在持有设备会话时发）。
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// 一个正在运行的固件灯色回读线程。
#[derive(Debug)]
pub struct LedPreviewSession {
    /// 停止标志。
    stop: Arc<AtomicBool>,
    /// 回读线程。
    thread: Option<JoinHandle<()>>,
}

impl LedPreviewSession {
    /// 通知线程停止，**不 join**。
    ///
    /// 调用方可能正持着 `led_preview` 锁跑在 tokio worker 上，而回读线程最坏
    /// 情况卡在一次 130 颗 `0x2D` 读里（设备被写命令占用时能到数秒）。在这里
    /// join 会把整条连接的处理堵住。句柄丢弃即 detach：线程下一轮看到停止标志
    /// 就退出，退出前还会再查一次标志，不会补一帧把画布重新点亮。
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.thread.take();
    }
}

/// 当前律动状态；没有会话时返回带目标帧率的空闲态。
pub fn status(daemon: &Daemon) -> RhythmStatus {
    let idle = RhythmStatus {
        target_fps: daemon.settings().rhythm.fps,
        ..RhythmStatus::default()
    };
    let Ok(guard) = daemon.rhythm().lock() else {
        return idle;
    };
    match guard.as_ref() {
        Some(session) => read_status(&session.status),
        None => idle,
    }
}

/// 开始音乐律动。已暂停的会话再次调用视为恢复，不会重复开一路采集。
pub fn start(daemon: &Arc<Daemon>) -> Result<RhythmStatus, ApiError> {
    if super::snake::running(daemon) {
        return Err(ApiError::new("device-busy", "贪吃蛇运行中不能启动律动"));
    }
    let settings = daemon.settings();
    settings.validate().map_err(ApiError::from)?;
    let config = nut108_audio::AudioConfig {
        fps: settings.rhythm.fps,
        gain: settings.rhythm.gain,
        desat: settings.rhythm.desat,
        tilt_db: settings.rhythm.tilt_db,
        floor: settings.rhythm.floor,
        peak: settings.rhythm.peak,
    };
    config
        .validate()
        .map_err(|error| ApiError::new("audio", error.to_string()))?;
    let device_name = settings.rhythm.device.clone();

    let mut guard = lock_rhythm(daemon);
    if let Some(existing) = guard.as_ref() {
        let current = read_status(&existing.status);
        if current.running {
            if current.paused {
                existing.pause.store(false, Ordering::Release);
                let resumed = RhythmStatus {
                    paused: false,
                    ..current
                };
                *lock_status(&existing.status) = resumed.clone();
                publish(daemon, &resumed);
                return Ok(resumed);
            }
            return Ok(current);
        }
    }
    // 线程可能因音频错误已退出但会话还在；先回收再重启。
    if let Some(mut stale) = guard.take() {
        stale.stop();
    }

    let client = daemon.client()?;
    // 律动与 0x2D 回读互斥：停掉回读线程再接管推流。
    stop_led_preview(daemon);
    let plan = client.start_stream(true).map_err(ApiError::from)?;
    if config.fps > plan.mode.max_fps() {
        let _ = client.stop_stream();
        return Err(ApiError::new(
            "audio",
            format!(
                "{:?} 模式上限 {} fps，设置 {}",
                plan.mode,
                plan.mode.max_fps(),
                config.fps
            ),
        ));
    }

    let initial = RhythmStatus {
        running: true,
        paused: false,
        mode: mode_name(plan.mode).to_owned(),
        target_fps: config.fps,
        fps: 0.0,
        packets_per_second: 0.0,
        device: None,
        levels: [0; 21],
        frames_total: 0,
        packets_total: 0,
        error: None,
    };
    let status = Arc::new(Mutex::new(initial.clone()));
    publish(daemon, &initial);

    let stop = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    let args = LoopArgs {
        daemon: daemon.clone(),
        client,
        plan,
        config,
        device_name,
        stop: stop.clone(),
        pause: pause.clone(),
        status: status.clone(),
    };
    let thread = thread::Builder::new()
        .name("nut108-rhythm".into())
        .spawn(move || rhythm_loop(args))
        .map_err(|error| ApiError::new("internal", format!("启动律动线程失败：{error}")))?;

    *guard = Some(RhythmSession {
        stop,
        pause,
        thread: Some(thread),
        status,
    });
    Ok(initial)
}

/// 暂停：采集线程继续排空 WASAPI，但不发 HID 帧，键盘保持最后一帧。
pub fn pause(daemon: &Daemon) -> RhythmStatus {
    let guard = lock_rhythm(daemon);
    let Some(session) = guard.as_ref() else {
        return idle_status(daemon);
    };
    session.pause.store(true, Ordering::Release);
    let status = RhythmStatus {
        paused: true,
        fps: 0.0,
        packets_per_second: 0.0,
        levels: [0; 21],
        ..read_status(&session.status)
    };
    *lock_status(&session.status) = status.clone();
    publish(daemon, &status);
    status
}

/// 恢复：清掉暂停标志，推流循环在下一轮重置统计窗口。
pub fn resume(daemon: &Daemon) -> RhythmStatus {
    let guard = lock_rhythm(daemon);
    let Some(session) = guard.as_ref() else {
        return idle_status(daemon);
    };
    session.pause.store(false, Ordering::Release);
    let status = RhythmStatus {
        paused: false,
        fps: 0.0,
        packets_per_second: 0.0,
        ..read_status(&session.status)
    };
    *lock_status(&session.status) = status.clone();
    publish(daemon, &status);
    status
}

/// 停止音乐律动并交还固件灯效。
pub fn stop(daemon: &Arc<Daemon>) -> RhythmStatus {
    let taken = {
        let mut guard = lock_rhythm(daemon);
        guard.take()
    };
    let mut idle = idle_status(daemon);
    if let Some(mut session) = taken {
        session.stop();
        idle = RhythmStatus {
            running: false,
            paused: false,
            fps: 0.0,
            packets_per_second: 0.0,
            levels: [0; 21],
            ..read_status(&session.status)
        };
    }
    if let Ok(client) = daemon.client() {
        // 线程已在上面 join；这里发 0x26。重复调用是幂等的。
        let _ = client.stop_stream();
    }
    publish(daemon, &idle);
    publish_clear_frame(daemon);
    idle
}

/// 开启固件灯效预览（只读 `0x2D`，不写设备）。律动运行时拒绝。
pub fn start_led_preview(daemon: &Arc<Daemon>) -> Result<(), ApiError> {
    if rhythm_running(daemon) {
        return Err(ApiError::new("device-busy", "律动运行中不能回读灯色"));
    }
    if super::snake::running(daemon) {
        return Err(ApiError::new("device-busy", "贪吃蛇运行中不能回读灯色"));
    }
    let client = daemon.client()?;
    stop_led_preview(daemon);

    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_daemon = daemon.clone();
    let thread = thread::Builder::new()
        .name("nut108-led-preview".into())
        .spawn(move || led_preview_loop(thread_daemon, thread_stop, client))
        .map_err(|error| ApiError::new("internal", format!("启动灯色预览失败：{error}")))?;

    *lock_led_preview(daemon) = Some(LedPreviewSession {
        stop,
        thread: Some(thread),
    });
    Ok(())
}

/// 关闭固件灯效预览（幂等）。
pub fn stop_led_preview(daemon: &Daemon) {
    let taken = {
        let mut guard = lock_led_preview(daemon);
        guard.take()
    };
    if let Some(mut session) = taken {
        session.stop();
    }
}

/// 预览线程是否还在跑（重启后恢复 UI 开关）。
pub fn led_preview_running(daemon: &Daemon) -> bool {
    lock_led_preview(daemon).is_some()
}

/// 律动会话是否存在（暂停也算在跑）。
pub fn rhythm_running(daemon: &Daemon) -> bool {
    lock_rhythm(daemon).is_some()
}

/// 枚举可选的输出回环设备。没有采集后端的平台返回 `audio` 错误，由 UI 禁用选择器。
pub fn devices() -> Result<Vec<RhythmDeviceInfo>, ApiError> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let devices = Backend::list_render_devices()
            .map_err(|error| ApiError::new("audio", error.to_string()))?;
        Ok(devices
            .into_iter()
            .map(|device| RhythmDeviceInfo {
                name: device.name,
                id: device.id,
                is_default: device.is_default,
            })
            .collect())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err(ApiError::new("audio", "音乐律动仅支持 Windows 与 Linux"))
    }
}

// ---- 内部 ----

fn lock_rhythm(daemon: &Daemon) -> MutexGuard<'_, Option<RhythmSession>> {
    daemon
        .rhythm()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn lock_led_preview(daemon: &Daemon) -> MutexGuard<'_, Option<LedPreviewSession>> {
    daemon
        .led_preview()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn lock_status(status: &Mutex<RhythmStatus>) -> MutexGuard<'_, RhythmStatus> {
    status
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 读一份状态快照。`RhythmStatus` 只有几十字节，克隆比借守卫简单。
fn read_status(status: &Mutex<RhythmStatus>) -> RhythmStatus {
    lock_status(status).clone()
}

fn idle_status(daemon: &Daemon) -> RhythmStatus {
    RhythmStatus {
        target_fps: daemon.settings().rhythm.fps,
        ..RhythmStatus::default()
    }
}

fn publish(daemon: &Daemon, status: &RhythmStatus) {
    daemon.publish(event::RHYTHM_STATUS, status);
}

/// 发一帧全黑，清掉键盘与 21 段前灯；失败留给下一帧正常错误路径处理。
#[cfg(any(windows, target_os = "linux"))]
fn send_blank(
    client: &nut108_runtime::actor::RuntimeClient,
    plan: nut108_runtime::stream::StreamPlan,
) {
    let colors = vec![[0u8, 0, 0]; plan.mode.led_count()];
    let _ = client.stream_frame(colors, Some([0u8; 21]));
}

fn mode_name(mode: nut108_runtime::stream::StreamMode) -> &'static str {
    match mode {
        nut108_runtime::stream::StreamMode::Compact => "compact",
        nut108_runtime::stream::StreamMode::Full => "full",
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 发一帧灯色镜像。窗口不可见时由 `publish_led` 丢弃。
pub(crate) fn emit_led(
    daemon: &Daemon,
    source: LedSource,
    colors: &[[u8; 3]],
    levels: Option<[u8; 21]>,
    mode: &str,
    clear: bool,
) {
    daemon.publish_led(&LedFrame {
        seq: 0,
        source,
        at_ms: now_ms(),
        clear,
        mode: mode.to_owned(),
        levels,
        colors: colors.to_vec(),
    });
}

/// 停止/断连时清掉预览，避免旧帧留在画布上。
pub(crate) fn publish_clear_frame(daemon: &Daemon) {
    emit_led(
        daemon,
        LedSource::Stream,
        &[[0u8; 3]; 130],
        Some([0u8; 21]),
        "effect",
        true,
    );
}

/// 固件灯效回读的帧间隔：USB 追 30 fps，2.4G 受 dongle 吞吐限制仍是 1 Hz。
const LED_PREVIEW_PERIOD_USB: Duration = Duration::from_millis(33);
const LED_PREVIEW_PERIOD_WIRELESS: Duration = Duration::from_millis(1000);
/// 回读错误时的最长间隔：连续失败要退让，别把 actor 占满。
const LED_PREVIEW_PERIOD_MAX: Duration = Duration::from_millis(500);
/// 读色流水线窗口：真机 USB 实测 8 包在途仍 0 掉包，整帧 26 ms。
const LED_PREVIEW_WINDOW: u8 = 8;

/// 固件效果回读线程：USB 约 30 fps、2.4G 约 1 Hz，律动/隐藏窗口时让路。
///
/// 节拍按**绝对时间**推进：读帧本身的 26–30 ms 算进周期，不再「读完再睡满
/// 一整个周期」—— 旧写法把整帧固定压到 5–7 fps。读失败时周期翻倍退让到
/// [`LED_PREVIEW_PERIOD_MAX`]，成功一帧立刻回到目标帧率。
fn led_preview_loop(
    daemon: Arc<Daemon>,
    stop: Arc<AtomicBool>,
    client: nut108_runtime::actor::RuntimeClient,
) {
    use nut108_runtime::DeviceState;

    let (period, window) = match client.device_status() {
        Ok(status) if status.transport == nut108_core::types::Transport::Wireless => {
            (LED_PREVIEW_PERIOD_WIRELESS, 1)
        }
        _ => (LED_PREVIEW_PERIOD_USB, LED_PREVIEW_WINDOW),
    };
    let mut interval = period;
    let mut next = Instant::now();

    while !stop.load(Ordering::Acquire) {
        if !daemon.ui_visible() || rhythm_running(&daemon) {
            thread::sleep(Duration::from_millis(100));
            next = Instant::now();
            continue;
        }
        let snapshot = client
            .snapshot()
            .unwrap_or_else(|_| nut108_runtime::Snapshot::disconnected());
        if snapshot.state != DeviceState::Ready {
            thread::sleep(Duration::from_millis(200));
            next = Instant::now();
            interval = period;
            continue;
        }
        match client.read_all_led_colors_pipelined(window) {
            Ok(colors) if colors.len() == 130 => {
                // 停止标志可能刚在读帧期间置位：此时不能再发帧，否则前端已经
                // `clearLiveFrame` 的画布会被这一帧重新点亮。
                if stop.load(Ordering::Acquire) {
                    break;
                }
                emit_led(&daemon, LedSource::Readback, &colors, None, "effect", false);
                interval = period;
            }
            _ => {
                interval = (interval * 2).min(LED_PREVIEW_PERIOD_MAX);
            }
        }
        next += interval;
        if next <= Instant::now() {
            // 落后太多（读帧超周期）就不要追帧，从当前时间重新起拍。
            next = Instant::now();
        }
        sleep_until(next, &stop);
    }
}

/// 分段睡眠：2.4G 的 1 s 周期下也要能及时看到停止标志。
fn sleep_until(deadline: Instant, stop: &AtomicBool) {
    loop {
        if stop.load(Ordering::Acquire) {
            return;
        }
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(50)));
    }
}

/// 律动线程的启动参数：字段多，打包传入。
struct LoopArgs {
    daemon: Arc<Daemon>,
    client: nut108_runtime::actor::RuntimeClient,
    plan: nut108_runtime::stream::StreamPlan,
    config: nut108_audio::AudioConfig,
    device_name: Option<String>,
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    status: Arc<Mutex<RhythmStatus>>,
}

fn rhythm_loop(args: LoopArgs) {
    let LoopArgs {
        daemon,
        client,
        plan,
        config,
        device_name,
        stop,
        pause,
        status,
    } = args;

    use nut108_audio::Capture;
    use nut108_runtime::stream::StreamMode;

    let set_device = |description: String| {
        if let Ok(mut guard) = status.lock() {
            guard.device = Some(description);
            let snapshot = guard.clone();
            drop(guard);
            publish(&daemon, &snapshot);
        }
    };

    let update = |running: bool, fps: f32, pps: f32, error: Option<String>| {
        if let Ok(mut guard) = status.lock() {
            guard.running = running;
            guard.fps = fps;
            guard.packets_per_second = pps;
            guard.error = error;
            let snapshot = guard.clone();
            drop(guard);
            publish(&daemon, &snapshot);
        }
    };

    // 21 段电平每 100 ms 推一次给 UI；比逐帧发事件轻，肉眼仍是实时的。
    let mut last_level_emit = Instant::now();
    // 镜像帧节流到 30 fps；HID 推流本身不受影响，前端不 setState 只看 buffer。
    let mut last_frame_emit = Instant::now();
    // full 模式镜像的复用缓冲：每帧 clear 后重填，避免 30 fps 下反复分配。
    let mut mirror_buf: Vec<[u8; 3]> =
        Vec::with_capacity(usize::from(nut108_core::protocol::LOGICAL_LED_COUNT));
    let name = mode_name(plan.mode);

    let mut emit_levels = |levels: [u8; 21]| {
        let now = Instant::now();
        if now.duration_since(last_level_emit) < Duration::from_millis(100) {
            return;
        }
        last_level_emit = now;
        if let Ok(mut guard) = status.lock() {
            guard.levels = levels;
            let snapshot = guard.clone();
            drop(guard);
            publish(&daemon, &snapshot);
        }
    };

    let open = || -> Result<(Backend, nut108_audio::Processor), String> {
        let capture = Backend::open(device_name.as_deref()).map_err(|error| error.to_string())?;
        let processor =
            nut108_audio::Processor::new(capture.sample_rate(), capture.channels(), config)
                .map_err(|error| error.to_string())?;
        Ok((capture, processor))
    };

    let (mut capture, mut processor) = match open() {
        Ok(pair) => pair,
        Err(error) => {
            update(false, 0.0, 0.0, Some(error));
            let _ = client.stop_stream();
            return;
        }
    };
    let mut device_id = capture.device_id().to_string();
    set_device(capture.description());

    let mut window = Instant::now();
    let mut last_device_check = Instant::now();
    let mut last_audio = Instant::now();
    let mut cleared = false;
    let mut window_frames = 0u64;
    let mut window_packets = 0u64;
    let mut was_paused = false;

    while !stop.load(Ordering::Acquire) {
        // 显式选了设备就锁定它；只有「跟随默认输出」才在切换端点时自动重开。
        if device_name.is_none() && last_device_check.elapsed() >= Duration::from_millis(500) {
            last_device_check = Instant::now();
            if let Ok(current) = Backend::default_render_device_id()
                && current != device_id
            {
                // 先清屏，避免旧端点最后一帧留在前灯；再换到新默认输出。
                send_blank(&client, plan);
                cleared = true;
                if let Ok((new_capture, new_processor)) = open() {
                    device_id = new_capture.device_id().to_string();
                    set_device(new_capture.description());
                    capture = new_capture;
                    processor = new_processor;
                    last_audio = Instant::now();
                    update(true, 0.0, 0.0, None);
                }
                window = Instant::now();
                window_frames = 0;
                window_packets = 0;
            }
        }

        let paused = pause.load(Ordering::Acquire);
        if paused != was_paused {
            // 暂停/恢复都重置统计窗口，暂停期间包/s 保持 0。
            was_paused = paused;
            window = Instant::now();
            window_frames = 0;
            window_packets = 0;
            cleared = false;
        }
        if paused {
            // 继续排空 WASAPI，避免回环缓冲溢出；但不分析、不发 HID，键盘保留最后一帧。
            let _ = capture.read_block();
            thread::sleep(Duration::from_millis(6));
            continue;
        }

        let block = match capture.read_block() {
            Ok(block) => block,
            Err(error) => {
                // 设备被拔掉/端点失效：清屏，半秒后下一轮重试打开同一个设备。
                send_blank(&client, plan);
                update(true, 0.0, 0.0, Some(error.to_string()));
                thread::sleep(Duration::from_millis(500));
                if let Ok((new_capture, new_processor)) = open() {
                    device_id = new_capture.device_id().to_string();
                    set_device(new_capture.description());
                    capture = new_capture;
                    processor = new_processor;
                    last_audio = Instant::now();
                }
                continue;
            }
        };
        if block.is_empty() {
            if last_audio.elapsed() >= Duration::from_secs(1) && !cleared {
                // 没有活动音频会话或流已失效：主动黑一帧，避免固件把上次前灯颜色留住。
                send_blank(&client, plan);
                cleared = true;
                update(true, 0.0, 0.0, None);
                window = Instant::now();
                window_frames = 0;
                window_packets = 0;
            }
            continue;
        }
        last_audio = Instant::now();
        cleared = false;

        let analyzed = match processor.push_interleaved(&block) {
            Ok(frames) => frames,
            Err(error) => {
                update(false, 0.0, 0.0, Some(error.to_string()));
                break;
            }
        };
        for frame in analyzed {
            emit_levels(frame.levels);
            let colors = if plan.mode == StreamMode::Compact {
                frame.colors.to_vec()
            } else {
                nut108_audio::full_colors(&frame)
            };
            let levels = (plan.mode == StreamMode::Compact).then_some(frame.levels);

            // 镜像自己发出的帧：compact 按固件 rank 规则展开成 130 颗，
            // full 已经是 130 颗（整列同亮，不套 rising 遮罩）。
            //
            // 窗口不可见时连展开都不做：`publish_led` 虽然会丢弃，但 `expand_stream`
            // 与 `full_colors` 已经跑完，30 fps 下的 CPU 白烧。关窗后律动照常推 HID，
            // 只是不再为没人看的画布组帧。
            if daemon.ui_visible() && last_frame_emit.elapsed() >= Duration::from_millis(33) {
                last_frame_emit = Instant::now();
                if plan.mode == StreamMode::Compact {
                    // expand_stream 返回 `[[u8;3]; 130]` 栈数组，直接借用即可。
                    let mirror = daemon.preview().expand_stream(&frame.levels, &frame.colors);
                    emit_led(&daemon, LedSource::Stream, &mirror, levels, name, false);
                } else {
                    // 与 `nut108_audio::full_colors` 同序：先 109 颗键（按 KEY_BAND），
                    // 再 21 颗锚点；复用缓冲只清空不重新分配。
                    mirror_buf.clear();
                    mirror_buf.extend(
                        nut108_audio::KEY_BAND
                            .iter()
                            .map(|band| frame.colors[*band]),
                    );
                    mirror_buf.extend_from_slice(&frame.colors);
                    emit_led(&daemon, LedSource::Stream, &mirror_buf, levels, name, false);
                }
            }

            match client.stream_frame(colors, levels) {
                Ok(writes) => {
                    window_frames += 1;
                    window_packets += writes as u64;
                    if let Ok(mut guard) = status.lock() {
                        guard.frames_total += 1;
                        guard.packets_total += writes as u64;
                    }
                }
                Err(error) => {
                    update(false, 0.0, 0.0, Some(error.to_string()));
                    let _ = client.stop_stream();
                    return;
                }
            }
        }
        if window.elapsed() >= Duration::from_secs(1) {
            let seconds = window.elapsed().as_secs_f32().max(0.001);
            update(
                true,
                window_frames as f32 / seconds,
                window_packets as f32 / seconds,
                None,
            );
            window = Instant::now();
            window_frames = 0;
            window_packets = 0;
        }
    }

    let _ = client.stop_stream();
    update(false, 0.0, 0.0, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[test]
    fn idle_status_carries_the_configured_target_fps() {
        let daemon = daemon();
        let status = status(&daemon);
        assert!(!status.running);
        assert!(!status.paused);
        assert_eq!(status.target_fps, daemon.settings().rhythm.fps);
        assert_eq!(status.levels, [0; 21]);
    }

    #[test]
    fn pause_and_resume_without_a_session_are_harmless() {
        let daemon = daemon();
        assert!(!pause(&daemon).running);
        assert!(!resume(&daemon).running);
        assert!(!stop(&daemon).running);
    }

    #[test]
    fn stop_led_preview_is_idempotent() {
        let daemon = daemon();
        stop_led_preview(&daemon);
        stop_led_preview(&daemon);
        assert!(!led_preview_running(&daemon));
    }

    #[tokio::test]
    async fn start_without_a_device_is_disconnected() {
        let daemon = daemon();
        let error = start(&daemon).expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }

    #[tokio::test]
    async fn led_preview_without_a_device_is_disconnected() {
        let daemon = daemon();
        let error = start_led_preview(&daemon).expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }
}
