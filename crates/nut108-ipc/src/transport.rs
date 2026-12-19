//! 端点命名与连接。
//!
//! Windows 用命名管道 `\\.\pipe\nut108-<session>-<user>[-p]`：内核对象、无端口占用、
//! 默认 DACL 只允许创建者本人。名字里折进会话名与用户名，避免同机多用户 / RDP
//! 会话互相连到对方的守护进程。
//!
//! Linux 分支用 `$XDG_RUNTIME_DIR/nut108/` 下的 Unix socket（目录 0700、socket 0600），
//! 供 Linux 正式产物与 `cargo test` / CI 共用；没有 XDG 时回落到临时目录并告警。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::error::IpcError;

/// 管道名前缀。改名会让已发布的界面连不上，不要动。
pub const NAME_PREFIX: &str = "nut108";

/// 端点：Windows 是管道路径字符串，Unix 是 socket 文件路径。
#[cfg(windows)]
pub type Endpoint = String;
/// 端点：Windows 是管道路径字符串，Unix 是 socket 文件路径。
#[cfg(unix)]
pub type Endpoint = std::path::PathBuf;

/// 客户端连接类型。
#[cfg(windows)]
pub type ClientStream = tokio::net::windows::named_pipe::NamedPipeClient;
/// 客户端连接类型。
#[cfg(unix)]
pub type ClientStream = tokio::net::UnixStream;

/// 生成端点名（不含路径前缀）。
///
/// `-p` 后缀给便携版：安装版与便携版数据目录不同，必须能同时运行。
#[must_use]
pub fn name(portable: bool) -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let session = std::env::var("SESSIONNAME").unwrap_or_default();
    let suffix = if portable { "-p" } else { "" };
    format!(
        "{NAME_PREFIX}-{:04x}-{:08x}{suffix}",
        hash(&session) & 0xffff,
        hash(&user) & 0xffff_ffff
    )
}

/// 解析出当前平台的端点。
#[must_use]
pub fn endpoint(portable: bool) -> Endpoint {
    let name = name(portable);
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\{name}")
    }
    #[cfg(unix)]
    {
        endpoint_unix(
            std::env::var_os("NUT108_IPC").map(std::path::PathBuf::from),
            std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from),
            &name,
        )
    }
}

/// Unix 端点选择的纯函数内核（抽出来是为了能喂假路径做单测——改进程环境变量
/// 在 edition 2024 里是 `unsafe`，而相关 crate 都 `forbid(unsafe_code)`）。
///
/// 优先 `NUT108_IPC`（测试与 CI 用它固定路径），其次 `$XDG_RUNTIME_DIR/nut108/`，
/// 都没有才回落 `/tmp` 并打警告。
///
/// **为什么不直接用 `/tmp`**：`/tmp` 是全局可读的 1777，同机其他用户能看到 socket、
/// 也能连上来——IPC 不带额外认证，能连上就等于能改键盘配置、能刷机。
/// `XDG_RUNTIME_DIR` 是 logind 按用户建的 0700 tmpfs，注销即销毁，正是为这种东西准备的。
#[cfg(unix)]
fn endpoint_unix(
    override_path: Option<std::path::PathBuf>,
    runtime_dir: Option<std::path::PathBuf>,
    name: &str,
) -> std::path::PathBuf {
    if let Some(path) = override_path {
        return path;
    }
    if let Some(dir) = runtime_dir
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .map(|dir| dir.join(NAME_PREFIX))
    {
        return dir.join(format!("{name}.sock"));
    }
    eprintln!(
        "警告：$XDG_RUNTIME_DIR 不可用，IPC 端点回落到 {}（同机其他用户可访问）",
        std::env::temp_dir().display()
    );
    std::env::temp_dir().join(format!("{name}.sock"))
}

/// 连接守护进程。连不上返回 [`IpcError::Down`]——调用方据此决定是否拉起守护进程。
pub async fn connect(portable: bool) -> Result<ClientStream, IpcError> {
    let endpoint = endpoint(portable);
    #[cfg(windows)]
    {
        tokio::net::windows::named_pipe::ClientOptions::new()
            .open(&endpoint)
            .map_err(|error| IpcError::Down(format!("{endpoint}: {error}")))
    }
    #[cfg(unix)]
    {
        tokio::net::UnixStream::connect(&endpoint)
            .await
            .map_err(|error| IpcError::Down(format!("{}: {error}", endpoint.display())))
    }
}

fn hash(value: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_and_installed_do_not_share_a_name() {
        assert_ne!(name(false), name(true));
        assert!(name(true).ends_with("-p"));
    }

    #[test]
    fn name_is_stable_within_a_process() {
        assert_eq!(name(false), name(false));
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::*;

    #[test]
    fn unix_endpoint_prefers_the_runtime_dir() {
        let dir = std::env::temp_dir().join(format!("nut108-ep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");

        let path = endpoint_unix(None, Some(dir.clone()), "nut108-0000-00000000");
        assert_eq!(
            path,
            dir.join(NAME_PREFIX).join("nut108-0000-00000000.sock"),
            "端点应落在 $XDG_RUNTIME_DIR/nut108/ 下"
        );

        // 显式覆盖（测试/CI）优先级最高
        assert_eq!(
            endpoint_unix(Some("/tmp/custom.sock".into()), Some(dir.clone()), "n"),
            std::path::PathBuf::from("/tmp/custom.sock")
        );

        // 相对路径或不存在 → 不认，回落 /tmp（并按规范只打警告）
        let fallback = endpoint_unix(None, Some("relative/dir".into()), "n");
        assert_eq!(fallback, std::env::temp_dir().join("n.sock"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
