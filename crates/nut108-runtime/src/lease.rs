//! 跨进程租约：设备独占与 ProfileStore 互斥都走这里。
//!
//! Windows 用 `LockFileEx`（fs4 封装），Linux/macOS 用 `flock`。
//! 租约随文件句柄关闭自动释放 —— 进程崩溃也不会留下死锁。

use std::fs::{File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use nut108_core::error::{Error, Result};

/// 租约类型。两类锁**不共用**文件，避免设备占用与配置写入互相拖死。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeaseKind {
    /// 设备独占（GUI 与 CLI 同时只允许一个持有）。
    Device,
    /// ProfileStore 写入互斥。
    Profile,
}

impl LeaseKind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Profile => "profile",
        }
    }
}

/// 已持有的租约；`Drop` 时释放。
#[derive(Debug)]
pub struct FileLease {
    file: File,
    path: PathBuf,
}

impl FileLease {
    /// 在 `dir` 下按 `kind + identity` 抢占租约。
    ///
    /// 已被其他句柄/进程持有时返回 [`Error::DeviceBusy`]。
    pub fn acquire(dir: &Path, kind: LeaseKind, identity: &str) -> Result<Self> {
        std::fs::create_dir_all(dir)
            .map_err(|error| Error::Io(format!("创建租约目录失败: {error}")))?;

        let path = dir.join(format!("{}-{:016x}.lock", kind.prefix(), hash(identity)));
        let file = match OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
        {
            Ok(file) => file,
            // 另一个进程以独占共享模式打开锁文件时，连 open 都会失败，走不到 try_lock。
            // 语义上这就是「设备被别人占着」，不要把它暴露成 os error 5——
            // 界面与 CLI 都按 `device-busy` 分支提示用户。
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(Error::DeviceBusy(format!("租约文件 {}", path.display())));
            }
            Err(error) => return Err(Error::Io(format!("打开租约文件失败: {error}"))),
        };

        // Rust 1.89 起 std 自带跨平台文件锁，不必引第三方 crate
        match file.try_lock() {
            Ok(()) => Ok(Self { file, path }),
            Err(std::fs::TryLockError::WouldBlock) => Err(Error::DeviceBusy(format!(
                "{} 已被其他进程占用",
                path.display()
            ))),
            Err(std::fs::TryLockError::Error(error)) => {
                Err(Error::Io(format!("加锁失败: {error}")))
            }
        }
    }

    /// 租约文件路径（排障用）。
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for FileLease {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn hash(identity: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    identity.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nut108-lease-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn second_acquire_is_busy() {
        let dir = temp_dir("busy");
        let first =
            FileLease::acquire(&dir, LeaseKind::Device, "0x342D:0xE554#1").expect("首个租约");
        let error = FileLease::acquire(&dir, LeaseKind::Device, "0x342D:0xE554#1").unwrap_err();
        assert_eq!(error.code(), "device-busy");
        drop(first);
        let _again = FileLease::acquire(&dir, LeaseKind::Device, "0x342D:0xE554#1")
            .expect("释放后可重新取得");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn device_and_profile_leases_are_independent() {
        let dir = temp_dir("independent");
        let _device = FileLease::acquire(&dir, LeaseKind::Device, "id").expect("设备租约");
        let _profile = FileLease::acquire(&dir, LeaseKind::Profile, "id").expect("配置租约");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn different_identity_does_not_conflict() {
        let dir = temp_dir("identity");
        let _a = FileLease::acquire(&dir, LeaseKind::Device, "a").expect("租约 a");
        let _b = FileLease::acquire(&dir, LeaseKind::Device, "b").expect("租约 b");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
