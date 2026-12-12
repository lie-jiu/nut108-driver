//! RPC 分发：一个方法一行，参数与返回都用共享类型。
//!
//! 方法名沿用旧 Tauri 命令名，界面侧的代理因此可以是一行转发。
//! 每连接串行（`conn::serve` 保证），设备调用在 `service/*` 里挪到线程池。
//!
//! P1 覆盖读路径 + 连接管理，P2 补齐写设备（改键、灯效、RGB、上色层、宏、休眠）。
//! 方案应用、律动与 DFU 在 P3/P4 搬过来，现在明确返回「未知方法」而不是假数据。

use std::sync::Arc;
use std::time::Duration;

use nut108_core::macros::MacroActionDto;
use nut108_core::types::{ArrowLightAction, HsColor, LightingState};
use nut108_ipc::api::{
    self, HelloParams, HelloReply, SetVisibleParams, ShutdownParams, SubscribeParams,
};
use nut108_ipc::{ApiError, Frame, PROTOCOL_VERSION, Request, error::code};
use nut108_runtime::settings::AppSettings;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::app::Daemon;
use crate::diag;
use crate::service;

/// 处理一条请求，永远返回一帧（错误也编成响应帧）。
pub async fn dispatch(daemon: &Arc<Daemon>, conn: u64, request: Request) -> Frame {
    let id = request.id;
    match handle(daemon, conn, id, &request).await {
        Ok(frame) => frame,
        Err(error) => {
            // `disconnected` 是常见状态（界面先开、键盘后插），不值得刷日志。
            if error.code != code::DISCONNECTED {
                diag::warn(format!("{} 失败：{error}", request.method));
            }
            Frame::err(id, &error)
        }
    }
}

