//! HID 传输抽象：真实实现用 hidapi，测试用脚本化 fake。
//!
//! 这层只负责「发一帧、收一帧」，不解释命令；握手与校验在 `nut108-runtime::session`。

use crate::error::Result;
use crate::protocol::{REPORT_SIZE, WRITE_SIZE};

/// 设备句柄的静态信息。枚举时就能拿到，不需要打开设备。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportInfo {
    /// 系统路径（hidapi）。做租约哈希时用它，不要用产品名。
    pub path: String,
    /// 产品名。
    pub product_name: String,
    /// 序列号。
    pub serial: Option<String>,
    /// VID。
    pub vendor_id: u16,
    /// PID。
    pub product_id: u16,
    /// 接口号。
    pub interface_number: i32,
}

impl TransportInfo {
    /// 新建。
    #[must_use]
    pub fn new(
        path: impl Into<String>,
        product_name: impl Into<String>,
        vendor_id: u16,
        product_id: u16,
        interface_number: i32,
    ) -> Self {
        Self {
            path: path.into(),
            product_name: product_name.into(),
            serial: None,
            vendor_id,
            product_id,
            interface_number,
        }
    }
}

/// 一帧写入 + 一帧读取。
///
/// `read` 返回 `Vec<u8>` 而不是定长数组：短帧必须能被上层看见并判错，
/// 不能被传输层悄悄补齐。
pub trait HidTransport: Send {
    /// 句柄信息。
    fn info(&self) -> &TransportInfo;

    /// 写一帧（33 字节，首字节 `0x00`）。
    fn write(&mut self, frame: &[u8; WRITE_SIZE]) -> Result<()>;

    /// 读一帧；`timeout_ms` 内没有数据就返回 [`crate::Error::Timeout`]。
    fn read(&mut self, timeout_ms: u64) -> Result<Vec<u8>>;

    /// 期望的读帧长度；正常实现恒为 32。
    fn report_size(&self) -> usize {
        REPORT_SIZE
    }
}
