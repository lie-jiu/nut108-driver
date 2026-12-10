//! 统一的退出序列。
//!
//! 在此之前，退出逻辑散在四处（托盘「退出」、界面 `SHUTDOWN` RPC、
//! `nut108d --stop`、以及 Linux 上根本没有的信号入口），每处都各写一遍清理。
//! 后果最明显的一条：**律动线程没被 join，`0x26` 没发出去**——用户点了退出，
//! 键盘还亮在最后一帧上。
//!
//! 现在只有这一条路，顺序是固定的：
//!
//! ```text
//! announce_quit()      界面一起退（否则它 500 ms 后重连，把守护进程拉回来）
//!   ↓
//! rhythm::stop()       join 采集线程 + 补发 0x26 交还灯效
//!   ↓
//! stop_led_preview()   灯效预览线程同样要收
//!   ↓
//! request_shutdown()   平台层收尾（Windows 投托盘事件，其余空实现）
//!   ↓
//! exit(0)
//! ```
//!
//! 两条保险：
//!
//! - **幂等**：关窗口、`--stop`、SIGTERM 同时到达时只有第一条真正跑清理，
//!   其余在这里挂住等进程消失，不会双写 `0x26`；
//! - **看门狗**：清理要等 actor 放开设备，而 actor 可能正卡在阻塞的 HID 读上。
//!   3 s 到点直接 `exit`，宁可少发一帧也不让 `systemctl stop` 卡到超时。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::app::Daemon;
use crate::diag;

/// 清理最多给它 3 s。systemd unit 的 `TimeoutStopSec=5` 比它宽，留了 2 s 余量。
const WATCHDOG: Duration = Duration::from_secs(3);

/// 是否已经有线程在跑清理序列。
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// 抢占退出权。
///
/// 返回 `true` 表示本次调用负责跑完清理并结束进程；`false` 表示别人已经在做，
/// 调用方必须挂住（不能返回，否则调用点会继续跑后面的逻辑）。
fn claim() -> bool {
    !SHUTTING_DOWN.swap(true, Ordering::AcqRel)
}

/// 唯一的退出入口。**永不返回**。
///
/// `reason` 只用于日志（`SIGTERM` / `tray` / `rpc` …），排障时能一眼看出
/// 是哪条路把进程带走的。
pub fn shutdown(daemon: &Arc<Daemon>, reason: &str) -> ! {
    if !claim() {
        diag::info(format!("已在退出中，忽略重复请求（{reason}）"));
        // 头一个调用正在清理，进程马上就会消失；这里挂住而不是返回，
        // 因为调用点的返回类型是 `!`，返回会执行到不该执行的后续逻辑。
        loop {
            std::thread::park();
        }
    }

    diag::info(format!("开始退出：{reason}"));
    start_watchdog();

    // 界面必须一起退：它是重连的主力，留着就会在 500 ms 后把守护进程拉回来，
    // 用户看到的是「点了退出，托盘又回来了」。
    daemon.announce_quit();

    // 律动在跑时直接退，键盘会停在最后一帧上亮着。先 join 采集线程，
    // 再补发 `0x26` 把灯效交还固件——这是本函数存在的主要理由。
    crate::service::rhythm::stop(daemon);
    crate::service::snake::stop(daemon);
    crate::service::rhythm::stop_led_preview(daemon);

    // socket 文件要显式删：`std::process::exit` 不跑析构，`UnixListener` 的 Drop
    // 到不了。留着它会让下一次启动看到"端点被占用"的假象（虽然 bind 前会探活清理，
    // 但 `ls $XDG_RUNTIME_DIR/nut108/` 干净一条是验收判据）。
    remove_endpoint(daemon);

    // 平台层收尾。Linux/无托盘是空实现（见 main.rs），Windows 托盘投一个退出事件；
    // 两种都不影响下面的 exit——清理已经做完了。
    daemon.request_shutdown();

    diag::info("清理完成，退出");
    std::process::exit(0);
}

/// 删掉 IPC 端点文件（仅 Unix）。失败不报错：这是清理，不是业务流程。
#[cfg(unix)]
fn remove_endpoint(daemon: &Arc<Daemon>) {
    let endpoint = nut108_ipc::transport::endpoint(daemon.portable());
    let _ = std::fs::remove_file(endpoint);
}

/// 3 s 后无条件结束进程。
///
/// 单独一个线程而不是 `tokio::time::timeout`：清理里调的是阻塞的
/// `rhythm::stop`（要 join OS 线程），异步超时管不到它。
fn start_watchdog() {
    let spawned = std::thread::Builder::new()
        .name("nut108d-exit-watchdog".into())
        .spawn(|| {
            std::thread::sleep(WATCHDOG);
            // 走到这里说明清理卡住了（多半是 actor 阻塞在 HID 读上）。
            // 用 eprintln 而不是 diag：日志锁可能也被卡住的线程持有。
            eprintln!("nut108d: 清理超过 {WATCHDOG:?}，强制退出");
            std::process::exit(0);
        });
    if let Err(error) = spawned {
        // 看门狗起不来不算致命：清理照跑，只是少了兜底
        diag::warn(format!("退出看门狗启动失败：{error}"));
    }
}

#[cfg(not(unix))]
fn remove_endpoint(_daemon: &Arc<Daemon>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_caller_wins() {
        // 这条测试会把全局标志翻成 true；放在这里是因为它没有副作用
        // （`claim` 只看原子变量，不碰设备与文件）。
        assert!(claim(), "第一次调用应当拿到退出权");
        assert!(!claim(), "第二次调用必须被挡下");
        assert!(!claim(), "标志一旦立起来就不会自己回落");
    }
}
