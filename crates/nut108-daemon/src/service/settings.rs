//! 应用设置（M7 律动调参、自启与启动模式）。
//!
//! 类型与文件读写在 `nut108_runtime::settings`，守护进程与界面共用一份。
//!
//! 写入要同时动三处，顺序不能反：
//!
//! 1. 校验参数（越界的 fps / gain 不该落盘，否则下次启动律动直接报错）；
//! 2. 注册表 Run 项（外部可见的副作用，失败就不该假装「已保存」）；
//! 3. `settings.json`，最后才改内存。
//!
//! 自启的目标是 **`nut108d.exe`**：登录时拉起常驻进程，界面关着也能连设备、放律动。

use std::sync::Arc;

use nut108_core::error::Error;
use nut108_ipc::ApiError;
use nut108_runtime::settings::AppSettings;

use crate::app::{Daemon, program_dir};
use crate::autostart;

/// 读设置。`autostart` 以注册表实际状态为准：
/// 用户可能手动删过启动项，界面显示的开关不能和系统不一致。
#[must_use]
pub fn get(daemon: &Arc<Daemon>) -> AppSettings {
    let mut settings = daemon.settings();
    if let Some(enabled) = autostart::is_enabled() {
        settings.autostart = enabled;
    }
    settings
}

/// 保存设置。返回落盘后的值（`autostart` 按注册表实际结果回填）。
pub fn update(daemon: &Arc<Daemon>, settings: AppSettings) -> Result<AppSettings, ApiError> {
    settings.validate().map_err(ApiError::from)?;

    if settings.autostart {
        autostart::enable(&daemon_exe()?, daemon.portable()).map_err(ApiError::from)?;
    } else {
        autostart::disable().map_err(ApiError::from)?;
    }

    nut108_runtime::settings::save(daemon.settings_path(), &settings).map_err(ApiError::from)?;
    daemon.set_settings(settings.clone());
    Ok(get(daemon))
}

/// 恢复默认设置：律动参数回到固件第六版调参，并关闭开机自启。
///
/// 只动主机侧 `settings.json` / Run 项，不碰设备、方案或 EEPROM。
pub fn reset(daemon: &Arc<Daemon>) -> Result<AppSettings, ApiError> {
    // 先关外部可见的自启项，再落盘；失败时不把「已恢复」写进内存。
    autostart::disable().map_err(ApiError::from)?;
    let settings = AppSettings::default();
    nut108_runtime::settings::save(daemon.settings_path(), &settings).map_err(ApiError::from)?;
    daemon.set_settings(settings);
    Ok(get(daemon))
}

/// 自启目标：与守护进程同目录的 `nut108d.exe`。
pub fn daemon_exe() -> Result<std::path::PathBuf, ApiError> {
    program_dir()
        .map(|dir| dir.join(autostart::DAEMON_EXE))
        .map_err(|error: Error| ApiError::from(error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[test]
    fn get_prefers_the_registry_state() {
        // 无论 settings.json 里写的是什么，`autostart` 都以注册表为准。
        let settings = get(&daemon());
        let expected = autostart::is_enabled().unwrap_or(false);
        assert_eq!(settings.autostart, expected);
    }

    #[test]
    fn invalid_rhythm_settings_are_rejected_before_touching_disk() {
        let daemon = daemon();
        let mut settings = daemon.settings();
        settings.rhythm.fps = 0;
        let error = update(&daemon, settings).expect_err("fps=0 必须被拒");
        assert_eq!(error.code, "audio", "{}", error.message);
    }

    #[test]
    fn daemon_exe_sits_next_to_the_daemon() {
        let exe = daemon_exe().expect("路径可得");
        assert_eq!(
            exe.file_name().and_then(|name| name.to_str()),
            Some(autostart::DAEMON_EXE)
        );
    }
}
