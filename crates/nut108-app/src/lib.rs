//! Tauri 适配层（M4）。
//!
//! 这里只放「命令 → runtime 请求」的映射与事件转发，不放设备逻辑。
//! Tauri 依赖以可选 feature 引入：不启用时 workspace 只需 Rust 工具链即可
//! `fmt / clippy / test`；启用 `--features tauri` 时才有窗口、托盘与单实例。

pub mod autostart;
pub mod settings;
pub mod state;

#[cfg(feature = "tauri")]
pub mod commands;
#[cfg(feature = "tauri")]
pub mod dfu;

pub use state::AppState;

/// 桌面应用入口：单实例 → 托盘 → 命令注册 → 事件循环。
///
/// 关闭主窗口默认隐藏到托盘并保持设备/律动；托盘提供「显示 / 退出」。
/// 只有托盘「退出」才结束进程，并先停律动、发 `0x26` 交还灯效。
#[cfg(feature = "tauri")]
pub fn run() {
    use tauri::Manager;

    let state = AppState::new().expect("加载布局 fixture 失败");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::get_snapshot,
            commands::get_layout,
            commands::keycode_catalog,
            commands::connect_device,
            commands::disconnect_device,
            commands::read_keymap,
            commands::apply_layer,
            commands::read_lighting,
            commands::apply_lighting,
            commands::pulse_arrow_light,
            commands::device_capabilities,
            commands::device_status,
            commands::read_led_colors,
            commands::read_rgb,
            commands::apply_rgb,
            commands::apply_paint_layer,
            commands::clear_paint_layer,
            commands::read_macros,
            commands::write_macros,
            commands::read_sleep,
            commands::write_sleep,
            commands::start_rhythm,
            commands::pause_rhythm,
            commands::resume_rhythm,
            commands::stop_rhythm,
            commands::rhythm_status,
            commands::start_led_preview,
            commands::stop_led_preview,
            commands::led_preview_status,
            commands::rhythm_devices,
            commands::get_app_settings,
            commands::update_app_settings,
            commands::reset_app_settings,
            commands::profile_list,
            commands::profile_show,
            commands::profile_save,
            commands::profile_rename,
            commands::profile_duplicate,
            commands::profile_delete,
            commands::profile_export,
            commands::profile_import,
            commands::profile_apply,
            commands::profile_restore,
            commands::app_data_dir,
            commands::device_state,
            dfu::dfu_status,
            dfu::dfu_info,
            dfu::dfu_backup,
            dfu::dfu_flash,
            dfu::dfu_restore,
            dfu::dfu_reset,
        ])
        .setup(|app| {
            build_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // 关闭窗口默认留存到托盘：律动与设备会话继续跑，不在后台偷偷退出。
                // 真正结束进程只走托盘「退出」（会先停律动、发 0x26）。
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("Tauri 启动失败");
}

/// 托盘退出时的兜底看门狗。
///
/// `app.exit(0)` 只是给事件循环投一条退出请求：一旦主线程或 actor 线程卡在
/// 阻塞式 HID 调用上（写入中拔线实测会出现），请求可能永远处理不到，
/// 进程继续占着设备租约，CLI 再连就是 `os error 5`。这里在独立线程里等一段
/// 时间，还没退出就强制结束——进程退出时系统会释放文件锁与 HID 句柄。
#[cfg(feature = "tauri")]
fn spawn_exit_watchdog() {
    use std::time::Duration;

    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    });
}

#[cfg(feature = "tauri")]
fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::Manager;
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};

    let show = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.stop_rhythm();
                }
                spawn_exit_watchdog();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_state_loads_the_real_layout() {
        let state = AppState::new().expect("状态可构造");
        assert_eq!(state.layout.keys.len(), 109);
        assert!(state.layout.width > 20.0);
    }

    #[test]
    fn stopping_led_preview_is_idempotent() {
        let state = AppState::new().expect("状态可构造");
        state.stop_led_preview();
        state.stop_led_preview();
        assert!(state.led_preview.lock().expect("锁可用").is_none());
    }
}
