//! Tauri 命令层：JS 只发意图与草稿，这里翻译成 runtime 请求。
//!
//! 所有写设备命令都在**用户确认之后**才被前端调用；命令本身不再二次确认
//! （CLI 有 stderr 提示，GUI 有弹窗）。事件带 revision，前端据此丢弃旧快照。

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::keycode_table::{BASIC_KEYCODES, EXTENDED_KEYCODES};
use nut108_core::keymap::KeyDiff;
use nut108_core::layout::KeyLayout;
use nut108_core::macros::{MacroAction, MacroSet};
use nut108_core::types::{HsColor, Keymap, LightingState};
use nut108_runtime::Snapshot;
use nut108_runtime::actor::RuntimeClient;
use nut108_runtime::apply::{
    ApplyPlan, ApplyProgress, ApplyReport, StageStatus, WriteStage, capture_profile,
};
use nut108_runtime::connect::{connect_reconnecting, data_dir};
use nut108_runtime::profile_store::{DeviceScope, ImportOutcome, Profile, ProfileSummary};
use nut108_runtime::{DeviceState, ReconnectPolicy};

use crate::state::{AppState, DeviceSession};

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
pub async fn disconnect_device(state: State<'_, AppState>) -> ApiResult<Snapshot> {
    let app_state = state.inner().clone();
    run_blocking(move || {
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