async fn handle(
    daemon: &Arc<Daemon>,
    conn: u64,
    id: u32,
    request: &Request,
) -> Result<Frame, ApiError> {
    match request.method.as_str() {
        // ---- 会话 ----
        api::method::HELLO => hello(daemon, conn, id, request),
        api::method::BOOTSTRAP => ok(id, &service::bootstrap::build(daemon).await?),
        api::method::INFO => ok(id, &daemon.info()),
        api::method::SET_VISIBLE => {
            let params: SetVisibleParams = request.params()?;
            daemon.set_visible(params.visible);
            ok(id, &())
        }
        api::method::SUBSCRIBE => {
            let params: SubscribeParams = request.params()?;
            daemon.subscribe(conn, params.events);
            ok(id, &())
        }
        api::method::FOCUS => {
            daemon.send_to(conn, api::method::FOCUS);
            ok(id, &())
        }
        api::method::SHUTDOWN => {
            let params: ShutdownParams = params_or_default(request)?;
            let force = params.force;
            let daemon = daemon.clone();
            // 先让响应写出去，再退出；否则客户端只会看到连接被重置。
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(80)).await;
                diag::info(if force {
                    "收到强制退出请求"
                } else {
                    "收到退出请求"
                });
                // 清理序列只有一份（announce_quit → rhythm::stop → 交还灯效 → exit），
                // 见 `service::lifecycle`。`force` 也照做——多花几十毫秒比留个亮着的键盘好。
                //
                // 交给阻塞线程池：`rhythm::stop` 要 join 采集线程，占着 tokio worker
                // 会让其余连接的请求排队到进程消失。
                let shared = daemon.clone();
                let reason = if force { "rpc(force)" } else { "rpc" };
                // 闭包返回 `!`，必须显式标出成功类型：`blocking` 的 `?` 要从
                // `Result<T, ApiError>` 里取，推断不出 `T`。
                let _ = service::blocking::<(), _>(move || {
                    service::lifecycle::shutdown(&shared, reason);
                })
                .await;
            });
            ok(id, &())
        }

        // ---- 设备（只读 + 连接管理）----
        "get_snapshot" => ok(id, &service::device::snapshot(daemon).await?),
        "connect_device" => ok(id, &service::device::connect(daemon).await?),
        "disconnect_device" => ok(id, &service::device::disconnect(daemon).await?),
        "device_status" => ok(id, &service::device::status(daemon).await?),
        "device_capabilities" => ok(id, &service::device::capabilities(daemon).await?),
        "read_led_colors" => ok(id, &service::device::read_led_colors(daemon).await?),
        "pulse_arrow_light" => {
            let params: PulseParams = request.params()?;
            service::device::pulse_arrow_light(daemon, params.action).await?;
            ok(id, &())
        }

        // ---- 键位 / 灯效 / 休眠 ----
        "read_keymap" => {
            let params: RefreshParams = params_or_default(request)?;
            ok(id, &service::keymap::read(daemon, params.refresh).await?)
        }
        "read_lighting" => {
            let params: RefreshParams = params_or_default(request)?;
            ok(id, &service::lighting::read(daemon, params.refresh).await?)
        }
        "read_rgb" => {
            let params: RecordParams = request.params()?;
            ok(
                id,
                &service::lighting::read_rgb(daemon, params.record, params.refresh).await?,
            )
        }
        "read_sleep" => ok(id, &service::sleep::read(daemon).await?),
        "read_macros" => ok(id, &service::macros::read(daemon).await?),

        // ---- 写设备 ----
        // 写事务动辄几十秒（147 格 RGB），客户端那边用 `WRITE_TIMEOUT`。
        // 成功后必须广播对应的 *-updated：镜像变了，界面若还拿着旧值，
        // 下次重开窗口就会把旧值当真。
        "apply_layer" => {
            let params: ApplyLayerParams = request.params()?;
            let diffs = service::keymap::write(daemon, params.layer, params.keys).await?;
            daemon.publish(
                api::event::KEYMAP_UPDATED,
                &serde_json::json!({ "layer": params.layer, "mismatches": diffs.len() }),
            );
            ok(id, &diffs)
        }
        "apply_lighting" => {
            let params: ApplyLightingParams = request.params()?;
            let readback = service::lighting::write(daemon, params.lighting, params.save).await?;
            daemon.publish(api::event::LIGHTING_UPDATED, &readback);
            ok(id, &readback)
        }
        "apply_rgb" => {
            let params: ApplyRgbParams = request.params()?;
            let result = service::lighting::write_rgb(daemon, params.cells, params.save).await?;
            daemon.publish(api::event::RGB_UPDATED, &result);
            ok(id, &result)
        }
        "apply_paint_layer" => {
            let params: PaintParams = request.params()?;
            service::lighting::paint(daemon, params.mask, params.colors, params.enabled).await?;
            ok(id, &())
        }
        "clear_paint_layer" => {
            let params: ClearPaintParams = request.params()?;
            service::lighting::clear_paint(daemon, params.enabled).await?;
            ok(id, &())
        }
        "write_macros" => {
            let params: WriteMacrosParams = request.params()?;
            ok(id, &service::macros::write(daemon, params.macros).await?)
        }
        "write_sleep" => {
            let params: WriteSleepParams = request.params()?;
            ok(id, &service::sleep::write(daemon, params.minutes).await?)
        }

        // ---- 音乐律动与灯效回读 ----
        // `start` 会开 WASAPI 采集（COM 初始化 + 端点打开）并起线程，
        // `stop` 要 join 那条线程，两者都必须离开 tokio worker。
        "rhythm_status" => ok(id, &service::rhythm::status(daemon)),
        "start_rhythm" => {
            let shared = daemon.clone();
            ok(
                id,
                &service::blocking(move || service::rhythm::start(&shared)).await?,
            )
        }
        "pause_rhythm" => ok(id, &service::rhythm::pause(daemon)),
        "resume_rhythm" => ok(id, &service::rhythm::resume(daemon)),
        "stop_rhythm" => {
            let shared = daemon.clone();
            ok(
                id,
                &service::blocking(move || Ok(service::rhythm::stop(&shared))).await?,
            )
        }
        "start_led_preview" => {
            service::rhythm::start_led_preview(daemon)?;
            ok(id, &())
        }
        "stop_led_preview" => {
            service::rhythm::stop_led_preview(daemon);
            ok(id, &())
        }
        "led_preview_status" => ok(id, &service::rhythm::led_preview_running(daemon)),
        "rhythm_devices" => ok(id, &service::blocking(service::rhythm::devices).await?),

        // ---- 主机侧贪吃蛇灯效 ----
        "snake_status" => ok(id, &service::snake::status(daemon)),
        "start_snake" => {
            let params: SnakeParams = request.params()?;
            let shared = daemon.clone();
            ok(
                id,
                &service::blocking(move || {
                    service::snake::start(
                        &shared,
                        params.fps.unwrap_or(service::snake::DEFAULT_FPS),
                        params.config(),
                    )
                })
                .await?,
            )
        }
        "stop_snake" => {
            let shared = daemon.clone();
            ok(
                id,
                &service::blocking(move || Ok(service::snake::stop(&shared))).await?,
            )
        }
        "set_snake_food" => {
            let params: SetSnakeFoodParams = request.params()?;
            service::snake::set_food(daemon, params.led)?;
            ok(id, &())
        }

        // ---- DFU（整片擦写，分钟级）----
        "dfu_status" => ok(id, &service::dfu::status().await?),
        "dfu_info" => ok(id, &service::dfu::info().await?),
        // 读内置固件目录：纯本地数据，不需要设备在 DFU 模式。
        "firmware_catalog" => ok(id, &service::firmware::catalog()),
        "dfu_backup" => {
            let params: DfuBackupParams = request.params()?;
            ok(
                id,
                &service::dfu::backup_flash(daemon, params.path, params.size).await?,
            )
        }
        "dfu_flash" => {
            let params: DfuFlashParams = request.params()?;
            ok(
                id,
                &service::dfu::flash(
                    daemon,
                    params.path,
                    params.sha256,
                    params.verify,
                    params.reset,
                    params.confirmed,
                )
                .await?,
            )
        }
        "dfu_restore" => {
            let params: DfuRestoreParams = request.params()?;
            ok(
                id,
                &service::dfu::restore(daemon, params.path, params.confirmed).await?,
            )
        }
        // 一键更新 / 一键还原：固件来自内置目录，界面只传目标 id。
        "dfu_install" => {
            let params: DfuInstallParams = request.params()?;
            ok(
                id,
                &service::dfu::install(daemon, params.target, params.confirmed).await?,
            )
        }
        "dfu_reset" => ok(id, &service::dfu::reset().await?),

        // ---- 静态数据 ----
        "get_layout" => ok(id, daemon.layout()),
        "keycode_catalog" => ok(id, &nut108_core::catalog::entries()),
        "app_data_dir" => ok(id, &daemon.data_dir()),
        "device_state" => ok(id, &daemon.snapshot().device_state),

        // ---- 设置与方案（只读）----
        "get_app_settings" => ok(id, &service::settings::get(daemon)),
        "update_app_settings" => {
            let params: SettingsParams = request.params()?;
            ok(id, &service::settings::update(daemon, params.settings)?)
        }
        "reset_app_settings" => ok(id, &service::settings::reset(daemon)?),
        "profile_list" => ok(id, &service::profile::list(daemon)?),
        "profile_show" => {
            let params: IdParams = request.params()?;
            ok(id, &service::profile::show(daemon, &params.id)?)
        }
        "profile_save" => {
            let params: NameParams = request.params()?;
            ok(id, &service::profile::save(daemon, params.name).await?)
        }
        "profile_rename" => {
            let params: RenameParams = request.params()?;
            ok(
                id,
                &service::profile::rename(daemon, &params.id, &params.name)?,
            )
        }
        "profile_duplicate" => {
            let params: RenameParams = request.params()?;
            ok(
                id,
                &service::profile::duplicate(daemon, &params.id, &params.name)?,
            )
        }
        "profile_delete" => {
            let params: IdParams = request.params()?;
            service::profile::delete(daemon, &params.id)?;
            ok(id, &())
        }
        "profile_export" => {
            let params: PathParams = request.params()?;
            ok(
                id,
                &service::profile::export(daemon, &params.id, &params.path)?,
            )
        }
        "profile_import" => {
            let params: ImportParams = request.params()?;
            ok(id, &service::profile::import(daemon, &params.path)?)
        }
        // 整份写事务：几十秒起步，客户端用 `LONG_TIMEOUT`。
        "profile_apply" => {
            let params: IdParams = request.params()?;
            ok(id, &service::apply::apply(daemon, params.id).await?)
        }
        "profile_restore" => {
            let params: ImportParams = request.params()?;
            ok(id, &service::apply::restore(daemon, params.path).await?)
        }

        other => Err(ApiError::protocol(format!("未知方法：{other}"))),
    }
}

