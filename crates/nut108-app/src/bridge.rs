//! 界面壳的 IPC 桥：把 Tauri 命令原样转发给守护进程。
//!
//! 这一层刻意**不认识任何业务类型**：参数与返回值都是 `serde_json::Value`，
//! 前端拿到的 JSON 形状与旧命令层逐字段一致，所以 `web/` 一行都不用改。
//! 业务类型（灯效、RGB、宏动作、方向键动作）全部由守护进程反序列化——
//! 「界面进程不含设备逻辑」在这里是一条**可编译检查**的边界，不是口号。
//!
//! 52 个命令全部是转发（2026-12-06 起没有「未实现」桩）。超时按命令性质分三档：
//! 读 10 s、写设备 120 s、整份方案应用与 DFU 600 s。
//!
//! 连接是**懒建 + 自动重连**的：`Bridge` 先被 `manage` 进 Tauri，第一条命令
//! 进来时才去连管道（必要时拉起 `nut108d.exe`）。这样窗口能立刻显示，
//! 不必等守护进程就绪；守护进程崩溃后，下一条命令又会把它拉起来。
//!
//! 例外是**用户主动退出**：托盘「退出」或 `--stop` 会先发 `daemon.quitting`，
//! 界面收到后直接退出进程，不会走这条重连逻辑。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Map, Value};
use tauri::State;

use nut108_ipc::api::{SetVisibleParams, method};
use nut108_ipc::client::{DEFAULT_TIMEOUT, LONG_TIMEOUT, WRITE_TIMEOUT};
use nut108_ipc::{ApiError, Client};

use crate::daemon;

/// 桥接状态：一条到守护进程的连接（可重建）。
#[derive(Debug, Clone)]
pub struct Bridge {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    portable: bool,
    client: Mutex<Option<Client>>,
    /// 串行化「建连」：多个命令同时冷启动时只拉起一个守护进程。
    connect: tokio::sync::Mutex<()>,
    /// 窗口可见性的当前值（也是最后一次成功告知后台的值）。
    visible: AtomicBool,
}

impl Bridge {
    /// 建桥。此时还没有连接。
    #[must_use]
    pub fn new(portable: bool) -> Self {
        Self {
            inner: Arc::new(Inner {
                portable,
                client: Mutex::new(None),
                connect: tokio::sync::Mutex::new(()),
                visible: AtomicBool::new(false),
            }),
        }
    }

