//! 方法名与载荷类型：daemon 的 `rpc.rs` 与界面的 `bridge.rs` 共用这一份。
//!
//! 方法名沿用现有 Tauri 命令名（`read_keymap`、`apply_layer`…），这样界面侧的代理
//! 就是一行 `call("read_keymap", args)`，`grep` 一个名字能同时命中前端、代理与分发三处。
//! 双进程新增的能力用点号命名（`session.*` / `ui.*` / `daemon.*`），一眼能分清新旧。

use serde::{Deserialize, Serialize};

/// 方法名常量。字符串一旦发布就不能改，前端与旧版界面都按名字调。
pub mod method {
    /// 握手，必须是连接后的第一帧。
    pub const HELLO: &str = "session.hello";
    /// 一次性拿全：快照 + 布局 + 方案 + 键码 + 设置 + 镜像缓存。
    pub const BOOTSTRAP: &str = "session.bootstrap";
    /// 断线重连补差。
    pub const SYNC: &str = "session.sync";
    /// 界面告知窗口可见性，控制灯色帧是否组包。
    pub const SET_VISIBLE: &str = "ui.set_visible";
    /// 订阅事件。
    pub const SUBSCRIBE: &str = "ui.subscribe";
    /// 让已有窗口显示并聚焦。
    pub const FOCUS: &str = "ui.focus";
    /// 守护进程退出。
    pub const SHUTDOWN: &str = "daemon.shutdown";
    /// 诊断信息。
    pub const INFO: &str = "daemon.info";
}

/// 事件名常量，与前端 `subscribe()` 里写的名字逐字一致。
pub mod event {
    /// 设备状态变化。
    pub const DEVICE_STATE: &str = "device-state-changed";
    /// 写事务进度。
    pub const WRITE_PROGRESS: &str = "write-progress";
    /// 写事务失败。
    pub const WRITE_FAILED: &str = "write-failed";
    /// 键位被改写。
    pub const KEYMAP_UPDATED: &str = "keymap-updated";
    /// 灯效被改写（载荷是设备读回值）。
    pub const LIGHTING_UPDATED: &str = "lighting-updated";
    /// 逐键 RGB 被改写（载荷是 `{ mismatched }`）。
    pub const RGB_UPDATED: &str = "rgb-updated";
    /// 律动状态变化。
    pub const RHYTHM_STATUS: &str = "rhythm-status-changed";
    /// 贪吃蛇状态变化。
    pub const SNAKE_STATUS: &str = "snake-status-changed";
    /// 灯色镜像帧（同时走二进制 `Led` tag）。
    pub const LED_FRAME: &str = "led-frame";
    /// DFU 进度。
    pub const DFU_PROGRESS: &str = "dfu://progress";
    /// 守护进程即将退出。界面收到后必须一起退出，**不得重连**。
    pub const QUITTING: &str = "daemon.quitting";
    /// 守护进程心跳，界面用它判断服务是否还活着。
    pub const HEARTBEAT: &str = "daemon.heartbeat";
}

/// 连接方角色。守护进程据此决定是否允许多开、是否投递灯色帧。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// 界面进程。
    Ui,
    /// 命令行 / 脚本。
    Cli,
    /// 诊断工具。
    Diag,
}

impl Role {
    /// 是否只能存在一个（界面进程单实例由守护进程仲裁）。
    #[must_use]
    pub const fn is_singleton(self) -> bool {
        matches!(self, Self::Ui)
    }
}

/// 握手请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloParams {
    /// 客户端协议版本。
    pub protocol: u16,
    /// 客户端版本号，用于诊断与「半升级」提示。
    pub app_version: String,
    /// 角色。
    pub role: Role,
    /// 进程号。
    pub pid: u32,
    /// 是否便携模式；必须与守护进程一致，否则说明连错了实例。
    pub portable: bool,
}

/// 握手应答。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloReply {
    /// 服务端协议版本。
    pub protocol: u16,
    /// 服务端版本号。
    pub server_version: String,
    /// 服务端进程号。
    pub pid: u32,
    /// 本次守护进程启动标识；界面据此判断服务是否重启过。
    pub boot_id: String,
    /// 是否已有同角色连接（界面重复打开时为 `true`）。
    pub duplicate: bool,
    /// 当前会话快照。
    pub session: SessionSnapshot,
}