fn hello(daemon: &Arc<Daemon>, conn: u64, id: u32, request: &Request) -> Result<Frame, ApiError> {
    let params: HelloParams = request.params()?;

    if params.protocol != PROTOCOL_VERSION {
        return Err(ApiError::new(
            code::PROTOCOL_MISMATCH,
            format!(
                "客户端协议 v{}，服务端 v{PROTOCOL_VERSION}",
                params.protocol
            ),
        ));
    }
    if params.portable != daemon.portable() {
        return Err(ApiError::protocol(
            "便携模式与守护进程不一致：连错了实例（检查 --portable）",
        ));
    }

    daemon.set_role(conn, params.role);

    // 界面单实例由守护进程仲裁：已有界面就把旧的拉到前台，新的自己退出。
    let duplicate = params.role.is_singleton() && daemon.has_other_ui(conn);
    if duplicate && let Some(existing) = daemon.other_ui(conn) {
        daemon.send_to(existing, api::method::FOCUS);
    }

    diag::info(format!(
        "连接 #{conn} 握手：{} v{} pid={} duplicate={duplicate}",
        match params.role {
            api::Role::Ui => "ui",
            api::Role::Cli => "cli",
            api::Role::Diag => "diag",
        },
        params.app_version,
        params.pid
    ));

    ok(
        id,
        &HelloReply {
            protocol: PROTOCOL_VERSION,
            server_version: daemon.version().to_owned(),
            pid: std::process::id(),
            boot_id: daemon.boot_id().to_owned(),
            duplicate,
            session: daemon.snapshot(),
        },
    )
}

