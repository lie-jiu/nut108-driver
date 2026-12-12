//! 界面进程：一个窗口 + 一座桥。
//!
//! 双进程拆分后这里只剩三件事：
//!
//! 1. 开窗口（WebView2 + React + Three.js）；
//! 2. 把命令转发给守护进程（[`bridge`]）；
//! 3. 把守护进程的事件转发给前端（[`forward`]）。
//!
//! **不再持有**设备会话、律动线程、托盘与单实例锁：
//!
//! - 托盘归守护进程——关窗后仍要能「显示窗口 / 退出」，只有常驻进程才做得到；
//! - 单实例由守护进程仲裁（`ui.focus` 让已有窗口浮起来）；
//! - 关窗就是退出进程，WebView2 与 Three.js 的内存全部还给系统。
//!
//! 依赖图上也没有设备栈了：`nut108-runtime`（hidapi / actor / 文件租约）、
//! `nut108-audio`（WASAPI）、`nut108-dfu`（nusb）都已从本 crate 移除，
//! 连 `nut108-core`（类型与错误）都不再需要——界面只认识 `serde_json::Value`。
//! 「界面进程不含设备逻辑」因此是**编译期**保证，不是纪律要求。
//!
//! Tauri 依赖仍以可选 feature 引入：不启用时 workspace 只需 Rust 工具链即可
//! `fmt / clippy / test`。

#[cfg(feature = "tauri")]
pub mod bridge;
#[cfg(feature = "tauri")]
pub mod daemon;
#[cfg(feature = "tauri")]
pub mod forward;

/// 桌面应用入口：建桥 → 开窗 → 转发事件。
///
/// 关闭主窗口即退出本进程；设备连接、律动与配置留在 `nut108d.exe` 里继续跑。
#[cfg(feature = "tauri")]
pub fn run() {
    use bridge::Bridge;

    let bridge = Bridge::new(daemon::portable());

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(bridge.clone())
        .invoke_handler(tauri::generate_handler![
            bridge::get_bootstrap,
            bridge::get_snapshot,
            bridge::get_layout,
            bridge::keycode_catalog,
            bridge::app_data_dir,
            bridge::device_state,
            bridge::device_capabilities,
            bridge::device_status,
            bridge::connect_device,
            bridge::disconnect_device,
            bridge::read_keymap,
            bridge::read_lighting,
            bridge::read_sleep,
            bridge::read_led_colors,
            bridge::read_macros,
            bridge::read_rgb,
            bridge::profile_list,
            bridge::profile_show,
            bridge::get_app_settings,
            bridge::pulse_arrow_light,
            // P2 起换成真正的写命令；现在一律报 not-implemented，不假装成功。
            bridge::apply_layer,
            bridge::apply_lighting,
            bridge::apply_rgb,
            bridge::apply_paint_layer,
            bridge::clear_paint_layer,
            bridge::write_macros,
            bridge::write_sleep,
            bridge::start_rhythm,
            bridge::pause_rhythm,
            bridge::resume_rhythm,
            bridge::stop_rhythm,
            bridge::rhythm_status,
            bridge::start_led_preview,
            bridge::stop_led_preview,
            bridge::led_preview_status,
            bridge::rhythm_devices,
            bridge::start_snake,
            bridge::stop_snake,
            bridge::set_snake_food,
            bridge::snake_status,
            bridge::update_app_settings,
            bridge::reset_app_settings,
            bridge::profile_save,
            bridge::profile_rename,
            bridge::profile_duplicate,
            bridge::profile_delete,
            bridge::profile_export,
            bridge::profile_import,
            bridge::profile_apply,
            bridge::profile_restore,
            bridge::dfu_status,
            bridge::dfu_info,
            bridge::firmware_catalog,
            bridge::dfu_backup,
            bridge::dfu_flash,
            bridge::dfu_restore,
            bridge::dfu_install,
            bridge::dfu_reset,
        ])
        .setup(move |app| {
            // 后台先把连接建起来：守护进程没在跑的话，窗口一出现就开始拉，
            // 而不是等用户点第一个按钮。
            forward::spawn(app.handle().clone(), bridge.clone());
            // 窗口已经在了，告诉后台「可见」——不可见时后台根本不组灯色帧。
            bridge.set_visible(true);
            Ok(())
        })
        .on_window_event(|window, event| {
            use tauri::Manager;
            match event {
                tauri::WindowEvent::CloseRequested { .. } => {
                    // 关窗即退出：这是双进程改造的**全部目的**。设备、律动、托盘
                    // 都在 nut108d 里，界面进程没有任何需要留存的东西。
                    window.app_handle().exit(0);
                }
                // 最小化时不再要帧：前端看不见，30 fps 的 IPC 与 GPU 全是白烧的。
                // 还原时同一条路径把可见性打开，预览立刻恢复。
                tauri::WindowEvent::Resized(_) => {
                    if let Some(bridge) = window.app_handle().try_state::<bridge::Bridge>() {
                        bridge.set_visible(!window.is_minimized().unwrap_or(false));
                    }
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("Tauri 启动失败");
}

#[cfg(test)]
mod tests {
    /// 界面进程只允许依赖 IPC 与 Tauri。这条断言放在这里，是因为
    /// 「不再链接 hidapi / WASAPI / nusb」是这个 crate 存在的理由，
    /// 一旦有人把 `nut108-runtime` 加回依赖，它就该红。
    #[test]
    fn ui_crate_has_no_device_dependencies() {
        let manifest = include_str!("../Cargo.toml");
        // 只看真正的依赖行（`name = ...`），注释里提到这些名字是允许的。
        let declared = |name: &str| {
            manifest.lines().any(|line| {
                let line = line.trim_start();
                line.strip_prefix(name)
                    .is_some_and(|rest| rest.trim_start().starts_with('='))
            })
        };
        // 连 `nut108-core` 都不该出现：界面只认识 JSON，业务类型全在守护进程那边。
        for banned in [
            "nut108-core",
            "nut108-runtime",
            "nut108-audio",
            "nut108-dfu",
        ] {
            assert!(
                !declared(banned),
                "界面进程不得依赖 {banned}：设备逻辑归 nut108d"
            );
        }
        assert!(declared("nut108-ipc"), "桥必须依赖 IPC");
    }
}