/// 设备摘要。只放界面顶栏要显示的字段，完整信息在 `device_status`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSummary {
    /// 产品名。
    pub name: String,
    /// 固件版本。
    pub firmware: Option<String>,
    /// 传输方式：`usb` / `wireless`。
    pub transport: Option<String>,
}

/// 会话快照：界面重开时恢复状态的唯一入口。
///
/// 字段只增不改；界面必须容忍缺失字段（`#[serde(default)]`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSnapshot {
    /// 守护进程启动标识。
    pub boot_id: String,
    /// 协议版本。
    pub protocol: u16,
    /// 守护进程版本。
    pub version: String,
    /// 守护进程进程号。
    pub pid: u32,
    /// 是否便携模式。
    pub portable: bool,
    /// 数据目录（方案与备份所在）。
    pub data_dir: String,
    /// 设备状态：`disconnected` / `connecting` / `ready` / `servicing`。
    pub device_state: String,
    /// 设备摘要；未连接为 `None`。
    pub device: Option<DeviceSummary>,
    /// actor 的 revision，单调递增。
    pub revision: u64,
    /// 镜像缓存版本；界面据此判断是否需要重拉键位/灯效。
    pub mirror_rev: u64,
    /// 律动是否在跑（暂停时仍为 `true`）。
    pub rhythm_running: bool,
    /// 固件灯效回读是否在跑。
    pub led_preview: bool,
    /// 灯色帧水位；界面重连后丢弃 `seq <= led_seq` 的旧帧。
    pub led_seq: u64,
    /// 是否有界面进程连着。
    pub ui_attached: bool,
    /// 同一 `boot_id` 内界面曾经断开过（决定是否回放草稿）。
    pub recovering: bool,
    /// 最近一次连接失败原因。
    pub last_error: Option<String>,
}

/// 诊断信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonInfo {
    /// 启动标识。
    pub boot_id: String,
    /// 进程号。
    pub pid: u32,
    /// 版本号。
    pub version: String,
    /// 已运行毫秒数。
    pub uptime_ms: u64,
    /// 当前连接数。
    pub clients: usize,
    /// 是否便携模式。
    pub portable: bool,
    /// 数据目录。
    pub data_dir: String,
    /// 管道端点。
    pub endpoint: String,
}

/// 订阅事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscribeParams {
    /// 事件名列表；空列表表示全部退订。
    pub events: Vec<String>,
}

/// 告知窗口可见性。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetVisibleParams {
    /// 窗口是否可见（未最小化、未隐藏）。
    pub visible: bool,
}

/// 退出守护进程。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShutdownParams {
    /// 跳过 drain，直接退出。
    #[serde(default)]
    pub force: bool,
}

/// 断线重连补差。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncParams {
    /// 界面最后见到的 revision。
    pub since_revision: u64,
    /// 界面记得的启动标识。
    pub boot_id: String,
}

/// 补差结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReply {
    /// 当前 revision。
    pub revision: u64,
    /// 当前镜像版本。
    pub mirror_rev: u64,
    /// 需要重拉的子项：`keymap` / `lighting` / `rgb` / `macros` / `rhythm` / `settings`。
    pub changed: Vec<String>,
    /// 启动标识已变，界面必须走全量 bootstrap。
    pub rebooted: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_serializes_as_snake_case() {
        assert_eq!(serde_json::to_string(&Role::Ui).unwrap(), "\"ui\"");
        assert!(Role::Ui.is_singleton());
        assert!(!Role::Cli.is_singleton());
    }

    #[test]
    fn hello_reply_roundtrips() {
        let reply = HelloReply {
            protocol: 1,
            server_version: "0.4.0".into(),
            pid: 42,
            boot_id: "boot".into(),
            duplicate: false,
            session: SessionSnapshot {
                boot_id: "boot".into(),
                protocol: 1,
                version: "0.4.0".into(),
                pid: 42,
                portable: false,
                data_dir: "C:\\data".into(),
                device_state: "disconnected".into(),
                device: None,
                revision: 0,
                mirror_rev: 0,
                rhythm_running: false,
                led_preview: false,
                led_seq: 0,
                ui_attached: true,
                recovering: false,
                last_error: None,
            },
        };
        let text = serde_json::to_string(&reply).unwrap();
        let back: HelloReply = serde_json::from_str(&text).unwrap();
        assert_eq!(back, reply);
    }

    #[test]
    fn shutdown_params_default_to_graceful() {
        let params: ShutdownParams = serde_json::from_str("{}").unwrap();
        assert!(!params.force);
    }
}