fn ok<T: serde::Serialize>(id: u32, value: &T) -> Result<Frame, ApiError> {
    Frame::ok(id, value).map_err(|error| ApiError::internal(error.to_string()))
}

/// 参数为空（`null` 或缺省）时用默认值。
fn params_or_default<T>(request: &Request) -> Result<T, ApiError>
where
    T: DeserializeOwned + Default,
{
    if request.params.is_null() {
        return Ok(T::default());
    }
    request.params().map_err(ApiError::from)
}

/// `read_keymap` / `read_lighting` 的可选参数。
#[derive(Debug, Default, Deserialize)]
struct RefreshParams {
    /// 是否强制回读设备。
    #[serde(default)]
    refresh: bool,
}

/// `read_rgb` 的参数。
#[derive(Debug, Deserialize)]
struct RecordParams {
    /// RGB 记录 0–3。
    record: u8,
    /// 是否强制回读。
    #[serde(default)]
    refresh: bool,
}

/// `pulse_arrow_light` 的参数。
#[derive(Debug, Deserialize)]
struct PulseParams {
    /// 动作：`mode` / `brightness`。
    action: ArrowLightAction,
}

/// 带 `name` 的参数（新建方案）。
#[derive(Debug, Deserialize)]
struct NameParams {
    /// 方案名。
    name: String,
}

/// 改名/复制：`id` + 新名字。
#[derive(Debug, Deserialize)]
struct RenameParams {
    /// 方案 id。
    id: String,
    /// 新名字。
    name: String,
}

/// 导出：方案 id + 目标路径（界面用文件对话框选）。
#[derive(Debug, Deserialize)]
struct PathParams {
    /// 方案 id。
    id: String,
    /// 目标文件路径。
    path: String,
}

/// 导入：源文件路径。
#[derive(Debug, Deserialize)]
struct ImportParams {
    /// 源文件路径。
    path: String,
}

/// 带 `id` 的参数（方案 id）。
#[derive(Debug, Deserialize)]
struct IdParams {
    /// 方案 id。
    id: String,
}

/// `apply_layer` 的参数。
#[derive(Debug, Deserialize)]
struct ApplyLayerParams {
    /// 层号 0–4。
    layer: u8,
    /// 一层的 147 个原始键码。
    keys: Vec<u16>,
}

