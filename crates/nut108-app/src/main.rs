//! 桌面入口。只有开启 `tauri` feature 才会真正启动窗口。

fn main() {
    #[cfg(feature = "tauri")]
    nut108_app::run();

    #[cfg(not(feature = "tauri"))]
    {
        eprintln!("nut108-app 需要开启 `--features tauri` 才能启动 GUI");
        std::process::exit(2);
    }
}
