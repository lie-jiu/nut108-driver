//! Tauri 命令层：JS 只发意图与草稿，这里翻译成 runtime 请求。
//!
//! 所有写设备命令都在**用户确认之后**才被前端调用；命令本身不再二次确认
//! （CLI 有 stderr 提示，GUI 有弹窗）。事件带 revision，前端据此丢弃旧快照。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::keycode_table::{BASIC_KEYCODES, EXTENDED_KEYCODES};
use nut108_core::keymap::KeyDiff;
use nut108_core::layout::KeyLayout;
use nut108_core::macros::{MacroAction, MacroSet};
use nut108_core::types::{
    ArrowLightAction, DeviceCapabilities, DeviceStatus, HsColor, Keymap, LightingState, Transport,
};
use nut108_runtime::Snapshot;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::apply::{
    ApplyPlan, ApplyProgress, ApplyReport, StageStatus, WriteStage, capture_profile,
};
use nut108_runtime::connect::{connect_reconnecting, data_dir};
use nut108_runtime::profile_store::{DeviceScope, ImportOutcome, Profile, ProfileSummary};
use nut108_runtime::{DeviceState, ReconnectPolicy};

use crate::autostart;
use crate::settings::AppSettings;
use crate::state::{
    AppState, DeviceSession, LedFrame, LedFrameSource, LedPreviewSession, RhythmSession,
    RhythmStatus,
};

/// 命令层错误：稳定 code + 中文消息。
#[derive(Debug, Serialize)]
pub struct ApiError {
    /// 稳定错误码（与 `nut108_core::Error::code()` 一致）。
    pub code: &'static str,
    /// 给人看的消息。
    pub message: String,
}

impl ApiError {
    /// 新建。
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<Error> for ApiError {
    fn from(error: Error) -> Self {
        Self {
            code: error.code(),
            message: error.to_string(),
        }
    }
}

/// 命令返回值。
pub type ApiResult<T> = std::result::Result<T, ApiError>;

fn lock<T>(mutex: &Mutex<T>) -> ApiResult<MutexGuard<'_, T>> {
    mutex
        .lock()
        .map_err(|_| ApiError::new("internal", "状态锁被污染，请重启应用"))
}

fn disconnected() -> ApiError {
    ApiError::new("disconnected", "未连接设备")
}

fn with_client<T>(
    state: &AppState,
    action: impl FnOnce(&RuntimeClient) -> Result<T>,
) -> ApiResult<T> {
    let guard = lock(&state.session)?;
    let session = guard.as_ref().ok_or_else(disconnected)?;
    Ok(action(&session.client)?)
}

fn snapshot_of(state: &AppState) -> Snapshot {
    let Ok(guard) = state.session.lock() else {
        return Snapshot::disconnected();
    };
    let Some(session) = guard.as_ref() else {
        return Snapshot::disconnected();
    };
    session
        .client
        .snapshot()
        .unwrap_or_else(|_| Snapshot::disconnected())
}

async fn run_blocking<T, F>(action: F) -> ApiResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> ApiResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(action)
        .await
        .map_err(|error| ApiError::new("internal", format!("后台任务失败: {error}")))?
}

/// 启动时一次性拿全：快照、布局、方案列表、键码表。
#[derive(Debug, Serialize)]
pub struct Bootstrap {
    /// 设备快照。
    pub snapshot: Snapshot,
    /// 应用版本。
    pub version: String,
    /// 109 键布局。
    pub layout: KeyLayout,
    /// 已保存方案。
    pub profiles: Vec<ProfileSummary>,
    /// 损坏方案（已隔离）。
    pub broken_profiles: Vec<String>,
    /// 是否便携模式。
    pub portable: bool,
    /// 最近一次连接错误。
    pub last_error: Option<String>,
    /// 键码目录（选择器用）。
    pub keycodes: Vec<KeycodeEntry>,
    /// 数据目录（方案与备份所在）。
    pub data_dir: String,
    /// M7 设置（律动调参 / 自启 / 启动模式）。
    pub settings: AppSettings,
}

/// 键码目录项。
#[derive(Debug, Clone, Serialize)]
pub struct KeycodeEntry {
    /// 原始键码。
    pub raw: u16,
    /// 显示名。
    pub name: String,
    /// 分类：special / basic / extended / layer / macro / custom。
    pub category: &'static str,
}

/// 方案列表结果。
#[derive(Debug, Serialize)]
pub struct ProfileListing {
    /// 可用方案。
    pub profiles: Vec<ProfileSummary>,
    /// 损坏文件说明。
    pub broken: Vec<String>,
}

/// 应用结果 + 备份路径。
#[derive(Debug, Serialize)]
pub struct ApplyOutcome {
    /// 逐阶段结果。
    pub report: ApplyReport,
    /// 应用前自动备份。
    pub backup_path: Option<String>,
}

/// 宏视图。
#[derive(Debug, Serialize)]
pub struct MacroView {
    /// 宏条数上限。
    pub count: u8,
    /// 容量（字节）。
    pub capacity: u16,
    /// 已用字节。
    pub used: usize,
    /// 每条宏的动作。
    pub macros: Vec<Vec<MacroActionDto>>,
    /// 解析失败时的提示。
    pub warning: Option<String>,
}

/// 宏动作（前端编辑用）。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MacroActionDto {
    /// 点按。
    Tap {
        /// 键码。
        keycode: u16,
    },
    /// 按下。
    Down {
        /// 键码。
        keycode: u16,
    },
    /// 抬起。
    Up {
        /// 键码。
        keycode: u16,
    },
    /// 延迟。
    Delay {
        /// 毫秒。
        ms: u16,
    },
}

impl MacroActionDto {
    fn to_action(&self) -> MacroAction {
        match *self {
            Self::Tap { keycode } => MacroAction::Tap(Keycode::new(keycode)),
            Self::Down { keycode } => MacroAction::Down(Keycode::new(keycode)),
            Self::Up { keycode } => MacroAction::Up(Keycode::new(keycode)),
            Self::Delay { ms } => MacroAction::Delay(ms),
        }
    }

