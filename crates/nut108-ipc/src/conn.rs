//! 单连接：读循环 + 写泵 + 出站队列。
//!
//! 三条通道分开，是这一层最重要的设计：
//!
//! - **control**：响应帧。可靠、阻塞式发送。用户点了「保存」就必须收到结果，
//!   不能因为界面卡顿把响应丢掉。
//! - **events**：状态类事件。有界队列（[`EVENT_CAPACITY`]），满了丢**新**帧并计数。
//! - **led**：灯色镜像。用 `watch` 通道天然实现「只保留最新一帧」——30 fps 下
//!   慢客户端只会看到更少的帧，永远不会把队列堆爆，也永远不会阻塞律动线程。
//!
//! 写泵是唯一碰 socket 的地方。律动线程只往 `Outbox` 里丢帧，绝不直接写管道。

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, watch};

use crate::error::IpcError;
use crate::frame::{self, Frame, Request, Tag};

/// 响应队列容量。写事务的进度帧也走这里，留足余量。
pub const CONTROL_CAPACITY: usize = 32;

/// 事件队列容量。满了丢新帧，界面靠下一次快照收敛。
pub const EVENT_CAPACITY: usize = 8;

/// 出站端。可克隆，服务端把它登记进连接表即可向该连接投递。
#[derive(Debug, Clone)]
pub struct Outbox {
    control: mpsc::Sender<Frame>,
    events: mpsc::Sender<Frame>,
    led: watch::Sender<Option<Frame>>,
    closed: watch::Sender<bool>,
    dropped: Arc<AtomicU64>,
}

/// 写泵独占的接收端。
#[derive(Debug)]
pub struct OutboxReader {
    control: mpsc::Receiver<Frame>,
    events: mpsc::Receiver<Frame>,
    led: watch::Receiver<Option<Frame>>,
    closed: watch::Receiver<bool>,
}

impl Outbox {
    /// 建一对收发端。`Outbox` 给业务层，`OutboxReader` 交给 [`serve`]。
    #[must_use]
    pub fn pair() -> (Self, OutboxReader) {
        let (control, control_rx) = mpsc::channel(CONTROL_CAPACITY);
        let (events, events_rx) = mpsc::channel(EVENT_CAPACITY);
        let (led, led_rx) = watch::channel(None);
        let (closed, closed_rx) = watch::channel(false);
        (
            Self {
                control,
                events,
                led,
                closed,
                dropped: Arc::new(AtomicU64::new(0)),
            },
            OutboxReader {
                control: control_rx,
                events: events_rx,
                led: led_rx,
                closed: closed_rx,
            },
        )
    }

    /// 发响应。队列满时等待——响应不允许丢。
    pub async fn reply(&self, frame: Frame) -> Result<(), IpcError> {
        self.control
            .send(frame)
            .await
            .map_err(|_| IpcError::Down("连接已关闭".into()))
    }

    /// 发事件。队列满时丢**新**帧并计数；返回是否入队成功。
    pub fn send_event(&self, frame: Frame) -> bool {
        match self.events.try_send(frame) {
            Ok(()) => true,
            Err(_) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// 发灯色帧。旧帧被直接覆盖，永远不阻塞。
    pub fn send_led(&self, frame: Frame) {
        self.led.send_replace(Some(frame));
    }

    /// 已丢弃的事件帧数（诊断用）。
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// 标记连接结束，写泵随即退出。
    pub fn close(&self) {
        self.closed.send_replace(true);
    }

    /// 连接是否已标记结束。
    #[must_use]
    pub fn is_closed(&self) -> bool {
        *self.closed.borrow()
    }
}

/// 在一个已建立的连接上跑读循环，直到对端关闭或协议出错。
///
/// `handler` 按**串行**方式被调用：同一条连接上的请求不会并发执行。
/// 长任务（方案应用、DFU）应在 `handler` 内部把工作丢到专用线程，
/// 而不是在这里并发——actor 本身就是串行的，并发只会把队列压得更深。
pub async fn serve<S, H, Fut>(stream: S, outbox: Outbox, reader: OutboxReader, handler: H)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    H: Fn(Request) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Frame> + Send + 'static,
{
    let (mut read_half, write_half) = tokio::io::split(stream);
    let pump = tokio::spawn(async move { pump_writer(write_half, reader).await });

    loop {
        match frame::read_frame(&mut read_half).await {
            Ok(Some(frame)) => {
                // 客户端只允许发请求；收到别的类型说明协议错位，直接断。
                if frame.tag != Tag::Req {
                    break;
                }
                let Ok(request) = frame.parse_request() else {
                    break;
                };
                let response = handler(request).await;
                if outbox.reply(response).await.is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }

    outbox.close();
    let _ = pump.await;
}

async fn pump_writer<W>(mut writer: W, reader: OutboxReader) -> Result<(), IpcError>
where
    W: AsyncWrite + Unpin,
{
    let OutboxReader {
        mut control,
        mut events,
        mut led,
        mut closed,
    } = reader;

    loop {
        tokio::select! {
            // 控制帧优先：先排空响应，再写事件，避免界面卡顿时「保存」等 8 帧。
            biased;
            _ = closed.changed() => return Ok(()),
            Some(frame) = control.recv() => frame::write_frame(&mut writer, &frame).await?,
            Some(frame) = events.recv() => frame::write_frame(&mut writer, &frame).await?,
            Ok(()) = led.changed() => {
                let latest = led.borrow_and_update().clone();
                if let Some(frame) = latest {
                    frame::write_frame(&mut writer, &frame).await?;
                }
            }
            else => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ApiError;

    #[tokio::test]
    async fn event_queue_drops_new_frames_instead_of_blocking() {
        let (outbox, _reader) = Outbox::pair();
        for _ in 0..(EVENT_CAPACITY + 3) {
            outbox.send_event(Frame::event("x", 0, &()).unwrap());
        }
        assert_eq!(outbox.dropped(), 3);
    }

    #[tokio::test]
    async fn led_frames_never_queue_up() {
        let (outbox, _reader) = Outbox::pair();
        for seq in 0..1000 {
            outbox.send_led(Frame::event("led-frame", seq, &()).unwrap());
        }
        assert_eq!(outbox.dropped(), 0);
    }

    #[tokio::test]
    async fn close_marks_outbox_closed() {
        let (outbox, _reader) = Outbox::pair();
        assert!(!outbox.is_closed());
        outbox.close();
        assert!(outbox.is_closed());
    }

    #[tokio::test]
    async fn reply_fails_after_reader_is_gone() {
        let (outbox, reader) = Outbox::pair();
        drop(reader);
        let frame = Frame::err(1, &ApiError::internal("x"));
        assert!(outbox.reply(frame).await.is_err());
    }
}
