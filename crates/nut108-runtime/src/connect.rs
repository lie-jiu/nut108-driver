//! 连接引导：枚举 → 抢租约 → 打开 hidapi → 起 actor → 握手。
//!
//! 顺序很重要：**先拿租约再打开设备**，避免两个进程同时打开同一个 HID 接口后
//! 都以为自己能写。租约失败直接返回 `DeviceBusy`，不碰设备。

use std::path::PathBuf;
use std::thread::JoinHandle;

use nut108_core::error::{Error, Result};
use nut108_core::protocol::{PRODUCT_ID, VENDOR_ID};
use nut108_core::transport::TransportProvider;

use crate::ReconnectPolicy;
use crate::actor::RuntimeClient;
use crate::devices::{HidInterface, enumerate_nut108};
use crate::hid::HidApiTransport;
use crate::lease::{FileLease, LeaseKind};

/// 设备租约的身份。
///
/// 刻意用 VID:PID 而不是 HID 路径：路径会随拔插和换口变化，按路径加锁会在
/// 「A 持旧路径锁、B 抢新路径锁」时让两个进程同时打开同一台键盘。
/// v0.1 只支持一把设备，固定到这串标识即可（也允许设备未插入时先拿锁等待）。
fn lease_identity() -> String {
    format!("{VENDOR_ID:04X}:{PRODUCT_ID:04X}")
}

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

/// 选接口：上次用过的路径还在就继续用它，否则按常规规则挑。
///
/// 「同口拔插」时路径不变，优先复用能避开重新挑选的歧义；
/// 换口后旧路径消失，自动落到 [`pick_interface`]。
fn choose_interface<'a>(
    interfaces: &'a [HidInterface],
    last_path: Option<&str>,
) -> Result<&'a HidInterface> {
    if let Some(path) = last_path
        && let Some(interface) = interfaces.iter().find(|interface| interface.path == path)
    {
        return Ok(interface);
    }
    pick_interface(interfaces)
}

/// 连接设备并完成握手。
pub fn connect() -> Result<Connection> {
    let interfaces = enumerate_nut108()?;
    let interface = pick_interface(&interfaces)?;

    let lease = FileLease::acquire(&data_dir(), LeaseKind::Device, &lease_identity())?;
    let transport = HidApiTransport::open(interface)?;
    let (client, handle) = RuntimeClient::spawn(transport);
    client.probe()?;

    Ok(Connection {
        client,
        handle,
        lease,
    })
}

/// 真机传输来源：每次打开都重新枚举，优先回到上次用过的接口。
///
/// 重连必须重新枚举：拔插后 `path` 可能变化（换口尤其明显），
/// 拿着旧句柄或旧路径重试只会一直失败。
#[derive(Debug, Default)]
pub struct HidProvider {
    last_path: Option<String>,
}

impl HidProvider {
    /// 新建。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl TransportProvider for HidProvider {
    type Transport = HidApiTransport;

    fn open(&mut self) -> Result<Self::Transport> {
        let interfaces = enumerate_nut108()?;
        let picked = choose_interface(&interfaces, self.last_path.as_deref())?;
        let transport = HidApiTransport::open(picked)?;
        self.last_path = Some(picked.path.clone());
        Ok(transport)
    }
}

/// 连接设备并保持可自动重连：拔线转 `Disconnected`，插回后 actor 自己重连。
///
/// 顺序与 [`connect`] 一致 —— 先抢租约再打开设备。
pub fn connect_reconnecting(policy: ReconnectPolicy) -> Result<Connection> {
    let lease = FileLease::acquire(&data_dir(), LeaseKind::Device, &lease_identity())?;

    let (client, handle) = RuntimeClient::spawn_reconnecting(HidProvider::new(), policy)?;
    if let Err(error) = client.probe() {
        drop(client);
        let _ = handle.join();
        return Err(error);
    }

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

    #[test]
    fn keeps_using_the_previous_path_when_it_is_still_present() {
        let interfaces = vec![interface(0x61, 1), interface(0x61, 2)];
        // 上次用的是接口 2（比如另一把同型号），仍在列表里就继续用
        let picked = choose_interface(&interfaces, Some("fake#2")).unwrap();
        assert_eq!(picked.interface_number, 2);
    }

    #[test]
    fn falls_back_to_pick_when_previous_path_is_gone() {
        let interfaces = vec![interface(0x61, 1), interface(0x61, 2)];
        // 换口后旧路径消失，退回按接口号选
        let picked = choose_interface(&interfaces, Some("fake#9")).unwrap();
        assert_eq!(picked.interface_number, 1);
    }
}
