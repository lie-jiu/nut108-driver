//! Windows 开机自启：只写当前用户的 Run 项，不碰系统范围。
//!
//! 关闭开关时删除同一个值；路径带空格时加引号，并带 `--autostart` 作为
//! 「本次由登录拉起」的标记。真正是否自动进律动由 `settings.json` 决定。
//! 便携模式必须同时带 `--portable`，否则登录后会去普通模式的数据目录读设置。

use std::path::Path;

use nut108_core::error::{Error, Result};

#[cfg(windows)]
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_SET_VALUE},
};

/// Run 项名称。改名字会让老用户留下一个失效的启动项，别随意改。
pub const APP_NAME: &str = "NUT108 Driver";
/// 登录拉起时带的参数。
pub const AUTOSTART_ARG: &str = "--autostart";
/// 便携模式参数：必须与 `AppState::new()` 的判定一致。
pub const PORTABLE_ARG: &str = "--portable";

#[cfg(windows)]
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// 生成 Run 项的值。带空格的路径必须加引号，否则 Windows 会按空格截断。
///
/// 便携模式要带上 `--portable`，否则重启后程序会去默认数据目录找 `settings.json`，
/// 读不到 `startup_mode=rhythm`，表现为「自启项在但没进律动」。
#[must_use]
pub fn command_for(exe: &Path, portable: bool) -> String {
    let path = exe.to_string_lossy();
    let quoted = if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path.into_owned()
    };
    let mut flags = Vec::with_capacity(2);
    if portable {
        flags.push(PORTABLE_ARG);
    }
    flags.push(AUTOSTART_ARG);
    format!("{} {}", quoted, flags.join(" "))
}

/// 当前是否已设置自启。非 Windows 固定返回 false。
pub fn is_enabled() -> Result<bool> {
    #[cfg(windows)]
    {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .map_err(|error| Error::Io(format!("读取启动项失败: {error}")))?;
        let value: String = key
            .get_value(APP_NAME)
            .map_err(|error| Error::Io(format!("读取启动项失败: {error}")))?;
        Ok(value.contains(AUTOSTART_ARG))
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

/// 写入自启。当前可执行文件不存在时不写，避免留下死路径。
pub fn enable(exe: &Path, portable: bool) -> Result<()> {
    if !exe.exists() {
        return Err(Error::Io(format!("可执行文件不存在: {}", exe.display())));
    }
    #[cfg(windows)]
    {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = root
            .create_subkey(RUN_KEY)
            .map_err(|error| Error::Io(format!("打开启动项失败: {error}")))?;
        key.set_value(APP_NAME, &command_for(exe, portable))
            .map_err(|error| Error::Io(format!("写入启动项失败: {error}")))?;
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, portable);
        return Err(Error::Io("开机自启仅支持 Windows".into()));
    }
    Ok(())
}

/// 关闭自启；启动项本来就不存在时视为成功（幂等）。
pub fn disable() -> Result<()> {
    #[cfg(windows)]
    {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        // open_subkey 默认只拿 KEY_READ，delete_value 会报 os error 5。
        // 写和删除都必须用 KEY_SET_VALUE 打开；键不存在仍按幂等成功处理。
        let key = match root.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
            Ok(key) => key,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(Error::Io(format!("打开启动项失败: {error}"))),
        };
        match key.delete_value(APP_NAME) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(Error::Io(format!("删除启动项失败: {error}"))),
        }
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_paths_with_spaces() {
        assert_eq!(
            command_for(
                Path::new("C:\\Program Files\\NUT108\\nut108-app.exe"),
                false
            ),
            "\"C:\\Program Files\\NUT108\\nut108-app.exe\" --autostart"
        );
        assert_eq!(
            command_for(Path::new("C:\\nut108\\nut108-app.exe"), false),
            "C:\\nut108\\nut108-app.exe --autostart"
        );
    }

    #[test]
    fn portable_command_keeps_portable_flag() {
        assert_eq!(
            command_for(Path::new("C:\\Program Files\\NUT108\\nut108-app.exe"), true),
            "\"C:\\Program Files\\NUT108\\nut108-app.exe\" --portable --autostart"
        );
    }
}