/// `apply_lighting` 的参数。
#[derive(Debug, Deserialize)]
struct ApplyLightingParams {
    /// 目标灯效。
    lighting: LightingState,
    /// 是否落 EEPROM。
    save: bool,
}

/// `apply_rgb` 的参数。
#[derive(Debug, Deserialize)]
struct ApplyRgbParams {
    /// 147 格 H/S。
    cells: Vec<HsColor>,
    /// 是否落 EEPROM。
    save: bool,
}

/// `apply_paint_layer` 的参数。
#[derive(Debug, Deserialize)]
struct PaintParams {
    /// 17 字节图层掩码。
    mask: Vec<u8>,
    /// 130 颗逻辑灯颜色。
    colors: Vec<HsColor>,
    /// 图层开关。
    enabled: bool,
}

/// `clear_paint_layer` 的参数。
#[derive(Debug, Deserialize)]
struct ClearPaintParams {
    /// 清空后图层开关恢复到该值。
    enabled: bool,
}

/// `write_macros` 的参数。
#[derive(Debug, Deserialize)]
struct WriteMacrosParams {
    /// 每条宏的动作列表。
    macros: Vec<Vec<MacroActionDto>>,
}

/// `write_sleep` 的参数。
#[derive(Debug, Deserialize)]
struct WriteSleepParams {
    /// 分钟。
    minutes: u8,
}

/// `dfu_backup` 的参数。
#[derive(Debug, Deserialize)]
struct DfuBackupParams {
    /// 输出 bin 路径。
    path: String,
    /// 覆盖读取的字节数（默认整片 flash）。
    #[serde(default)]
    size: Option<u32>,
}

/// `dfu_flash` 的参数。
#[derive(Debug, Deserialize)]
struct DfuFlashParams {
    /// 固件 bin 路径。
    path: String,
    /// 期望的 SHA-256（给了就必须匹配）。
    #[serde(default)]
    sha256: Option<String>,
    /// 是否逐页读回校验。
    #[serde(default = "default_true")]
    verify: bool,
    /// 是否刷完复位。
    #[serde(default = "default_true")]
    reset: bool,
    /// 用户已在界面确认（不可撤销）。
    #[serde(default)]
    confirmed: bool,
}

/// `dfu_restore` 的参数。
#[derive(Debug, Deserialize)]
struct DfuRestoreParams {
    /// 备份 bin 路径。
    path: String,
    /// 用户已在界面确认（不可撤销）。
    #[serde(default)]
    confirmed: bool,
}

/// `dfu_install` 的参数。
#[derive(Debug, Deserialize)]
struct DfuInstallParams {
    /// 目标固件 id：`update`（自定义固件）/ `stock`（原厂固件）。
    target: String,
    /// 用户已在界面确认（不可撤销）。
    #[serde(default)]
    confirmed: bool,
}

/// serde 的 `bool` 默认值：刷机这类参数缺省应当是「是」。
fn default_true() -> bool {
    true
}

/// `start_snake` 的参数；缺省按界面推荐值。
#[derive(Debug, Deserialize)]
struct SnakeParams {
    /// 目标帧率，全量模式下 1..=10。
    #[serde(default)]
    fps: Option<u8>,
    /// 身体色相 0–255。
    #[serde(default)]
    hue: Option<u8>,
    /// 饱和度 0–255。
    #[serde(default)]
    saturation: Option<u8>,
    /// 随机种子；0/缺省用当前时间。
    #[serde(default)]
    seed: Option<u64>,
}

impl SnakeParams {
    fn config(&self) -> nut108_core::snake::SnakeConfig {
        nut108_core::snake::SnakeConfig {
            hue: self.hue.unwrap_or(100),
            saturation: self.saturation.unwrap_or(255),
            initial_len: 3,
            seed: self.seed.unwrap_or(0),
        }
    }
}

/// `set_snake_food` 的参数。
#[derive(Debug, Deserialize)]
struct SetSnakeFoodParams {
    /// 苹果所在的逻辑灯索引（0–108）。
    led: u8,
}

/// `update_app_settings` 的参数。
#[derive(Debug, Deserialize)]
struct SettingsParams {
    /// 完整设置（前端整份提交，不做局部更新）。
    settings: AppSettings,
}
