//! 逐键上色预设：列表、保存、重命名、删除。
//!
//! 预设是**主机侧数据**（文件在数据目录的 `paint-presets/` 下），只保存用户
//! 锁定的格子与颜色，不来自设备回读，也不写设备。文件读写本身很快（最多
//! 20 个 JSON），`PaintPresetStore` 自带跨进程文件锁，不需要线程池。

use nut108_ipc::ApiError;
use nut108_runtime::paint_preset::{PaintCell, PaintPreset};
use serde::Serialize;

use crate::app::Daemon;

/// 预设列表结果。
#[derive(Debug, Serialize)]
pub struct PresetListing {
    /// 可用预设（含格子与颜色）。
    pub presets: Vec<PaintPreset>,
    /// 损坏预设说明（已隔离）。
    pub broken: Vec<String>,
}

/// 列出全部上色预设。
pub fn list(daemon: &Daemon) -> Result<PresetListing, ApiError> {
    let listing = daemon.presets().list().map_err(ApiError::from)?;
    Ok(PresetListing {
        presets: listing.presets,
        broken: listing
            .broken
            .iter()
            .map(|broken| format!("{}：{}", broken.path.display(), broken.reason))
            .collect(),
    })
}

/// 保存一份上色预设（名字 + 锁定格集合）。
pub fn save(daemon: &Daemon, name: String, cells: Vec<PaintCell>) -> Result<PaintPreset, ApiError> {
    let mut preset = PaintPreset::new(name, cells);
    daemon.presets().save(&mut preset).map_err(ApiError::from)?;
    Ok(preset)
}

/// 重命名。
pub fn rename(daemon: &Daemon, id: &str, name: &str) -> Result<PaintPreset, ApiError> {
    daemon.presets().rename(id, name).map_err(ApiError::from)
}

/// 删除。
pub fn delete(daemon: &Daemon, id: &str) -> Result<(), ApiError> {
    daemon.presets().delete(id).map_err(ApiError::from)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[test]
    fn empty_cells_are_rejected_without_touching_disk() {
        let daemon = daemon();
        let error = save(&daemon, "空预设".into(), Vec::new()).expect_err("空预设必须拒绝");
        assert_eq!(error.code, "preset");
    }

    #[test]
    fn deleting_a_missing_preset_is_an_error() {
        let daemon = daemon();
        let error = delete(&daemon, "no-such-preset").expect_err("不存在");
        assert_eq!(error.code, "preset");
    }

    #[test]
    fn listing_never_fails_even_without_directory() {
        let daemon = daemon();
        let listing = list(&daemon).expect("列表不应失败");
        assert!(listing.presets.len() <= nut108_runtime::paint_preset::MAX_PRESETS);
    }
}