    /// 告知后台窗口可见性。
    ///
    /// 后台在窗口不可见时**根本不组灯色帧**，所以这条消息不发就等于没有实时预览。
    /// 值没变就不发：拖动窗口会连续触发 `Resized`，每次都打一趟 IPC 太浪费。
    pub fn set_visible(&self, visible: bool) {
        if self.inner.visible.swap(visible, Ordering::AcqRel) == visible {
            return;
        }
        let bridge = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Ok(client) = bridge.client().await {
                let _ = client
                    .call::<Value>(method::SET_VISIBLE, SetVisibleParams { visible })
                    .await;
            }
        });
    }

    /// 把当前可见性重新告诉后台。断线重连后必须补发：新的守护进程默认不可见。
    pub async fn push_visible(&self, client: &Client) {
        let visible = self.inner.visible.load(Ordering::Acquire);
        let _ = client
            .call::<Value>(method::SET_VISIBLE, SetVisibleParams { visible })
            .await;
    }

    /// 是否便携模式（决定连哪个管道）。
    #[must_use]
    pub fn portable(&self) -> bool {
        self.inner.portable
    }

    /// 拿一条可用连接；断了就重连（必要时拉起守护进程）。
    ///
    /// # Errors
    ///
    /// 守护进程连不上且拉不起来时返回 `daemon-down`。
    pub async fn client(&self) -> Result<Client, ApiError> {
        if let Some(client) = self.cached() {
            return Ok(client);
        }
        // 双重检查：等锁期间别人可能已经连上了。
        let _guard = self.inner.connect.lock().await;
        if let Some(client) = self.cached() {
            return Ok(client);
        }
        let client = daemon::ensure(self.inner.portable)
            .await
            .map_err(ApiError::from)?;
        *self.slot() = Some(client.clone());
        Ok(client)
    }

    /// 发一条请求。超时值按命令性质给：读 10 s，写 120 s。
    async fn call_with(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, ApiError> {
        self.client()
            .await?
            .call_with_timeout::<Value, _>(method, params, timeout)
            .await
            .map_err(ApiError::from)
    }

    fn cached(&self) -> Option<Client> {
        self.slot()
            .as_ref()
            .filter(|client| !client.is_closed())
            .cloned()
    }

    fn slot(&self) -> MutexGuard<'_, Option<Client>> {
        self.inner
            .client
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// 生成命令代理。
///
/// `$timeout` 是这条命令的等待上限。参数类型只允许 `serde_json::Value` 与
/// 基本标量——复杂结构交给守护进程解析，界面侧不引业务类型。
macro_rules! command {
    ($timeout:expr; $($name:ident { $($arg:ident : $ty:ty),* $(,)? }),* $(,)?) => {
        $(
            #[tauri::command]
            pub async fn $name(
                bridge: State<'_, Bridge>,
                $($arg: $ty),*
            ) -> Result<Value, ApiError> {
                #[allow(unused_mut, reason = "无参命令也要构造空参数表")]
                let mut params = Map::new();
                $(
                    params.insert(
                        stringify!($arg).to_string(),
                        serde_json::to_value(&$arg).map_err(|error| {
                            ApiError::internal(format!(
                                "参数 {} 无法序列化：{error}",
                                stringify!($arg)
                            ))
                        })?,
                    );
                )*
                bridge
                    .call_with(stringify!($name), Value::Object(params), $timeout)
                    .await
            }
        )*
    };
}

/// `get_bootstrap` 在守护进程那边叫 `session.bootstrap`：它比旧命令多带
/// `session`（`boot_id` / `led_seq` 等重连信息）与 `cache`（镜像缓存）。
#[tauri::command]
pub async fn get_bootstrap(bridge: State<'_, Bridge>) -> Result<Value, ApiError> {
    bridge
        .call_with("session.bootstrap", Value::Null, DEFAULT_TIMEOUT)
        .await
}

// ---- 读：命中后台镜像缓存，10 s 上限足够 ----
command!(DEFAULT_TIMEOUT;
    get_snapshot {},
    get_layout {},
    keycode_catalog {},
    app_data_dir {},
    device_state {},
    device_capabilities {},
    device_status {},
    connect_device {},
    disconnect_device {},
    read_keymap {},
    read_lighting {},
    read_sleep {},
    read_led_colors {},
    read_macros {},
    profile_list {},
    get_app_settings {},
    read_rgb { record: u8 },
    profile_show { id: String },
    pulse_arrow_light { action: Value },
    // 设置：要写 `settings.json` 与 HKCU Run 项，但都是毫秒级，走读超时足够。
    update_app_settings { settings: Value },
    reset_app_settings {},
    // 方案：除 `profile_save`（要抓设备，几十毫秒到数秒）外都是纯文件操作。
    profile_rename { id: String, name: String },
    profile_duplicate { id: String, name: String },
    profile_delete { id: String },
    profile_export { id: String, path: String },
    profile_import { path: String },
    // 律动：`start` 要开 WASAPI 采集（COM 初始化 + 端点打开），`stop` 要 join 采集线程，
    // 都在守护进程的 `spawn_blocking` 里跑；10 s 对这两步足够。
    start_rhythm {},
    pause_rhythm {},
    resume_rhythm {},
    stop_rhythm {},
    rhythm_status {},
    start_led_preview {},
    stop_led_preview {},
    led_preview_status {},
    rhythm_devices {},
    // 贪吃蛇：start 只起线程，stop 要 join，10 s 足够。
    start_snake { fps: u8, hue: u8, saturation: u8 },
    stop_snake {},
    set_snake_food { led: u8 },
    snake_status {},
);

// ---- 写：147 格 RGB / 5 层键位，几十秒是常态，用写事务上限 ----
command!(WRITE_TIMEOUT;
    apply_layer { layer: u8, keys: Value },
    apply_lighting { lighting: Value, save: bool },
    apply_rgb { cells: Value, save: bool },
    apply_paint_layer { mask: Value, colors: Value, enabled: bool },
    clear_paint_layer { enabled: bool },
    write_macros { macros: Value },
    write_sleep { minutes: u8 },
);

command!(WRITE_TIMEOUT;
    profile_save { name: String },
);

// 整份写事务：5 层键位 + 宏 + 灯效 + 147 格 RGB + 休眠，几十秒是常态。
// DFU 整片擦写更慢（分钟级），同样走 600 s。
command!(LONG_TIMEOUT;
    profile_apply { id: String },
    profile_restore { path: String },
    dfu_status {},
    dfu_info {},
    firmware_catalog {},
    dfu_backup { path: String, size: Value },
    dfu_flash { path: String, sha256: Value, verify: bool, reset: bool, confirmed: bool },
    dfu_restore { path: String, confirmed: bool },
    dfu_install { target: String, confirmed: bool },
    dfu_reset {},
);
