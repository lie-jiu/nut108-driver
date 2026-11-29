//! 设备 actor：独占一条传输、串行处理命令、维护状态与 revision。
//!
//! 写事务是**一条** actor 命令：进入 `Servicing` → 写 → 读回 → 无论成败都离开。
//! 所有出口（成功、读回不符、传输错误、断连）都走 `end_transaction`，
//! 不允许把 `Servicing` 留在快照里。

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::keymap::KeyDiff;
use nut108_core::protocol::{MATRIX_COLS, MATRIX_ROWS};
use nut108_core::transport::HidTransport;
use nut108_core::types::{DeviceCapabilities, DeviceInfo, Keymap};

use crate::session::{Handshake, Session};
use crate::{DeviceState, Revision, Snapshot};

/// actor 命令。每个请求自带回执通道，调用方阻塞等结果。
#[derive(Debug)]
pub enum Request {
    /// 握手并建立设备信息。
    Probe(Sender<Result<Handshake>>),
    /// 取当前快照。
    Snapshot(Sender<Snapshot>),
    /// 写休眠时间并读回校验（完整写事务）。
    WriteSleep {
        /// 目标值。
        value: u8,
        /// 回执。
        reply: Sender<Result<()>>,
    },
    /// 读全部层键位。
    ReadKeymap(Sender<Result<Keymap>>),
    /// 读原始宏缓冲。
    ReadMacros(Sender<Result<Vec<u8>>>),
    /// 写宏缓冲并读回比对（完整写事务）。
    WriteMacros {
        /// 要写入的字节（不含容量填充）。
        bytes: Vec<u8>,
        /// 回执：`Ok(true)` 表示读回一致。
        reply: Sender<Result<bool>>,
    },
    /// 写一层键位并读回比对（完整写事务）。
    WriteLayer {
        /// 层号。
        layer: u8,
        /// 该层 147 个键码。
        keys: Vec<Keycode>,
        /// 回执：返回差异，空表示一致。
        reply: Sender<Result<Vec<KeyDiff>>>,
    },
    /// 退出 actor 线程。
    Shutdown(Sender<()>),
}

/// actor 线程里的状态。
struct Actor<T: HidTransport> {
    session: Session<T>,
    state: DeviceState,
    revision: Revision,
    info: Option<DeviceInfo>,
    capabilities: Option<DeviceCapabilities>,
    layers: u8,
    macro_capacity: u16,
    events: Sender<Snapshot>,
}

impl<T: HidTransport> Actor<T> {
    fn new(session: Session<T>, events: Sender<Snapshot>) -> Self {
        Self {
            session,
            state: DeviceState::Disconnected,
            revision: Revision::initial(),
            info: None,
            capabilities: None,
            layers: 0,
            macro_capacity: 0,
            events,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            device: self.info.clone(),
            state: self.state,
            revision: self.revision,
        }
    }

    /// 状态变化时推进 revision 并广播快照。
    fn set_state(&mut self, state: DeviceState) {
        if self.state == state {
            return;
        }
        self.state = state;
        self.revision = self.revision.next();
        let snapshot = self.snapshot();
        // 没有订阅者不是错误
        let _ = self.events.send(snapshot);
    }

    fn probe(&mut self) -> Result<Handshake> {
        match self.session.handshake() {
            Ok(handshake) => {
                self.info = Some(handshake.info.clone());
                self.layers = handshake.capabilities.layers;
                self.macro_capacity = handshake.capabilities.macro_capacity;
                self.capabilities = Some(handshake.capabilities.clone());
                self.set_state(DeviceState::Ready);
                Ok(handshake)
            }
            Err(error) => {
                self.set_state(DeviceState::Disconnected);
                Err(error)
            }
        }
    }

