//! 固件镜像：读文件、算哈希、按预期哈希校验。
//!
//! 原厂与自编译固件都是裸 `.bin`（无头部、无签名），因此“校验”只能做到
//! 长度 + SHA-256 + 目标 flash 范围；这点在文档里必须说清，不能假装有签名链。

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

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
}
