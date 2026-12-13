//! 固件镜像：读文件、算哈希、按预期哈希校验。
//!
//! 原厂与自编译固件都是裸 `.bin`（无头部、无签名），因此“校验”只能做到
//! 长度 + SHA-256 + 目标 flash 范围 + 向量表像不像这颗芯片的固件；这点在
//! 文档里必须说清，不能假装有签名链。

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::protocol::{APP_BASE, RawChipInfo};

/// 初始栈指针所在的 SRAM 基址（WB32FQ95）。
pub const SRAM_BASE: u32 = 0x2000_0000;
/// SRAM 窗口上限：128 KiB。远大于 WB32FQ95 的 36 KiB，只用于排除「这根本不是固件」。
pub const SRAM_WINDOW: u32 = 0x0002_0000;
/// flash 窗口上限：16 MiB。WB32FQ95 实际 256 KiB，这里只做粗筛。
pub const FLASH_WINDOW: u32 = 0x0100_0000;

/// 一个已读入内存的固件镜像。
#[derive(Debug, Clone)]
pub struct FirmwareImage {
    bytes: Vec<u8>,
    sha256: String,
    source: Option<PathBuf>,
}

impl FirmwareImage {
    /// 从文件读取。
    ///
    /// # Errors
    ///
    /// 读失败或文件为空。
    pub fn from_file(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)
            .map_err(|error| Error::Io(format!("读取 {} 失败: {error}", path.display())))?;
        let mut image = Self::from_bytes(bytes)?;
        image.source = Some(path.to_path_buf());
        Ok(image)
    }

    /// 从内存字节构造。
    ///
    /// # Errors
    ///
    /// 空镜像直接拒绝：刷 0 字节没有意义，而且会让人误以为刷成功。
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        if bytes.is_empty() {
            return Err(Error::Image("固件文件为空".to_string()));
        }
        let sha256 = hex(&Sha256::digest(&bytes));
        Ok(Self {
            bytes,
            sha256,
            source: None,
        })
    }

    /// 镜像字节。
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// 长度（字节）。
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// 是否为空（构造时已拒绝，保留给 clippy 的 `len_without_is_empty`）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// 小写十六进制 SHA-256。
    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// 来源路径（从内存构造时为空）。
    #[must_use]
    pub fn source(&self) -> Option<&Path> {
        self.source.as_deref()
    }

    /// 与预期哈希比对（大小写不敏感）。
    ///
    /// # Errors
    ///
    /// 哈希不等或长度不是 64 个十六进制字符。
    pub fn verify_sha256(&self, expected: &str) -> Result<()> {
        let expected = expected.trim().to_ascii_lowercase();
        if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Image(format!(
                "预期哈希不是 64 位十六进制：{expected}"
            )));
        }
        if expected != self.sha256 {
            return Err(Error::Image(format!(
                "SHA-256 不匹配：实际 {}，预期 {expected}",
                self.sha256
            )));
        }
        Ok(())
    }

    /// 刷写前检查向量表：这是一份「WB32FQ95 应用区固件」吗。
    ///
    /// 裸 bin 没有签名，这条检查挡的是**根本不是固件**的文件——最典型的是把
    /// HTTP 错误页或空壳资产存成了 `.bin`。哈希只能证明「文件没被改过」，
    /// 证明不了「它是一份固件」，所以必须在刷写前单独看一眼。
    ///
    /// # Errors
    ///
    /// 不足 8 字节、初始 SP 不在 SRAM、Reset 不在应用区或没有 Thumb 位。
    pub fn validate_vector_table(&self, info: &RawChipInfo) -> Result<()> {
        let (sp, reset) = vector_pair(&self.bytes)?;
        if let Some(problem) = vector_problem(sp, reset) {
            return Err(Error::Image(problem));
        }
        let sram_limit = SRAM_BASE.saturating_add(info.sram_size);
        if sp > sram_limit {
            return Err(Error::Image(format!(
                "初始 SP 0x{sp:08X} 超过芯片 SRAM 上界 0x{sram_limit:08X}（SRAM {} 字节）",
                info.sram_size
            )));
        }
        let app_limit = info.app_limit();
        if reset < APP_BASE || reset >= app_limit {
            return Err(Error::Image(format!(
                "Reset 向量 0x{reset:08X} 不在应用区 0x{APP_BASE:08X}..0x{app_limit:08X}"
            )));
        }
        Ok(())
    }
}

/// 取向量表前两项：初始 SP 与 Reset 处理入口（小端）。
fn vector_pair(bytes: &[u8]) -> Result<(u32, u32)> {
    if bytes.len() < 8 {
        return Err(Error::Image(format!(
            "固件只有 {} 字节，放不下向量表（初始 SP + Reset 共 8 字节）",
            bytes.len()
        )));
    }
    let sp = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let reset = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    Ok((sp, reset))
}

/// 不做芯片查询的通用检查：前 8 字节像不像这颗芯片的应用区固件。
///
/// `catalog` 在打开 USB 设备之前就能用它标记「内置固件不可用」；真正刷写前
/// 还会再走一遍更严格的 [`FirmwareImage::validate_vector_table`]。
#[must_use]
pub fn vector_table_problem(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 8 {
        return Some(format!(
            "固件只有 {} 字节，放不下向量表（初始 SP + Reset 共 8 字节）",
            bytes.len()
        ));
    }
    let (sp, reset) = vector_pair(bytes).ok()?;
    vector_problem(sp, reset)
}