    fn write_sleep(&mut self, value: u8) -> Result<()> {
        if !self.state.can_start_write() {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始写事务",
                self.state
            )));
        }
        self.set_state(DeviceState::Servicing);

        let result = self.session.write_sleep(value).and_then(|()| {
            let readback = self.session.read_sleep()?;
            if readback == value {
                Ok(())
            } else {
                Err(Error::Protocol(format!(
                    "休眠时间读回 {readback}，写入 {value}"
                )))
            }
        });

        self.end_transaction();
        result
    }

    fn read_keymap(&mut self) -> Result<Keymap> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        let fast = self.session.via_protocol() >= 8;
        self.session
            .read_keymap(self.layers, MATRIX_ROWS, MATRIX_COLS, fast)
    }

    fn read_macros(&mut self) -> Result<Vec<u8>> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        self.session.read_macro_buffer(self.macro_capacity)
    }

    fn write_macros(&mut self, bytes: Vec<u8>) -> Result<bool> {
        if !self.state.can_start_write() {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始写事务",
                self.state
            )));
        }
        self.set_state(DeviceState::Servicing);
        let result = self
            .session
            .write_macro_buffer(&bytes, self.macro_capacity)
            .and_then(|()| {
                let readback = self.session.read_macro_buffer(self.macro_capacity)?;
                let mut expected = bytes.clone();
                expected.resize(self.macro_capacity as usize, 0);
                Ok(readback == expected)
            });
        self.end_transaction();
        result
    }

    fn write_layer(&mut self, layer: u8, keys: Vec<Keycode>) -> Result<Vec<KeyDiff>> {
        if !self.state.can_start_write() {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始写事务",
                self.state
            )));
        }
        if layer >= self.layers {
            return Err(Error::Protocol(format!(
                "层 {layer} 超出设备层数 {}",
                self.layers
            )));
        }
        self.set_state(DeviceState::Servicing);
        let fast = self.session.via_protocol() >= 8;
        let result =
            self.session
                .write_layer_verified(layer, &keys, MATRIX_ROWS, MATRIX_COLS, fast);
        self.end_transaction();
        result
    }

    /// 写事务唯一出口。
    fn end_transaction(&mut self) {
        let next = if self.session.is_alive() {
            DeviceState::Ready
        } else {
            DeviceState::Disconnected
        };
        self.set_state(next);
    }

    /// 返回 `false` 表示收到 Shutdown。
    fn handle(&mut self, request: Request) -> bool {
        match request {
            Request::Probe(reply) => {
                let _ = reply.send(self.probe());
            }
            Request::Snapshot(reply) => {
                let _ = reply.send(self.snapshot());
            }
            Request::WriteSleep { value, reply } => {
                let _ = reply.send(self.write_sleep(value));
            }
            Request::ReadMacros(reply) => {
                let _ = reply.send(self.read_macros());
            }
            Request::WriteMacros { bytes, reply } => {
                let _ = reply.send(self.write_macros(bytes));
            }
            Request::ReadKeymap(reply) => {
                let _ = reply.send(self.read_keymap());
            }
            Request::WriteLayer { layer, keys, reply } => {
                let _ = reply.send(self.write_layer(layer, keys));
            }
            Request::Shutdown(reply) => {
                let _ = reply.send(());
                return false;
            }
        }
        true
    }
}

/// 前端/CLI 持有的客户端句柄。
#[derive(Debug)]
pub struct RuntimeClient {
    tx: Sender<Request>,
    events: Receiver<Snapshot>,
}

impl RuntimeClient {
    /// 在一个专用线程里跑 actor（传输是 `Send`，不要求 `Sync`）。
    #[must_use]
    pub fn spawn<T: HidTransport + 'static>(transport: T) -> (Self, JoinHandle<()>) {
        let (tx, rx) = channel::<Request>();
        let (event_tx, event_rx) = channel::<Snapshot>();

        let handle = thread::spawn(move || {
            let mut actor = Actor::new(Session::new(transport), event_tx);
            while let Ok(request) = rx.recv() {
                if !actor.handle(request) {
                    break;
                }
            }
        });

        (
            Self {
                tx,
                events: event_rx,
            },
            handle,
        )
    }

    fn call<R>(&self, build: impl FnOnce(Sender<Result<R>>) -> Request) -> Result<R> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(build(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 握手并返回结果。
    pub fn probe(&self) -> Result<Handshake> {
        self.call(Request::Probe)
    }

    /// 取快照。
    pub fn snapshot(&self) -> Result<Snapshot> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::Snapshot(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))
    }

    /// 写休眠时间（完整写事务，含读回校验）。
    pub fn write_sleep(&self, value: u8) -> Result<()> {
        self.call(|reply| Request::WriteSleep { value, reply })
    }

    /// 读全部层键位。
    pub fn read_keymap(&self) -> Result<Keymap> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::ReadKeymap(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 读原始宏缓冲（含末尾补零）。
    pub fn read_macros(&self) -> Result<Vec<u8>> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::ReadMacros(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 写宏缓冲并读回；`Ok(true)` 表示一致。
    pub fn write_macros(&self, bytes: Vec<u8>) -> Result<bool> {
        self.call(|reply| Request::WriteMacros { bytes, reply })
    }

    /// 写一层键位并读回；返回差异（空 = 一致）。
    pub fn write_layer(&self, layer: u8, keys: Vec<Keycode>) -> Result<Vec<KeyDiff>> {
        self.call(|reply| Request::WriteLayer { layer, keys, reply })
    }

    /// 非阻塞取一条状态事件。
    #[must_use]
    pub fn try_event(&self) -> Option<Snapshot> {
        self.events.try_recv().ok()
    }
}

impl Drop for RuntimeClient {
    fn drop(&mut self) {
        let (reply_tx, _reply_rx) = channel();
        let _ = self.tx.send(Request::Shutdown(reply_tx));
    }
}
