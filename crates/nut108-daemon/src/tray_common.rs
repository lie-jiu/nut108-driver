//! 两套托盘共用的两件事：拉起界面进程、菜单里的状态文案。
//!
//! Windows（`tray-icon` + tao）和 Linux（StatusNotifierItem）是两套互不相干的托盘
//! 实现，但「点显示主窗口」和「菜单里那行状态」必须长得一样——否则同一个版本在
//! 两个平台上说法不同，用户会以为是两个程序。

use crate::diag;

/// 菜单里的状态行。
#[must_use]
pub fn status_line(device_connected: bool, clients: usize) -> String {
    if device_connected {
        format!("设备：已连接（{clients} 个客户端）")
    } else {
        "设备：未连接".to_string()
    }
}

/// 拉起界面进程。已有窗口时由守护进程发 `ui.focus`，不走这里。
///
/// 界面和守护进程必须在同一目录（安装包与便携包都这么摆）。找不到就只记一行日志：
/// 托盘点一下没反应比弹出错误框更克制，日志里有路径可查。
pub fn spawn_ui(portable: bool) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let ui = dir.join(if cfg!(windows) {
        "nut108-app.exe"
    } else {
        "nut108-app"
    });
    if !ui.exists() {
        diag::warn(format!("界面程序不存在：{}", ui.display()));
        return;
    }

    let mut command = std::process::Command::new(&ui);
    if portable {
        command.arg("--portable");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // 独立进程：守护进程退出或重启都不该把界面带走。
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        command.creation_flags(DETACHED_PROCESS);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // 新进程组：终端里按 Ctrl-C、或 `kill -TERM -<pgid>` 打守护进程那一组时，
        // 界面不会跟着一起死（Windows 侧对应 `DETACHED_PROCESS`）。
        // 脱离 systemd 的 cgroup 是另一回事，靠 unit 里的 `KillMode=process`——两者缺一不可：
        // 少了这条，`systemctl --user stop/restart nut108d` 会把用户正开着的窗口一起收掉。
        command.process_group(0);
    }

    match command.spawn() {
        Ok(child) => diag::info(format!("已拉起界面进程 pid={}", child.id())),
        Err(error) => diag::error(format!("拉起界面进程失败：{error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_distinguishes_connected_and_idle() {
        assert_eq!(status_line(false, 0), "设备：未连接");
        assert_eq!(status_line(true, 2), "设备：已连接（2 个客户端）");
    }
}
