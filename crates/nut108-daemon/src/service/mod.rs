//! 设备能力层：一个方法一组，全部把阻塞式 HID 调用挪到专用线程池。
//!
//! 分层的意义是让 `rpc.rs` 只剩「参数反序列化 + 调这里 + 编响应」，
//! 而 `conn::serve` 的串行语义与 actor 的串行语义在这里对齐：
//! 同一条连接上的请求顺序 == actor 收到命令的顺序。

pub mod apply;
pub mod bootstrap;
pub mod device;
pub mod dfu;
pub mod firmware;
pub mod keymap;
pub mod lifecycle;
pub mod lighting;
pub mod macros;
pub mod profile;
pub mod rhythm;
pub mod settings;
pub mod sleep;
pub mod snake;
#[cfg(windows)]
mod snake_win;

use nut108_ipc::ApiError;

/// 把阻塞式设备调用挪到 `spawn_blocking`，别占 tokio 的 worker 线程。
///
/// tokio 只开两个 worker：一次 130 颗灯的读要 305 ms，直接跑在 worker 上
/// 会让另一个连接的请求排队，界面就会「点一下卡一下」。
pub async fn blocking<T, F>(action: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ApiError> + Send + 'static,
{
    tokio::task::spawn_blocking(action)
        .await
        .map_err(|error| ApiError::internal(format!("后台任务失败：{error}")))?
}