fn vector_problem(sp: u32, reset: u32) -> Option<String> {
    let sram_limit = SRAM_BASE + SRAM_WINDOW;
    if !(SRAM_BASE..=sram_limit).contains(&sp) {
        return Some(format!(
            "初始 SP 0x{sp:08X} 不落在 SRAM 窗口 0x{SRAM_BASE:08X}..0x{sram_limit:08X}：\
             这个文件不像 WB32 固件（下载到错误页或空资产时最常见）"
        ));
    }
    let flash_limit = APP_BASE + FLASH_WINDOW;
    if !(APP_BASE..flash_limit).contains(&reset) {
        return Some(format!(
            "Reset 向量 0x{reset:08X} 不落在 flash 窗口 0x{APP_BASE:08X}..0x{flash_limit:08X}：\
             这个文件不像 WB32 固件"
        ));
    }
    if (reset & 1) == 0 {
        return Some(format!(
            "Reset 向量 0x{reset:08X} 的 Thumb 位是 0：Cortex-M 必须从奇数地址取指，这个文件不是可执行固件"
        ));
    }
    None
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

    #[test]
    fn sha256_matches_known_vector() {
        let image = FirmwareImage::from_bytes(b"abc".to_vec()).expect("构造");
        assert_eq!(
            image.sha256(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn empty_image_is_rejected() {
        assert!(FirmwareImage::from_bytes(Vec::new()).is_err());
    }

    #[test]
    fn hash_check_is_case_insensitive_and_strict() {
        let image = FirmwareImage::from_bytes(b"abc".to_vec()).expect("构造");
        image
            .verify_sha256("BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD")
            .expect("大写也应通过");
        assert!(image.verify_sha256("deadbeef").is_err());
        assert!(image.verify_sha256(&"0".repeat(64)).is_err());
    }

    fn chip_info() -> crate::protocol::RawChipInfo {
        // 与真机一致：WB32FQ95 / 256 KiB flash / 36 KiB SRAM。
        crate::protocol::RawChipInfo {
            bootloader_major: 0,
            bootloader_minor: 4,
            chip_id: 0x3A50_E980,
            flash_size: 0x0004_0000,
            sram_size: 0x0000_9000,
        }
    }

    fn image_with_vectors(sp: u32, reset: u32) -> FirmwareImage {
        let mut bytes = vec![0u8; 64];
        bytes[0..4].copy_from_slice(&sp.to_le_bytes());
        bytes[4..8].copy_from_slice(&reset.to_le_bytes());
        FirmwareImage::from_bytes(bytes).expect("构造")
    }

    #[test]
    fn plausible_vector_table_passes() {
        let image = image_with_vectors(0x2000_0400, 0x0800_01B9);
        image.validate_vector_table(&chip_info()).expect("应当通过");
        assert!(vector_table_problem(image.bytes()).is_none());
    }

    #[test]
    fn html_error_page_is_rejected_as_not_a_firmware() {
        // 典型坏包：curl 没加 -f，404 页面被存成 .bin。
        let html = b"<!DOCTYPE html><html><body>404</body></html>".to_vec();
        let image = FirmwareImage::from_bytes(html).expect("非空就能构造");
        let error = image
            .validate_vector_table(&chip_info())
            .expect_err("必须拒绝");
        assert!(error.to_string().contains("SRAM"), "{error}");
    }

    #[test]
    fn sp_outside_sram_is_rejected() {
        let image = image_with_vectors(0x0000_0400, 0x0800_01B9);
        assert!(image.validate_vector_table(&chip_info()).is_err());
        let too_high = image_with_vectors(0x4000_0400, 0x0800_01B9);
        assert!(too_high.validate_vector_table(&chip_info()).is_err());
    }

    #[test]
    fn sp_above_chip_sram_is_rejected() {
        // 0x2000A000 在通用窗口内，但超过这颗芯片 36 KiB 的 SRAM（上界 0x20009000）。
        let image = image_with_vectors(0x2000_A000, 0x0800_01B9);
        let error = image
            .validate_vector_table(&chip_info())
            .expect_err("必须拒绝");
        assert!(error.to_string().contains("SRAM 上界"), "{error}");
    }

    #[test]
    fn reset_outside_flash_is_rejected() {
        let image = image_with_vectors(0x2000_0400, 0x2000_01B9);
        assert!(image.validate_vector_table(&chip_info()).is_err());
    }

    #[test]
    fn reset_beyond_chip_flash_is_rejected() {
        // 在通用 16 MiB 窗口内，但超出这颗芯片 256 KiB 的 flash。
        let image = image_with_vectors(0x2000_0400, 0x0804_01B9);
        let error = image
            .validate_vector_table(&chip_info())
            .expect_err("必须拒绝");
        assert!(error.to_string().contains("应用区"), "{error}");
    }

    #[test]
    fn reset_without_thumb_bit_is_rejected() {
        let image = image_with_vectors(0x2000_0400, 0x0800_01B8);
        let error = image
            .validate_vector_table(&chip_info())
            .expect_err("必须拒绝");
        assert!(error.to_string().contains("Thumb"), "{error}");
    }

    #[test]
    fn too_short_image_is_rejected() {
        let image = FirmwareImage::from_bytes(vec![0u8; 7]).expect("非空");
        assert!(image.validate_vector_table(&chip_info()).is_err());
        assert!(vector_table_problem(&[0u8; 7]).is_some());
    }
}
