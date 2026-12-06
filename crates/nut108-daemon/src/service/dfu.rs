//! DFU 刷机（WB32 私有协议）。
//!
//! 与 `nut108 dfu` CLI 同一套语义与三条铁律：
//!
//! 1. 刷写 / 恢复必须由前端显式传 `confirmed`，命令本身不再二次确认；
//! 2. 备份默认整片读并写同名 `.json`（含 SHA-256），恢复前强制校验；
//! 3. 读保护不自动解锁（写选项字节等于整片擦除），只报错并指向官方 `-t`。
//!
//! 进度经 `dfu://progress` 广播。DFU 是**另一条 USB 设备**（bootloader），
//! 与设备会话无关；刷写期间应用模式的设备会消失，actor 的重连循环会一直失败，
//! 这是正常的，不需要额外处理。
//!
//! 这些操作动辄几分钟，客户端必须用 `LONG_TIMEOUT`（600 s）。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nut108_dfu::backup;
use nut108_dfu::catalog::{self, Kind};
use nut108_dfu::device::Wb32Dfu;
use nut108_dfu::protocol::APP_BASE;
use nut108_dfu::transport::{NusbTransport, app_present, list_dfu_devices};
use nut108_dfu::{FirmwareImage, FlashOptions};
use nut108_ipc::ApiError;
use serde::Serialize;

use super::blocking;
use crate::app::Daemon;

/// 进度事件名。前端 `subscribe("dfu://progress")` 用的就是它。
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

/// 一键刷写结果：在 [`DfuFlashReport`] 上补「刷的是哪份固件」。
#[derive(Debug, Clone, Serialize)]
pub struct DfuInstallReport {
    /// 目标 id（`update` / `stock`）。
    pub target: String,
    /// 界面标题。
    pub label: String,
    /// 目标版本。
    pub version: String,
    /// 固件类别（`signalrgb` / `stock`）。
    pub kind: Kind,
    /// flash 过程报告。
    #[serde(flatten)]
    pub report: DfuFlashReport,
}

fn dfu_error(error: nut108_dfu::Error) -> ApiError {
    ApiError::new("dfu", error.to_string())
}

fn open() -> Result<Wb32Dfu<NusbTransport>, ApiError> {
    Wb32Dfu::open().map_err(dfu_error)
}

