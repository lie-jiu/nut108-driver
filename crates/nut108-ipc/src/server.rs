//! 服务端监听：单实例由管道的 `first_pipe_instance` 保证。
//!
//! 第一个实例用 `first_pipe_instance(true)` 创建；第二个进程再 `CreateNamedPipe`
//! 会直接失败，于是它只能以 exit code 0 退出——不需要额外的锁文件或互斥体，
//! 也不会出现「两个守护进程抢同一台键盘」。

use crate::error::IpcError;
use crate::transport;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

/// 服务端连接类型。
#[cfg(windows)]
pub type ServerStream = tokio::net::windows::named_pipe::NamedPipeServer;
/// 服务端连接类型。
#[cfg(unix)]
pub type ServerStream = tokio::net::UnixStream;

/// 监听器。按平台选实现，对外只暴露 [`Server`]。
#[derive(Debug)]
pub struct Server {
    listener: Listener,
    endpoint: transport::Endpoint,
}

impl Server {
    /// 在默认端点上监听（安装版与便携版端点不同）。
    pub async fn bind(portable: bool) -> Result<Self, IpcError> {
        Self::bind_endpoint(transport::endpoint(portable)).await
    }

    /// 在指定端点上监听。测试用它避免并行用例互撞。
    pub async fn bind_endpoint(endpoint: transport::Endpoint) -> Result<Self, IpcError> {
        let listener = Listener::bind(&endpoint).await?;
        Ok(Self { listener, endpoint })
    }

    /// 端点文本形式（写日志、诊断用）。
    #[must_use]
    pub fn endpoint(&self) -> String {
        endpoint_text(&self.endpoint)
    }

    /// 等下一个客户端。
    pub async fn accept(&mut self) -> Result<ServerStream, IpcError> {
        self.listener.accept().await
    }
}

#[cfg(windows)]
fn endpoint_text(endpoint: &transport::Endpoint) -> String {
    endpoint.clone()
}

#[cfg(unix)]
fn endpoint_text(endpoint: &transport::Endpoint) -> String {
    endpoint.display().to_string()
}

#[cfg(windows)]
#[derive(Debug)]
struct Listener {
    pipe: tokio::net::windows::named_pipe::NamedPipeServer,
    path: String,
}

#[cfg(windows)]
impl Listener {
    async fn bind(path: &str) -> Result<Self, IpcError> {
        use tokio::net::windows::named_pipe::ServerOptions;

        // 只有一个进程能抢到 first instance，其余在此处失败。
        let pipe = ServerOptions::new()
            .first_pipe_instance(true)
            .create(path)?;
        Ok(Self {
            pipe,
            path: path.to_owned(),
        })
    }

    async fn accept(&mut self) -> Result<ServerStream, IpcError> {
        use tokio::net::windows::named_pipe::ServerOptions;

        self.pipe.connect().await?;
        // 先把下一个实例建好，再交出已连接的这一个：否则两个客户端同时连会丢一个。
        let next = ServerOptions::new().create(&self.path)?;
        Ok(std::mem::replace(&mut self.pipe, next))
    }
}

#[cfg(unix)]
#[derive(Debug)]
struct Listener {
    socket: tokio::net::UnixListener,
    path: std::path::PathBuf,
}

#[cfg(unix)]
impl Drop for Listener {
    fn drop(&mut self) {
        // 正常析构时把 socket 文件带走，别给下一个实例留垃圾。
        // 注意 `std::process::exit` **不会**跑析构：真正的退出路径要在
        // `service::lifecycle` 里显式删一次（见那边的 `remove_endpoint`）。
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
impl Listener {
    async fn bind(path: &transport::Endpoint) -> Result<Self, IpcError> {
        // 只有测试与 CI 走这里。残留 socket 文件先探活：能连上说明有活的守护进程，
        // 此时必须失败（模拟 first_pipe_instance 的语义），不能把别人的端点删掉。
        if path.exists() {
            if tokio::net::UnixStream::connect(path).await.is_ok() {
                return Err(IpcError::Down(format!(
                    "{} 已有守护进程在监听",
                    path.display()
                )));
            }
            let _ = std::fs::remove_file(path);
        }

        // `$XDG_RUNTIME_DIR/nut108/` 由我们自己建，所以顺手收紧到 0700。
        // 只对**新建**目录 chmod：若父目录是 /tmp（回落路径），把 /tmp 改成 0700
        // 会直接把整台机器的多用户能力弄坏。
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty())
            && !dir.exists()
        {
            std::fs::create_dir_all(dir)
                .map_err(|error| IpcError::Down(format!("创建 {} 失败: {error}", dir.display())))?;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }

        let socket = tokio::net::UnixListener::bind(path)?;
        // socket 自身也收紧：目录 0700 已挡住遍历，但端点可能被回落路径放到别处，
        // 多一层 0600 不吃亏（失败不致命，ACL 与目录权限仍在起作用）。
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));

        Ok(Self {
            socket,
            path: path.clone(),
        })
    }

    async fn accept(&mut self) -> Result<ServerStream, IpcError> {
        let (stream, _addr) = self.socket.accept().await?;
        Ok(stream)
    }
}
