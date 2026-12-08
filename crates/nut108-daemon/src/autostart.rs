//! 开机自启：Windows 写 HKCU 的 Run 项，Linux 写 XDG autostart 的 `.desktop`。
//!
//! 两边都只动**当前用户**范围（不碰系统级配置），口径也一致：`is_enabled()` 看
//! "目标值里有没有 `--autostart`"，不看"条目存不存在"——被用户手工改坏的条目
//! 不能算开着。
//!
//! P4 起自启的**目标换成 `nut108d`**：常驻的是守护进程，界面关掉也不影响
//! 设备与律动。这带来两个必须处理的事：
//!
//! 1. **老条目迁移**：0.3.x 的 Run 项指向 `nut108-app.exe --autostart`，升级后
//!    要改写成守护进程，否则登录只会拉起一个空窗口。名字仍是同一个
//!    [`APP_NAME`]，直接覆盖即可。
//! 2. **启动即律动搬进守护进程**：登录时没有界面，`startup_mode=rhythm` 必须由
//!    `nut108d` 自己判断（见 `main.rs` 的 `spawn_autostart_rhythm`）。
//!
//! 关闭开关时删除同一个值；路径带空格时加引号。便携模式必须同时带 `--portable`，
//! 否则登录后会去普通模式的数据目录读设置。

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

/// 便携模式参数。
pub const PORTABLE_ARG: &str = "--portable";

/// 自启目标文件名。
///
/// 与 `nut108-app` 的 `daemon::DAEMON_EXE` 是**同一事实的两处定义**（跨 crate 无法共享
/// 私有常量），改名字必须同时改两处，`settings.rs` 与打包脚本都从这里取。
/// 用 `cfg!` 而非 `EXE_SUFFIX`：后者不是字面量，拼不出 `const`。
pub const DAEMON_EXE: &str = if cfg!(windows) {
    "nut108d.exe"
} else {
    "nut108d"
};

#[cfg(windows)]
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// Linux 自启项的路径：`$XDG_CONFIG_HOME/autostart/nut108d.desktop`。
///
/// `XDG_CONFIG_HOME` 按规范只在**绝对路径**时有效，否则回落到 `~/.config`。
/// 返回 `None` 说明连 `$HOME` 都没有——这种环境（比如 systemd 裸跑）不该自启，
/// 调用方按"读不到"处理即可。
#[cfg(target_os = "linux")]
fn desktop_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config"))
        })?;
    Some(base.join("autostart").join("nut108d.desktop"))
}

/// 生成 `.desktop` 文件内容（纯函数，便于单测）。
///
/// 两点讲究：
/// 1. `Exec` 用 [`command_for`] 生成，带空格的路径会被引号包住——`Exec` 是按空白
///    切参数的，不引号就会把 `/opt/NUT108 Driver/nut108d` 切坏；
/// 2. `X-GNOME-Autostart-enabled=true` 是 GNOME 的开关，缺省也算开，但写上的好处是
///    用户能在「启动应用程序」里把它关掉，而不会让 `is_enabled()` 与界面显示不一致。
#[cfg(target_os = "linux")]
fn desktop_entry(exe: &Path, portable: bool) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={APP_NAME}\n\
         Comment=NUT108 键盘常驻守护进程（关掉界面也继续连设备、放律动）\n\
         Exec={exec}\n\
         Terminal=false\n\
         NoDisplay=false\n\
         X-GNOME-Autostart-enabled=true\n",
        exec = command_for(exe, portable)
    )
}

/// 生成 Run 项的值。带空格的路径必须加引号，否则 Windows 会按空格截断。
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

/// 是否已经设置自启。读不到（键/文件不存在、平台不支持）返回 `None`。
#[cfg(windows)]
#[must_use]
pub fn is_enabled() -> Option<bool> {
    registered_command().map(|value| value.contains(AUTOSTART_ARG))
}

/// Linux：看 `~/.config/autostart/nut108d.desktop` 在不在、`Exec` 里有没有 `--autostart`。
///
/// 口径与 Windows 一致（"值里含 `--autostart`"），因为目录里的文件可能被人手工删改：
/// 只看文件存在会被一个 `X-GNOME-Autostart-enabled=false` 的文件骗到。
#[cfg(target_os = "linux")]
#[must_use]
pub fn is_enabled() -> Option<bool> {
    let path = desktop_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.contains(AUTOSTART_ARG))
}

