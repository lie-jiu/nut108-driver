//! Linux 托盘：StatusNotifierItem（KDE / freedesktop 规范）走会话 D-Bus。
//!
//! **为什么不用 Windows 那套 `tao` + `tray-icon`**：那条路在 Linux 上要先初始化
//! GTK 主循环，再靠 `libappindicator` 挂图标。守护进程是登录即起的常驻服务，
//! 在 ssh、`systemd --user`、无 Wayland/X11 的环境里 `gtk::init()` 直接失败，
//! tai（tao）的 `EventLoop::build()` 会 panic——**托盘失败不该把设备服务一起带走**。
//! StatusNotifierItem 只是一组 D-Bus 对象，没有桌面会话时连接失败、我们记一行
//! 日志继续跑，语义正好。
//!
//! 代价：托盘要显示，宿主得支持 SNI（KDE、Xfce、Cinnamon、GNOME 需装
//! AppIndicator 扩展）。没有宿主时图标不出现，但守护进程照常工作，退出走
//! `nut108d --stop` 或 `systemctl --user stop nut108d`。
//!
//! 菜单回调运行在 D-Bus 服务任务里，**不能在里面跑清理序列**（会 join 律动线程
//! 并最终 `exit`，把托盘服务一起卡死），所以退出动作丢给独立线程。

use std::sync::Arc;

use ksni::menu::{Disposition, MenuItem, StandardItem};
use ksni::{Handle, Icon, ToolTip, Tray, TrayMethods};

use crate::app::Daemon;
use crate::diag;

/// 托盘图标边长。StatusNotifierItem 的像素图由宿主缩放，32 够用。
const ICON_SIZE: u32 = 32;

/// 托盘条目。状态行在创建时取一次快照，与 Windows 托盘一致。
#[derive(Debug)]
pub struct Nut108Tray {
    daemon: Arc<Daemon>,
    portable: bool,
    status: String,
}

impl Nut108Tray {
    /// 用当前设备状态建一个托盘条目。
    #[must_use]
    pub fn new(daemon: Arc<Daemon>, portable: bool) -> Self {
        let connected = daemon.snapshot().device.is_some();
        let status = crate::tray_common::status_line(connected, daemon.client_count());
        Self {
            daemon,
            portable,
            status,
        }
    }

    /// 退出守护进程。清理序列永不返回，必须离开 D-Bus 服务任务。
    fn request_quit(&self) {
        let daemon = self.daemon.clone();
        let spawned = std::thread::Builder::new()
            .name("nut108d-tray-quit".into())
            .spawn(move || crate::service::lifecycle::shutdown(&daemon, "tray"));
        if let Err(error) = spawned {
            diag::error(format!("启动退出线程失败：{error}"));
        }
    }

    /// 菜单：显示主窗口 / 状态 / 退出。
    ///
    /// 文案与顺序沿用 Windows 托盘，两个平台看到的菜单必须一致。
    fn menu_items(&self) -> Vec<MenuItem<Self>> {
        let show = StandardItem {
            label: "显示主窗口".to_string(),
            activate: Box::new(|this: &mut Self| {
                crate::tray_common::spawn_ui(this.portable);
            }),
            ..Default::default()
        };
        let status = StandardItem {
            label: self.status.clone(),
            enabled: false,
            disposition: Disposition::Informative,
            ..Default::default()
        };
        let quit = StandardItem {
            label: "退出".to_string(),
            disposition: Disposition::Warning,
            activate: Box::new(|this: &mut Self| this.request_quit()),
            ..Default::default()
        };
        vec![
            show.into(),
            MenuItem::Separator,
            status.into(),
            MenuItem::Separator,
            quit.into(),
        ]
    }
}

impl Tray for Nut108Tray {
    // 左键直接开窗口，不弹菜单（与 Windows 的 `menu_on_left_click(false)` 对齐）。
    const MENU_ON_ACTIVATE: bool = false;

    fn id(&self) -> String {
        // 同一台机器只该有一个守护进程，固定 id 让宿主把重复图标合并。
        "nut108d".to_string()
    }

    fn title(&self) -> String {
        "NUT108 Driver".to_string()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "NUT108 Driver · 后台服务".to_string(),
            description: self.status.clone(),
            ..Default::default()
        }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![Icon {
            width: i32::try_from(ICON_SIZE).unwrap_or(32),
            height: i32::try_from(ICON_SIZE).unwrap_or(32),
            data: crate::tray_icon::argb(ICON_SIZE),
        }]
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        self.menu_items()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        crate::tray_common::spawn_ui(self.portable);
    }

    fn watcher_online(&self) {
        diag::info("托盘宿主已上线（StatusNotifierWatcher）");
    }

    fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
        // 返回 true = 继续等宿主回来（登录时会话可能比守护进程晚起）。
        diag::warn(format!(
            "托盘宿主不可用（{reason:?}）；图标暂不显示，退出请用 `nut108d --stop`"
        ));
        true
    }
}

/// 在会话总线上注册托盘，返回的句柄必须活到进程结束（drop 掉图标就消失）。
///
/// 失败一律降级为「没有托盘」：日志里给出退出方式，绝不 `exit`——托盘只是便利，
/// 设备服务才是本体。
pub async fn start(daemon: Arc<Daemon>, portable: bool) -> Option<Handle<Nut108Tray>> {
    let tray = Nut108Tray::new(daemon, portable);
    // `assume_sni_available(true)`：登录自启时宿主可能还没起来，先占位、等它回来，
    // 而不是把「这次没抢到」当成永久失败。
    match tray.assume_sni_available(true).spawn().await {
        Ok(handle) => {
            diag::info("托盘已创建（StatusNotifierItem）");
            Some(handle)
        }
        Err(error) => {
            diag::warn(format!(
                "托盘创建失败：{error}；退出请用 `nut108d --stop` 或 `systemctl --user stop nut108d`"
            ));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 与 `app.rs` 的测试同一个构造方式：这里只关心菜单内容，不碰设备。
    fn daemon() -> Arc<Daemon> {
        Arc::new(Daemon::new("test", false, "pipe", Box::new(|| {})).expect("守护进程可构造"))
    }

    #[test]
    fn menu_matches_the_windows_tray() {
        let tray = Nut108Tray::new(daemon(), false);
        let items = tray.menu_items();
        assert_eq!(items.len(), 5, "显示 / 分隔 / 状态 / 分隔 / 退出");

        let labels: Vec<String> = items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Standard(standard) => Some(standard.label.clone()),
                MenuItem::Separator => None,
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["显示主窗口", "设备：未连接", "退出"]);

        // 状态行不可点，退出项可点。
        let MenuItem::Standard(status) = &items[2] else {
            panic!("第三项应是状态行");
        };
        assert!(!status.enabled, "状态行不该可点");
        let MenuItem::Standard(quit) = &items[4] else {
            panic!("第五项应是退出");
        };
        assert!(quit.enabled);
    }

    #[test]
    fn tray_identity_is_stable() {
        let tray = Nut108Tray::new(daemon(), false);
        assert_eq!(tray.id(), "nut108d");
        assert_eq!(tray.title(), "NUT108 Driver");
    }

    #[test]
    fn icon_is_argb_32_square() {
        let tray = Nut108Tray::new(daemon(), false);
        let icons = tray.icon_pixmap();
        assert_eq!(icons.len(), 1);
        assert_eq!((icons[0].width, icons[0].height), (32, 32));
        assert_eq!(icons[0].data.len(), 32 * 32 * 4);
    }
}
