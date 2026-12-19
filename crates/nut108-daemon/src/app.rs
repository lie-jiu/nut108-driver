//! 守护进程的会话状态：连接表、订阅、可见性、灯色序号与设备会话。
//!
//! 所有可变字段都用短临界区的 `std::sync::Mutex` 保护——里面**不放** `await`，
//! 也不在持锁时做设备 I/O。设备调用一律先 clone 出 `RuntimeClient`、放开锁，
//! 拿到结果再回来更新缓存（见 `service/*`）。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nut108_core::Keycode;
use nut108_core::error::Error;
use nut108_core::keymap::KeyDiff;
use nut108_core::layout::KeyLayout;
use nut108_core::preview::PreviewLayout;
use nut108_core::types::{
    DeviceCapabilities, DeviceInfo, DeviceStatus, HsColor, Keymap, LightingState,
};
use nut108_ipc::api::{DaemonInfo, DeviceSummary, Role, SessionSnapshot};
use nut108_ipc::{ApiError, Outbox, PROTOCOL_VERSION};
use nut108_runtime::ReconnectPolicy;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::connect::data_dir as runtime_data_dir;
use nut108_runtime::lease::FileLease;
use nut108_runtime::paint_preset::PaintPresetStore;
use nut108_runtime::settings::{self as app_settings, AppSettings};
use nut108_runtime::{DeviceState, Snapshot};

use crate::diag;
use crate::service::rhythm::{LedPreviewSession, RhythmSession};
use crate::service::snake::SnakeSession;

/// 设备状态查询的缓存有效期。`0x2E` 每次要一次往返，界面 1 Hz 刷新没必要。
pub const STATUS_TTL: Duration = Duration::from_secs(2);

/// 一次设备会话；字段顺序即 drop 顺序，先停 actor 再放租约。
#[derive(Debug)]
pub struct DeviceSession {
    /// actor 客户端。
    pub client: RuntimeClient,
    /// actor 线程。
    pub actor: JoinHandle<()>,
    /// 事件转发线程。
    pub forwarder: Option<JoinHandle<()>>,
    /// 设备租约。
    pub lease: FileLease,
}

impl DeviceSession {
    /// 关闭会话：先停 actor（Drop 发 `Shutdown`），再等线程，最后放租约。
    pub fn close(self) {
        let Self {
            client,
            actor,
            forwarder,
            lease,
        } = self;
        drop(client);
        let _ = actor.join();
        if let Some(forwarder) = forwarder {
            let _ = forwarder.join();
        }
        drop(lease);
    }
}

/// 设备槽位：连接状态 + 镜像缓存。
///
/// 镜像缓存的唯一目的是「重开窗口不重读设备」：读 5 层键位在真机 USB 上要 2 s，
/// 2.4G 要 4 s。没有它，关窗真退出就会变成每次开窗的固定卡顿。
#[derive(Debug)]
pub struct DeviceSlot {
    /// `disconnected` / `connecting` / `ready` / `servicing`。
    pub state: String,
    /// 设备摘要。
    pub device: Option<DeviceSummary>,
    /// actor revision。
    pub revision: u64,
    /// 镜像缓存版本；每次写入 +1。
    pub mirror_rev: u64,
    /// 最近一次错误。
    pub last_error: Option<String>,
    /// 当前设备会话。
    pub session: Option<DeviceSession>,
    /// 键位镜像（5 层 × 147）。
    pub keymap: Option<Keymap>,
    /// 灯效镜像。
    pub lighting: Option<LightingState>,
    /// 4 个 RGB 记录的镜像。
    pub rgb: [Option<Vec<HsColor>>; 4],
    /// 休眠分钟镜像。
    pub sleep: Option<u8>,
    /// 设备状态镜像（带 TTL）。
    pub status: Option<(Instant, DeviceStatus)>,
    /// 能力集合镜像。
    pub capabilities: Option<DeviceCapabilities>,
}

impl Default for DeviceSlot {
    fn default() -> Self {
        Self {
            state: "disconnected".into(),
            device: None,
            revision: 0,
            mirror_rev: 0,
            last_error: None,
            session: None,
            keymap: None,
            lighting: None,
            rgb: std::array::from_fn(|_| None),
            sleep: None,
            status: None,
            capabilities: None,
        }
    }
}

