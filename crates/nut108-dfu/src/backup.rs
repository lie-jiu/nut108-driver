//! 备份文件格式：`xxx.bin`（整片 flash）+ `xxx.bin.json`（元数据与 SHA-256）。
//!
//! 备份的是**应用区**（0x08000000 起），不含 bootloader；bootloader 在系统区
//! 且读保护，本来也读不到。恢复就是把这份 bin 原样刷回去。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::device::{ChipInfo, Wb32Dfu, ensure_in_range};
use crate::error::{Error, Result};
use crate::protocol::APP_BASE;
use crate::transport::Transport;

/// 备份元数据 schema。
pub const BACKUP_SCHEMA: &str = "nut108.dfu-backup/1";

/// 备份元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupMeta {
    /// 固定为 [`BACKUP_SCHEMA`]。
    pub schema: String,
    /// 创建时间（Unix 秒）。
    pub created_unix: u64,
    /// flash 基址。
    pub base: u32,
    /// 备份字节数。
    pub size: u32,
    /// 内容的 SHA-256（小写十六进制）。
    pub sha256: String,
    /// 芯片 ID。
    pub chip_id: u32,
    /// flash 大小。
    pub flash_size: u32,
    /// SRAM 大小。
    pub sram_size: u32,
    /// bootloader 版本，例如 `1.4`。
    pub bootloader: String,
}

/// 一次备份的内存表示。
#[derive(Debug, Clone)]
pub struct Backup {
    /// flash 内容。
    pub bytes: Vec<u8>,
    /// 元数据。
    pub meta: BackupMeta,
}

/// 读整片（或指定长度）flash 并生成备份。
///
/// # Errors
///
/// `size` 为 0、越界、读保护或传输失败。
pub fn capture<T: Transport>(
    dfu: &mut Wb32Dfu<T>,
    size: Option<u32>,
    progress: impl FnMut(usize),
) -> Result<Backup> {
    let info = dfu.info()?;
    let size = size.unwrap_or(info.flash_size);
    if size == 0 {
        return Err(Error::Image("备份长度不能为 0".to_string()));
    }
    ensure_in_range(APP_BASE, size as usize, &info)?;
    let bytes = dfu.read_flash(APP_BASE, size as usize, progress)?;
    let sha256 = hex(&Sha256::digest(&bytes));
    let chip = ChipInfo::from(info);
    Ok(Backup {
        bytes,
        meta: BackupMeta {
            schema: BACKUP_SCHEMA.to_string(),
            created_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0),
            base: APP_BASE,
            size,
            sha256,
            chip_id: chip.chip_id,
            flash_size: chip.flash_size,
            sram_size: chip.sram_size,
            bootloader: chip.bootloader,
        },
    })
}

/// 写入 `<bin_path>` 与 `<bin_path>.json`，返回元数据文件路径。
///
/// # Errors
///
/// 任一路径写失败。
pub fn save(backup: &Backup, bin_path: &Path) -> Result<PathBuf> {
    if let Some(parent) = bin_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| Error::Io(format!("创建 {} 失败: {error}", parent.display())))?;
    }
    std::fs::write(bin_path, &backup.bytes)
        .map_err(|error| Error::Io(format!("写入 {} 失败: {error}", bin_path.display())))?;
    let meta_path = meta_path(bin_path);
    let text = serde_json::to_string_pretty(&backup.meta)
        .map_err(|error| Error::Image(format!("序列化备份元数据失败: {error}")))?;
    std::fs::write(&meta_path, format!("{text}\n"))
        .map_err(|error| Error::Io(format!("写入 {} 失败: {error}", meta_path.display())))?;
    Ok(meta_path)
}

