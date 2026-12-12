//! 主机侧贪吃蛇灯效：AI 在 109 键图上自动玩，按全量 130 灯推流。
//!
//! 与律动同构：会话槽位在 `Daemon` 里，线程用 `AtomicBool` 停止；停止顺序固定
//! 为 join → `0x26` → 清屏，避免线程在清屏后又补一帧。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(target_os = "linux")]
use std::fs::{self, File, OpenOptions};
#[cfg(target_os = "linux")]
use std::io::{ErrorKind, Read};
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;

use nut108_core::snake::{SnakeConfig, SnakeEffect};
use nut108_ipc::api::event;
use nut108_ipc::{ApiError, LedSource};
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::stream::StreamMode;
use serde::Serialize;

use crate::app::Daemon;
use crate::diag;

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
    /// 物理按键旁路线程；Windows 或打开失败时为空。
    keys: Vec<JoinHandle<()>>,
    status: Arc<Mutex<SnakeStatus>>,
    /// 与推流线程共享：用户点键放苹果时直接改游戏状态。
    engine: Arc<Mutex<SnakeEffect>>,
}

impl SnakeSession {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        for keys in self.keys.drain(..) {
            let _ = keys.join();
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
    // 物理按键旁路（Linux）：读一次当前键位表，把 HID usage 反查成逻辑灯。
    // 读失败不影响游戏，只是退回「窗口前台按键 / 鼠标点键帽」。
    let led_map = match client.read_keymap() {
        Ok(keymap) => Some(build_led_map(daemon.layout(), &keymap)),
        Err(error) => {
            diag::info(format!("贪吃蛇读键位表失败，物理按键旁路关闭：{error}"));
            None
        }
    };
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
    let engine = Arc::new(Mutex::new(engine));
    let status = Arc::new(Mutex::new(initial.clone()));
    let stop = Arc::new(AtomicBool::new(false));
    let args = LoopArgs {
        daemon: daemon.clone(),
        client: client.clone(),
        fps,
        stop: stop.clone(),
        status: status.clone(),
        engine: engine.clone(),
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

    let keys = led_map
        .map(|map| spawn_key_listeners(map, engine.clone(), stop.clone()))
        .unwrap_or_default();
    *guard = Some(SnakeSession {
        stop,
        thread: Some(thread),
        keys,
        status,
        engine,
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

/// 用户点击某颗键：把苹果放到这颗键上。宽键、孤立键或蛇身占用的键会被拒绝。
pub fn set_food(daemon: &Daemon, led: u8) -> Result<(), ApiError> {
    let guard = lock_snake(daemon);
    let Some(session) = guard.as_ref() else {
        return Err(ApiError::new("effect", "贪吃蛇未运行"));
    };
    let mut engine = session
        .engine
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if engine.set_food_led(led) {
        Ok(())
    } else {
        Err(ApiError::new(
            "effect",
            format!("{led} 号键不在贪吃蛇网格里，或已被蛇身占用"),
        ))
    }
}

/// Linux `input_event.code` / Windows VKey 转换后的 HID usage → 逻辑灯。
pub(super) type LedMap = [Option<u8>; 256];

/// HID usage（QMK 基础键码）→ Linux `input_event.code`。
///
/// 只覆盖 NUT108 上会出现的键；映射来源是内核 `hid-input` 的固定表。
#[cfg(target_os = "linux")]
fn hid_to_evdev(usage: u16) -> Option<u16> {
    Some(match usage {
        0x04 => 30,
        0x05 => 48,
        0x06 => 46,
        0x07 => 32,
        0x08 => 18,
        0x09 => 33,
        0x0a => 34,
        0x0b => 35,
        0x0c => 23,
        0x0d => 36,
        0x0e => 37,
        0x0f => 38,
        0x10 => 50,
        0x11 => 49,
        0x12 => 24,
        0x13 => 25,
        0x14 => 16,
        0x15 => 19,
        0x16 => 31,
        0x17 => 20,
        0x18 => 22,
        0x19 => 47,
        0x1a => 17,
        0x1b => 45,
        0x1c => 21,
        0x1d => 44,
        0x1e => 2,
        0x1f => 3,
        0x20 => 4,
        0x21 => 5,
        0x22 => 6,
        0x23 => 7,
        0x24 => 8,
        0x25 => 9,
        0x26 => 10,
        0x27 => 11,
        0x28 => 28,
        0x29 => 1,
        0x2a => 14,
        0x2b => 15,
        0x2c => 57,
        0x2d => 12,
        0x2e => 13,
        0x2f => 26,
        0x30 => 27,
        0x31 => 43,
        0x33 => 39,
        0x34 => 40,
        0x35 => 41,
        0x36 => 51,
        0x37 => 52,
        0x38 => 53,
        0x39 => 58,
        0x3a..=0x43 => 59 + (usage - 0x3a),
        0x44 => 87,
        0x45 => 88,
        0x46 => 99,
        0x47 => 70,
        0x48 => 119,
        0x49 => 110,
        0x4a => 102,
        0x4b => 104,
        0x4c => 111,
        0x4d => 107,
        0x4e => 109,
        0x4f => 106,
        0x50 => 105,
        0x51 => 108,
        0x52 => 103,
        0x53 => 69,
        0x54 => 98,
        0x55 => 55,
        0x56 => 74,
        0x57 => 78,
        0x58 => 96,
        0x59 => 79,
        0x5a => 80,
        0x5b => 81,
        0x5c => 75,
        0x5d => 76,
        0x5e => 77,
        0x5f => 71,
        0x60 => 72,
        0x61 => 73,
        0x62 => 82,
        0x63 => 83,
        0x64 => 86,
        0x65 => 127,
        0xe0 => 29,
        0xe1 => 42,
        0xe2 => 56,
        0xe3 => 125,
        0xe4 => 97,
        0xe5 => 54,
        0xe6 => 100,
        0xe7 => 126,
        _ => return None,
    })
}

/// 用设备当前键位表把 HID usage 反查成逻辑灯。
///
/// Linux 侧的按键是 evdev code，Windows 侧直接是 HID usage，所以索引口径不同。
fn build_led_map(
    layout: &nut108_core::layout::KeyLayout,
    keymap: &nut108_core::types::Keymap,
) -> LedMap {
    let mut map = [None; 256];
    for key in &layout.keys {
        let cell = key.matrix_cell.get() as usize;
        let Some(&code) = keymap.keycodes.get(cell) else {
            continue;
        };
        if code == 0 || code > 0xFF {
            continue;
        }
        #[cfg(target_os = "linux")]
        let index = {
            let Some(evdev) = hid_to_evdev(code as u16) else {
                continue;
            };
            evdev as usize
        };
        #[cfg(not(target_os = "linux"))]
        let index = code as usize;
        if let Some(slot) = map.get_mut(index) {
            *slot = Some(key.logical_led.get() as u8);
        }
    }
    map
}

/// Linux `input_event`：64 位下 timeval 16 字节 + type/code/value 8 字节。
#[cfg(target_os = "linux")]
const EVENT_SIZE: usize = 24;
#[cfg(target_os = "linux")]
const EV_KEY: u16 = 0x01;
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0x800;

/// 起后台线程读 `/dev/input/event*`，不依赖窗口焦点。
#[cfg(target_os = "linux")]
fn spawn_key_listeners(
    map: LedMap,
    engine: Arc<Mutex<SnakeEffect>>,
    stop: Arc<AtomicBool>,
) -> Vec<JoinHandle<()>> {
    match thread::Builder::new()
        .name("nut108-snake-keys".into())
        .spawn(move || key_loop(map, engine, stop))
    {
        Ok(handle) => {
            diag::info("贪吃蛇物理按键监听已启动（后台读 /dev/input，不需要窗口前台）");
            vec![handle]
        }
        Err(error) => {
            diag::info(format!("贪吃蛇物理按键监听线程启动失败：{error}"));
            Vec::new()
        }
    }
}

#[cfg(windows)]
fn spawn_key_listeners(
    map: LedMap,
    engine: Arc<Mutex<SnakeEffect>>,
    stop: Arc<AtomicBool>,
) -> Vec<JoinHandle<()>> {
    let on_key: nut108_wininput::OnKey = Arc::new(move |led| {
        engine
            .lock()
            .map(|mut engine| engine.set_food_led(led))
            .unwrap_or(false)
    });
    let log: nut108_wininput::Log = Arc::new(|line: &str| diag::info(line));
    nut108_wininput::spawn(map, on_key, log, stop)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn spawn_key_listeners(
    _map: LedMap,
    _engine: Arc<Mutex<SnakeEffect>>,
    _stop: Arc<AtomicBool>,
) -> Vec<JoinHandle<()>> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn key_loop(map: LedMap, engine: Arc<Mutex<SnakeEffect>>, stop: Arc<AtomicBool>) {
    let mut files: Vec<File> = Vec::new();
    let mut mods = 0u8;
    let mut buf = [0u8; EVENT_SIZE * 64];
    let mut warned = false;
    while !stop.load(Ordering::Acquire) {
        if files.is_empty() {
            files = open_event_files();
            if files.is_empty() {
                if !warned {
                    diag::info(
                        "贪吃蛇物理按键监听等待 /dev/input 权限（装 udev 规则后自动生效，无需重启）",
                    );
                    warned = true;
                }
                thread::sleep(Duration::from_millis(800));
                continue;
            }
            diag::info(format!(
                "贪吃蛇物理按键监听已连接 {} 个键盘事件设备",
                files.len()
            ));
        }
        let mut any = false;
        let mut broken = false;
        for file in &mut files {
            loop {
                match file.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        any = true;
                        handle_events(&buf[..n], &map, &engine, &mut mods);
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(error) => {
                        diag::info(format!("贪吃蛇物理按键读取中断：{error}"));
                        broken = true;
                        break;
                    }
                }
            }
            if broken {
                break;
            }
        }
        if broken {
            files.clear();
        }
        if !any {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

#[cfg(target_os = "linux")]
fn handle_events(buf: &[u8], map: &LedMap, engine: &Arc<Mutex<SnakeEffect>>, mods: &mut u8) {
    for chunk in buf.chunks_exact(EVENT_SIZE) {
        let kind = u16::from_ne_bytes([chunk[16], chunk[17]]);
        if kind != EV_KEY {
            continue;
        }
        let code = u16::from_ne_bytes([chunk[18], chunk[19]]);
        let value = i32::from_ne_bytes([chunk[20], chunk[21], chunk[22], chunk[23]]);
        if let Some(bit) = modifier_bit(code) {
            match value {
                1 => *mods |= bit,
                0 => *mods &= !bit,
                _ => {}
            }
            continue;
        }
        // Ctrl/Alt/Gui 组合留给系统与快捷键；Shift 不挡。
        if value == 1 && *mods == 0 {
            if let Some(&Some(led)) = map.get(code as usize) {
                if let Ok(mut engine) = engine.lock() {
                    if engine.set_food_led(led) {
                        diag::info(format!("贪吃蛇物理键放苹果：led {led}"));
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn modifier_bit(code: u16) -> Option<u8> {
    Some(match code {
        29 => 1,   // LEFTCTRL
        97 => 2,   // RIGHTCTRL
        56 => 4,   // LEFTALT
        100 => 8,  // RIGHTALT
        125 => 16, // LEFTMETA
        126 => 32, // RIGHTMETA
        _ => return None,
    })
}

/// 找 NUT108 的键盘事件节点（主键盘与复合键盘），排除鼠标/消费控制/系统控制。
#[cfg(target_os = "linux")]
fn open_event_files() -> Vec<File> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/input") else {
        return files;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let node = name.to_string_lossy();
        if !node.starts_with("event") {
            continue;
        }
        let Ok(uevent) = fs::read_to_string(entry.path().join("device/uevent")) else {
            continue;
        };
        if !input_uevent_is_nut108_keyboard(&uevent) {
            continue;
        }
        let path = format!("/dev/input/{node}");
        match OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(&path)
        {
            Ok(file) => files.push(file),
            Err(_) => {}
        }
    }
    files
}

#[cfg(target_os = "linux")]
fn input_uevent_is_nut108_keyboard(uevent: &str) -> bool {
    let mut nut108 = false;
    let mut keyboard = true;
    for line in uevent.lines() {
        if let Some(value) = line.strip_prefix("PRODUCT=") {
            let mut parts = value.split('/');
            let (Some(_bus), Some(vendor), Some(product)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return false;
            };
            nut108 = u16::from_str_radix(vendor, 16) == Ok(nut108_core::protocol::VENDOR_ID)
                && u16::from_str_radix(product, 16) == Ok(nut108_core::protocol::PRODUCT_ID);
        } else if let Some(value) = line.strip_prefix("NAME=") {
            let label = value.trim_matches('"');
            keyboard = !label.contains("Mouse")
                && !label.contains("Consumer")
                && !label.contains("System");
        }
    }
    nut108 && keyboard
}

struct LoopArgs {
    daemon: Arc<Daemon>,
    client: RuntimeClient,
    fps: u8,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<SnakeStatus>>,
    engine: Arc<Mutex<SnakeEffect>>,
}

fn snake_loop(args: LoopArgs) {
    let LoopArgs {
        daemon,
        client,
        fps,
        stop,
        status,
        engine,
    } = args;
    let period = Duration::from_millis(1000 / u64::from(fps));
    let mut next = Instant::now();
    let mut window = Instant::now();
    let mut window_frames = 0u64;
    let mut window_packets = 0u64;

    while !stop.load(Ordering::Acquire) {
        let (colors, length) = {
            let mut engine = engine
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            engine.step();
            (engine.render(), engine.length())
        };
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
                guard.length = length;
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

    #[cfg(target_os = "linux")]
    #[test]
    fn hid_usage_maps_to_linux_keycode() {
        assert_eq!(hid_to_evdev(0x04), Some(30)); // A
        assert_eq!(hid_to_evdev(0x1a), Some(17)); // W
        assert_eq!(hid_to_evdev(0x1e), Some(2)); // 1
        assert_eq!(hid_to_evdev(0x28), Some(28)); // Enter
        assert_eq!(hid_to_evdev(0x3a), Some(59)); // F1
        assert_eq!(hid_to_evdev(0x45), Some(88)); // F12
        assert_eq!(hid_to_evdev(0x52), Some(103)); // Up
        assert_eq!(hid_to_evdev(0xe5), Some(54)); // RShift
        assert_eq!(hid_to_evdev(0x02), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn input_uevent_matches_keyboards_only() {
        let main = "PRODUCT=3/342d/e554/111\nNAME=\"LEKU NUT108\"\n";
        assert!(input_uevent_is_nut108_keyboard(main));
        let extra = "PRODUCT=3/342d/e554/111\nNAME=\"LEKU NUT108 Keyboard\"\n";
        assert!(input_uevent_is_nut108_keyboard(extra));
        let mouse = "PRODUCT=3/342d/e554/111\nNAME=\"LEKU NUT108 Mouse\"\n";
        assert!(!input_uevent_is_nut108_keyboard(mouse));
        let other = "PRODUCT=3/046d/c547/111\nNAME=\"Logitech USB Receiver\"\n";
        assert!(!input_uevent_is_nut108_keyboard(other));
    }

    #[test]
    fn stop_without_a_session_is_harmless() {
        let daemon = daemon();
        assert!(!stop(&daemon).running);
        assert!(!running(&daemon));
    }

    #[test]
    fn placing_food_without_a_session_is_rejected() {
        let daemon = daemon();
        let error = set_food(&daemon, 20).expect_err("未运行");
        assert_eq!(error.code, "effect");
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
