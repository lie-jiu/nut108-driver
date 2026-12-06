//! 错误模型：与前端既有的 `{ code, message }` 契约保持一致。
//!
//! `code` 一律取稳定串（`nut108_core::Error::code()` 的口径），前端按 `code` 分支；
//! `message` 是给人看的中文。两者都不得承载可变信息（进程号、路径），
//! 需要排障细节时另开字段或写日志。

use serde::{Deserialize, Serialize};

/// 稳定错误码。新增码只增不改，避免前端判断失效。
pub mod code {
    /// 连不上管道，或连接已断开。
    pub const DAEMON_DOWN: &str = "daemon-down";
    /// 握手协议版本不一致（半升级）。
    pub const PROTOCOL_MISMATCH: &str = "protocol-mismatch";
    /// 客户端等待超时。
    pub const TIMEOUT: &str = "timeout";
    /// 请求被拒绝（例如长任务进行中）。
    pub const CANCELED: &str = "canceled";
    /// 协议层错误：帧超限、方法未知、载荷无法解析。
    pub const PROTOCOL: &str = "protocol";
    /// 内部错误（锁污染、序列化失败等）。
    pub const INTERNAL: &str = "internal";
    /// 未连接设备。与 `nut108_core` 的同名码一致。
    pub const DISCONNECTED: &str = "disconnected";
}

/// 跨进程错误载荷。与 `nut108-app` 里旧的 `ApiError` 逐字段一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    /// 稳定错误码。
    pub code: String,
    /// 给人看的消息。
    pub message: String,
}

impl ApiError {
    /// 新建。
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    /// 内部错误。
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(code::INTERNAL, message)
    }

    /// 协议错误。
    #[must_use]
    pub fn protocol(message: impl Into<String>) -> Self {
        Self::new(code::PROTOCOL, message)
    }

    /// 未连接设备。
    #[must_use]
    pub fn disconnected() -> Self {
        Self::new(code::DISCONNECTED, "未连接设备")
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}（{}）", self.message, self.code)
    }
}

impl std::error::Error for ApiError {}

/// IPC 层自身的错误。对 UI 一律经 [`ApiError`] 上浮，避免前端认识两套错误形状。
#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    /// 后台服务不可用：管道不存在、连接被拒、连接中途断开。
    #[error("后台服务不可用：{0}")]
    Down(String),
    /// 协议错误：帧超限、tag 未知、载荷结构不符。
    #[error("协议错误：{0}")]
    Protocol(String),
    /// 等待响应超时。注意：请求**可能**已经在服务端执行，写命令不得自动重试。
    #[error("等待后台服务响应超时")]
    Timeout,
    /// 服务端返回的业务错误。
    #[error("{0}")]
    Remote(ApiError),
    /// 底层 IO 错误。
    #[error("IO 错误：{0}")]
    Io(#[from] std::io::Error),
    /// JSON 编解码错误。
    #[error("编解码错误：{0}")]
    Codec(#[from] serde_json::Error),
}

impl From<nut108_core::Error> for ApiError {
    /// 把设备层的错误映射成同一个 `{code, message}` 形状。
    ///
    /// 放在这里而不是各调用方，是为了让 `?` 在守护进程里直接可用：
    /// `client.read_keymap()?` 出来的 `nut108_core::Error` 自动变成 `ApiError`。
    fn from(error: nut108_core::Error) -> Self {
        Self::new(error.code(), error.to_string())
    }
}

impl From<IpcError> for ApiError {
    fn from(error: IpcError) -> Self {
        match error {
            IpcError::Remote(remote) => remote,
            IpcError::Down(message) => Self::new(code::DAEMON_DOWN, message),
            IpcError::Timeout => Self::new(code::TIMEOUT, "后台服务未在超时内响应"),
            IpcError::Protocol(message) => Self::protocol(message),
            other => Self::internal(other.to_string()),
        }
    }
}
