//! 连接引导：枚举 → 抢租约 → 打开 hidapi → 起 actor → 握手。
//!
//! 顺序很重要：**先拿租约再打开设备**，避免两个进程同时打开同一个 HID 接口后
//! 都以为自己能写。租约失败直接返回 `DeviceBusy`，不碰设备。

use std::path::PathBuf;
use std::thread::JoinHandle;

use nut108_core::error::{Error, Result};

use crate::actor::RuntimeClient;
use crate::devices::{HidInterface, enumerate_nut108};
use crate::hid::HidApiTransport;
use crate::lease::{FileLease, LeaseKind};

/// 一次可用连接。
#[derive(Debug)]
pub struct Connection {
    /// actor 客户端。
    pub client: RuntimeClient,
    /// actor 线程句柄。
    pub handle: JoinHandle<()>,
    /// 设备租约，随连接存活。
    pub lease: FileLease,
}

impl Connection {
    /// 关闭 actor 并等待线程结束（租约随后自动释放）。
    pub fn close(self) {
        let Self {
            client,
            handle,
            lease,
        } = self;
        drop(client);
        let _ = handle.join();
        drop(lease);
    }
}

/// 数据目录：`%LOCALAPPDATA%\nut108`（Windows）或 `$XDG_DATA_HOME/nut108`。
#[must_use]
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("NUT108_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(base).join("nut108");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(base) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(base).join("nut108");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local/share/nut108");
        }
    }
    std::env::temp_dir().join("nut108")
}

/// 选一个 raw HID 接口：优先 usage `0xFF60` 且接口号最小的那个。
fn pick_interface(interfaces: &[HidInterface]) -> Result<&HidInterface> {
    interfaces
        .iter()
        .min_by_key(|interface| (interface.usage != 0x61, interface.interface_number))
        .ok_or_else(|| Error::Transport("未找到 NUT108（0x342D:0xE554 的 0xFF60 接口）".into()))
}

/// 连接设备并完成握手。
pub fn connect() -> Result<Connection> {
    let interfaces = enumerate_nut108()?;
    let interface = pick_interface(&interfaces)?;

    let lease = FileLease::acquire(&data_dir(), LeaseKind::Device, &interface.path)?;
    let transport = HidApiTransport::open(interface)?;
    let (client, handle) = RuntimeClient::spawn(transport);
    client.probe()?;

    Ok(Connection {
        client,
        handle,
        lease,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(usage: u16, number: i32) -> HidInterface {
        HidInterface {
            path: format!("fake#{number}"),
            product_name: Some("NUT108".into()),
            serial: None,
            vendor_id: 0x342D,
            product_id: 0xE554,
            usage_page: 0xFF60,
            usage,
            interface_number: number,
        }
    }

    #[test]
    fn picks_raw_hid_interface_with_lowest_number() {
        let interfaces = vec![interface(0x06, 0), interface(0x61, 2), interface(0x61, 1)];
        let picked = pick_interface(&interfaces).unwrap();
        assert_eq!(picked.interface_number, 1);
    }

    #[test]
    fn prefers_usage_0x61_over_keyboard_usage() {
        let interfaces = vec![interface(0x06, 0), interface(0x61, 3)];
        assert_eq!(pick_interface(&interfaces).unwrap().usage, 0x61);
    }

    #[test]
    fn empty_list_is_an_error() {
        assert_eq!(pick_interface(&[]).unwrap_err().code(), "transport");
    }
}
