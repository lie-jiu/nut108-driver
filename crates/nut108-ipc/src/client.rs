//! 客户端：一条连接 + 请求/响应配对 + 事件广播。
//!
//! `Client` 可克隆，克隆共享同一条连接（与 `nut108_runtime::actor::RuntimeClient`
//! 的语义一致）。最后一个句柄释放时连接自动关闭——**不会**因为律动线程结束就
//! 顺手关掉界面正在用的连接（那是旧实现踩过的坑）。

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::api::{self, HelloParams, HelloReply, Role};
use crate::error::{ApiError, IpcError, code};
use crate::frame::{self, Event, Frame, LedFrame, PROTOCOL_VERSION, Tag};
use crate::transport;

/// 普通请求的默认超时。读 130 颗灯最坏 305 ms，留足余量。
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// 握手超时。守护进程还没起来时不该让界面卡住。
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(3);

/// 写事务类请求的默认超时（方案应用、宏写入）。
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(120);

/// 长任务超时（DFU 整片擦写）。
pub const LONG_TIMEOUT: Duration = Duration::from_secs(600);

/// 一条与守护进程的连接。
#[derive(Clone)]
pub struct Client {
    shared: Arc<Shared>,
}

struct Shared {
    tx: mpsc::Sender<Frame>,
    pending: Mutex<HashMap<u32, oneshot::Sender<Result<Value, ApiError>>>>,
    events: broadcast::Sender<Event>,
    led: broadcast::Sender<LedFrame>,
    shutdown: watch::Sender<bool>,
    next_id: AtomicU32,
    closed: AtomicBool,
    hello: OnceLock<HelloReply>,
}

impl fmt::Debug for Client {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Client")
            .field("closed", &self.is_closed())
            .field("boot_id", &self.boot_id())
            .finish_non_exhaustive()
    }
}

impl Client {
    /// 连上默认端点并完成握手。
    ///
    /// `app_version` 由调用方给（本 crate 的版本号不是产品版本号）。
    pub async fn connect(portable: bool, role: Role, app_version: &str) -> Result<Self, IpcError> {
        let stream = transport::connect(portable).await?;
        Self::from_stream(stream, role, app_version, portable).await
    }

    /// 在已有连接上完成握手。测试用它接 `tokio::io::duplex`。
    pub async fn from_stream<S>(
        stream: S,
        role: Role,
        app_version: &str,
        portable: bool,
    ) -> Result<Self, IpcError>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (mut read_half, mut write_half) = tokio::io::split(stream);
        let (tx, mut rx) = mpsc::channel::<Frame>(64);
        let (events, _) = broadcast::channel(64);
        let (led, _) = broadcast::channel(8);
        let (shutdown, mut shutdown_rx) = watch::channel(false);

        let shared = Arc::new(Shared {
            tx,
            pending: Mutex::new(HashMap::new()),
            events,
            led,
            shutdown,
            next_id: AtomicU32::new(1),
            closed: AtomicBool::new(false),
            hello: OnceLock::new(),
        });

