//! 双进程 IPC：守护进程与界面进程之间的唯一通道。
//!
//! 这一层**不依赖任何设备 crate**（不碰 hidapi / nusb / wasapi），只做三件事：
//!
//! 1. 定帧（`u32 len | u8 tag | payload`）与编解码；
//! 2. 定方法名与载荷结构（两端共用同一份类型，禁止各写一份）；
//! 3. 提供客户端（`Client`）与服务端（`Server` + `conn::serve`）的异步骨架。
//!
//! 设计要点（原双进程计划已清理，结论索引见 `docs/plans/README.md`）：
//!
//! - `REQ` / `RES` 走可靠通道；事件走有界队列，满了丢最旧；
//! - `LED` 帧单独走二进制 tag（JSON 会把 390 B 撑到 1.6 KB）；
//! - 客户端可随时消失，服务端不因一次写失败回滚任何设备状态。

pub mod api;
pub mod client;
pub mod conn;
pub mod error;
pub mod frame;
pub mod server;
pub mod transport;

pub use api::{DaemonInfo, HelloParams, HelloReply, Role, SessionSnapshot};
pub use client::Client;
pub use conn::{Outbox, OutboxReader};
pub use error::{ApiError, IpcError};
pub use frame::{Frame, LedFrame, LedSource, PROTOCOL_VERSION, Request, Response, Tag};
pub use server::Server;