    fn from_action(action: MacroAction) -> Self {
        match action {
            MacroAction::Tap(key) => Self::Tap { keycode: key.raw() },
            MacroAction::Down(key) => Self::Down { keycode: key.raw() },
            MacroAction::Up(key) => Self::Up { keycode: key.raw() },
            MacroAction::Delay(ms) => Self::Delay { ms },
        }
    }
}

/// `write-failed` 事件载荷。
#[derive(Debug, Clone, Serialize)]
pub struct WriteFailed {
    /// 失败阶段。
    pub stage: WriteStage,
    /// 原因。
    pub message: String,
    /// 是否可能已部分写入。
    pub may_have_partially_written: bool,
    /// 设备是否已经发生变化。
    pub device_updated: bool,
}

#[tauri::command]
pub fn get_bootstrap(state: State<'_, AppState>) -> ApiResult<Bootstrap> {
    let app = state.inner();
    let listing = app.profiles.list().map_err(ApiError::from)?;
    let last_error = lock(&app.last_error)?.clone();
    let mut settings = lock(&app.settings)?.clone();
    // 用户可能手动删过注册表启动项；以实际状态为准，避免 UI 显示不一致。
    settings.autostart = autostart::is_enabled().unwrap_or(settings.autostart);
    Ok(Bootstrap {
        snapshot: snapshot_of(app),
        version: env!("CARGO_PKG_VERSION").to_string(),
        layout: (*app.layout).clone(),
        profiles: listing.profiles,
        broken_profiles: listing
            .broken
            .iter()
            .map(|broken| format!("{}：{}", broken.path.display(), broken.reason))
            .collect(),
        portable: app.portable,
        last_error,
        keycodes: catalog_entries(),
        data_dir: app.profiles.root().parent().map_or_else(
            || app.profiles.root().display().to_string(),
            |path| path.display().to_string(),
        ),
        settings,
    })
}

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> ApiResult<Snapshot> {
    Ok(snapshot_of(state.inner()))
}

#[tauri::command]
pub fn get_layout(state: State<'_, AppState>) -> ApiResult<KeyLayout> {
    Ok((*state.layout).clone())
}

#[tauri::command]
pub fn keycode_catalog() -> ApiResult<Vec<KeycodeEntry>> {
    Ok(catalog_entries())
}

#[tauri::command]
pub async fn connect_device(app: AppHandle, state: State<'_, AppState>) -> ApiResult<Snapshot> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        {
            let guard = lock(&app_state.session)?;
            if let Some(session) = guard.as_ref() {
                return Ok(session.client.snapshot()?);
            }
        }
        match connect_reconnecting(ReconnectPolicy::desktop()) {
            Ok(connection) => {
                let mut client = connection.client;
                let snapshot = client.snapshot()?;
                let forwarder = client
                    .take_events()
                    .map(|events| spawn_forwarder(&app, events));
                let mut guard = lock(&app_state.session)?;
                *guard = Some(DeviceSession {
                    client,
                    actor: connection.handle,
                    forwarder,
                    lease: connection.lease,
                });
                *lock(&app_state.last_error)? = None;
                Ok(snapshot)
            }
            Err(error) => {
                *lock(&app_state.last_error)? = Some(error.to_string());
                Err(error.into())
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn disconnect_device(app: AppHandle, state: State<'_, AppState>) -> ApiResult<Snapshot> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        app_state.stop_rhythm();
        emit_idle_led_frame(&app, &app_state);
        let taken = { lock(&app_state.session)?.take() };
        if let Some(session) = taken {
            session.close();
        }
        Ok(Snapshot::disconnected())
    })
    .await
}

#[tauri::command]
pub async fn read_keymap(state: State<'_, AppState>) -> ApiResult<Keymap> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, RuntimeClient::read_keymap)).await
}

#[tauri::command]
pub async fn apply_layer(
    app: AppHandle,
    state: State<'_, AppState>,
    layer: u8,
    keys: Vec<u16>,
) -> ApiResult<Vec<KeyDiff>> {
    let app_state = state.inner().clone();
    let diffs = run_blocking(move || {
        let keycodes = keys.into_iter().map(Keycode::new).collect::<Vec<_>>();
        with_client(&app_state, |client| client.write_layer(layer, keycodes))
    })
    .await?;
    let _ = app.emit(
        "keymap-updated",
        serde_json::json!({ "layer": layer, "mismatches": diffs.len() }),
    );
    Ok(diffs)
}

#[tauri::command]
pub async fn read_lighting(state: State<'_, AppState>) -> ApiResult<LightingState> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, RuntimeClient::read_lighting)).await
}

#[tauri::command]
pub async fn apply_lighting(
    app: AppHandle,
    state: State<'_, AppState>,
    lighting: LightingState,
    save: bool,
) -> ApiResult<LightingState> {
    let app_state = state.inner().clone();
    let readback = run_blocking(move || {
        with_client(&app_state, |client| client.write_lighting(lighting, save))
    })
    .await?;
    let _ = app.emit("lighting-updated", &readback);
    Ok(readback)
}

/// 发一次方向键装饰灯脉冲（`0x2C`，固件 69.0.3 起）。
///
/// 不弹确认框、不进写事务：它不写 EEPROM，也不改灯效模式，只是让固件给外部
/// 灯控芯片发一个 50/100 ms 的 D2 脉冲（等价于用户按 `Fn+[` / `Fn+]`）。
/// 固件在脉冲结束后才回响应，所以这条命令本身要几十到一百毫秒。
#[tauri::command]
pub async fn pulse_arrow_light(
    state: State<'_, AppState>,
    action: ArrowLightAction,
) -> ApiResult<()> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, |client| client.pulse_arrow_light(action))).await
}

/// 当前设备能力集合；未连接时为 `null`。
///
/// 不重新握手，直接读 actor 里握手时缓存的那份 —— UI 的开关按它渲染，不靠猜。
#[tauri::command]
pub async fn device_capabilities(
    state: State<'_, AppState>,
) -> ApiResult<Option<DeviceCapabilities>> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, RuntimeClient::capabilities)).await
}

