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
    ///
    /// 打不开分两类，必须分开报：**没权限**（EACCES）与**其他传输错误**。
    /// 前者在 Linux 上几乎总是"udev 规则没装/没生效"，报成 `transport`
    /// 会让界面显示"未找到 NUT108"——设备明明插着，用户只会去拔插。
    pub fn open(interface: &HidInterface) -> Result<Self> {
        let api = hidapi::HidApi::new().map_err(|error| Error::Transport(error.to_string()))?;
        let path = CString::new(interface.path.clone())
            .map_err(|_| Error::Transport("设备路径包含 NUL".into()))?;
        let device = api
            .open_path(&path)
            .map_err(|error| open_error(&interface.path, error))?;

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

/// 把 `hidapi` 的打开失败翻译成本项目的错误语义。
///
/// Linux 上的判定依据是 `EACCES`（`PermissionDenied`）：实测没装 udev 规则时
/// hidapi 报的是 `Failed to open a device with path '/dev/hidraw5': Permission denied`，
/// 而这个 `strerror` 文本会包在 `HidError::HidApiError` 里（不是 `IoError`），
/// 所以两条路都要认。
fn open_error(path: &str, error: hidapi::HidError) -> Error {
    if !is_permission_denied(&error) {
        return Error::Transport(format!("打开设备失败: {error}"));
    }

    #[cfg(target_os = "linux")]
    let hint = "装 udev 规则后执行 `sudo udevadm control --reload && sudo udevadm trigger`，\
                且必须在**本机桌面会话**里（ssh 里 uaccess 不生效）";
    #[cfg(windows)]
    let hint = "确认没有被官方驱动 / VIA 网页版 / 另一个 nut108d 独占，必要时以管理员身份运行";
    #[cfg(not(any(windows, target_os = "linux")))]
    let hint = "确认当前用户对设备节点有读写权限";

    Error::Permission(format!("{path}：{error}；{hint}"))
}

/// `EACCES` / `PermissionDenied` 判定。
fn is_permission_denied(error: &hidapi::HidError) -> bool {
    match error {
        hidapi::HidError::IoError { error } => error.kind() == std::io::ErrorKind::PermissionDenied,
        other => {
            let text = other.to_string();
            text.contains("Permission denied") || text.contains("Access is denied")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn io_error(kind: std::io::ErrorKind) -> hidapi::HidError {
        hidapi::HidError::IoError {
            error: std::io::Error::from(kind),
        }
    }

    #[test]
    fn eacces_becomes_a_permission_error_with_a_fix_hint() {
        let error = open_error(
            "/dev/hidraw5",
            io_error(std::io::ErrorKind::PermissionDenied),
        );
        match error {
            Error::Permission(message) => {
                assert!(message.contains("/dev/hidraw5"), "{message}");
                // 修复指引必须跟着走，否则界面只有一句"打不开"
                assert!(
                    message.contains("udevadm") || message.contains("独占"),
                    "{message}"
                );
            }
            other => panic!("应当映射成 Permission，实际是 {other:?}"),
        }
    }

    #[test]
    fn other_io_errors_stay_transport() {
        let error = open_error("/dev/hidraw5", io_error(std::io::ErrorKind::NotFound));
        assert_eq!(error.code(), "transport", "{error}");
    }

    #[test]
    fn strerror_text_is_also_recognised() {
        // Linux 下 hidapi 走的是 HidApiError{message}，不是 IoError
        let error = hidapi::HidError::HidApiError {
            message: "Failed to open a device with path '/dev/hidraw5': Permission denied".into(),
        };
        assert!(is_permission_denied(&error));
        assert_eq!(open_error("/dev/hidraw5", error).code(), "permission");
    }
}
