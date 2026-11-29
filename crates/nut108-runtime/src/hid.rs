//! 真实 HID 传输（hidapi）。
//!
//! **写帧必须带 report id 前缀**：Windows 的 HID 栈把缓冲区首字节当 report id，
//! 无编号报告也要写 `0x00`。因此这里传完整 33 字节（`00 + 32 字节负载`），
//! 由 OS 去掉首字节后固件收到的正是官方 `sendReport(0, 32 字节)` 的等价载荷。
//!
//! 实测依据（2026-11-29，原厂固件）：只写 32 字节时，固件把第二个字节当命令号，
//! 收到 `0x00` 回 `0xFF (unhandled)`；补上 `0x00` 前缀后 `0x01` 正常返回协议版本。

use std::ffi::CString;

use nut108_core::error::{Error, Result};
use nut108_core::protocol::{REPORT_SIZE, WRITE_SIZE};
use nut108_core::transport::{HidTransport, TransportInfo};

use crate::devices::HidInterface;

/// hidapi 句柄。
#[derive(Debug)]
pub struct HidApiTransport {
    device: hidapi::HidDevice,
    info: TransportInfo,
    read_buffer: Vec<u8>,
}

impl HidApiTransport {
    /// 按枚举到的接口路径打开设备。
    pub fn open(interface: &HidInterface) -> Result<Self> {
        let api = hidapi::HidApi::new().map_err(|error| Error::Transport(error.to_string()))?;
        let path = CString::new(interface.path.clone())
            .map_err(|_| Error::Transport("设备路径包含 NUL".into()))?;
        let device = api
            .open_path(&path)
            .map_err(|error| Error::Transport(format!("打开设备失败: {error}")))?;

        let info = TransportInfo {
            path: interface.path.clone(),
            product_name: interface.product_name.clone().unwrap_or_default(),
            serial: interface.serial.clone(),
            vendor_id: interface.vendor_id,
            product_id: interface.product_id,
            interface_number: interface.interface_number,
        };

        Ok(Self {
            device,
            info,
            read_buffer: vec![0u8; REPORT_SIZE + 1],
        })
    }
}

impl HidTransport for HidApiTransport {
    fn info(&self) -> &TransportInfo {
        &self.info
    }

    fn write(&mut self, frame: &[u8; WRITE_SIZE]) -> Result<()> {
        crate::trace::record("tx", frame, "hidapi write");
        // 传整帧（含首字节 0x00 作 report id），见文件头注释
        let written = self
            .device
            .write(frame)
            .map_err(|error| Error::Transport(format!("写失败: {error}")))?;
        if written < WRITE_SIZE {
            return Err(Error::Transport(format!(
                "写入了 {written} 字节，期望 {WRITE_SIZE}"
            )));
        }
        Ok(())
    }

    fn read(&mut self, timeout_ms: u64) -> Result<Vec<u8>> {
        let read = self
            .device
            .read_timeout(&mut self.read_buffer, timeout_ms as i32)
            .map_err(|error| Error::Transport(format!("读失败: {error}")))?;
        if read == 0 {
            return Err(Error::Timeout(timeout_ms));
        }
        // 有的后端会带 report id 前缀（33 字节），有的不带（32 字节）
        let payload = if read == REPORT_SIZE + 1 {
            &self.read_buffer[1..]
        } else {
            &self.read_buffer[..read.min(REPORT_SIZE)]
        };
        crate::trace::record("rx", payload, "hidapi read");
        Ok(payload.to_vec())
    }
}