fn emit_progress(daemon: &Daemon, phase: &'static str, done: usize, total: u32) {
    let done = u32::try_from(done).unwrap_or(u32::MAX);
    daemon.publish(PROGRESS_EVENT, &DfuProgress { phase, done, total });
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

/// 应用模式 / DFU 模式在线情况（不打开设备，纯枚举）。
pub async fn status() -> Result<DfuStatus, ApiError> {
    blocking(|| {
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
    })
    .await
}

/// 读 bootloader 的芯片信息（需要设备已在 DFU 模式）。
pub async fn info() -> Result<DfuInfo, ApiError> {
    blocking(|| {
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
pub async fn backup_flash(
    daemon: &Arc<Daemon>,
    path: String,
    size: Option<u32>,
) -> Result<DfuBackupReport, ApiError> {
    let shared = daemon.clone();
    blocking(move || {
        let mut dfu = open()?;
        let info = dfu.info().map_err(dfu_error)?;
        let total = size.unwrap_or(info.flash_size);
        let captured = backup::capture(&mut dfu, Some(total), |done| {
            emit_progress(&shared, "backup", done, total);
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
pub async fn flash(
    daemon: &Arc<Daemon>,
    path: String,
    sha256: Option<String>,
    verify: bool,
    reset: bool,
    confirmed: bool,
) -> Result<DfuFlashReport, ApiError> {
    let shared = daemon.clone();
    blocking(move || {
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
        flash_image(&shared, image, verify, reset, "flash")
    })
    .await
}

/// 从备份文件恢复（同名 `.json` 存在时强制校验 SHA-256）。
pub async fn restore(
    daemon: &Arc<Daemon>,
    path: String,
    confirmed: bool,
) -> Result<DfuFlashReport, ApiError> {
    let shared = daemon.clone();
    blocking(move || {
        if !confirmed {
            return Err(ApiError::new(
                "dfu",
                "恢复会覆盖整个应用区且不可撤销；请在界面上确认后重试",
            ));
        }
        let loaded = backup::load(&PathBuf::from(&path)).map_err(dfu_error)?;
        let image = FirmwareImage::from_bytes(loaded.bytes).map_err(dfu_error)?;
        flash_image(&shared, image, true, true, "restore")
    })
    .await
}

/// 一键刷写内置固件（`update` / `stock`）。
///
/// 与 [`flash`] 的区别只在固件来源：路径由内置目录解析，SHA-256 在目录层
/// 已复核过一遍，这里再经 [`FirmwareImage::verify_sha256`] 复核。`confirmed`
/// 的语义与自定义刷写完全一致——界面确认之前一律拒绝，且拒绝发生在打开
/// USB 设备之前。
pub async fn install(
    daemon: &Arc<Daemon>,
    target: String,
    confirmed: bool,
) -> Result<DfuInstallReport, ApiError> {
    let shared = daemon.clone();
    blocking(move || {
        if !confirmed {
            return Err(ApiError::new(
                "dfu",
                "一键刷写会覆盖整个应用区且不可撤销；请在界面上确认后重试",
            ));
        }
        let firmware = catalog::resolve(&target).map_err(dfu_error)?;
        // 原厂固件走 `restore` 进度相位：界面文案是「还原」而不是「更新」。
        let phase = if firmware.entry.kind == Kind::Stock {
            "restore"
        } else {
            "flash"
        };
        let image = firmware.image().map_err(dfu_error)?;
        let report = flash_image(&shared, image, true, true, phase)?;
        Ok(DfuInstallReport {
            target: firmware.entry.id,
            label: firmware.entry.label,
            version: firmware.entry.version,
            kind: firmware.entry.kind,
            report,
        })
    })
    .await
}

/// 只让 bootloader 复位回应用模式（不写 flash）。
pub async fn reset() -> Result<bool, ApiError> {
    blocking(|| {
        let mut dfu = open()?;
        dfu.info().map_err(dfu_error)?;
        dfu.reset().map_err(dfu_error)?;
        Ok(wait_for_app(Duration::from_secs(15)))
    })
    .await
}

fn flash_image(
    daemon: &Daemon,
    image: FirmwareImage,
    verify: bool,
    reset: bool,
    phase: &'static str,
) -> Result<DfuFlashReport, ApiError> {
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
    let report = nut108_dfu::flash::flash_image(
        &mut dfu,
        &image,
        APP_BASE,
        FlashOptions { verify, reset },
        |progress| {
            emit_progress(daemon, phase, progress.done as usize, progress.total);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn status_never_needs_a_device() {
        // 纯枚举：没有 DFU 设备也要返回结构，而不是报错。
        let status = status().await.expect("枚举不该失败");
        assert!(status.devices.len() <= 8);
    }

    #[tokio::test]
    async fn flash_without_confirmation_is_rejected_before_touching_usb() {
        let daemon =
            Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"));
        let error = flash(&daemon, "C:/nope.bin".into(), None, true, true, false)
            .await
            .expect_err("未确认必须拒绝");
        assert_eq!(error.code, "dfu");
        assert!(error.message.contains("不可撤销"), "{}", error.message);
    }

    #[tokio::test]
    async fn restore_without_confirmation_is_rejected() {
        let daemon =
            Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"));
        let error = restore(&daemon, "C:/nope.bin".into(), false)
            .await
            .expect_err("未确认必须拒绝");
        assert_eq!(error.code, "dfu");
    }

    #[tokio::test]
    async fn install_without_confirmation_is_rejected() {
        let daemon =
            Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"));
        let error = install(&daemon, "update".into(), false)
            .await
            .expect_err("未确认必须拒绝");
        assert_eq!(error.code, "dfu");
        assert!(error.message.contains("不可撤销"), "{}", error.message);
    }

    #[tokio::test]
    async fn install_with_unknown_target_fails_before_opening_usb() {
        // 目录解析失败必须发生在 `open()` 之前：测试机上没有 DFU 设备，
        // 若实现先开设备，这里会拿到 NotFound 而不是「没有 id」。
        let daemon =
            Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"));
        let error = install(&daemon, "nope".into(), true)
            .await
            .expect_err("未知目标必须拒绝");
        assert!(error.message.contains("nope"), "{}", error.message);
    }
}