/// 其余平台恒为关闭。
#[cfg(not(any(windows, target_os = "linux")))]
#[must_use]
pub fn is_enabled() -> Option<bool> {
    Some(false)
}

/// 读当前 Run 项的值（没有则为 `None`）。
#[cfg(windows)]
fn registered_command() -> Option<String> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .ok()?;
    key.get_value(APP_NAME).ok()
}

/// 写入自启。目标必须是存在的 `nut108d.exe`。
pub fn enable(exe: &Path, portable: bool) -> Result<()> {
    // debug 构建的 `nut108d` 是控制台子系统程序，登录时会闪一个黑框；
    // 这种条目写进去只会让人以为中了病毒。开发构建直接拒绝。
    if cfg!(debug_assertions) {
        return Err(Error::Io(
            "当前为开发构建（守护进程带控制台窗口），无法设置开机自启；请使用发布版".into(),
        ));
    }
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
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let path = desktop_path()
            .ok_or_else(|| Error::Io("找不到 $XDG_CONFIG_HOME 或 $HOME，无法写自启项".into()))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|error| Error::Io(format!("创建 {} 失败: {error}", dir.display())))?;
        }
        std::fs::write(&path, desktop_entry(exe, portable))
            .map_err(|error| Error::Io(format!("写入 {} 失败: {error}", path.display())))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (exe, portable);
        Err(Error::Io("开机自启仅支持 Windows 与 Linux".into()))
    }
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
    #[cfg(target_os = "linux")]
    {
        // 文件本来就不存在时视为成功（幂等），与 Windows 的 delete_value 同口径
        let Some(path) = desktop_path() else {
            return Ok(());
        };
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(Error::Io(format!("删除 {} 失败: {error}", path.display()))),
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Ok(())
    }
}

/// 把老的 `nut108-app.exe` 启动项改写成守护进程。
///
/// 只在「已开启且目标不是 `nut108d.exe`」时动手，幂等。返回值表示是否真的改了，
/// 供启动日志记录。写失败不报错——自启是附加功能，不该挡住守护进程启动。
pub fn migrate(exe: &Path, portable: bool) -> bool {
    #[cfg(windows)]
    {
        let Some(current) = registered_command() else {
            return false;
        };
        if current.contains(DAEMON_EXE) {
            return false;
        }
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let Ok((key, _)) = root.create_subkey(RUN_KEY) else {
            return false;
        };
        key.set_value(APP_NAME, &command_for(exe, portable)).is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, portable);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_paths_with_spaces() {
        assert_eq!(
            command_for(Path::new("C:\\Program Files\\NUT108\\nut108d.exe"), false),
            "\"C:\\Program Files\\NUT108\\nut108d.exe\" --autostart"
        );
        assert_eq!(
            command_for(Path::new("C:\\nut108\\nut108d.exe"), false),
            "C:\\nut108\\nut108d.exe --autostart"
        );
    }

    #[test]
    fn portable_command_keeps_portable_flag() {
        assert_eq!(
            command_for(Path::new("C:\\Program Files\\NUT108\\nut108d.exe"), true),
            "\"C:\\Program Files\\NUT108\\nut108d.exe\" --portable --autostart"
        );
    }

    #[test]
    fn debug_build_refuses_to_register_autostart() {
        // 这条断言只在 debug 下成立；release 打包时自动跳过。
        if cfg!(debug_assertions) {
            let error = enable(Path::new("C:\\whatever\\nut108d.exe"), false)
                .expect_err("开发构建必须拒绝");
            assert!(error.to_string().contains("开发构建"), "{error}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_entry_points_at_the_daemon_with_autostart_flag() {
        let text = desktop_entry(Path::new("/opt/NUT108 Driver/nut108d"), false);
        // 带空格的路径必须带引号，否则 Exec 按空白切参数会切坏
        assert!(
            text.contains("Exec=\"/opt/NUT108 Driver/nut108d\" --autostart"),
            "{text}"
        );
        assert!(text.contains("Type=Application"), "{text}");
        assert!(text.contains("Terminal=false"), "{text}");
        // is_enabled 只看这一条：条目里没有 --autostart 就等于没开
        assert!(text.contains(AUTOSTART_ARG), "{text}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_entry_keeps_portable_flag() {
        let text = desktop_entry(Path::new("/usr/bin/nut108d"), true);
        assert!(
            text.contains("Exec=/usr/bin/nut108d --portable --autostart"),
            "{text}"
        );
    }
}