/// 设备状态（`0x2E`，固件 69.1.0 起）：电量 / 连接方式 / 充电与接管标志。
///
/// 只读一包，不进写事务，也不弹确认。UI 用它渲染连接徽章：USB 有线不显示电量
/// （无线模块不在线，固件值是初值），2.4G 下才显示百分比。
#[tauri::command]
pub async fn device_status(state: State<'_, AppState>) -> ApiResult<DeviceStatus> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, RuntimeClient::device_status)).await
}

/// 读全部 130 颗当前实际灯色（`0x2D`，只读预览，不写设备）。
///
/// 律动推流中会被 runtime 拒绝（15 包查询会拉出明显空档）；前端据此提示先停律动。
#[tauri::command]
pub async fn read_led_colors(state: State<'_, AppState>) -> ApiResult<Vec<[u8; 3]>> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, RuntimeClient::read_all_led_colors)).await
}

#[tauri::command]
pub async fn read_rgb(state: State<'_, AppState>, record: u8) -> ApiResult<Vec<HsColor>> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        if record > 3 {
            return Err(ApiError::new("protocol", "RGB 记录号只能是 0–3"));
        }
        with_client(&app_state, |client| client.read_rgb_record(record))
    })
    .await
}

/// RGB 写入结果。
#[derive(Debug, Serialize)]
pub struct RgbApplyResult {
    /// 读回不一致的格数。
    pub mismatched: usize,
}

#[tauri::command]
pub async fn apply_rgb(
    app: AppHandle,
    state: State<'_, AppState>,
    cells: Vec<HsColor>,
    save: bool,
) -> ApiResult<RgbApplyResult> {
    let app_state = state.inner().clone();
    let mismatched = run_blocking(move || {
        if cells.len() != nut108_core::protocol::MATRIX_CELLS as usize {
            return Err(ApiError::new(
                "protocol",
                format!("RGB 需要 147 格，收到 {}", cells.len()),
            ));
        }
        with_client(&app_state, |client| {
            let record = nut108_core::rgb::WRITABLE_RECORD;
            let mut mismatched = 0usize;
            for (cell, color) in cells.iter().enumerate() {
                let (row, col) = nut108_core::rgb::cell_to_row_col(cell as u16)?;
                let readback = client.write_rgb_cell(record, row, col, *color, false)?;
                if readback != *color {
                    mismatched += 1;
                }
            }
            if save {
                // 单格写不会落 EEPROM；最后再写一次末格并让它顺带保存，
                // 避免为「保存」把 147 格再重写一遍。
                let last = cells.len() - 1;
                let (row, col) = nut108_core::rgb::cell_to_row_col(last as u16)?;
                client.write_rgb_cell(record, row, col, cells[last], true)?;
            }
            Ok(mismatched)
        })
    })
    .await?;
    let result = RgbApplyResult { mismatched };
    let _ = app.emit("rgb-updated", &result);
    Ok(result)
}

/// 写入上色层（固件 69.2.0 起，`0x2F`）。
///
/// 只写固件 RAM，不进 EEPROM；律动推流期间也允许调用，由 actor 串行插在
/// 帧之间。mask 是 130 个逻辑灯位的 17 字节位图，colors 是同一逻辑序的 H/S。
#[tauri::command]
pub async fn apply_paint_layer(
    state: State<'_, AppState>,
    mask: Vec<u8>,
    colors: Vec<HsColor>,
    enabled: bool,
) -> ApiResult<()> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        if mask.len() != nut108_core::protocol::PAINT_MASK_BYTES {
            return Err(ApiError::new(
                "protocol",
                format!(
                    "上色层 mask 需要 {} 字节，收到 {}",
                    nut108_core::protocol::PAINT_MASK_BYTES,
                    mask.len()
                ),
            ));
        }
        if colors.len() != nut108_core::protocol::LOGICAL_LED_COUNT as usize {
            return Err(ApiError::new(
                "protocol",
                format!(
                    "上色层颜色需要 {} 颗，收到 {}",
                    nut108_core::protocol::LOGICAL_LED_COUNT,
                    colors.len()
                ),
            ));
        }
        with_client(&app_state, |client| {
            client.apply_paint_layer(mask, colors, enabled)
        })
    })
    .await
}

/// 清空固件里的上色层，并把图层开关恢复到 `enabled`。
#[tauri::command]
pub async fn clear_paint_layer(state: State<'_, AppState>, enabled: bool) -> ApiResult<()> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, |client| client.clear_paint_layer(enabled))).await
}

#[tauri::command]
pub async fn read_macros(state: State<'_, AppState>) -> ApiResult<MacroView> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        with_client(&app_state, |client| {
            let handshake = client.probe()?;
            let bytes = client.read_macros()?;
            let capacity = handshake.capabilities.macro_capacity;
            match MacroSet::decode(&bytes) {
                Ok(set) => {
                    let used = set.trimmed().encode().len();
                    Ok(MacroView {
                        count: handshake.macro_count,
                        capacity,
                        used,
                        macros: set
                            .macros
                            .into_iter()
                            .map(|actions| {
                                actions
                                    .into_iter()
                                    .map(MacroActionDto::from_action)
                                    .collect()
                            })
                            .collect(),
                        warning: None,
                    })
                }
                Err(error) => Ok(MacroView {
                    count: handshake.macro_count,
                    capacity,
                    used: 0,
                    macros: Vec::new(),
                    warning: Some(format!("设备上的宏无法解析：{error}")),
                }),
            }
        })
    })
    .await
}

/// 宏写入结果。
#[derive(Debug, Serialize)]
pub struct MacroWriteResult {
    /// 读回是否一致。
    pub verified: bool,
    /// 写入字节数。
    pub bytes: usize,
}

