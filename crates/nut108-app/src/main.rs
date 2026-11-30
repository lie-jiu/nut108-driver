//! 桌面入口。只有开启 `tauri` feature 才会真正启动窗口。
//!
//! release 构建必须是 Windows 子系统程序，否则双击会先弹一个 cmd 控制台窗口
//! （Windows 默认按 console 子系统链接 bin）。debug 保留控制台，方便看日志。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(feature = "tauri")]
    nut108_app::run();

    #[cfg(not(feature = "tauri"))]
    {
        eprintln!("nut108-app 需要开启 `--features tauri` 才能启动 GUI");
        std::process::exit(2);
    }
}
