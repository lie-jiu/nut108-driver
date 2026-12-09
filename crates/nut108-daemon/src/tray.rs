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
                    Action::ShowUi => crate::tray_common::spawn_ui(portable),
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

    let icon =
        Icon::from_rgba(crate::tray_icon::rgba(32), 32, 32).map_err(|error| error.to_string())?;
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
    crate::tray_common::status_line(snapshot.device.is_some(), daemon.client_count())
}

/// 退出。P3 起在这之前插入：停律动 → 发 `0x26` → 关监听 → 放租约，
/// 并挂 3 s 看门狗兜底（actor 卡在阻塞式 HID 读时主线程的清理可能走不完）。
fn shutdown_and_exit(daemon: &Arc<Daemon>, code: i32) -> ! {
    // 清理序列只有一份，见 `service::lifecycle`：announce_quit → rhythm::stop
    // → stop_led_preview → request_shutdown → exit。托盘以前自己抄了一遍，
    // 两份迟早会走偏（漏一次 `0x26` 就是「退出后键盘还亮着」）。
    //
    // `code` 保留在签名里是因为调用点按事件来源传了不同值；现在统一由
    // lifecycle 决定退出码（0），异常退出走 `process::exit(1)` 的初始化失败路径。
    let _ = code;
    crate::service::lifecycle::shutdown(daemon, "tray");
}
