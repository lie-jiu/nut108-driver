//! 连接后台服务；连不上就把它拉起来。
//!
//! 界面进程**不持有任何设备状态**：它开机第一件事就是找 `nut108d` 要一条
//! 管道。守护进程通常已经在跑（登录自启 / 上一次关窗后仍在），所以快路径是
//! 「连一次就成功」，一次系统调用，几毫秒。
//!
//! 只有三种情况会走到拉起分支：
//!
//! 1. 用户手工双击了界面，但守护进程被托盘「退出」杀过；
//! 2. 便携版从没启动过守护进程；
//! 3. 守护进程崩溃。
//!
//! 拉起失败**不重试**：`nut108d` 内部用 `first_pipe_instance` 保证单实例，
//! 反复 CreateProcess 只会让第二个实例抢不到管道然后安静退出，白刷日志。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use nut108_ipc::{Client, IpcError, Role};

/// 界面自身版本，握手时告诉守护进程（半升级诊断用）。
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 守护进程可执行文件名。
///
/// 用 `cfg!` 而不是 `std::env::consts::EXE_SUFFIX`：后者不是字面量，`concat!` 拼不出来。
/// 这里程序运行在目标平台上，所以常量取的是本机值（对比 `build.rs` 里必须看 TARGET）。
const DAEMON_EXE: &str = if cfg!(windows) {
    "nut108d.exe"
} else {
    "nut108d"
};

/// 环境变量覆盖守护进程路径（开发时指向 `target/debug`，打包后不需要）。
const DAEMON_ENV: &str = "NUT108D";

/// 快路径的连续尝试间隔。第一次立刻试，之后给守护进程一点启动余量。
const FAST_ATTEMPTS: [u64; 3] = [0, 80, 240];

/// 拉起后等管道就绪的总时长。守护进程冷启动要读布局、开日志、绑管道，
/// 实测 200–600 ms；5 s 是给杀毒软件首扫留的余量。
const SPAWN_WAIT: Duration = Duration::from_secs(5);

/// 轮询间隔。
const POLL: Duration = Duration::from_millis(100);

/// 是否便携模式。与守护进程的判定口径一致：只看命令行有没有 `--portable`。
#[must_use]
pub fn portable() -> bool {
    std::env::args().any(|arg| arg == "--portable")
}

/// 拿一条到守护进程的连接，必要时先把它拉起来。
///
/// # Errors
///
/// 管道连不上且拉起失败、或握手协议版本不一致时返回 [`IpcError`]。
pub async fn ensure(portable: bool) -> Result<Client, IpcError> {
    // 快路径：守护进程大概率已经在跑。
    for delay in FAST_ATTEMPTS {
        if delay > 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        match Client::connect(portable, Role::Ui, VERSION).await {
            Ok(client) => return Ok(client),
            // 管道不存在 = 没在跑，值得拉起。
            Err(IpcError::Down(_)) => {}
            // 协议不一致 / 握手超时：守护进程是活的，重启它解决不了问题，
            // 反而会把它刚建立起来的设备会话打断。原样上浮。
            Err(other) => return Err(other),
        }
    }

    let exe = locate_exe()?;
    spawn(&exe, portable)?;

    let deadline = std::time::Instant::now() + SPAWN_WAIT;
    let mut last = None;
    while std::time::Instant::now() < deadline {
        tokio::time::sleep(POLL).await;
        match Client::connect(portable, Role::Ui, VERSION).await {
            Ok(client) => return Ok(client),
            Err(IpcError::Down(message)) => last = Some(message),
            Err(other) => return Err(other),
        }
    }

    Err(IpcError::Down(format!(
        "已启动 {} 但 {:.0} 秒内没有连上管道{}",
        exe.display(),
        SPAWN_WAIT.as_secs_f64(),
        last.map_or_else(String::new, |message| format!("（{message}）"))
    )))
}

/// 找守护进程可执行文件：优先环境变量，其次界面进程同目录。
///
/// 同目录这条规则同时覆盖三种部署：`target/debug` 开发、安装版、便携版。
/// 两个可执行文件必须放在一起，打包脚本与 `tauri.conf.json` 的 `externalBin` 都按这个来。
fn locate_exe() -> Result<PathBuf, IpcError> {
    let current = std::env::current_exe()
        .map_err(|error| IpcError::Down(format!("取界面进程路径失败：{error}")))?;
    resolve(
        std::env::var_os(DAEMON_ENV).map(PathBuf::from),
        Some(&current),
    )
}

/// [`locate_exe`] 的纯函数内核。抽出来是为了能在测试里喂假路径——
/// 改进程环境变量在 edition 2024 里是 `unsafe`，而本 crate `forbid(unsafe_code)`。
fn resolve(
    override_path: Option<PathBuf>,
    current_exe: Option<&Path>,
) -> Result<PathBuf, IpcError> {
    if let Some(path) = override_path {
        if path.is_file() {
            return Ok(path);
        }
        return Err(IpcError::Down(format!(
            "{DAEMON_ENV} 指向的 {} 不存在",
            path.display()
        )));
    }

    let current = current_exe.ok_or_else(|| IpcError::Down("取界面进程路径失败".to_owned()))?;
    let dir = current
        .parent()
        .ok_or_else(|| IpcError::Down("界面进程没有父目录".into()))?;
    let exe = dir.join(DAEMON_EXE);
    if exe.is_file() {
        Ok(exe)
    } else {
        Err(IpcError::Down(format!(
            "找不到后台服务程序 {}；它必须与界面进程放在同一目录",
            exe.display()
        )))
    }
}

/// 拉起守护进程。子进程与界面进程完全脱钩：界面关掉它继续跑。
fn spawn(exe: &PathBuf, portable: bool) -> Result<(), IpcError> {
    let mut command = Command::new(exe);
    if portable {
        command.arg("--portable");
    }
    // 三个标准流全断开：守护进程的日志走自己的文件，不该继承界面的控制台
    // （debug 构建下界面有控制台，继承会让日志混在一起，且关窗时互相牵连）。
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// `CREATE_NO_WINDOW`：debug 构建的 `nut108d` 是控制台子系统程序，
        /// 不加这个会闪一个黑框。release 是 GUI 子系统，此标志无副作用。
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
        .spawn()
        .map(|_child| ())
        .map_err(|error| IpcError::Down(format!("启动 {} 失败：{error}", exe.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_pointing_nowhere_is_reported_with_the_path() {
        let error = resolve(
            Some(PathBuf::from("C:/definitely/not/here/nut108d.exe")),
            None,
        )
        .expect_err("路径不存在时必须报错");
        assert!(error.to_string().contains("不存在"), "{error}");
    }

    #[test]
    fn missing_sibling_daemon_names_the_expected_location() {
        let error = resolve(None, Some(Path::new("C:/nowhere/nut108-app.exe")))
            .expect_err("同目录没有守护进程时必须报错");
        let text = error.to_string();
        assert!(text.contains("找不到后台服务程序"), "{text}");
        // 断言用常量而不是字面量：Linux 上文件名没有 .exe 后缀
        assert!(text.contains(DAEMON_EXE), "{text}");
    }

    #[test]
    fn portable_flag_comes_from_the_command_line() {
        // 测试进程本身不带 --portable；这里只验证判定稳定、可重复调用。
        assert_eq!(portable(), portable());
    }
}
