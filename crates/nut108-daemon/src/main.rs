//! `nut108d`：NUT108 守护进程。
//!
//! 不链接 Tauri / WebView2 / React / Three.js。持有设备会话、音乐律动、逐键上色、
//! 配置持久化与系统托盘；界面进程只通过命名管道调它。
//!
//! 线程模型（IPC 契约见 `nut108-ipc`；原双进程计划已清理，结论索引见 `docs/plans/README.md`）：
//!
//! ```text
//! 主线程        tao 消息循环 + 托盘（不建窗口）
//! nut108d-ipc   tokio 运行时：管道 accept、每连接读循环、写泵、心跳
//! nut108d-events actor 状态事件 → IPC 事件
//! actor         随设备会话起（P1）
//! ```

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod diag;
mod rpc;
mod service;
#[cfg(windows)]
mod tray;
/// 两套托盘共用的图标 / 状态行 / 拉起界面。
#[cfg(any(windows, target_os = "linux"))]
mod tray_common;
#[cfg(any(windows, target_os = "linux"))]
mod tray_icon;
#[cfg(target_os = "linux")]
mod tray_linux;

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use nut108_ipc::api::{DaemonInfo, event, method};
use nut108_ipc::server::ServerStream;
use nut108_ipc::transport::{self, Endpoint};
use nut108_ipc::{Client, IpcError, Outbox, Role, Server, conn};
use nut108_runtime::connect::data_dir;
use nut108_runtime::settings::StartupMode;

use crate::app::Daemon;

/// 版本号。
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 命令行参数。只认几个开关，不引 clap——守护进程的启动路径越短越好。
struct Args {
    /// 便携模式：数据写程序目录，管道名带 `-p` 后缀。
    portable: bool,
    /// 由登录项拉起（仅用于日志与后续「启动即律动」）。
    autostart: bool,
    /// 当客户端用：打印诊断信息后退出。
    ping: bool,
    /// 当客户端用：让守护进程退出（安装/卸载与开发用）。
    stop: bool,
    /// 不建托盘（调试用）。
    no_tray: bool,
    /// 当客户端用：调用一个方法并打印 JSON 结果（A/B 对比门禁用）。
    rpc: Option<String>,
    /// `--rpc` 的参数（JSON）。
    params: Option<String>,
}

impl Args {
    fn parse() -> Self {
        let mut args = Self {
            portable: false,
            autostart: false,
            ping: false,
            stop: false,
            no_tray: false,
            rpc: None,
            params: None,
        };

        let mut iter = std::env::args().skip(1);
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--portable" => args.portable = true,
                "--autostart" => args.autostart = true,
                "--ping" => args.ping = true,
                "--stop" => args.stop = true,
                "--no-tray" => args.no_tray = true,
                "--rpc" => args.rpc = iter.next(),
                "--params" => args.params = iter.next(),
                "--help" | "-h" => {
                    print_help();
                    std::process::exit(0);
                }
                other => {
                    eprintln!("未知参数：{other}（用 --help 看用法）");
                    std::process::exit(2);
                }
            }
        }
        args
    }
}

fn print_help() {
    println!(
        "nut108d {VERSION} — NUT108 守护进程\n\
         \n\
         用法：nut108d [--portable] [--autostart] [--no-tray]\n\
               nut108d --ping [--portable]\n\
               nut108d --stop [--portable]\n\
               nut108d --rpc <方法> [--params <JSON>] [--portable]\n\
         \n\
         --portable   便携模式（数据写程序目录，可与安装版同时运行）\n\
         --autostart  由登录项拉起（只影响日志与启动模式）\n\
         --no-tray    不创建托盘图标（调试用）\n\
         --ping       连接已有守护进程并打印诊断信息\n\
         --stop       让已有守护进程退出\n\
         --rpc        调用一个方法并打印 JSON 结果（例：--rpc read_keymap）"
    );
}

fn main() -> ExitCode {
    let args = Args::parse();
    diag::init(&data_dir());
    if args.ping {
        return ping(&args);
    }
    if args.stop {
        return stop(&args);
    }
    if args.rpc.is_some() {
        return rpc(&args);
    }
    run(args)
}

