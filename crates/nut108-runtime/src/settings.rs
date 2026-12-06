//! 应用设置：律动调参、开机自启与启动模式。
//!
//! 设置存一份 JSON：普通模式在数据目录，`--portable` 时在程序目录。
//! 这里不依赖 Tauri，也不直接碰设备；改设置时同步自启注册表的动作在调用方
//! （界面命令层或守护进程）——本模块只管类型与文件。
//!
//! P1 起从 `nut108-app` 搬到这里：守护进程与界面共用同一份类型和同一套读写，
//! 避免「两个进程各写一份 settings.json 解析」这种漂移。

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use nut108_core::error::{Error, Result};
use serde::{Deserialize, Serialize};

/// 律动调参文件尾缀；与方案/备份分开，避免方案应用时被覆盖。
pub const SETTINGS_FILE: &str = "settings.json";

/// 音乐律动参数。默认值与固件 69.0.2 第六版调参一致。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct RhythmSettings {
    /// 回环设备友好名；`None` = 跟随系统默认输出。
    pub device: Option<String>,
    /// 目标帧率；compact 上限 30，full 上限 10。
    pub fps: u8,
    /// 灵敏度：动态跨度 = 20 × gain dB。
    pub gain: f32,
    /// 去白程度。
    pub desat: f32,
    /// 低频 shelf 补偿 dB。
    pub tilt_db: f32,
    /// 无能量段亮度下限。
    pub floor: f32,
    /// 全局亮度缩放（只压发光，不改柱高）。
    pub peak: f32,
}

impl Default for RhythmSettings {
    fn default() -> Self {
        Self {
            device: None,
            fps: 30,
            gain: 0.6,
            desat: 0.25,
            tilt_db: 16.0,
            floor: 0.0,
            peak: 1.0,
        }
    }
}

impl RhythmSettings {
    /// 校验范围。与 `nut108_audio::AudioConfig::validate()` 保持一致；
    /// 命令层启动推流时会再按 audio crate 的口径校验一次。
    pub fn validate(&self) -> Result<()> {
        let finite = |value: f32| value.is_finite();
        if !(1..=30).contains(&self.fps) {
            return Err(Error::Audio(format!(
                "fps 必须在 1..=30，收到 {}",
                self.fps
            )));
        }
        if !finite(self.gain) || !(0.0..=3.0).contains(&self.gain) {
            return Err(Error::Audio("gain 必须在 0..=3".into()));
        }
        if !finite(self.desat) || !(0.0..=1.0).contains(&self.desat) {
            return Err(Error::Audio("desat 必须在 0..=1".into()));
        }
        if !finite(self.tilt_db) || !(-30.0..=30.0).contains(&self.tilt_db) {
            return Err(Error::Audio("tilt 必须在 -30..=30 dB".into()));
        }
        if !finite(self.floor) || !(0.0..=1.0).contains(&self.floor) {
            return Err(Error::Audio("floor 必须在 0..=1".into()));
        }
        if !finite(self.peak) || !(0.0..=2.0).contains(&self.peak) {
            return Err(Error::Audio("peak 必须在 0..=2".into()));
        }
        if let Some(name) = self.device.as_ref()
            && name.trim().is_empty()
        {
            return Err(Error::Audio("回环设备名不能为空".into()));
        }
        Ok(())
    }
}

/// 应用启动后进入的模式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupMode {
    /// 普通模式：只连接设备，等用户操作。
    #[default]
    Normal,
    /// 律动模式：设备就绪后自动开始推流。
    Rhythm,
}

/// 持久化设置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct AppSettings {
    /// 音乐律动参数。
    pub rhythm: RhythmSettings,
    /// 是否写入 Windows 启动项。
    pub autostart: bool,
    /// 启动后进入的模式。
    pub startup_mode: StartupMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            rhythm: RhythmSettings::default(),
            autostart: false,
            startup_mode: StartupMode::Normal,
        }
    }
}

impl AppSettings {
    /// 再校验一次整体设置；目前只有律动参数有约束。
    pub fn validate(&self) -> Result<()> {
        self.rhythm.validate()
    }
}

/// 配置文件路径：普通模式在数据目录，便携模式在程序目录。
#[must_use]
pub fn settings_path(portable: bool, data_dir: &Path, program_dir: &Path) -> PathBuf {
    let base = if portable { program_dir } else { data_dir };
    base.join(SETTINGS_FILE)
}

/// 读取设置。文件缺失或损坏时回退默认值，不阻断启动。
#[must_use]
pub fn load(path: &Path) -> AppSettings {
    let Ok(text) = fs::read_to_string(path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// 原子写入设置。写临时文件 → flush → rename，失败时清掉临时文件。
pub fn save(path: &Path, settings: &AppSettings) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::Io("设置路径没有父目录".into()))?;
    fs::create_dir_all(parent).map_err(|error| Error::Io(format!("创建设置目录失败: {error}")))?;
    let text = serde_json::to_string_pretty(settings)?;
    let temp = path.with_extension("json.tmp");
    let result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(Error::Io(format!("写入设置失败: {error}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "nut108-settings-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn default_matches_firmware_tuning() {
        let settings = AppSettings::default();
        assert!(!settings.autostart);
        assert_eq!(settings.startup_mode, StartupMode::Normal);
        assert_eq!(settings.rhythm.fps, 30);
        assert_eq!(settings.rhythm.gain, 0.6);
        assert_eq!(settings.rhythm.tilt_db, 16.0);
        assert_eq!(settings.rhythm.peak, 1.0);
        settings.validate().unwrap();
    }

    #[test]
    fn save_load_roundtrip_leaves_no_temp_file() {
        let dir = temp_dir("roundtrip");
        let path = settings_path(false, &dir, &dir);
        let settings = AppSettings {
            autostart: true,
            startup_mode: StartupMode::Rhythm,
            rhythm: RhythmSettings {
                device: Some("扬声器 (测试)".into()),
                fps: 24,
                ..RhythmSettings::default()
            },
        };
        save(&path, &settings).unwrap();
        assert_eq!(load(&path), settings);
        assert!(!path.with_extension("json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_broken_file_falls_back_to_default() {
        let dir = temp_dir("broken");
        let path = settings_path(false, &dir, &dir);
        assert_eq!(load(&path), AppSettings::default());
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load(&path), AppSettings::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validation_rejects_out_of_range_values() {
        let mut settings = AppSettings::default();
        settings.rhythm.fps = 0;
        assert!(settings.validate().is_err());
        settings.rhythm.fps = 30;
        settings.rhythm.gain = f32::NAN;
        assert!(settings.validate().is_err());
        settings.rhythm.gain = 0.6;
        settings.rhythm.device = Some("  ".into());
        assert!(settings.validate().is_err());
    }
}
