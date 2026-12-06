//! Windows 托盘：tao 提供消息循环，tray-icon 提供图标与菜单。
//!
//! 托盘必须挂在常驻进程上——这正是这次拆分的起点：Tauri 的托盘绑在窗口进程上，
//! 所以窗口进程不能真退，关窗只能 hide。
//!
//! 这里**不创建任何窗口**，tao 只负责一个合法的 Win32 消息循环。
//! 菜单与托盘事件通过 `muda` / `tray-icon` 的事件处理器回调（在主线程的消息泵里执行），
//! 处理器只往一个 std 通道里塞动作，真正的动作在独立线程做——避免在消息泵里
//! 拉起进程或退出，把事件循环卡住。

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::app::Daemon;
use crate::diag;

/// 投递给 tao 主循环的用户事件。
#[derive(Debug, Clone)]
pub enum UserEvent {
    /// 退出守护进程。
    Shutdown,
}

/// 菜单/托盘动作。只在这个枚举里出现，避免把业务逻辑写进消息泵。
enum Action {
    /// 显示或拉起界面窗口。
    ShowUi,
    /// 退出。
    Quit,
}

/// 建事件循环与代理。代理要在起 tokio 线程之前拿到，供 `daemon.shutdown` 用。
#[must_use]
pub fn build_loop() -> (EventLoop<UserEvent>, EventLoopProxy<UserEvent>) {
    let mut builder = EventLoopBuilder::<UserEvent>::with_user_event();
    let event_loop = builder.build();
    let proxy = event_loop.create_proxy();
    (event_loop, proxy)
}

/// 跑主循环。永不返回。
pub fn run(event_loop: EventLoop<UserEvent>, daemon: Arc<Daemon>, portable: bool) -> ! {
    let (action_tx, action_rx) = mpsc::channel::<Action>();
    let actions = Arc::new(Mutex::new(action_tx));

    // 动作线程：菜单里点「显示主窗口」不该在消息泵里 CreateProcess。
    let action_daemon = daemon.clone();
    std::thread::Builder::new()
        .name("nut108d-actions".into())
        .spawn(move || {
            while let Ok(action) = action_rx.recv() {
                match action {
                    Action::ShowUi => spawn_ui(portable),
                    Action::Quit => {
                        diag::info("托盘请求退出");
                        shutdown_and_exit(&action_daemon, 0);
                    }
                }
            }
        })
        .ok();

    install_menu_handler(actions.clone());
    install_tray_handler(actions);

    // 托盘图标必须在整个循环里活着，否则图标会立刻消失；只写不读，故加下划线前缀。
    let mut _tray: Option<TrayIcon> = None;
    event_loop.run(move |event, _target, control_flow| {
        // 没有窗口，无事可做时就让线程睡在 GetMessage 上，别空转。
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match build_tray(&daemon) {
                Ok(icon) => {
                    _tray = Some(icon);
                    diag::info("托盘已创建");
                }
                Err(error) => diag::error(format!("托盘创建失败：{error}")),
            },
            Event::UserEvent(UserEvent::Shutdown) => {
                diag::info("收到退出事件");
                shutdown_and_exit(&daemon, 0);
            }
            Event::LoopDestroyed => shutdown_and_exit(&daemon, 0),
            _ => {}
        }
    })
}

fn install_menu_handler(actions: Arc<Mutex<Sender<Action>>>) {
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let action = match event.id.0.as_str() {
            "show" => Action::ShowUi,
            "quit" => Action::Quit,
            _ => return,
        };
        if let Ok(sender) = actions.lock() {
            let _ = sender.send(action);
        }
    })));
}

fn install_tray_handler(actions: Arc<Mutex<Sender<Action>>>) {
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            ..
        } = event
            && let Ok(sender) = actions.lock()
        {
            let _ = sender.send(Action::ShowUi);
        }
    }));
}