impl DeviceSlot {
    fn bump(&mut self) {
        self.mirror_rev = self.mirror_rev.saturating_add(1);
    }

    /// 写入键位镜像。
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = Some(keymap);
        self.bump();
    }

    /// 写入灯效镜像。
    pub fn set_lighting(&mut self, lighting: LightingState) {
        self.lighting = Some(lighting);
        self.bump();
    }

    /// 写入某个 RGB 记录的镜像。
    pub fn set_rgb(&mut self, record: u8, colors: Vec<HsColor>) {
        if let Some(slot) = self.rgb.get_mut(usize::from(record)) {
            *slot = Some(colors);
            self.bump();
        }
    }

    /// 写入休眠镜像。
    pub fn set_sleep(&mut self, minutes: u8) {
        self.sleep = Some(minutes);
        self.bump();
    }

    /// 写回一层键位后修补镜像。
    ///
    /// 不重读整份键位（USB 2 s、2.4G 4 s）：写入时我们**知道**写了什么，
    /// 读回差异又给出了设备实际留下的值，两者合起来就是新的真相。
    ///
    /// 长度对不上时整块放弃——宁可让下次读键位走一次设备，也不能把镜像写歪。
    pub fn patch_layer(&mut self, layer: u8, keys: &[Keycode], diffs: &[KeyDiff]) {
        let Some(keymap) = self.keymap.as_mut() else {
            return;
        };
        let layers = usize::from(keymap.layers.max(1));
        let total = keymap.keycodes.len();
        if total == 0 || total % layers != 0 {
            self.keymap = None;
            self.bump();
            return;
        }
        let per_layer = total / layers;
        let start = usize::from(layer) * per_layer;
        if keys.len() != per_layer || start + per_layer > total {
            self.keymap = None;
            self.bump();
            return;
        }

        for (offset, keycode) in keys.iter().enumerate() {
            keymap.keycodes[start + offset] = keycode.raw();
        }
        // 读回不一致的格子以设备实际值为准。
        for diff in diffs {
            if let Some(cell) = keymap.keycodes.get_mut(start + usize::from(diff.cell)) {
                *cell = diff.actual.raw();
            }
        }
        self.bump();
    }

    /// 写入设备状态镜像。
    pub fn set_status(&mut self, status: DeviceStatus) {
        self.status = Some((Instant::now(), status));
        self.bump();
    }

    /// 写入能力镜像。
    pub fn set_capabilities(&mut self, capabilities: DeviceCapabilities) {
        self.capabilities = Some(capabilities);
        self.bump();
    }

    /// 清空全部镜像。断连、重连与显式断开都要走这里：
    /// 用户可能在 VIA / 官方页面里改过设备，旧缓存不可信。
    pub fn clear_mirror(&mut self) {
        self.keymap = None;
        self.lighting = None;
        self.rgb = std::array::from_fn(|_| None);
        self.sleep = None;
        self.status = None;
        self.capabilities = None;
        self.bump();
    }

    /// 取未过期的设备状态。
    #[must_use]
    pub fn fresh_status(&self) -> Option<DeviceStatus> {
        self.status
            .as_ref()
            .filter(|(at, _)| at.elapsed() < STATUS_TTL)
            .map(|(_, status)| *status)
    }
}

/// 一条已握手的连接。
#[derive(Debug)]
struct Conn {
    id: u64,
    role: Role,
    subs: Vec<String>,
    outbox: Outbox,
}

/// 守护进程全局状态。
pub struct Daemon {
    boot_id: String,
    version: String,
    pid: u32,
    started: Instant,
    portable: bool,
    data_dir: String,
    endpoint: String,
    layout: KeyLayout,
    /// compact 镜像帧的展开表（与固件常量对拍过）。
    preview: Arc<PreviewLayout>,
    slot: Mutex<DeviceSlot>,
    conns: Mutex<Vec<Conn>>,
    next_conn: AtomicU64,
    event_seq: AtomicU64,
    led_seq: AtomicU64,
    ui_visible: AtomicBool,
    ui_ever_attached: AtomicBool,
    settings: Mutex<AppSettings>,
    /// `settings.json` 的实际路径（便携模式在程序目录）。
    settings_path: std::path::PathBuf,
    /// 当前律动会话；`None` 表示未运行。
    rhythm: Mutex<Option<RhythmSession>>,
    /// 当前贪吃蛇会话；`None` 表示未运行。
    snake: Mutex<Option<SnakeSession>>,
    /// 当前固件灯效回读会话。
    led_preview: Mutex<Option<LedPreviewSession>>,
    presets: PaintPresetStore,
    shutdown: Box<dyn Fn() + Send + Sync>,
}

