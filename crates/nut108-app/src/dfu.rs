//! GUI 侧 DFU 命令（WB32 私有协议）。
//!
//! 与 `nut108 dfu` CLI 同一套语义与三条铁律：
//! 1. 刷写 / 恢复必须由前端显式传 `confirmed`，命令本身不再二次确认；
//! 2. 备份默认整片读并写同名 `.json`（含 SHA-256），恢复前强制校验；
//! 3. 读保护不自动解锁（写选项字节等于整片擦除），只报错并指向官方 `-t`。
//!
//! 进度通过 `dfu://progress` 事件推给前端；长耗时操作都放到阻塞线程池。

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use nut108_dfu::backup;
use nut108_dfu::device::Wb32Dfu;
use nut108_dfu::protocol::APP_BASE;
use nut108_dfu::transport::{NusbTransport, app_present, list_dfu_devices};
use nut108_dfu::{FirmwareImage, FlashOptions};

use crate::commands::{ApiError, ApiResult};

/// 进度事件名。
const PROGRESS_EVENT: &str = "dfu://progress";

/// 进度载荷。
#[derive(Debug, Clone, Serialize)]
pub struct DfuProgress {
    /// `backup` / `flash` / `restore`。
    pub phase: &'static str,
    /// 已处理字节。
    pub done: u32,
    /// 总字节。
    pub total: u32,
}

/// 一台 DFU 模式设备。
#[derive(Debug, Clone, Serialize)]
pub struct DfuDevice {
    /// USB 总线号。
    pub bus: String,
    /// 设备地址。
    pub address: u8,
    /// 序列号（若有）。
    pub serial: Option<String>,
}

/// 应用模式 / DFU 模式在线情况。
#[derive(Debug, Clone, Serialize)]
pub struct DfuStatus {
    /// 应用模式（`342D:E554`）是否在线。
    pub app_present: bool,
    /// DFU 模式（`342D:DFA0`）设备列表。
    pub devices: Vec<DfuDevice>,
}

/// bootloader 芯片信息。
#[derive(Debug, Clone, Serialize)]
pub struct DfuInfo {
    /// bootloader 版本，例如 `1.4`。
    pub bootloader: String,
    /// 芯片 ID。
    pub chip_id: u32,
    /// flash 字节数。
    pub flash_size: u32,
    /// SRAM 字节数。
    pub sram_size: u32,
    /// 应用区上界（不含）。
    pub app_limit: u32,
}

/// 备份结果。
#[derive(Debug, Clone, Serialize)]
pub struct DfuBackupReport {
    /// bin 路径。
    pub bin_path: String,
    /// 元数据路径。
    pub meta_path: String,
    /// 备份字节数。
    pub bytes: u32,
    /// 内容 SHA-256。
    pub sha256: String,
}

/// 刷写 / 恢复结果。
#[derive(Debug, Clone, Serialize)]
pub struct DfuFlashReport {
    /// 写入字节数。
    pub bytes: u32,
    /// 写入页数。
    pub pages: u32,
    /// 是否逐页读回校验。
    pub verified: bool,
    /// 是否发过复位。
    pub reset: bool,
    /// 镜像 SHA-256。
    pub sha256: String,
    /// 复位后是否等到应用模式重新上线。
    pub app_back: bool,
}

fn dfu_error(error: nut108_dfu::Error) -> ApiError {
    ApiError::new("dfu", error.to_string())
}