fn build_tray(daemon: &Arc<Daemon>) -> Result<TrayIcon, String> {
    let menu = Menu::new();

    let show = MenuItem::with_id("show", "显示主窗口", true, None);
    let status = MenuItem::with_id("status", status_text(daemon), false, None);
    let quit = MenuItem::with_id("quit", "退出", true, None);
    let sep_one = PredefinedMenuItem::separator();
    let sep_two = PredefinedMenuItem::separator();

    let items: [&dyn IsMenuItem; 5] = [&show, &sep_one, &status, &sep_two, &quit];
    menu.append_items(&items)
        .map_err(|error| error.to_string())?;

    let icon = Icon::from_rgba(icon_rgba(32), 32, 32).map_err(|error| error.to_string())?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(icon)
        .with_tooltip("NUT108 Driver · 后台服务")
        .with_menu_on_left_click(false)
        .build()
        .map_err(|error| error.to_string())
}

/// 状态行。P1 起改成「设备：NUT108 · 69.2.0 · USB」。
fn status_text(daemon: &Arc<Daemon>) -> String {
    let snapshot = daemon.snapshot();
    if snapshot.device.is_some() {
        format!("设备：已连接（{} 个客户端）", daemon.client_count())
    } else {
        "设备：未连接".to_string()
    }
}

/// 拉起界面进程。已有窗口时由守护进程发 `ui.focus`，不走这里。
fn spawn_ui(portable: bool) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let ui = dir.join(if cfg!(windows) {
        "nut108-app.exe"
    } else {
        "nut108-app"
    });
    if !ui.exists() {
        diag::warn(format!("界面程序不存在：{}", ui.display()));
        return;
    }

    let mut command = std::process::Command::new(&ui);
    if portable {
        command.arg("--portable");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // 独立进程：守护进程退出或重启都不该把界面带走。
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        command.creation_flags(DETACHED_PROCESS);
    }

    match command.spawn() {
        Ok(child) => diag::info(format!("已拉起界面进程 pid={}", child.id())),
        Err(error) => diag::error(format!("拉起界面进程失败：{error}")),
    }
}

/// 退出。P3 起在这之前插入：停律动 → 发 `0x26` → 关监听 → 放租约，
/// 并挂 3 s 看门狗兜底（actor 卡在阻塞式 HID 读时主线程的清理可能走不完）。
fn shutdown_and_exit(daemon: &Arc<Daemon>, code: i32) -> ! {
    // 先告诉界面一起退：它关着的话会在 500 ms 后重连并把守护进程重新拉起，
    // 用户看到的就是「点了退出，托盘又回来了」。
    daemon.announce_quit();
    // 律动在跑时必须先 join 采集线程并补发 `0x26` 交还灯效，否则键盘会停在
    // 最后一帧上亮着——用户点了「退出」，键盘却还在闪，是最难解释的那种 bug。
    crate::service::rhythm::stop(daemon);
    crate::service::rhythm::stop_led_preview(daemon);
    diag::info(format!("退出，code={code}"));
    std::process::exit(code);
}

/// 生成 32×32 托盘图标：圆角方块 + 三根键位横条。
///
/// 不引 `image` crate 解 PNG——图标是纯几何图形，代码画出来比带一个解码器便宜。
fn icon_rgba(size: u32) -> Vec<u8> {
    let side = i32::try_from(size).unwrap_or(32);
    let mut buffer = vec![0u8; (size * size * 4) as usize];
    let accent = [58u8, 217, 239, 255];
    let ink = [255u8, 255, 255, 235];

    for y in 0..side {
        for x in 0..side {
            // 圆角：四角按到圆心的距离裁掉，其余铺满。
            let dx = if x < 6 {
                6 - x
            } else if x > side - 7 {
                x - (side - 7)
            } else {
                0
            };
            let dy = if y < 6 {
                6 - y
            } else if y > side - 7 {
                y - (side - 7)
            } else {
                0
            };
            if dx * dx + dy * dy > 36 {
                continue;
            }

            let bar = (9..=12).contains(&y) || (15..=18).contains(&y) || (21..=24).contains(&y);
            let color = if bar && (8..=23).contains(&x) {
                ink
            } else {
                accent
            };
            let index = ((y * side + x) * 4) as usize;
            buffer[index..index + 4].copy_from_slice(&color);
        }
    }
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_rgba_sized() {
        let rgba = icon_rgba(32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }

    #[test]
    fn icon_corners_are_transparent() {
        let rgba = icon_rgba(32);
        assert_eq!(rgba[3], 0, "左上角应透明");
        let center = ((16 * 32 + 4) * 4) as usize;
        assert_eq!(rgba[center + 3], 255, "左侧中部应不透明");
    }
}
