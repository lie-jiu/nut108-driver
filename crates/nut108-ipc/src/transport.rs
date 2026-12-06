//! 端点命名与连接。
//!
//! Windows 用命名管道 `\\.\pipe\nut108-<session>-<user>[-p]`：内核对象、无端口占用、
//! 默认 DACL 只允许创建者本人。名字里折进会话名与用户名，避免同机多用户 / RDP
//! 会话互相连到对方的守护进程。
//!
//! 非 Windows 分支用 Unix socket，仅供 `cargo test` 与 CI；正式产物只发 Windows。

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
        // 测试与 CI 用 `NUT108_IPC` 指定固定路径，避免并行用例互撞。
        std::env::var_os("NUT108_IPC").map_or_else(
            || std::env::temp_dir().join(format!("{name}.sock")),
            std::path::PathBuf::from,
        )
    }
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