/// 常驻路径。永不返回。
fn run(args: Args) -> ! {
    // Windows 与 Linux 都有真实的托盘图标（实现不同：tao / StatusNotifierItem）。
    #[cfg(any(windows, target_os = "linux"))]
    diag::info(format!(
        "nut108d {VERSION} 启动（portable={}，autostart={}，tray={}）",
        args.portable, args.autostart, !args.no_tray
    ));
    #[cfg(not(any(windows, target_os = "linux")))]
    diag::info(format!(
        "nut108d {VERSION} 启动（portable={}，autostart={}，platform={}，tray=none）",
        args.portable,
        args.autostart,
        std::env::consts::OS
    ));

    let endpoint = transport::endpoint(args.portable);
    let endpoint_text = endpoint_text(&endpoint);
    migrate_autostart(args.portable);

    #[cfg(windows)]
    {
        if args.no_tray {
            let daemon = build_daemon(
                args.portable,
                endpoint_text,
                Box::new(|| std::process::exit(0)),
            );
            spawn_runtime(daemon, endpoint, args.autostart);
            park_forever()
        } else {
            let (event_loop, proxy) = tray::build_loop();
            let daemon = build_daemon(
                args.portable,
                endpoint_text,
                Box::new(move || {
                    let _ = proxy.send_event(tray::UserEvent::Shutdown);
                }),
            );
            spawn_runtime(daemon.clone(), endpoint, args.autostart);
            tray::run(event_loop, daemon, args.portable)
        }
    }

    // Linux 的托盘不占主线程：图标是 tokio 侧注册的一组 D-Bus 对象。主线程照旧
    // park 等信号，托盘创建失败也只降级成「没有图标」，不影响设备服务。
    #[cfg(target_os = "linux")]
    {
        // 回调留空：没有跨线程的事件循环要唤醒，退出由托盘线程直接调
        // `service::lifecycle`，清理后 `exit(0)`。
        let daemon = build_daemon(args.portable, endpoint_text, Box::new(|| {}));
        spawn_runtime_tray(daemon.clone(), endpoint, args.autostart, !args.no_tray);
        park_until_shutdown(&daemon)
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = args.no_tray;
        // 回调留空：没有托盘循环要唤醒，退出由 `service::lifecycle` 自己
        // 跑完清理后 `exit(0)`。给 `process::exit` 会绕过清理，正是这次要修的 bug。
        let daemon = build_daemon(args.portable, endpoint_text, Box::new(|| {}));
        spawn_runtime(daemon.clone(), endpoint, args.autostart);
        park_until_shutdown(&daemon)
    }
}

/// 把 0.3.x 的 `nut108-app.exe` 启动项改写成 `nut108d.exe`。
///
/// 只在发布构建里做：debug 版守护进程带控制台，写进 Run 项登录时会闪黑框。
fn migrate_autostart(portable: bool) {
    if cfg!(debug_assertions) {
        return;
    }
    let Ok(dir) = app::program_dir() else {
        return;
    };
    if autostart::migrate(&dir.join(autostart::DAEMON_EXE), portable) {
        diag::info("启动项已迁移到 nut108d.exe");
    }
}

fn build_daemon(
    portable: bool,
    endpoint_text: String,
    shutdown: Box<dyn Fn() + Send + Sync>,
) -> Arc<Daemon> {
    match Daemon::new(VERSION, portable, endpoint_text, shutdown) {
        Ok(daemon) => Arc::new(daemon),
        Err(error) => {
            diag::error(format!("初始化失败：{error}"));
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn park_forever() -> ! {
    loop {
        std::thread::park();
    }
}

/// Linux 的主线程：等信号，等不到就一直睡。
///
/// 实际收信号的是 tokio 侧（`serve()` 里注册了 SIGTERM/SIGINT），这里只需要
/// 别让主线程返回——`run()` 是 `-> !`，主线程一退出进程就没了，而清理可能还在跑。
/// **不要**把 `park_forever` 直接改成这个：Windows 的 `--no-tray` 路径依赖
/// `park_forever` 的语义（它只等待，不参与退出决策）。
#[cfg(not(windows))]
fn park_until_shutdown(daemon: &Arc<Daemon>) -> ! {
    let _ = daemon;
    loop {
        std::thread::park();
    }
}

/// 起 tokio 运行时线程并开始监听。主线程留给 tao 的消息循环。
#[cfg(not(target_os = "linux"))]
fn spawn_runtime(daemon: Arc<Daemon>, endpoint: Endpoint, autostart: bool) {
    spawn_runtime_with(daemon, endpoint, autostart, false);
}

/// Linux：托盘由 tokio 侧注册（StatusNotifierItem），主线程仍旧 park。
#[cfg(target_os = "linux")]
fn spawn_runtime_tray(daemon: Arc<Daemon>, endpoint: Endpoint, autostart: bool, tray: bool) {
    spawn_runtime_with(daemon, endpoint, autostart, tray);
}

fn spawn_runtime_with(daemon: Arc<Daemon>, endpoint: Endpoint, autostart: bool, tray: bool) {
    let spawned = std::thread::Builder::new()
        .name("nut108d-ipc".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    diag::error(format!("创建异步运行时失败：{error}"));
                    std::process::exit(1);
                }
            };
            runtime.block_on(async move {
                if let Err(error) = serve(daemon, endpoint, autostart, tray).await {
                    // 监听失败最常见的原因是「已有守护进程占着端点」。
                    // 那不是错误，第二实例直接安静退出即可。
                    diag::warn(format!("IPC 监听失败，按已有实例处理：{error}"));
                    std::process::exit(0);
                }
            });
        });

    if let Err(error) = spawned {
        diag::error(format!("启动 IPC 线程失败：{error}"));
        std::process::exit(1);
    }
}