#[tauri::command]
pub async fn write_macros(
    state: State<'_, AppState>,
    macros: Vec<Vec<MacroActionDto>>,
) -> ApiResult<MacroWriteResult> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        with_client(&app_state, |client| {
            let handshake = client.probe()?;
            let set = MacroSet::new(
                macros
                    .iter()
                    .map(|actions| actions.iter().map(MacroActionDto::to_action).collect())
                    .collect(),
            );
            let encoded = set.encode();
            if encoded.len() > handshake.capabilities.macro_capacity as usize {
                return Err(Error::Profile(format!(
                    "宏内容 {} 字节超过容量 {}",
                    encoded.len(),
                    handshake.capabilities.macro_capacity
                )));
            }
            let verified = client.write_macros(encoded.clone())?;
            Ok(MacroWriteResult {
                verified,
                bytes: encoded.len(),
            })
        })
    })
    .await
}

#[tauri::command]
pub async fn read_sleep(state: State<'_, AppState>) -> ApiResult<u8> {
    let app_state = state.inner().clone();
    run_blocking(move || with_client(&app_state, RuntimeClient::read_sleep)).await
}

#[tauri::command]
pub async fn write_sleep(state: State<'_, AppState>, minutes: u8) -> ApiResult<u8> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        with_client(&app_state, |client| {
            client.write_sleep(minutes)?;
            let readback = client.read_sleep()?;
            if readback != minutes {
                return Err(Error::Protocol(format!(
                    "休眠读回 {readback}，写入 {minutes}"
                )));
            }
            Ok(readback)
        })
    })
    .await
}

#[tauri::command]
pub fn profile_list(state: State<'_, AppState>) -> ApiResult<ProfileListing> {
    let listing = state.profiles.list().map_err(ApiError::from)?;
    Ok(ProfileListing {
        profiles: listing.profiles,
        broken: listing
            .broken
            .iter()
            .map(|broken| format!("{}：{}", broken.path.display(), broken.reason))
            .collect(),
    })
}

#[tauri::command]
pub fn profile_show(state: State<'_, AppState>, id: String) -> ApiResult<Profile> {
    state.profiles.load(&id).map_err(ApiError::from)
}

#[tauri::command]
pub async fn profile_save(state: State<'_, AppState>, name: String) -> ApiResult<Profile> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        let mut profile = with_client(&app_state, |client| capture_profile(client, &name))?;
        app_state
            .profiles
            .save(&mut profile)
            .map_err(ApiError::from)?;
        Ok(profile)
    })
    .await
}

#[tauri::command]
pub fn profile_rename(state: State<'_, AppState>, id: String, name: String) -> ApiResult<Profile> {
    state.profiles.rename(&id, &name).map_err(ApiError::from)
}