fn open() -> ApiResult<Wb32Dfu<NusbTransport>> {
    Wb32Dfu::open().map_err(dfu_error)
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

fn wait_for_app(timeout: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if app_present() {
            // 固件初始化 USB/EEPROM 还要一点时间，别急着宣告成功。
            std::thread::sleep(Duration::from_millis(800));
            return true;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    false
}

fn emit_progress(app: &AppHandle, phase: &'static str, done: usize, total: u32) {
    let done = u32::try_from(done).unwrap_or(u32::MAX);
    let _ = app.emit(PROGRESS_EVENT, DfuProgress { phase, done, total });
}

/// 应用模式 / DFU 模式在线情况（不打开设备，纯枚举）。
#[tauri::command]
pub fn dfu_status() -> ApiResult<DfuStatus> {
    let devices = list_dfu_devices().map_err(dfu_error)?;
    Ok(DfuStatus {
        app_present: app_present(),
        devices: devices
            .into_iter()
            .map(|device| DfuDevice {
                bus: device.bus,
                address: device.address,
                serial: device.serial,
            })
            .collect(),
    })
}

/// 读 bootloader 的芯片信息（需要设备已在 DFU 模式）。
#[tauri::command]
pub async fn dfu_info() -> ApiResult<DfuInfo> {
    run_blocking(|| {
        let mut dfu = open()?;
        let info = dfu.info().map_err(dfu_error)?;
        Ok(DfuInfo {
            bootloader: format!("{}.{}", info.bootloader_major, info.bootloader_minor),
            chip_id: info.chip_id,
            flash_size: info.flash_size,
            sram_size: info.sram_size,
            app_limit: info.app_limit(),
        })
    })
    .await
}

/// 备份应用区 flash 到 `path`（同名 `.json` 写元数据与 SHA-256）。
#[tauri::command]
pub async fn dfu_backup(
    app: AppHandle,
    path: String,
    size: Option<u32>,
) -> ApiResult<DfuBackupReport> {
    run_blocking(move || {
        let mut dfu = open()?;
        let info = dfu.info().map_err(dfu_error)?;
        let total = size.unwrap_or(info.flash_size);
        let handle = app.clone();
        let captured = backup::capture(&mut dfu, Some(total), |done| {
            emit_progress(&handle, "backup", done, total);
        })
        .map_err(dfu_error)?;
        let bin = PathBuf::from(&path);
        let meta = backup::save(&captured, &bin).map_err(dfu_error)?;
        Ok(DfuBackupReport {
            bin_path: bin.display().to_string(),
            meta_path: meta.display().to_string(),
            bytes: u32::try_from(captured.bytes.len()).unwrap_or(u32::MAX),
            sha256: captured.meta.sha256.clone(),
        })
    })
    .await
}

/// 把固件刷进应用区；`confirmed` 为 false 时直接拒绝（覆盖应用区不可撤销）。
#[tauri::command]
pub async fn dfu_flash(
    app: AppHandle,
    path: String,
    sha256: Option<String>,
    verify: bool,
    reset: bool,
    confirmed: bool,
) -> ApiResult<DfuFlashReport> {
    run_blocking(move || {
        if !confirmed {
            return Err(ApiError::new(
                "dfu",
                "刷写会覆盖整个应用区且不可撤销；请在界面上确认后重试",
            ));
        }
        let image = FirmwareImage::from_file(&PathBuf::from(&path)).map_err(dfu_error)?;
        if let Some(expected) = sha256.as_deref() {
            image.verify_sha256(expected).map_err(dfu_error)?;
        }
        flash_image(&app, image, verify, reset, "flash")
    })
    .await
}

/// 从备份文件恢复（同名 `.json` 存在时强制校验 SHA-256）。
#[tauri::command]
pub async fn dfu_restore(
    app: AppHandle,
    path: String,
    confirmed: bool,
) -> ApiResult<DfuFlashReport> {
    run_blocking(move || {
        if !confirmed {
            return Err(ApiError::new(
                "dfu",
                "恢复会覆盖整个应用区且不可撤销；请在界面上确认后重试",
            ));
        }
        let loaded = backup::load(&PathBuf::from(&path)).map_err(dfu_error)?;
        let image = FirmwareImage::from_bytes(loaded.bytes).map_err(dfu_error)?;
        flash_image(&app, image, true, true, "restore")
    })
    .await
}

/// 只让 bootloader 复位回应用模式（不写 flash）。
#[tauri::command]
pub async fn dfu_reset() -> ApiResult<bool> {
    run_blocking(|| {
        let mut dfu = open()?;
        dfu.info().map_err(dfu_error)?;
        dfu.reset().map_err(dfu_error)?;
        Ok(wait_for_app(Duration::from_secs(15)))
    })
    .await
}

fn flash_image(
    app: &AppHandle,
    image: FirmwareImage,
    verify: bool,
    reset: bool,
    phase: &'static str,
) -> ApiResult<DfuFlashReport> {
    let mut dfu = open()?;
    let info = dfu.info().map_err(dfu_error)?;
    if image.len() > info.flash_size as usize {
        return Err(ApiError::new(
            "dfu",
            format!(
                "固件 {} 字节超过 flash {} 字节",
                image.len(),
                info.flash_size
            ),
        ));
    }
    let handle = app.clone();
    let report = nut108_dfu::flash::flash_image(
        &mut dfu,
        &image,
        APP_BASE,
        FlashOptions { verify, reset },
        |progress| {
            emit_progress(&handle, phase, progress.done as usize, progress.total);
        },
    )
    .map_err(dfu_error)?;
    let app_back = if report.reset {
        wait_for_app(Duration::from_secs(20))
    } else {
        false
    };
    Ok(DfuFlashReport {
        bytes: report.bytes,
        pages: report.pages,
        verified: report.verified,
        reset: report.reset,
        sha256: report.sha256,
        app_back,
    })
}