impl std::fmt::Debug for Daemon {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Daemon")
            .field("boot_id", &self.boot_id)
            .field("portable", &self.portable)
            .field("clients", &self.client_count())
            .finish_non_exhaustive()
    }
}

impl Daemon {
    /// 装配：解析布局、定位数据目录、打开上色预设存储与设置。
    ///
    /// `shutdown` 由平台层提供：Windows 走 `EventLoopProxy`，其余直接退出进程。
    pub fn new(
        version: impl Into<String>,
        portable: bool,
        endpoint: impl Into<String>,
        shutdown: Box<dyn Fn() + Send + Sync>,
    ) -> Result<Self, Error> {
        let parsed = nut108_core::layout::Nut108Layout::from_json(include_str!(
            "../../../fixtures/layout/nut108-layout.json"
        ))?;
        let preview = Arc::new(PreviewLayout::from_layout(&parsed)?);
        let layout = parsed.key_layout()?;

        let presets = if portable {
            PaintPresetStore::open_portable(&program_dir()?)?
        } else {
            PaintPresetStore::open_default()
        };

        let data_dir = runtime_data_dir();
        let settings_path = app_settings::settings_path(portable, &data_dir, &program_dir()?);
        let settings = app_settings::load(&settings_path);
        diag::info(format!(
            "设置：{}（律动 {} fps，启动模式 {:?}）",
            settings_path.display(),
            settings.rhythm.fps,
            settings.startup_mode
        ));

        Ok(Self {
            boot_id: boot_id(),
            version: version.into(),
            pid: std::process::id(),
            started: Instant::now(),
            portable,
            data_dir: data_dir.display().to_string(),
            endpoint: endpoint.into(),
            layout,
            preview,
            slot: Mutex::new(DeviceSlot::default()),
            conns: Mutex::new(Vec::new()),
            next_conn: AtomicU64::new(1),
            event_seq: AtomicU64::new(0),
            led_seq: AtomicU64::new(0),
            ui_visible: AtomicBool::new(false),
            ui_ever_attached: AtomicBool::new(false),
            settings: Mutex::new(settings),
            settings_path,
            rhythm: Mutex::new(None),
            snake: Mutex::new(None),
            led_preview: Mutex::new(None),
            presets,
            shutdown,
        })
    }

    /// 启动标识。
    #[must_use]
    pub fn boot_id(&self) -> &str {
        &self.boot_id
    }

    /// 版本号。
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// 是否便携模式。
    #[must_use]
    pub fn portable(&self) -> bool {
        self.portable
    }

    /// 数据目录。
    #[must_use]
    pub fn data_dir(&self) -> &str {
        &self.data_dir
    }

    /// 109 键布局。
    #[must_use]
    pub fn layout(&self) -> &KeyLayout {
        &self.layout
    }

    /// compact 镜像帧的展开表。
    #[must_use]
    pub fn preview(&self) -> &PreviewLayout {
        &self.preview
    }

    /// 律动会话槽位。**不得**在持锁时做阻塞设备 I/O 以外的长等待。
    pub fn rhythm(&self) -> &Mutex<Option<RhythmSession>> {
        &self.rhythm
    }

    /// 贪吃蛇会话槽位。
    pub fn snake(&self) -> &Mutex<Option<SnakeSession>> {
        &self.snake
    }

    /// 固件灯效回读会话槽位。
    pub fn led_preview(&self) -> &Mutex<Option<LedPreviewSession>> {
        &self.led_preview
    }

    /// 上色预设存储。
    #[must_use]
    pub fn presets(&self) -> &PaintPresetStore {
        &self.presets
    }