#[tauri::command]
pub fn profile_duplicate(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> ApiResult<Profile> {
    state.profiles.duplicate(&id, &name).map_err(ApiError::from)
}

#[tauri::command]
pub fn profile_delete(state: State<'_, AppState>, id: String) -> ApiResult<()> {
    state.profiles.delete(&id).map_err(ApiError::from)
}

#[tauri::command]
pub fn profile_export(state: State<'_, AppState>, id: String, path: String) -> ApiResult<String> {
    let target = std::path::PathBuf::from(&path);
    state
        .profiles
        .export_to(&id, &target)
        .map_err(ApiError::from)?;
    Ok(target.display().to_string())
}

#[tauri::command]
pub fn profile_import(state: State<'_, AppState>, path: String) -> ApiResult<ImportOutcome> {
    state
        .profiles
        .import_file(std::path::Path::new(&path))
        .map_err(ApiError::from)
}

#[tauri::command]
pub async fn profile_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> ApiResult<ApplyOutcome> {
    let app_state = state.inner().clone();
    let profile = app_state.profiles.load(&id).map_err(ApiError::from)?;
    run_blocking(move || apply_profile(&app, &app_state, &profile)).await
}

#[tauri::command]
pub async fn profile_restore(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> ApiResult<ApplyOutcome> {
    let app_state = state.inner().clone();
    let text = std::fs::read_to_string(&path)
        .map_err(|error| ApiError::new("io", format!("读取 {path} 失败：{error}")))?;
    let profile: Profile = serde_json::from_str(&text)
        .map_err(|error| ApiError::new("serde", format!("方案文件无效：{error}")))?;
    if profile.format != nut108_runtime::profile_store::PROFILE_FORMAT {
        return Err(ApiError::new("profile", "不是 nut108.profile 文件"));
    }
    run_blocking(move || apply_profile(&app, &app_state, &profile)).await
}

fn spawn_forwarder(app: &AppHandle, events: Receiver<Snapshot>) -> thread::JoinHandle<()> {
    let app = app.clone();
    thread::spawn(move || {
        loop {
            match events.recv_timeout(Duration::from_millis(500)) {
                Ok(snapshot) => {
                    let _ = app.emit("device-state-changed", &snapshot);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    })
}

fn apply_profile(app: &AppHandle, state: &AppState, profile: &Profile) -> ApiResult<ApplyOutcome> {
    let guard = lock(&state.session)?;
    let session = guard.as_ref().ok_or_else(disconnected)?;
    let client = &session.client;

    let handshake = client.probe()?;
    let target = DeviceScope::from_device(&handshake.info, &handshake.capabilities);
    profile.ensure_compatible(&target)?;

    let backup = capture_profile(client, "pre-apply")?;
    let backup_path = write_backup(state, &backup)?;

    let plan = ApplyPlan::from_profile(profile);
    let (tx, rx) = channel::<ApplyProgress>();
    let app_handle = app.clone();
    let forwarder = thread::spawn(move || {
        while let Ok(progress) = rx.recv() {
            if progress.status == StageStatus::Failed {
                let payload = WriteFailed {
                    stage: progress.stage,
                    message: progress.detail.clone().unwrap_or_default(),
                    may_have_partially_written: true,
                    device_updated: true,
                };
                let _ = app_handle.emit("write-failed", &payload);
            }
            let _ = app_handle.emit("write-progress", &progress);
        }
    });
    let result = client.apply_profile(plan, tx);
    let _ = forwarder.join();
    let report = result?;

    Ok(ApplyOutcome {
        report,
        backup_path: Some(backup_path.display().to_string()),
    })
}

fn write_backup(state: &AppState, profile: &Profile) -> ApiResult<std::path::PathBuf> {
    let dir = state.backup_dir()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let path = dir.join(format!("pre-apply-{stamp}.json"));
    let text = serde_json::to_string_pretty(profile)
        .map_err(|error| ApiError::new("serde", format!("序列化备份失败：{error}")))?;
    std::fs::write(&path, text)
        .map_err(|error| ApiError::new("io", format!("写入备份失败：{error}")))?;
    Ok(path)
}

/// `nut108-via-v3.json` 的 21 个 `customKeycodes` 的 shortName，顺序即 QK_KB 编号。
const VIA_CUSTOM_KEYCODES: &[&str] = &[
    "DEV BT1", "DEV BT2", "DEV BT3", "DEV 2.4G", "DEV USB", "BATQ", "LED_TOG", "DEB_TOG",
    "KC_TESTW", "SYS_CUT", "RL_MOD", "RL_VAI", "RL_VAD", "MUS_CUT", "MUS_STA", "HS_DESK",
    "RL1_MOD", "RL1_VAI", "NUM_TOG", "FREQU_T", "BT_TEST",
];

/// 键码目录：基础 + 扩展 + 参数化层/宏/自定义键。
///
/// 同一个 raw 只保留一条：`EXTENDED_KEYCODES` 已含 `QK_MACRO`..`QK_MACRO_15`
/// （0x7700–0x770F），与参数化的 `MACRO(0)`..`MACRO(15)` 撞值。前端 Mantine 的
/// `Select` 遇到重复 value 会直接抛错并卸载整棵 React 树（表现为黑屏），所以
/// 在数据源头去重；参数化名更适合宏编辑器，覆盖扩展表里的名字。
fn catalog_entries() -> Vec<KeycodeEntry> {
    // 目录是编译期常量派生的，进程内不变：构造一次（约 700 项、含 parse），
    // 之后每次调用只 clone 一份返回。
    static CACHE: OnceLock<Vec<KeycodeEntry>> = OnceLock::new();
    CACHE.get_or_init(build_catalog).clone()
}

fn build_catalog() -> Vec<KeycodeEntry> {
    let mut entries = Vec::with_capacity(600);
    entries.push(KeycodeEntry {
        raw: 0,
        name: "KC_NO".into(),
        category: "special",
    });
    entries.push(KeycodeEntry {
        raw: 1,
        name: "KC_TRNS".into(),
        category: "special",
    });
    for (usage, name) in BASIC_KEYCODES {
        entries.push(KeycodeEntry {
            raw: u16::from(*usage),
            name: (*name).to_string(),
            category: "basic",
        });
    }
    for (raw, name) in EXTENDED_KEYCODES {
        entries.push(KeycodeEntry {
            raw: *raw,
            name: (*name).to_string(),
            category: "extended",
        });
    }
    for layer in 0..5u8 {
        for template in ["MO({layer})", "TG({layer})", "TO({layer})", "DF({layer})"] {
            let name = template.replace("{layer}", &layer.to_string());
            if let Ok(keycode) = Keycode::parse(&name) {
                entries.push(KeycodeEntry {
                    raw: keycode.raw(),
                    name,
                    category: "layer",
                });
            }
        }
    }
    for index in 0..16u8 {
        for template in ["MACRO({index})", "TD({index})"] {
            let name = template.replace("{index}", &index.to_string());
            if let Ok(keycode) = Keycode::parse(&name) {
                entries.push(KeycodeEntry {
                    raw: keycode.raw(),
                    name,
                    category: "macro",
                });
            }
        }
    }
    // VIA 定义（nut108-via-v3.json）里的 21 个 customKeycodes，按声明顺序
    // 落到 QK_KB_0..20 = 0x7E00..0x7E14。用 shortName 显示，前面几项是设备
    // 专有功能；前灯/拾音模式都在这一段，必须能在改键页分配给按键。
    for (index, name) in VIA_CUSTOM_KEYCODES.iter().enumerate() {
        let raw = 0x7E00u16 + index as u16;
        entries.push(KeycodeEntry {
            raw,
            name: (*name).to_string(),
            category: "custom",
        });
    }
    for index in VIA_CUSTOM_KEYCODES.len()..32usize {
        let name = format!("KB({index})");
        if let Ok(keycode) = Keycode::parse(&name) {
            entries.push(KeycodeEntry {
                raw: keycode.raw(),
                name,
                category: "custom",
            });
        }
    }

    let mut positions: HashMap<u16, usize> = HashMap::new();
    let mut unique: Vec<KeycodeEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if let Some(&index) = positions.get(&entry.raw) {
            unique[index] = entry;
        } else {
            positions.insert(entry.raw, unique.len());
            unique.push(entry);
        }
    }
    unique
}

/// 律动页设备下拉项（Windows WASAPI 输出端点）。
#[derive(Debug, Serialize)]
pub struct RhythmDeviceInfo {
    /// 友好名，设置里保存的就是这个名字。
    pub name: String,
    /// 端点 ID，用来标记默认设备。
    pub id: String,
    /// 是否为当前系统默认输出。
    pub is_default: bool,
}

/// 读取 M7 设置；`autostart` 以注册表实际状态为准。
#[tauri::command]
pub fn get_app_settings(state: State<'_, AppState>) -> ApiResult<AppSettings> {
    let mut settings = lock(&state.settings)?.clone();
    settings.autostart = autostart::is_enabled().unwrap_or(settings.autostart);
    Ok(settings)
}

/// 写入 M7 设置并同步开机自启。
///
/// 先改注册表再落盘：注册表是外部可见状态，写失败就不持久化，
/// 下次打开还能从磁盘读回旧值。关闭自启是幂等的。
#[tauri::command]
pub fn update_app_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> ApiResult<AppSettings> {
    settings.validate()?;
    if settings.autostart {
        let exe = std::env::current_exe()
            .map_err(|error| ApiError::new("io", format!("取可执行文件路径失败: {error}")))?;
        autostart::enable(&exe, state.portable)?;
    } else {
        autostart::disable()?;
    }
    state.save_settings(&settings)?;
    *lock(&state.settings)? = settings.clone();
    Ok(settings)
}

/// 恢复默认 M7 设置：律动参数回到固件第六版调参，关闭开机自启。
///
/// 只动主机侧 `settings.json` / Run 项，不碰设备、方案或 EEPROM。
#[tauri::command]
pub fn reset_app_settings(state: State<'_, AppState>) -> ApiResult<AppSettings> {
    // 先关外部可见的自启项，再落盘；失败时不把「已恢复」写进内存。
    autostart::disable()?;
    let settings = AppSettings::default();
    state.save_settings(&settings)?;
    *lock(&state.settings)? = settings.clone();
    Ok(settings)
}

/// 枚举可选的输出回环设备。非 Windows 返回错误，由 UI 禁用选择器。
#[tauri::command]
pub fn rhythm_devices() -> ApiResult<Vec<RhythmDeviceInfo>> {
    #[cfg(windows)]
    {
        let devices = nut108_audio::wasapi::WasapiLoopback::list_render_devices()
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
    #[cfg(not(windows))]
    {
        Err(ApiError::new("audio", "音乐律动仅支持 Windows WASAPI"))
    }
}

fn emit_rhythm(app: &AppHandle, status: &RhythmStatus) {
    let _ = app.emit("rhythm-status-changed", status);
}

/// 窗口隐藏/最小化时不发预览帧：前端看不见，省掉 30 fps 的 IPC 与 GPU 开销。
/// 取不到窗口（测试宿主）时按可见处理，避免漏帧。
fn preview_window_visible(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return true;
    };
    !matches!(window.is_visible(), Ok(false)) && !matches!(window.is_minimized(), Ok(true))
}

/// 发一帧灯色镜像。`colors` 是 130 颗逻辑灯；扁平化成 390 B 后交给前端 store。
fn emit_led_frame(
    app: &AppHandle,
    state: &AppState,
    source: LedFrameSource,
    colors: &[[u8; 3]],
    levels: Option<[u8; 21]>,
    mode: &str,
    clear: bool,
) {
    if !preview_window_visible(app) {
        return;
    }
    let seq = state.led_frame_seq.fetch_add(1, Ordering::Relaxed) + 1;
    let at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let mut flat = Vec::with_capacity(colors.len() * 3);
    for color in colors {
        flat.extend_from_slice(color);
    }
    let _ = app.emit(
        "led-frame",
        &LedFrame {
            source,
            seq,
            colors: flat,
            levels,
            mode: mode.into(),
            at_ms,
            clear,
        },
    );
}

/// 停止/断连时清掉预览，避免旧帧留在画布上。
fn emit_idle_led_frame(app: &AppHandle, state: &AppState) {
    emit_led_frame(
        app,
        state,
        LedFrameSource::Stream,
        &[[0u8, 0, 0]; 130],
        Some([0u8; 21]),
        "effect",
        true,
    );
}

/// 律动是否正在跑（预览线程用它自动让路）。
fn rhythm_is_running(state: &AppState) -> bool {
    let Ok(guard) = state.rhythm.lock() else {
        return false;
    };
    guard.as_ref().is_some_and(|session| {
        session
            .status
            .lock()
            .map(|status| status.running)
            .unwrap_or(false)
    })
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
/// 120 ms」—— 旧写法把整帧固定压到 5–7 fps。读失败时周期翻倍退让到
/// [`LED_PREVIEW_PERIOD_MAX`]，成功一帧立刻回到目标帧率。
fn led_preview_loop(app: AppHandle, state: AppState, stop: Arc<AtomicBool>, client: RuntimeClient) {
    let (period, window) = match client.device_status() {
        Ok(status) if status.transport == Transport::Wireless => (LED_PREVIEW_PERIOD_WIRELESS, 1),
        _ => (LED_PREVIEW_PERIOD_USB, LED_PREVIEW_WINDOW),
    };
    let mut interval = period;
    let mut next = Instant::now();
    while !stop.load(Ordering::Acquire) {
        if !preview_window_visible(&app) || rhythm_is_running(&state) {
            thread::sleep(Duration::from_millis(100));
            next = Instant::now();
            continue;
        }
        let snapshot = client
            .snapshot()
            .unwrap_or_else(|_| Snapshot::disconnected());
        if snapshot.state != DeviceState::Ready {
            thread::sleep(Duration::from_millis(200));
            next = Instant::now();
            interval = period;
            continue;
        }
        match client.read_all_led_colors_pipelined(window) {
            Ok(colors) if colors.len() == 130 => {
                // 停止标志可能刚在读帧期间置位：此时不能再发帧，
                // 否则前端已经 clearLiveFrame 的画布会被这一帧重新点亮。
                if stop.load(Ordering::Acquire) {
                    break;
                }
                emit_led_frame(
                    &app,
                    &state,
                    LedFrameSource::Readback,
                    &colors,
                    None,
                    "effect",
                    false,
                );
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

/// 开启固件灯效预览（只读 `0x2D`，不写设备）。律动运行时拒绝。
#[tauri::command]
pub fn start_led_preview(app: AppHandle, state: State<'_, AppState>) -> ApiResult<()> {
    let app_state = state.inner().clone();
    if rhythm_is_running(&app_state) {
        return Err(ApiError::new("device-busy", "律动运行中不能回读灯色"));
    }
    let client = {
        let guard = lock(&app_state.session)?;
        guard.as_ref().ok_or_else(disconnected)?.client.clone()
    };
    app_state.stop_led_preview();
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread_app = app.clone();
    let thread_state = app_state.clone();
    let thread = thread::Builder::new()
        .name("nut108-led-preview".into())
        .spawn(move || led_preview_loop(thread_app, thread_state, thread_stop, client))
        .map_err(|error| ApiError::new("internal", format!("启动灯色预览失败：{error}")))?;
    *lock(&app_state.led_preview)? = Some(LedPreviewSession {
        stop,
        thread: Some(thread),
    });
    Ok(())
}

/// 关闭固件灯效预览（幂等）。
#[tauri::command]
pub fn stop_led_preview(state: State<'_, AppState>) -> ApiResult<()> {
    state.inner().stop_led_preview();
    Ok(())
}

/// 预览线程是否还在跑（重启后恢复 UI 开关）。
#[tauri::command]
pub fn led_preview_status(state: State<'_, AppState>) -> ApiResult<bool> {
    Ok(lock(&state.led_preview)?.is_some())
}

/// 开始音乐律动。后台线程负责采集 + 分析 + 推流，前端只拿状态。
///
/// 已暂停的会话再次调用 `start` 视为恢复，不会重复开一路采集。
#[tauri::command]
pub async fn start_rhythm(app: AppHandle, state: State<'_, AppState>) -> ApiResult<RhythmStatus> {
    #[cfg(not(windows))]
    {
        let _ = (&app, &state);
        return Err(ApiError::new("audio", "音乐律动仅支持 Windows WASAPI"));
    }
    #[cfg(windows)]
    {
        use nut108_audio::AudioConfig;
        use nut108_runtime::stream::StreamMode;

        let app_state = state.inner().clone();
        run_blocking(move || {
            let settings = lock(&app_state.settings)?.clone();
            settings.validate()?;
            let config = AudioConfig {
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

            let mut guard = lock(&app_state.rhythm)?;
            if let Some(existing) = guard.as_ref() {
                let status = lock(&existing.status)?.clone();
                if status.running {
                    if status.paused {
                        existing.pause.store(false, Ordering::Release);
                        let mut resumed = status;
                        resumed.paused = false;
                        {
                            let mut status_guard = lock(&existing.status)?;
                            *status_guard = resumed.clone();
                        }
                        emit_rhythm(&app, &resumed);
                        return Ok(resumed);
                    }
                    return Ok(status);
                }
            }
            // 线程可能因音频错误已退出但会话还在；先回收再重启。
            if let Some(mut stale) = guard.take() {
                stale.stop();
            }
            let client = {
                let session = lock(&app_state.session)?;
                session.as_ref().ok_or_else(disconnected)?.client.clone()
            };
            // 律动与 0x2D 回读互斥：停掉回读线程再接管推流。
            app_state.stop_led_preview();
            let plan = client.start_stream(true)?;
            if config.fps > plan.mode.max_fps() {
                let _ = client.stop_stream();
                return Err(ApiError::new(
                    "audio",
                    format!(
                        "{:?} 模式上限 {} fps，设置 {fps}",
                        plan.mode,
                        plan.mode.max_fps(),
                        fps = config.fps
                    ),
                ));
            }
            let initial = RhythmStatus {
                running: true,
                paused: false,
                mode: match plan.mode {
                    StreamMode::Compact => "compact".into(),
                    StreamMode::Full => "full".into(),
                },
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
            emit_rhythm(&app, &initial);

            let stop = Arc::new(AtomicBool::new(false));
            let pause = Arc::new(AtomicBool::new(false));
            let thread_stop = stop.clone();
            let thread_pause = pause.clone();
            let thread_status = status.clone();
            let thread_app = app.clone();
            let thread_state = app_state.clone();
            let thread = thread::Builder::new()
                .name("nut108-rhythm".into())
                .spawn(move || {
                    rhythm_loop(RhythmLoopArgs {
                        client,
                        plan,
                        config,
                        device_name,
                        stop: thread_stop,
                        pause: thread_pause,
                        status: thread_status,
                        app: thread_app,
                        state: thread_state,
                    });
                })
                .map_err(|error| ApiError::new("internal", format!("启动律动线程失败：{error}")))?;
            *guard = Some(RhythmSession {
                stop,
                pause,
                thread: Some(thread),
                status: status.clone(),
            });
            Ok(initial)
        })
        .await
    }
}

/// 暂停：采集线程继续排空 WASAPI，但不发 HID 帧，键盘保持最后一帧。
#[tauri::command]
pub fn pause_rhythm(app: AppHandle, state: State<'_, AppState>) -> ApiResult<RhythmStatus> {
    let guard = lock(&state.rhythm)?;
    let Some(rhythm) = guard.as_ref() else {
        return Ok(RhythmStatus::default());
    };
    rhythm.pause.store(true, Ordering::Release);
    let mut status = lock(&rhythm.status)?.clone();
    status.paused = true;
    status.fps = 0.0;
    status.packets_per_second = 0.0;
    status.levels = [0; 21];
    *lock(&rhythm.status)? = status.clone();
    emit_rhythm(&app, &status);
    Ok(status)
}

/// 恢复：清掉暂停标志，推流循环在下一轮重置统计窗口。
#[tauri::command]
pub fn resume_rhythm(app: AppHandle, state: State<'_, AppState>) -> ApiResult<RhythmStatus> {
    let guard = lock(&state.rhythm)?;
    let Some(rhythm) = guard.as_ref() else {
        return Ok(RhythmStatus::default());
    };
    rhythm.pause.store(false, Ordering::Release);
    let mut status = lock(&rhythm.status)?.clone();
    status.paused = false;
    status.fps = 0.0;
    status.packets_per_second = 0.0;
    *lock(&rhythm.status)? = status.clone();
    emit_rhythm(&app, &status);
    Ok(status)
}

/// 停止音乐律动并交还固件灯效。
#[tauri::command]
pub async fn stop_rhythm(app: AppHandle, state: State<'_, AppState>) -> ApiResult<RhythmStatus> {
    let app_state = state.inner().clone();
    run_blocking(move || {
        let taken = {
            let mut guard = lock(&app_state.rhythm)?;
            guard.take()
        };
        let mut idle = RhythmStatus {
            target_fps: lock(&app_state.settings)?.rhythm.fps,
            ..RhythmStatus::default()
        };
        if let Some(mut rhythm) = taken {
            rhythm.stop();
            if let Ok(status) = rhythm.status.lock() {
                idle = status.clone();
            }
            idle.running = false;
            idle.paused = false;
            idle.fps = 0.0;
            idle.packets_per_second = 0.0;
            idle.levels = [0; 21];
        }
        if let Ok(session) = lock(&app_state.session)
            && let Some(session) = session.as_ref()
        {
            // 线程已在上面 join；这里发 0x26。重复调用是幂等的。
            let _ = session.client.stop_stream();
        }
        emit_rhythm(&app, &idle);
        emit_idle_led_frame(&app, &app_state);
        Ok(idle)
    })
    .await
}

/// 当前律动状态。
#[tauri::command]
pub fn rhythm_status(state: State<'_, AppState>) -> ApiResult<RhythmStatus> {
    let guard = lock(&state.inner().rhythm)?;
    match guard.as_ref() {
        Some(rhythm) => Ok(lock(&rhythm.status)?.clone()),
        None => Ok(RhythmStatus {
            target_fps: lock(&state.settings)?.rhythm.fps,
            ..RhythmStatus::default()
        }),
    }
}

/// 发一帧全黑，清掉键盘与 21 段前灯；失败留给下一帧正常错误路径处理。
#[cfg(windows)]
fn send_blank(client: &RuntimeClient, plan: nut108_runtime::stream::StreamPlan) {
    let colors = vec![[0u8, 0, 0]; plan.mode.led_count()];
    let _ = client.stream_frame(colors, Some([0u8; 21]));
}

/// 律动线程的启动参数：字段多，打包传入，避免参数表继续膨胀。
#[cfg(windows)]
struct RhythmLoopArgs {
    client: RuntimeClient,
    plan: nut108_runtime::stream::StreamPlan,
    config: nut108_audio::AudioConfig,
    device_name: Option<String>,
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    status: Arc<Mutex<RhythmStatus>>,
    app: AppHandle,
    state: AppState,
}

#[cfg(windows)]
fn rhythm_loop(args: RhythmLoopArgs) {
    let RhythmLoopArgs {
        client,
        plan,
        config,
        device_name,
        stop,
        pause,
        status,
        app,
        state,
    } = args;

    use nut108_audio::Capture;
    use nut108_audio::wasapi::WasapiLoopback;
    use nut108_runtime::stream::StreamMode;

    let open_device = device_name.clone();
    let set_device = |description: String| {
        if let Ok(mut guard) = status.lock() {
            guard.device = Some(description);
        }
        if let Ok(guard) = status.lock() {
            emit_rhythm(&app, &guard);
        }
    };

    let update = |running: bool, fps: f32, pps: f32, error: Option<String>| {
        if let Ok(mut guard) = status.lock() {
            guard.running = running;
            guard.fps = fps;
            guard.packets_per_second = pps;
            guard.error = error;
        }
        if let Ok(guard) = status.lock() {
            emit_rhythm(&app, &guard);
        }
    };

    // 21 段电平每 100 ms 推一次给 UI；比逐帧发事件轻，肉眼仍是实时的。
    let mut last_level_emit = Instant::now();
    // 镜像帧节流到 30 fps；HID 推流本身不受影响，前端不 setState 只看 buffer。
    let mut last_frame_emit = Instant::now();
    // full 模式镜像的复用缓冲：每帧 clear 后重填，避免 30 fps 下反复分配。
    let mut mirror_buf: Vec<[u8; 3]> =
        Vec::with_capacity(usize::from(nut108_core::protocol::LOGICAL_LED_COUNT));
    let mode_name = if plan.mode == StreamMode::Compact {
        "compact"
    } else {
        "full"
    };
    let mut emit_levels = |levels: [u8; 21]| {
        let now = Instant::now();
        if now.duration_since(last_level_emit) < Duration::from_millis(100) {
            return;
        }
        last_level_emit = now;
        if let Ok(mut guard) = status.lock() {
            guard.levels = levels;
            let snapshot = guard.clone();
            emit_rhythm(&app, &snapshot);
        }
    };

    let open = || -> std::result::Result<(WasapiLoopback, nut108_audio::Processor), String> {
        let capture =
            WasapiLoopback::open(open_device.as_deref()).map_err(|error| error.to_string())?;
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
            if let Ok(current) = WasapiLoopback::default_render_device_id()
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
            // 两条路径都直接借用现成缓冲，不再 to_vec / clone。
            if last_frame_emit.elapsed() >= Duration::from_millis(33) {
                last_frame_emit = Instant::now();
                if plan.mode == StreamMode::Compact {
                    // expand_stream 返回 `[[u8;3]; 130]` 栈数组，直接借用即可。
                    let mirror = state.preview.expand_stream(&frame.levels, &frame.colors);
                    emit_led_frame(
                        &app,
                        &state,
                        LedFrameSource::Stream,
                        &mirror,
                        levels,
                        mode_name,
                        false,
                    );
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
                    emit_led_frame(
                        &app,
                        &state,
                        LedFrameSource::Stream,
                        &mirror_buf,
                        levels,
                        mode_name,
                        false,
                    );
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

/// 数据目录（给设置页展示）。
#[tauri::command]
pub fn app_data_dir() -> String {
    data_dir().display().to_string()
}

/// 当前设备状态（给测试与调试用）。
#[tauri::command]
pub fn device_state(state: State<'_, AppState>) -> String {
    match snapshot_of(state.inner()).state {
        DeviceState::Disconnected => "disconnected".into(),
        DeviceState::Connecting => "connecting".into(),
        DeviceState::Ready => "ready".into(),
        DeviceState::Servicing => "servicing".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::catalog_entries;

    #[test]
    fn keycode_catalog_has_no_duplicate_raw_values() {
        let entries = catalog_entries();
        let mut seen = std::collections::HashSet::new();
        let duplicates: Vec<String> = entries
            .iter()
            .filter(|entry| !seen.insert(entry.raw))
            .map(|entry| format!("0x{:04X} {}", entry.raw, entry.name))
            .collect();
        assert!(duplicates.is_empty(), "键码目录有重复 raw：{duplicates:?}");
    }

    #[test]
    fn macro_keycodes_keep_the_parameterised_name() {
        let entries = catalog_entries();
        let entry = entries
            .iter()
            .find(|entry| entry.raw == 0x7700)
            .expect("MACRO(0) 应在目录里");
        assert_eq!(entry.name, "MACRO(0)");
        assert_eq!(entry.category, "macro");
    }
}