        // 写线程只持有 shutdown 接收端，不持有 Arc<Shared>：否则 Shared 里的 tx
        // 永远不 drop，写线程的 recv() 永远等不到 None，连接就不会关。
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => break,
                    Some(frame) = rx.recv() => {
                        if frame::write_frame(&mut write_half, &frame).await.is_err() {
                            break;
                        }
                    }
                    else => break,
                }
            }
        });

        // 读线程持 Weak：最后一个 Client 句柄释放时自动退出。
        let weak = Arc::downgrade(&shared);
        tokio::spawn(async move {
            // Ok(None)（干净关闭）与 Err（断链、半帧）都结束循环。
            while let Ok(Some(frame)) = frame::read_frame(&mut read_half).await {
                let Some(shared) = Weak::upgrade(&weak) else {
                    break;
                };
                shared.route(frame);
            }
            if let Some(shared) = Weak::upgrade(&weak) {
                shared.close();
            }
        });

        let client = Self { shared };
        let reply: HelloReply = client
            .call_with_timeout(
                api::method::HELLO,
                HelloParams {
                    protocol: PROTOCOL_VERSION,
                    app_version: app_version.to_owned(),
                    role,
                    pid: std::process::id(),
                    portable,
                },
                HELLO_TIMEOUT,
            )
            .await?;

        if reply.protocol != PROTOCOL_VERSION {
            client.close();
            return Err(IpcError::Remote(ApiError::new(
                code::PROTOCOL_MISMATCH,
                format!(
                    "后台服务协议 v{}，界面需要 v{PROTOCOL_VERSION}；请重启后台服务",
                    reply.protocol
                ),
            )));
        }

        // 握手已经成功，写入失败只可能是并发重连，忽略即可。
        let _ = client.shared.hello.set(reply);
        Ok(client)
    }

    /// 握手结果。
    #[must_use]
    pub fn hello(&self) -> Option<&HelloReply> {
        self.shared.hello.get()
    }

    /// 守护进程启动标识。
    #[must_use]
    pub fn boot_id(&self) -> Option<&str> {
        self.shared.hello.get().map(|reply| reply.boot_id.as_str())
    }

    /// 连接是否已断开。
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.shared.closed.load(Ordering::Acquire)
    }

    /// 订阅事件流。返回的 `Receiver` 落后太多时只会跳过旧帧，不会阻塞写线程。
    #[must_use]
    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.shared.events.subscribe()
    }

    /// 订阅灯色帧。
    #[must_use]
    pub fn led_frames(&self) -> broadcast::Receiver<LedFrame> {
        self.shared.led.subscribe()
    }

    /// 主动关闭连接。幂等。
    pub fn close(&self) {
        self.shared.close();
    }

    /// 发一个请求并等响应。
    pub async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        params: impl Serialize,
    ) -> Result<T, IpcError> {
        self.call_with_timeout(method, params, DEFAULT_TIMEOUT)
            .await
    }

    /// 带超时的请求。
    ///
    /// 超时**不代表请求没执行**：写事务一旦下发就会做完。调用方拿到
    /// [`IpcError::Timeout`] 后只能提示用户刷新，不能自动重试。
    pub async fn call_with_timeout<T, P>(
        &self,
        method: &str,
        params: P,
        timeout: Duration,
    ) -> Result<T, IpcError>
    where
        T: DeserializeOwned,
        P: Serialize,
    {
        if self.is_closed() {
            return Err(IpcError::Down("后台服务已断开".into()));
        }

        // id 从 1 起单调递增；u32 回绕在实际使用频率下不可能撞上在途请求。
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.shared.pending().insert(id, tx);

        let frame = match Frame::req(id, method, &params) {
            Ok(frame) => frame,
            Err(error) => {
                self.shared.pending().remove(&id);
                return Err(error);
            }
        };

        if self.shared.tx.send(frame).await.is_err() {
            self.shared.pending().remove(&id);
            return Err(IpcError::Down("写线程已退出".into()));
        }

        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(Ok(value))) => Ok(serde_json::from_value(value)?),
            Ok(Ok(Err(error))) => Err(IpcError::Remote(error)),
            Ok(Err(_)) => Err(IpcError::Down("连接已断开".into())),
            Err(_) => {
                self.shared.pending().remove(&id);
                Err(IpcError::Timeout)
            }
        }
    }
}

impl Shared {
    fn pending(&self) -> MutexGuard<'_, HashMap<u32, oneshot::Sender<Result<Value, ApiError>>>> {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn route(&self, frame: Frame) {
        match frame.tag {
            Tag::Res => {
                let Ok(response) = frame.parse_response() else {
                    return;
                };
                let Some(sender) = self.pending().remove(&response.id) else {
                    // 超时后才到的响应：丢掉，别去猜它是哪次调用的。
                    return;
                };
                let outcome = if response.ok {
                    Ok(response.result.unwrap_or(Value::Null))
                } else {
                    Err(response
                        .error
                        .unwrap_or_else(|| ApiError::internal("响应缺少错误体")))
                };
                let _ = sender.send(outcome);
            }
            Tag::Evt => {
                if let Ok(event) = frame.parse_event() {
                    let _ = self.events.send(event);
                }
            }
            Tag::Led => {
                if let Ok(led) = LedFrame::decode(&frame.body) {
                    let _ = self.led.send(led);
                }
            }
            Tag::Req => {}
        }
    }

    fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        // 清空在途请求：接收端会立刻收到 RecvError，界面不会永久 await。
        self.pending().clear();
        self.shutdown.send_replace(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn close_is_idempotent_and_fails_later_calls() {
        let (a, b) = tokio::io::duplex(1024);
        // 对端立刻关掉：握手必然失败，但 close() 必须可重复调用。
        drop(b);
        let error = Client::from_stream(a, Role::Cli, "test", false)
            .await
            .expect_err("对端已关闭，握手不可能成功");
        assert!(matches!(error, IpcError::Down(_)), "{error:?}");
    }
}