    /// 设置快照。
    #[must_use]
    pub fn settings(&self) -> AppSettings {
        self.settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 替换内存里的设置（落盘由调用方负责，顺序不能反：先落盘再改内存）。
    pub fn set_settings(&self, settings: AppSettings) {
        *self
            .settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = settings;
    }

    /// `settings.json` 路径。
    #[must_use]
    pub fn settings_path(&self) -> &std::path::Path {
        &self.settings_path
    }

    /// 设备槽位。调用方**不得**在持锁时做设备 I/O。
    pub fn slot(&self) -> MutexGuard<'_, DeviceSlot> {
        self.slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 取设备客户端；未连接时给稳定错误码 `disconnected`。
    pub fn client(&self) -> Result<RuntimeClient, ApiError> {
        self.slot()
            .session
            .as_ref()
            .map(|session| session.client.clone())
            .ok_or_else(ApiError::disconnected)
    }

    /// 是否已连接。
    #[must_use]
    pub fn has_session(&self) -> bool {
        self.slot().session.is_some()
    }

    /// 装入设备会话。
    pub fn install_session(&self, session: DeviceSession) {
        self.slot().session = Some(session);
    }

    /// 取出设备会话（调用方负责 `close()`）。
    pub fn take_session(&self) -> Option<DeviceSession> {
        self.slot().session.take()
    }

    /// 记录最近一次连接错误。
    pub fn set_last_error(&self, message: Option<String>) {
        self.slot().last_error = message;
    }

    /// 把 actor 的状态事件落到槽位并广播。
    ///
    /// 断连清镜像；**真的重新连上**也清镜像（设备可能被 VIA 改过）。
    ///
    /// 注意别把「写事务往返」当重连：一次写会走 `ready → servicing → ready`，
    /// 如果在 `servicing → ready` 时清镜像，刚写进去的键位就会被自己的清理逻辑
    /// 丢掉（实测：`apply_layer` 之后 `cache.keymap` 变成 `null`）。
    pub fn apply_snapshot(&self, snapshot: Snapshot) {
        {
            let mut slot = self.slot();
            let previous = slot.state.clone();
            slot.revision = snapshot.revision.get();
            slot.state = state_text(snapshot.state).to_string();
            slot.device = snapshot.device.as_ref().map(summary_of);
            match snapshot.state {
                DeviceState::Disconnected => slot.clear_mirror(),
                DeviceState::Ready
                    if matches!(previous.as_str(), "disconnected" | "connecting") =>
                {
                    slot.clear_mirror();
                }
                _ => {}
            }
        }
        self.publish(nut108_ipc::api::event::DEVICE_STATE, &snapshot);
    }

    /// 登记一条连接，返回连接号。
    pub fn register(&self, role: Role, outbox: Outbox) -> u64 {
        let id = self.next_conn.fetch_add(1, Ordering::Relaxed);
        self.conns().push(Conn {
            id,
            role,
            subs: Vec::new(),
            outbox,
        });
        if role.is_singleton() {
            self.ui_ever_attached.store(true, Ordering::Release);
        }
        id
    }

    /// 注销连接。写泵会因所有 `Outbox` 克隆释放而退出。
    pub fn unregister(&self, id: u64) {
        let mut conns = self.conns();
        conns.retain(|conn| conn.id != id);
        if !conns.iter().any(|conn| conn.role.is_singleton()) {
            // 最后一个界面退出：立刻关掉灯色帧与回读。否则守护进程仍以为窗口
            // 在看着，会按 30 fps 组镜像帧、回读线程也会继续每 33 ms 读 130 颗灯
            // ——关窗后最不该发生的事。新窗口连上后由 `ui.set_visible` 重新打开。
            self.ui_visible.store(false, Ordering::Release);
        }
    }

    /// 设置订阅列表。
    pub fn subscribe(&self, id: u64, events: Vec<String>) {
        if let Some(conn) = self.conns().iter_mut().find(|conn| conn.id == id) {
            conn.subs = events;
        }
    }

    /// 握手后修正连接角色。登记时还不知道对端是谁，先按 CLI 记。
    pub fn set_role(&self, id: u64, role: Role) {
        if let Some(conn) = self.conns().iter_mut().find(|conn| conn.id == id) {
            conn.role = role;
        }
        if role.is_singleton() {
            self.ui_ever_attached.store(true, Ordering::Release);
        }
    }

    /// 窗口可见性。不可见时不组灯色帧。
    pub fn set_visible(&self, visible: bool) {
        self.ui_visible.store(visible, Ordering::Release);
    }

    /// 窗口是否可见（决定灯色帧要不要组包）。
    #[must_use]
    pub fn ui_visible(&self) -> bool {
        self.ui_visible.load(Ordering::Acquire)
    }

    /// 除 `except` 之外的另一条界面连接。
    #[must_use]
    pub fn other_ui(&self, except: u64) -> Option<u64> {
        self.conns()
            .iter()
            .find(|conn| conn.id != except && conn.role.is_singleton())
            .map(|conn| conn.id)
    }

    /// 除 `except` 之外是否还有界面连着（用于界面单实例仲裁）。
    #[must_use]
    pub fn has_other_ui(&self, except: u64) -> bool {
        self.other_ui(except).is_some()
    }

    /// 通知所有界面连接「服务要退出了」，返回通知到的连接数。
    ///
    /// 故意**绕过订阅表**：界面订阅的是业务事件，这条控制事件必须无条件下发。
    /// 少了它，界面会在 500 ms 后把刚退掉的守护进程重新拉起来——用户点了托盘
    /// 「退出」，托盘图标过一会又冒出来，就是这么来的。
    pub fn announce_quit(&self) -> usize {
        let frame = match nut108_ipc::Frame::event(
            nut108_ipc::api::event::QUITTING,
            self.next_event_seq(),
            &(),
        ) {
            Ok(frame) => frame,
            Err(_) => return 0,
        };
        let mut notified = 0;
        for conn in self.conns().iter() {
            if conn.role.is_singleton() && conn.outbox.send_event(frame.clone()) {
                notified += 1;
            }
        }
        notified
    }

    /// 给指定连接投递一个事件（用于 `ui.focus`）。
    pub fn send_to(&self, id: u64, event: &str) -> bool {
        let frame = match nut108_ipc::Frame::event(event, self.next_event_seq(), &()) {
            Ok(frame) => frame,
            Err(_) => return false,
        };
        self.conns()
            .iter()
            .find(|conn| conn.id == id)
            .is_some_and(|conn| conn.outbox.send_event(frame))
    }

    /// 广播事件。只有显式订阅过的连接会收到。
    pub fn publish<T: serde::Serialize>(&self, event: &str, data: &T) {
        // 没人订阅就直接返回：界面关掉后律动线程仍会 10 Hz 推状态，
        // 先序列化再发现「没有接收方」是白烧 CPU。
        let subscribed = self
            .conns()
            .iter()
            .any(|conn| conn.subs.iter().any(|name| name == event));
        if !subscribed {
            return;
        }
        let seq = self.next_event_seq();
        let Ok(frame) = nut108_ipc::Frame::event(event, seq, data) else {
            return;
        };
        for conn in self.conns().iter() {
            if conn.subs.iter().any(|name| name == event) {
                // 队列满时丢新帧：状态类事件靠下一次快照收敛，不能阻塞广播方。
                conn.outbox.send_event(frame.clone());
            }
        }
    }

    /// 广播灯色帧。既要订阅了 `led-frame`，也要窗口可见。
    pub fn publish_led(&self, led: &nut108_ipc::LedFrame) {
        if !self.ui_visible.load(Ordering::Acquire) {
            return;
        }
        let seq = self.led_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let mut led = led.clone();
        led.seq = seq;
        let frame = nut108_ipc::Frame::led(&led);
        for conn in self.conns().iter() {
            if conn
                .subs
                .iter()
                .any(|name| name == nut108_ipc::api::event::LED_FRAME)
            {
                conn.outbox.send_led(frame.clone());
            }
        }
    }

    /// 当前灯色帧水位。
    #[must_use]
    pub fn led_seq(&self) -> u64 {
        self.led_seq.load(Ordering::Relaxed)
    }

    /// 会话快照。
    ///
    /// 律动/回读状态在**拿槽位锁之前**取：`start_rhythm` 的锁序是
    /// 「先 rhythm 再 slot」，这里若反过来就会死锁。
    #[must_use]
    pub fn snapshot(&self) -> SessionSnapshot {
        let rhythm_running = crate::service::rhythm::rhythm_running(self);
        let led_preview = crate::service::rhythm::led_preview_running(self);
        let led_seq = self.led_seq();
        let ui_attached = self.ui_attached();
        let recovering = self.ui_ever_attached.load(Ordering::Acquire);

        let slot = self.slot();
        SessionSnapshot {
            boot_id: self.boot_id.clone(),
            protocol: PROTOCOL_VERSION,
            version: self.version.clone(),
            pid: self.pid,
            portable: self.portable,
            data_dir: self.data_dir.clone(),
            device_state: slot.state.clone(),
            device: slot.device.clone(),
            revision: slot.revision,
            mirror_rev: slot.mirror_rev,
            rhythm_running,
            led_preview,
            led_seq,
            ui_attached,
            recovering,
            last_error: slot.last_error.clone(),
        }
    }

    /// 诊断信息。
    #[must_use]
    pub fn info(&self) -> DaemonInfo {
        DaemonInfo {
            boot_id: self.boot_id.clone(),
            pid: self.pid,
            version: self.version.clone(),
            uptime_ms: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            clients: self.client_count(),
            portable: self.portable,
            data_dir: self.data_dir.clone(),
            endpoint: self.endpoint.clone(),
        }
    }

    /// 是否有界面连着。
    #[must_use]
    pub fn ui_attached(&self) -> bool {
        self.conns().iter().any(|conn| conn.role.is_singleton())
    }

    /// 连接数。
    #[must_use]
    pub fn client_count(&self) -> usize {
        self.conns().len()
    }

    /// 请求退出。由平台层决定怎么结束进程。
    pub fn request_shutdown(&self) {
        (self.shutdown)();
    }

    /// 事件序号。界面据此丢弃乱序帧。
    pub fn next_event_seq(&self) -> u64 {
        self.event_seq.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn conns(&self) -> MutexGuard<'_, Vec<Conn>> {
        self.conns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// 起一个线程把 actor 的状态事件转发成 IPC 事件。
pub fn spawn_forwarder(
    daemon: Arc<Daemon>,
    events: std::sync::mpsc::Receiver<Snapshot>,
) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("nut108d-events".into())
        .spawn(move || {
            loop {
                match events.recv_timeout(Duration::from_millis(500)) {
                    Ok(snapshot) => daemon.apply_snapshot(snapshot),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .ok()
}

/// 设备状态 → 前端用的 kebab-case 串（与 `DeviceState` 的 serde 表示一致）。
fn state_text(state: DeviceState) -> &'static str {
    match state {
        DeviceState::Disconnected => "disconnected",
        DeviceState::Connecting => "connecting",
        DeviceState::Ready => "ready",
        DeviceState::Servicing => "servicing",
    }
}

/// 设备信息 → 顶栏摘要。
fn summary_of(info: &DeviceInfo) -> DeviceSummary {
    DeviceSummary {
        name: info.product_name.clone(),
        firmware: info.firmware_version.clone(),
        transport: None,
    }
}

/// 便携模式的程序目录。
pub fn program_dir() -> Result<std::path::PathBuf, Error> {
    let exe = std::env::current_exe()
        .map_err(|error| Error::Io(format!("取可执行文件路径失败: {error}")))?;
    exe.parent()
        .map(std::path::PathBuf::from)
        .ok_or_else(|| Error::Io("可执行文件没有父目录".into()))
}

/// 重连策略：1 s 轮询 + 2 s 只读心跳，与界面时代一致。
#[must_use]
pub const fn reconnect_policy() -> ReconnectPolicy {
    ReconnectPolicy::desktop()
}

/// 启动标识：纳秒时间戳 + 进程号。不引 uuid，够用且不会撞。
fn boot_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{:x}-{:x}", nanos, std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nut108_core::types::{ConnectionKind, ModuleState, Transport};

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[test]
    fn new_daemon_starts_disconnected() {
        let snapshot = daemon().snapshot();
        assert_eq!(snapshot.device_state, "disconnected");
        assert!(snapshot.device.is_none());
        assert!(!snapshot.ui_attached);
    }

    #[test]
    fn layout_has_109_keys() {
        assert_eq!(daemon().layout().keys.len(), 109);
    }

    #[test]
    fn mirror_bumps_revision_on_every_write() {
        let daemon = daemon();
        let before = daemon.snapshot().mirror_rev;
        daemon.slot().set_sleep(30);
        let after = daemon.snapshot().mirror_rev;
        assert_eq!(after, before + 1);
        assert_eq!(daemon.slot().sleep, Some(30));
    }

    #[test]
    fn clear_mirror_drops_every_cached_value() {
        let daemon = daemon();
        {
            let mut slot = daemon.slot();
            slot.set_sleep(10);
            slot.set_rgb(0, vec![HsColor { h: 1, s: 2 }]);
            slot.clear_mirror();
        }
        let slot = daemon.slot();
        assert!(slot.sleep.is_none());
        assert!(slot.rgb.iter().all(Option::is_none));
    }

    #[test]
    fn status_cache_expires() {
        let status = DeviceStatus {
            battery: 80,
            connection: ConnectionKind::Usb,
            bluetooth_channel: None,
            transport: Transport::Usb,
            module: ModuleState::None,
            charging: false,
            full: false,
            srgb_active: false,
            compact: false,
            levels_valid: false,
        };
        let mut slot = DeviceSlot::default();
        slot.set_status(status);
        assert!(slot.fresh_status().is_some());

        // 把时间戳往前推，模拟过期。
        slot.status = Some((
            Instant::now() - STATUS_TTL - Duration::from_millis(1),
            status,
        ));
        assert!(slot.fresh_status().is_none());
    }

    #[test]
    fn unregister_drops_the_connection() {
        let daemon = daemon();
        let (outbox, _reader) = Outbox::pair();
        let id = daemon.register(Role::Ui, outbox);
        assert_eq!(daemon.client_count(), 1);
        assert!(daemon.ui_attached());
        daemon.unregister(id);
        assert_eq!(daemon.client_count(), 0);
    }

    #[test]
    fn announce_quit_only_targets_ui_connections() {
        let daemon = daemon();
        let (ui, _ui_reader) = Outbox::pair();
        let (cli, _cli_reader) = Outbox::pair();
        daemon.register(Role::Ui, ui);
        daemon.register(Role::Cli, cli);
        // 只有一个界面连接：恰好通知一次，CLI/诊断连接不该收到。
        assert_eq!(daemon.announce_quit(), 1);
    }

    #[test]
    fn last_ui_leaving_turns_visibility_off() {
        let daemon = daemon();
        let (first, _a) = Outbox::pair();
        let (second, _b) = Outbox::pair();
        let first_id = daemon.register(Role::Ui, first);
        let second_id = daemon.register(Role::Ui, second);
        daemon.set_visible(true);

        // 还留着一个界面：可见性不能被顺带关掉。
        daemon.unregister(first_id);
        assert!(daemon.ui_visible(), "还有界面连着时不该停帧");

        // 最后一个界面退出：组帧与 `0x2D` 回读都必须停。
        daemon.unregister(second_id);
        assert!(!daemon.ui_visible(), "最后一个界面退出后必须停止组帧");
    }

    #[test]
    fn duplicate_ui_is_detected_but_cli_is_not() {
        let daemon = daemon();
        let (first, _a) = Outbox::pair();
        let (second, _b) = Outbox::pair();
        let (cli, _c) = Outbox::pair();
        let ui = daemon.register(Role::Ui, first);
        let cli_id = daemon.register(Role::Cli, cli);
        assert!(daemon.has_other_ui(cli_id));
        assert!(!daemon.has_other_ui(ui));
        let _ = daemon.register(Role::Ui, second);
    }

    #[test]
    fn recovering_turns_true_after_first_ui() {
        let daemon = daemon();
        assert!(!daemon.snapshot().recovering);
        let (outbox, _reader) = Outbox::pair();
        let id = daemon.register(Role::Ui, outbox);
        daemon.unregister(id);
        assert!(daemon.snapshot().recovering);
    }

    #[test]
    fn client_without_session_is_disconnected() {
        let error = daemon().client().expect_err("未连接");
        assert_eq!(error.code, "disconnected");
    }

    fn slot_with_two_layers() -> DeviceSlot {
        let mut slot = DeviceSlot::default();
        slot.set_keymap(Keymap {
            layers: 2,
            rows: 1,
            cols: 2,
            keycodes: vec![1, 2, 3, 4],
        });
        slot
    }

    #[test]
    fn patch_layer_rewrites_only_the_target_layer() {
        let mut slot = slot_with_two_layers();
        let before = slot.mirror_rev;
        slot.patch_layer(1, &[Keycode::new(9), Keycode::new(8)], &[]);

        let keymap = slot.keymap.expect("镜像还在");
        assert_eq!(keymap.keycodes, vec![1, 2, 9, 8]);
        assert_eq!(slot.mirror_rev, before + 1, "写回必须让 mirror_rev 前进");
    }

    #[test]
    fn patch_layer_trusts_the_device_readback_over_what_we_wrote() {
        let mut slot = slot_with_two_layers();
        // 写了 9 但设备读回是 7：镜像必须记 7，否则界面显示的和设备不一致。
        slot.patch_layer(
            0,
            &[Keycode::new(9), Keycode::new(9)],
            &[KeyDiff {
                cell: 0,
                expected: Keycode::new(9),
                actual: Keycode::new(7),
            }],
        );

        let keymap = slot.keymap.expect("镜像还在");
        assert_eq!(keymap.keycodes, vec![7, 9, 3, 4]);
    }

    #[test]
    fn patch_layer_drops_the_cache_when_the_shape_disagrees() {
        let mut slot = slot_with_two_layers();
        // 长度对不上（这里只有 1 格）：宁可下次读设备，也不能把镜像写歪。
        slot.patch_layer(0, &[Keycode::new(9)], &[]);
        assert!(slot.keymap.is_none());
    }

    #[test]
    fn patch_layer_without_cache_is_a_no_op() {
        let mut slot = DeviceSlot::default();
        slot.patch_layer(0, &[Keycode::new(1)], &[]);
        assert!(slot.keymap.is_none());
    }

    fn snapshot(state: DeviceState) -> Snapshot {
        Snapshot {
            device: None,
            state,
            revision: nut108_runtime::Revision::initial(),
        }
    }

    #[test]
    fn write_transaction_does_not_wipe_the_mirror() {
        let daemon = daemon();
        // 先连上，再读一次键位。
        daemon.apply_snapshot(snapshot(DeviceState::Ready));
        daemon.slot().set_keymap(Keymap {
            layers: 1,
            rows: 1,
            cols: 2,
            keycodes: vec![1, 2],
        });

        // 写事务：ready → servicing → ready。
        daemon.apply_snapshot(snapshot(DeviceState::Servicing));
        daemon.apply_snapshot(snapshot(DeviceState::Ready));

        assert!(
            daemon.slot().keymap.is_some(),
            "写事务往返不该清掉镜像——那会把刚写进去的键位一起丢掉"
        );
    }

    #[test]
    fn reconnecting_from_disconnected_still_clears_the_mirror() {
        let daemon = daemon();
        daemon.apply_snapshot(snapshot(DeviceState::Ready));
        daemon.slot().set_sleep(30);
        daemon.apply_snapshot(snapshot(DeviceState::Disconnected));
        daemon.apply_snapshot(snapshot(DeviceState::Connecting));
        daemon.apply_snapshot(snapshot(DeviceState::Ready));
        assert!(daemon.slot().sleep.is_none(), "重新连上必须重读设备");
    }

    #[test]
    fn led_frames_are_dropped_while_the_window_is_hidden() {
        let daemon = daemon();
        let frame = nut108_ipc::LedFrame {
            seq: 0,
            source: nut108_ipc::LedSource::Stream,
            at_ms: 1,
            clear: false,
            mode: "compact".into(),
            levels: None,
            colors: vec![[1, 2, 3]; 130],
        };

        // 窗口不可见时连序号都不该推进：组包与 IPC 全白烧。
        daemon.publish_led(&frame);
        assert_eq!(daemon.led_seq(), 0);

        daemon.set_visible(true);
        daemon.publish_led(&frame);
        assert_eq!(daemon.led_seq(), 1);
    }

    #[test]
    fn snapshot_reports_the_running_rhythm_and_preview() {
        let daemon = daemon();
        let idle = daemon.snapshot();
        assert!(!idle.rhythm_running);
        assert!(!idle.led_preview);
    }
}