async fn serve(
    daemon: Arc<Daemon>,
    endpoint: Endpoint,
    autostart: bool,
    tray: bool,
) -> Result<(), IpcError> {
    let mut server = Server::bind_endpoint(endpoint).await?;
    diag::info(format!("IPC 就绪：{}", server.endpoint()));

    // 托盘放在 bind 之后：已有实例占着端点时上面已经退出了，不会留下两个图标。
    // 建图标可能要等 D-Bus（宿主没起来时最长到调用超时），所以丢进任务里，
    // 不让它拖慢 accept 循环；句柄活在任务里、任务永远 pending——
    // `ksni::Handle` 一 drop 图标就消失，进程退出时随运行时一起回收。
    // 创建失败只降级成「没有托盘」，日志里给 `--stop` 的退出方式，不 `exit`。
    #[cfg(target_os = "linux")]
    if tray {
        let daemon = daemon.clone();
        tokio::spawn(async move {
            let _tray = crate::tray_linux::start(daemon.clone(), daemon.portable()).await;
            std::future::pending::<()>().await;
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = tray;

    spawn_heartbeat(daemon.clone());
    // 信号入口必须在这里注册：`tokio::signal` 要运行在运行时上下文里，
    // 而主线程已经留给 park 了。
    #[cfg(unix)]
    spawn_signal_watch(daemon.clone());
    // 常驻进程自己把设备连上：登录后不需要开窗口就该是「设备就绪」。
    // 失败只试一次——界面/CLI 占着设备时反复重试只会刷日志，用户点连接会再触发。
    let connect_target = daemon.clone();
    tokio::spawn(async move {
        if let Err(error) = service::device::connect(&connect_target).await {
            diag::warn(format!("启动时连接设备失败：{error}"));
        }
    });
    // 登录拉起时按 `startup_mode` 自动开始律动。登录场景没有界面，
    // 这件事只能由守护进程自己判断（界面的 `tryAutostart()` 只是补一次）。
    if autostart && daemon.settings().startup_mode == StartupMode::Rhythm {
        spawn_autostart_rhythm(daemon.clone());
    }

    loop {
        match server.accept().await {
            Ok(stream) => {
                let daemon = daemon.clone();
                tokio::spawn(async move { handle_conn(daemon, stream).await });
            }
            Err(error) => {
                // 单个连接建立失败不该拖垮监听；退一步继续 accept。
                diag::warn(format!("接受连接失败：{error}"));
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

async fn handle_conn(daemon: Arc<Daemon>, stream: ServerStream) {
    let (outbox, reader) = Outbox::pair();
    // 角色要等 hello 才知道，先按 CLI 登记；hello 里会改成实际角色。
    let id = daemon.register(Role::Cli, outbox.clone());
    diag::info(format!("连接 #{id} 已建立"));

    let handler = daemon.clone();
    conn::serve(stream, outbox, reader, move |request| {
        let daemon = handler.clone();
        async move { rpc::dispatch(&daemon, id, request).await }
    })
    .await;

    daemon.unregister(id);
    diag::info(format!("连接 #{id} 已关闭"));
}

/// 登录拉起时自动开始律动：等设备就绪，再起推流。
///
/// 设备连接是并发的，这里最多等 30 s。等不到就只记一条日志——用户插上键盘后
/// 仍可从界面手动开始，没必要把守护进程卡在这件事上。
fn spawn_autostart_rhythm(daemon: Arc<Daemon>) {
    tokio::spawn(async move {
        for _ in 0..60 {
            if daemon.has_session() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        if !daemon.has_session() {
            diag::warn("启动即律动：设备未就绪，跳过");
            return;
        }
        let target = daemon.clone();
        match tokio::task::spawn_blocking(move || service::rhythm::start(&target)).await {
            Ok(Ok(status)) => diag::info(format!("启动即律动：已开始推流（{}）", status.mode)),
            Ok(Err(error)) => diag::warn(format!("启动即律动失败：{error}")),
            Err(error) => diag::warn(format!("启动即律动任务失败：{error}")),
        }
    });
}

/// 心跳：每 5 s 广播一次，界面用它判断后台服务是否还活着。
fn spawn_heartbeat(daemon: Arc<Daemon>) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            daemon.publish(event::HEARTBEAT, &daemon.info());
        }
    });
}

/// 接住 `SIGTERM` / `SIGINT`，走统一退出序列。
///
/// 不接的话 `systemctl stop` 的默认动作是直接杀进程：律动采集线程不会被 join，
/// `0x26` 也发不出去，键盘就停在最后一帧上亮着——这是 Linux 上**必现**的问题，
/// 也是 `TimeoutStopSec=5` 存在的理由。
///
/// `SIGHUP` 不接：终端断开不代表用户要停键盘，交给默认行为（进程退出）反而更省心。
#[cfg(unix)]
fn spawn_signal_watch(daemon: Arc<Daemon>) {
    use tokio::signal::unix::{SignalKind, signal};

    tokio::spawn(async move {
        let mut terminate = match signal(SignalKind::terminate()) {
            Ok(stream) => stream,
            Err(error) => {
                diag::warn(format!(
                    "注册 SIGTERM 失败，systemctl stop 可能卡帧：{error}"
                ));
                return;
            }
        };
        let mut interrupt = match signal(SignalKind::interrupt()) {
            Ok(stream) => stream,
            Err(error) => {
                diag::warn(format!("注册 SIGINT 失败：{error}"));
                return;
            }
        };

        let reason = tokio::select! {
            _ = terminate.recv() => "SIGTERM",
            _ = interrupt.recv() => "SIGINT",
        };
        diag::info(format!("收到 {reason}"));

        // 清理会 join 采集线程（阻塞），不能占死 tokio worker。
        let target = daemon.clone();
        let _ = tokio::task::spawn_blocking(move || {
            crate::service::lifecycle::shutdown(&target, reason);
        })
        .await;
    });
}

/// 建一个当前线程运行时跑一段客户端逻辑。
fn client_runtime() -> Option<tokio::runtime::Runtime> {
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => Some(runtime),
        Err(error) => {
            eprintln!("创建运行时失败：{error}");
            None
        }
    }
}

/// 当客户端用：连已有守护进程，打印诊断信息。
fn ping(args: &Args) -> ExitCode {
    let Some(runtime) = client_runtime() else {
        return ExitCode::FAILURE;
    };

    let result = runtime.block_on(async {
        let client = Client::connect(args.portable, Role::Diag, VERSION).await?;
        let info: DaemonInfo = client.call(method::INFO, ()).await?;
        client.close();
        Ok::<DaemonInfo, IpcError>(info)
    });

    match result {
        Ok(info) => {
            let text = serde_json::to_string_pretty(&info).unwrap_or_default();
            println!("{text}");
            diag::info(format!("ping 成功：{text}"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ping 失败：{error}");
            diag::error(format!("ping 失败：{error}"));
            ExitCode::FAILURE
        }
    }
}

/// 当客户端用：请求守护进程退出。
fn stop(args: &Args) -> ExitCode {
    let Some(runtime) = client_runtime() else {
        return ExitCode::FAILURE;
    };

    let result = runtime.block_on(async {
        let client = Client::connect(args.portable, Role::Diag, VERSION).await?;
        client
            .call::<serde_json::Value>(
                method::SHUTDOWN,
                nut108_ipc::api::ShutdownParams { force: false },
            )
            .await?;
        client.close();
        Ok::<(), IpcError>(())
    });

    match result {
        Ok(()) => {
            println!("已请求后台服务退出");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("请求退出失败：{error}");
            ExitCode::FAILURE
        }
    }
}

/// 当客户端用：调用一个方法并打印 JSON。
///
/// 这是 P1 的 A/B 门禁工具：同一台设备上 `nut108 keymap dump` 与
/// `nut108d --rpc read_keymap` 的输出应当逐字节一致。
fn rpc(args: &Args) -> ExitCode {
    let Some(method_name) = args.rpc.as_deref() else {
        eprintln!("缺少方法名");
        return ExitCode::FAILURE;
    };

    let params = match args.params.as_deref() {
        Some(text) => match serde_json::from_str::<serde_json::Value>(text) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("--params 不是合法 JSON：{error}");
                return ExitCode::FAILURE;
            }
        },
        None => serde_json::Value::Null,
    };

    let Some(runtime) = client_runtime() else {
        return ExitCode::FAILURE;
    };

    let result = runtime.block_on(async {
        // 读键位要 2–4 s，给足超时；长任务请用各自的专用超时。
        let client = Client::connect(args.portable, Role::Diag, VERSION).await?;
        let value: serde_json::Value = client
            .call_with_timeout(method_name, params, nut108_ipc::client::WRITE_TIMEOUT)
            .await?;
        client.close();
        Ok::<serde_json::Value, IpcError>(value)
    });

    match result {
        Ok(value) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&value).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{method_name} 失败：{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn endpoint_text(endpoint: &Endpoint) -> String {
    endpoint.clone()
}

#[cfg(not(windows))]
fn endpoint_text(endpoint: &Endpoint) -> String {
    endpoint.display().to_string()
}
