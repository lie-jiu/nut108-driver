//! NUT108 的基础模型：协议常量、索引类型、布局映射与错误分类。
//!
//! 这个 crate **不做 I/O**：不打开 HID、不读文件、不取系统时间。
//! 设备访问在 `nut108-runtime`，界面在 `nut108-app`，音频在 `nut108-audio`。
//!
//! 索引纪律见 [`indices`]：147 / 130 / 109 / 21 是四套不同的索引，
//! 不允许互相 `as` 转换。

pub mod catalog;
pub mod error;
pub mod indices;
pub mod keycode;
pub mod keycode_table;
pub mod keymap;
pub mod layout;
pub mod macros;
pub mod preview;
pub mod protocol;
pub mod rgb;
pub mod snake;
pub mod transport;
pub mod types;

pub use catalog::KeycodeEntry;
pub use error::{Error, Result};
pub use indices::{AnchorIndex, KeyIndex, LogicalLedIndex, MatrixCellIndex, PhysicalLedIndex};
pub use keycode::{Keycode, KeycodeKind, LayerOp};
pub use layout::{KeyLayout, KeyLayoutItem, Nut108Layout};
pub use preview::PreviewLayout;
pub use protocol::{MATRIX_COLS, MATRIX_ROWS, PRODUCT_ID, REPORT_SIZE, VENDOR_ID, WRITE_SIZE};
pub use transport::{HidTransport, TransportInfo};