/// 读取备份：bin 必填，同名 `.json` 存在则校验 schema 与 SHA-256。
///
/// # Errors
///
/// 文件缺失、元数据 schema 不认、哈希与内容不一致。
pub fn load(bin_path: &Path) -> Result<Backup> {
    let bytes = std::fs::read(bin_path)
        .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", bin_path.display())))?;
    if bytes.is_empty() {
        return Err(Error::Image("备份文件为空".to_string()));
    }
    let sha256 = hex(&Sha256::digest(&bytes));

    let meta_path = meta_path(bin_path);
    let meta = if meta_path.exists() {
        let text = std::fs::read_to_string(&meta_path)
            .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", meta_path.display())))?;
        let meta: BackupMeta = serde_json::from_str(&text).map_err(|error| {
            Error::Image(format!(
                "{} 不是合法的备份元数据: {error}",
                meta_path.display()
            ))
        })?;
        if meta.schema != BACKUP_SCHEMA {
            return Err(Error::Image(format!(
                "备份 schema 不匹配：{}（期望 {BACKUP_SCHEMA}）",
                meta.schema
            )));
        }
        if meta.size as usize != bytes.len() {
            return Err(Error::Image(format!(
                "备份长度不一致：元数据 {} 字节，文件 {} 字节",
                meta.size,
                bytes.len()
            )));
        }
        if meta.sha256 != sha256 {
            return Err(Error::Image(format!(
                "备份哈希不一致：文件 {sha256}，元数据 {}",
                meta.sha256
            )));
        }
        Some(meta)
    } else {
        None
    };

    let meta = meta.unwrap_or_else(|| BackupMeta {
        schema: BACKUP_SCHEMA.to_string(),
        created_unix: 0,
        base: APP_BASE,
        size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
        sha256: sha256.clone(),
        chip_id: 0,
        flash_size: 0,
        sram_size: 0,
        bootloader: String::new(),
    });

    Ok(Backup { bytes, meta })
}

/// 元数据路径：`foo.bin` → `foo.bin.json`。
#[must_use]
pub fn meta_path(bin_path: &Path) -> PathBuf {
    let mut name = bin_path.as_os_str().to_os_string();
    name.push(".json");
    PathBuf::from(name)
}

fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::fake::FakeDevice;

    #[test]
    fn capture_reads_full_flash_and_hashes_it() {
        let mut device = FakeDevice::new();
        device.flash[0] = 0x42;
        let mut dfu = Wb32Dfu::new(device);
        let backup = capture(&mut dfu, Some(512), |_| {}).expect("备份");
        assert_eq!(backup.bytes.len(), 512);
        assert_eq!(backup.bytes[0], 0x42);
        assert_eq!(backup.meta.size, 512);
        assert_eq!(backup.meta.base, APP_BASE);
        assert_eq!(backup.meta.bootloader, "0.4");
        assert_eq!(backup.meta.sha256.len(), 64);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().expect("临时目录");
        let bin = dir.path().join("backup.bin");
        let mut device = FakeDevice::new();
        device.flash[7] = 0x99;
        let mut dfu = Wb32Dfu::new(device);
        let backup = capture(&mut dfu, Some(256), |_| {}).expect("备份");
        let meta = save(&backup, &bin).expect("保存");

        assert!(bin.exists() && meta.exists());
        let loaded = load(&bin).expect("读取");
        assert_eq!(loaded.bytes, backup.bytes);
        assert_eq!(loaded.meta.sha256, backup.meta.sha256);
    }

    #[test]
    fn tampering_is_detected() {
        let dir = tempfile::tempdir().expect("临时目录");
        let bin = dir.path().join("backup.bin");
        let mut dfu = Wb32Dfu::new(FakeDevice::new());
        let backup = capture(&mut dfu, Some(256), |_| {}).expect("备份");
        save(&backup, &bin).expect("保存");

        let mut bytes = std::fs::read(&bin).expect("读");
        bytes[0] ^= 0xFF;
        std::fs::write(&bin, bytes).expect("改");
        assert!(load(&bin).is_err(), "内容改动必须被元数据哈希抓到");
    }

    #[test]
    fn missing_sidecar_still_loads() {
        let dir = tempfile::tempdir().expect("临时目录");
        let bin = dir.path().join("raw.bin");
        std::fs::write(&bin, [0u8; 32]).expect("写");
        let loaded = load(&bin).expect("无元数据也能读");
        assert_eq!(loaded.bytes.len(), 32);
        assert_eq!(loaded.meta.size, 32);
    }
}
