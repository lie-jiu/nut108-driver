//! 构建脚本：摆放 sidecar，再交给 `tauri-build`。
//!
//! Tauri 的 `externalBin` 是在 **build script 阶段**把文件复制进 `target/` 的
//! （`tauri_build::build()` → `copy_binaries`），所以它必须在 `cargo build` 开始
//! 之前就存在。而 `nut108d` 是另一个 crate，cargo 不保证它先被构建——这个先有鸡
//! 还是先有蛋的问题只能由构建脚本自己解决：
//!
//! ```text
//! cargo build -p nut108-daemon          → target/<profile>/nut108d[.exe]
//!         ↓ 本脚本复制
//! crates/nut108-app/binaries/nut108d-<triple>[.exe]
//!         ↓ tauri-build 复制（并去掉 triple 后缀）
//! target/<profile>/nut108d[.exe]        → 与界面同目录，打包时一起进安装包
//! ```
//!
//! 后缀按 **TARGET 三元组**判断，不用 `std::env::consts::EXE_SUFFIX`：build script
//! 是给 **host** 编译的，交叉编译（Linux 上编 Windows 包）时 `EXE_SUFFIX` 会是空串，
//! 复制出来的 sidecar 名字就和 tauri 期待的对不上。
//!
//! `binaries/` 是生成物，已 gitignore。**不要**把它提交进仓库：一份陈旧的
//! 守护进程比没有更危险，打包时会静默带上旧版本。

fn main() {
    #[cfg(feature = "tauri")]
    {
        stage_sidecar();
        tauri_build::build();
    }
}

/// 把刚构建出来的 `nut108d[.exe]` 摆成 `externalBin` 期待的名字。
#[cfg(feature = "tauri")]
fn stage_sidecar() {
    use std::path::{Path, PathBuf};

    let target = std::env::var("TARGET").expect("TARGET 由 cargo 注入");
    let suffix = exe_suffix(&target);
    let manifest = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR 由 cargo 注入"),
    );
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR 由 cargo 注入"));

    // OUT_DIR 形如 `<profile>/build/<pkg>-<hash>/out`。层级在不同 cargo 版本/配置下
    // 可能变，所以不数层数，而是找名为 `build` 的祖先，它的父级就是 `<profile>` 目录
    // ——与 `tauri-build` 自己的 `target_dir_from_out_dir` 同一套规则。
    let profile_dir = out_dir
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "build"))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| panic!("无法从 OUT_DIR {} 推断 target 目录", out_dir.display()));

    let src = profile_dir.join(format!("nut108d{suffix}"));
    let dest_dir = manifest.join("binaries");
    let dest = dest_dir.join(format!("nut108d-{target}{suffix}"));

    if src.exists() {
        // 守护进程重建后必须重新复制，否则打出来的包带的是旧版本。
        println!("cargo:rerun-if-changed={}", src.display());
        if let Err(error) = std::fs::create_dir_all(&dest_dir) {
            panic!("创建 {} 失败：{error}", dest_dir.display());
        }
        if let Err(error) = std::fs::copy(&src, &dest) {
            panic!("复制 {} → {} 失败：{error}", src.display(), dest.display());
        }
        return;
    }

    if dest.exists() {
        // 已经有摆放好的副本：可能是别人先构建过。能用，但可能是旧的。
        println!(
            "cargo:warning=没找到 {}，沿用已有的 {}（可能是旧版本）",
            src.display(),
            dest.display()
        );
        println!("cargo:rerun-if-changed={}", dest.display());
        return;
    }

    panic!(
        "缺少后台服务二进制 {src}\n\
         先构建守护进程再构建界面：\n  \
         cargo build -p nut108-daemon\n\
         （release 打包用 cargo build --release -p nut108-daemon）",
        src = src.display()
    );
}

/// Windows 目标带 `.exe`，其余平台（Linux/macOS）不带。
///
/// 判断依据是 **TARGET 三元组**而不是 host 的 `EXE_SUFFIX`，见文件头。
#[cfg(feature = "tauri")]
fn exe_suffix(target: &str) -> &'static str {
    if target.contains("windows") {
        ".exe"
    } else {
        ""
    }
}
