//! 设备 actor：独占一条传输、串行处理命令、维护状态与 revision。
//!
//! 写事务是**一条** actor 命令：进入 `Servicing` → 写 → 读回 → 无论成败都离开。
//! 所有出口（成功、读回不符、传输错误、断连）都走 `end_transaction`，
//! 不允许把 `Servicing` 留在快照里。

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nut108_core::error::{Error, Result};
use nut108_core::keycode::Keycode;
use nut108_core::keymap::KeyDiff;
use nut108_core::protocol::ANCHOR_COUNT;
use nut108_core::protocol::{MATRIX_COLS, MATRIX_ROWS, ViaCommand};
use nut108_core::transport::{HidTransport, TransportProvider};
use nut108_core::types::{
    ArrowLightAction, DeviceCapabilities, DeviceInfo, DeviceStatus, FirmwareKind, HsColor, Keymap,
    LightingState,
};

use crate::apply::{ApplyContext, ApplyPlan, ApplyProgress, ApplyReport};
use crate::session::{Handshake, Session};
use crate::stream::{StreamMode, StreamPlan};
use crate::{DeviceState, ReconnectPolicy, Revision, Snapshot};

/// 心跳超时：比常规查询短，避免空闲时被一帧卡住一秒。
const HEARTBEAT_TIMEOUT_MS: u64 = 120;

/// 重新打开设备用的闭包。
///
/// 把 [`TransportProvider`] 擦成 trait object，actor 就不必多带一个泛型参数；
/// 打开动作发生在 actor 线程内，设备热插拔不需要外部再起监视线程。
type OpenFn<T> = Box<dyn FnMut() -> Result<T> + Send>;

/// actor 命令。每个请求自带回执通道，调用方阻塞等结果。
#[derive(Debug)]
pub enum Request {
    /// 握手并建立设备信息。
    Probe(Sender<Result<Handshake>>),
    /// 取当前快照。
    Snapshot(Sender<Snapshot>),
    /// 写休眠时间并读回校验（完整写事务）。
    WriteSleep {
        /// 目标值。
        value: u8,
        /// 回执。
        reply: Sender<Result<()>>,
    },
    /// 读全部层键位。
    ReadKeymap(Sender<Result<Keymap>>),
    /// 发一帧原始命令（排查用，不校验命令号）。
    Raw {
        /// 展示用的原始载荷。
        label: String,
        /// 实际发出的字节。
        bytes: Vec<u8>,
        /// 回执。
        reply: Sender<Result<Vec<u8>>>,
    },
    /// 读休眠时间。
    ReadSleep(Sender<Result<u8>>),
    /// 读灯效状态。
    ReadLighting(Sender<Result<LightingState>>),
    /// 写灯效状态（可选保存）并读回。
    WriteLighting {
        /// 目标状态。
        state: LightingState,
        /// 是否写 EEPROM。
        save: bool,
        /// 回执：读回的状态。
        reply: Sender<Result<LightingState>>,
    },
    /// 读一个 RGB 记录的 147 格。
    ReadRgbRecord {
        /// 记录号 0–3。
        record: u8,
        /// 回执。
        reply: Sender<Result<Vec<HsColor>>>,
    },
    /// 写单格 HS 并读回（只允许固件渲染用的记录 0）。
    WriteRgbCell {
        /// 记录号。
        record: u8,
        /// 行。
        row: u8,
        /// 列。
        col: u8,
        /// 目标颜色。
        color: HsColor,
        /// 是否写 EEPROM。
        save: bool,
        /// 回执：读回的颜色。
        reply: Sender<Result<HsColor>>,
    },
    /// 用同一颜色填满一个记录（只允许固件渲染用的记录 0），写后读回比对。
    FillRgbRecord {
        /// 记录号。
        record: u8,
        /// 颜色。
        color: HsColor,
        /// 是否写 EEPROM。
        save: bool,
        /// 回执：不一致的格数。
        reply: Sender<Result<usize>>,
    },
    /// 写入上色层（`0x2F`，固件 69.2.0 起）。
    ApplyPaintLayer {
        /// 130 逻辑灯位 × 17 字节位图。
        mask: Vec<u8>,
        /// 130 个逻辑灯位的 H/S。
        colors: Vec<HsColor>,
        /// 是否启用。
        enabled: bool,
        /// 回执。
        reply: Sender<Result<()>>,
    },
    /// 清空上色层，并把图层开关恢复到 `enabled`。
    ClearPaintLayer {
        /// 清空后是否保持启用。
        enabled: bool,
        /// 回执。
        reply: Sender<Result<()>>,
    },
    /// 读原始宏缓冲。
    ReadMacros(Sender<Result<Vec<u8>>>),
    /// 写宏缓冲并读回比对（完整写事务）。
    WriteMacros {
        /// 要写入的字节（不含容量填充）。
        bytes: Vec<u8>,
        /// 回执：`Ok(true)` 表示读回一致。
        reply: Sender<Result<bool>>,
    },
    /// 写一层键位并读回比对（完整写事务）。
    WriteLayer {
        /// 层号。
        layer: u8,
        /// 该层 147 个键码。
        keys: Vec<Keycode>,
        /// 回执：返回差异，空表示一致。
        reply: Sender<Result<Vec<KeyDiff>>>,
    },
    /// 应用一份 Profile 的全部内容（键位 → 宏 → 灯效 → RGB → 休眠）。
    ///
    /// 整个应用是**一次**写事务：中途不退出 `Servicing`，进度通过 `progress`
    /// 逐阶段上报（GUI 转 `write-progress`/`write-failed`）。任一阶段失败
    /// 立即停止，已写阶段保留，不自动回滚。
    ApplyProfile {
        /// 待应用内容。
        plan: ApplyPlan,
        /// 进度通道；接收端丢弃不影响应用。
        progress: Sender<ApplyProgress>,
        /// 回执：逐阶段结果。
        reply: Sender<Result<ApplyReport>>,
    },
    /// 开始律动推流：接管灯效并选择 compact/full。
    StartStream {
        /// 是否优先 compact；`false` 强制 full 10 fps。
        prefer_compact: bool,
        /// 回执：实际采用的模式。
        reply: Sender<Result<StreamPlan>>,
    },
    /// 写一帧律动颜色；`levels` 只在 plan 要求时发送。
    StreamFrame {
        /// compact 21 色或 full 130 色。
        colors: Vec<[u8; 3]>,
        /// 21 段电平。
        levels: Option<[u8; ANCHOR_COUNT as usize]>,
        /// 回执：实际写出的帧数。
        reply: Sender<Result<usize>>,
    },
    /// 停止推流并交还固件灯效。
    StopStream(Sender<Result<()>>),
    /// 发一次方向键装饰灯脉冲（`0x2C`，固件 69.0.3 起）。
    PulseArrowLight {
        /// 切下一档 / 加亮度。
        action: ArrowLightAction,
        /// 回执。
        reply: Sender<Result<()>>,
    },
    /// 读设备状态（`0x2E`，固件 69.1.0 起）。
    DeviceStatus(Sender<Result<DeviceStatus>>),
    /// 读一段当前灯色（`0x2D`，单包最多 9 颗，只读预览）。
    ReadLedColors {
        /// 起始逻辑灯下标。
        start: u8,
        /// 本包颗数。
        count: u8,
        /// 回执。
        reply: Sender<Result<Vec<[u8; 3]>>>,
    },
    /// 读全部 130 颗当前灯色（15 包）。
    ReadAllLedColors(Sender<Result<Vec<[u8; 3]>>>),
    /// 读全部 130 颗当前灯色，允许先发后收（实时预览用）。
    ReadAllLedColorsPipelined {
        /// 在途未完成包上限：1 等价于一包一发一收，上限见
        /// [`crate::session::COLOR_READ_WINDOW_MAX`]。
        window: u8,
        /// 回执。
        reply: Sender<Result<Vec<[u8; 3]>>>,
    },
    /// 取当前能力集合；未握手时为 `None`。
    Capabilities(Sender<Result<Option<DeviceCapabilities>>>),
    /// 立刻尝试重连（只在 `Disconnected` 时有意义）。
    ///
    /// 自动重连由轮询驱动；这个命令给 UI「重试连接」按钮和测试用同步入口。
    Reconnect(Sender<Result<Handshake>>),
    /// 退出 actor 线程。
    Shutdown(Sender<()>),
}

/// actor 线程里的状态。
struct Actor<T: HidTransport> {
    session: Session<T>,
    /// 重连来源；`None` 表示这个连接不支持自动重连（CLI 短连接）。
    reopen: Option<OpenFn<T>>,
    policy: ReconnectPolicy,
    /// 上次心跳时刻，避免刚连上就发探测帧。
    last_heartbeat: Instant,
    state: DeviceState,
    revision: Revision,
    info: Option<DeviceInfo>,
    capabilities: Option<DeviceCapabilities>,
    streaming: Option<StreamPlan>,
    layers: u8,
    macro_capacity: u16,
    events: Sender<Snapshot>,
}

impl<T: HidTransport> Actor<T> {
    fn new(
        session: Session<T>,
        reopen: Option<OpenFn<T>>,
        policy: ReconnectPolicy,
        events: Sender<Snapshot>,
    ) -> Self {
        Self {
            session,
            reopen,
            policy,
            last_heartbeat: Instant::now(),
            state: DeviceState::Disconnected,
            revision: Revision::initial(),
            info: None,
            capabilities: None,
            streaming: None,
            layers: 0,
            macro_capacity: 0,
            events,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            device: self.info.clone(),
            state: self.state,
            revision: self.revision,
        }
    }

    /// 状态变化时推进 revision 并广播快照。
    fn set_state(&mut self, state: DeviceState) {
        if self.state == state {
            return;
        }
        self.state = state;
        self.revision = self.revision.next();
        let snapshot = self.snapshot();
        // 没有订阅者不是错误
        let _ = self.events.send(snapshot);
    }

    fn probe(&mut self) -> Result<Handshake> {
        match self.session.handshake() {
            Ok(handshake) => {
                self.info = Some(handshake.info.clone());
                self.layers = handshake.capabilities.layers;
                self.macro_capacity = handshake.capabilities.macro_capacity;
                self.capabilities = Some(handshake.capabilities.clone());
                self.set_state(DeviceState::Ready);
                Ok(handshake)
            }
            Err(error) => {
                self.set_state(DeviceState::Disconnected);
                Err(error)
            }
        }
    }

    fn write_sleep(&mut self, value: u8) -> Result<()> {
        if !self.state.can_start_write() {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始写事务",
                self.state
            )));
        }
        self.set_state(DeviceState::Servicing);

        let result = self.session.write_sleep(value).and_then(|()| {
            let readback = self.session.read_sleep()?;
            if readback == value {
                Ok(())
            } else {
                Err(Error::Protocol(format!(
                    "休眠时间读回 {readback}，写入 {value}"
                )))
            }
        });

        self.end_transaction();
        result
    }

    fn read_keymap(&mut self) -> Result<Keymap> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        let fast = self.session.via_protocol() >= 8;
        self.session
            .read_keymap(self.layers, MATRIX_ROWS, MATRIX_COLS, fast)
    }

    fn read_macros(&mut self) -> Result<Vec<u8>> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        self.session.read_macro_buffer(self.macro_capacity)
    }

    fn write_macros(&mut self, bytes: Vec<u8>) -> Result<bool> {
        if !self.state.can_start_write() {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始写事务",
                self.state
            )));
        }
        self.set_state(DeviceState::Servicing);
        let result = self
            .session
            .write_macro_buffer(&bytes, self.macro_capacity)
            .and_then(|()| {
                let readback = self.session.read_macro_buffer(self.macro_capacity)?;
                Ok(nut108_core::macros::readback_matches(
                    &bytes,
                    &readback,
                    self.macro_capacity,
                ))
            });
        self.end_transaction();
        result
    }

    fn write_layer(&mut self, layer: u8, keys: Vec<Keycode>) -> Result<Vec<KeyDiff>> {
        if !self.state.can_start_write() {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始写事务",
                self.state
            )));
        }
        if layer >= self.layers {
            return Err(Error::Protocol(format!(
                "层 {layer} 超出设备层数 {}",
                self.layers
            )));
        }
        self.set_state(DeviceState::Servicing);
        let fast = self.session.via_protocol() >= 8;
        let result =
            self.session
                .write_layer_verified(layer, &keys, MATRIX_ROWS, MATRIX_COLS, fast);
        self.end_transaction();
        result
    }

    fn fill_rgb_record(&mut self, record: u8, color: HsColor, save: bool) -> Result<usize> {
        self.transaction(|actor| {
            for cell in 0..nut108_core::rgb::CELLS_PER_RECORD {
                let (row, col) = nut108_core::rgb::cell_to_row_col(cell)?;
                actor.session.write_key_hs(record, row, col, color)?;
            }
            if save {
                actor.session.save_rgb_record()?;
            }
            let readback = actor.session.read_rgb_record(record)?;
            Ok(readback.iter().filter(|cell| **cell != color).count())
        })
    }

    /// 上色层能力检查：老固件没有 `0x2F`，直接报错让 UI 提示升级。
    fn ensure_paint_layer(&self) -> Result<()> {
        let capabilities = self
            .capabilities
            .as_ref()
            .ok_or_else(|| Error::DeviceBusy("设备尚未握手".into()))?;
        if !capabilities.supports_paint_layer {
            return Err(Error::Protocol(
                "固件不支持上色层（需要 69.2.0 及以上）".into(),
            ));
        }
        Ok(())
    }

    /// 写上色层。律动推流期间（`Servicing`）也允许写，actor 串行保证不会插进
    /// `0x24` → `0x2A` 的帧中间；写完后下一帧覆写即生效。
    fn apply_paint_layer(
        &mut self,
        mask: Vec<u8>,
        colors: Vec<HsColor>,
        enabled: bool,
    ) -> Result<()> {
        if !matches!(self.state, DeviceState::Ready | DeviceState::Servicing) {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        self.ensure_paint_layer()?;
        let result = self.session.apply_paint_layer(&mask, &colors, enabled);
        self.finish_paint_io(result)
    }

    /// 清空上色层，并把图层开关恢复到 `enabled`。
    fn clear_paint_layer(&mut self, enabled: bool) -> Result<()> {
        if !matches!(self.state, DeviceState::Ready | DeviceState::Servicing) {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        self.ensure_paint_layer()?;
        let result = self.session.clear_paint_layer(enabled);
        self.finish_paint_io(result)
    }

    /// 上色层写失败时若传输已死，立即收敛到断开并停推流（与帧推流一致），
    /// 避免快照停在 Ready 让 UI 误以为设备还在。
    fn finish_paint_io(&mut self, result: Result<()>) -> Result<()> {
        if result.is_err() && !self.session.is_alive() {
            self.streaming = None;
            self.set_state(DeviceState::Disconnected);
        }
        result
    }

    /// 通用写事务：进入 `Servicing`，执行，必然离开。
    fn transaction<R>(&mut self, action: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        if !self.state.can_start_write() {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始写事务",
                self.state
            )));
        }
        self.set_state(DeviceState::Servicing);
        let result = action(self);
        self.end_transaction();
        result
    }

    /// 应用整份方案：单次事务内按阶段执行并上报进度。
    fn apply_profile(
        &mut self,
        plan: ApplyPlan,
        progress: Sender<ApplyProgress>,
    ) -> Result<ApplyReport> {
        self.transaction(|actor| {
            let context = ApplyContext {
                macro_capacity: actor.macro_capacity,
                layers: actor.layers,
                rows: MATRIX_ROWS,
                cols: MATRIX_COLS,
                fast: actor.session.via_protocol() >= 8,
            };
            Ok(crate::apply::run(
                &mut actor.session,
                &plan,
                context,
                &progress,
            ))
        })
    }

    fn read_sleep(&mut self) -> Result<u8> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        self.session.read_sleep()
    }

    fn read_lighting(&mut self) -> Result<LightingState> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        self.session.read_lighting()
    }

    fn write_lighting(&mut self, state: LightingState, save: bool) -> Result<LightingState> {
        self.transaction(|actor| {
            actor.session.write_lighting(state, save)?;
            let readback = actor.session.read_lighting()?;
            // 固件会做量化/归一（实测亮度 127 读回 125、饱和度 0 读回 4），
            // 所以不能按严格相等判定；超出容差才算失败。
            let near = |a: u8, b: u8| a.abs_diff(b) <= 4;
            if readback.effect != state.effect
                || !near(readback.brightness, state.brightness)
                || !near(readback.speed, state.speed)
                || !near(readback.color.h, state.color.h)
                || !near(readback.color.s, state.color.s)
            {
                return Err(Error::Protocol(format!(
                    "灯效读回 {readback:?} 与写入 {state:?} 相差超出容差"
                )));
            }
            Ok(readback)
        })
    }

    fn read_rgb_record(&mut self, record: u8) -> Result<Vec<HsColor>> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        self.session.read_rgb_record(record)
    }

    fn write_rgb_cell(
        &mut self,
        record: u8,
        row: u8,
        col: u8,
        color: HsColor,
        save: bool,
    ) -> Result<HsColor> {
        self.transaction(|actor| {
            actor.session.write_key_hs(record, row, col, color)?;
            if save {
                actor.session.save_rgb_record()?;
            }
            let readback = actor.session.read_key_hs(record, row, col)?;
            if readback != color {
                return Err(Error::Protocol(format!(
                    "颜色读回 {readback:?} 与写入 {color:?} 不一致"
                )));
            }
            Ok(readback)
        })
    }

    /// 开始推流：`0x25` 接管 → 尝试 `0x29` compact → 进入长写事务状态。
    fn start_stream(&mut self, prefer_compact: bool) -> Result<StreamPlan> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能开始推流",
                self.state
            )));
        }
        let Some(capabilities) = self.capabilities.clone() else {
            return Err(Error::DeviceBusy("尚未握手".into()));
        };
        if capabilities.firmware_kind != FirmwareKind::SignalRgb {
            return Err(Error::Protocol(
                "当前固件不是 SignalRGB 分支，不能推流".into(),
            ));
        }
        self.session.enable_stream()?;

        let mut compact_confirmed = false;
        if prefer_compact && capabilities.supports_compact {
            match self.session.set_compact(true) {
                Ok(confirmed) => compact_confirmed = confirmed,
                // 老固件不认 0x29：超时/0xFE/0xFF 都按「不支持」回退，不中断。
                Err(Error::Timeout(_) | Error::Protocol(_)) => compact_confirmed = false,
                Err(error) => {
                    let _ = self.session.disable_stream();
                    return Err(error);
                }
            }
        }
        let plan = StreamPlan::from_capabilities(&capabilities, compact_confirmed);
        // 69.x 都认识 0x29：即使强制 full，也要显式关掉上次残留的 compact。
        // 老固件不认这个命令，不能发给它，否则错误帧会被下一帧误判。
        if plan.mode == StreamMode::Full && capabilities.supports_compact {
            let _ = self.session.set_compact(false);
        }
        self.streaming = Some(plan);
        self.set_state(DeviceState::Servicing);
        Ok(plan)
    }

    fn push_stream_frame(
        &mut self,
        colors: Vec<[u8; 3]>,
        levels: Option<[u8; ANCHOR_COUNT as usize]>,
    ) -> Result<usize> {
        let Some(plan) = self.streaming else {
            return Err(Error::DeviceBusy("推流尚未开始".into()));
        };
        if self.state != DeviceState::Servicing {
            return Err(Error::DeviceBusy(format!("当前状态 {:?}", self.state)));
        }
        if colors.len() != plan.mode.led_count() {
            return Err(Error::Protocol(format!(
                "{:?} 模式需要 {} 色，收到 {}",
                plan.mode,
                plan.mode.led_count(),
                colors.len()
            )));
        }
        let levels = if plan.levels { levels.as_ref() } else { None };
        match self
            .session
            .write_stream_frame(&colors, levels, plan.commit)
        {
            Ok(writes) => Ok(writes),
            Err(error) => {
                if !self.session.is_alive() {
                    self.streaming = None;
                    self.set_state(DeviceState::Disconnected);
                }
                Err(error)
            }
        }
    }

    fn stop_stream(&mut self) -> Result<()> {
        if self.streaming.is_none() {
            return Ok(());
        }
        self.streaming = None;
        let result = self.session.disable_stream();
        self.end_transaction();
        result
    }

    /// 方向键装饰灯脉冲（`0x2C`）。
    ///
    /// 不进 `Servicing`：它不改 EEPROM、不动灯效模式，只给外部灯控芯片发一个
    /// 50/100 ms 的 D2 脉冲 —— 与用户按住 `Fn+[` / `Fn+]` 等价。固件在脉冲
    /// 结束后才回响应，所以这条命令本身就要几十到一百毫秒。
    fn pulse_arrow_light(&mut self, action: ArrowLightAction) -> Result<()> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能发方向键装饰灯脉冲",
                self.state
            )));
        }
        let result = self.session.pulse_arrow_light(action);
        if !self.session.is_alive() {
            self.set_state(DeviceState::Disconnected);
        }
        result
    }

    /// 读设备状态（`0x2E`）。
    ///
    /// 只读一包，不进写事务。律动推流期间也允许：actor 的每帧（3×`0x24` +
    /// `0x2B` + `0x2A`）是一条命令，状态查询只会落在两帧之间 —— 否则律动一开
    /// 就是 `Servicing`，顶栏徽章会永远停在旧值。
    fn device_status(&mut self) -> Result<DeviceStatus> {
        let streaming = self.streaming.is_some();
        let usable =
            self.state == DeviceState::Ready || (self.state == DeviceState::Servicing && streaming);
        if !usable {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能查询设备状态",
                self.state
            )));
        }
        let result = self.session.device_status();
        if !self.session.is_alive() {
            self.set_state(DeviceState::Disconnected);
        }
        result
    }

    /// 读一段当前灯色（`0x2D`）。
    fn read_led_colors(&mut self, start: u8, count: u8) -> Result<Vec<[u8; 3]>> {
        self.ensure_color_read_idle()?;
        let result = self.session.read_led_colors(start, count);
        if !self.session.is_alive() {
            self.set_state(DeviceState::Disconnected);
        }
        result
    }

    /// 读全部 130 颗当前灯色（15 包）。
    ///
    /// `window > 1` 时为流水线：先把最多 `window` 个查询发出去再按序收，
    /// 省掉每包的等待往返。只读预览用，律动推流期间会被拒绝。
    fn read_all_led_colors(&mut self, window: usize) -> Result<Vec<[u8; 3]>> {
        self.ensure_color_read_idle()?;
        let result = if window <= 1 {
            self.session.read_all_led_colors()
        } else {
            self.session.read_all_led_colors_pipelined(window)
        };
        if !self.session.is_alive() {
            self.set_state(DeviceState::Disconnected);
        }
        result
    }

    /// 读色的前置条件：设备就绪且没在推流。
    ///
    /// 律动期间读 130 颗要 15 个往返（2.4G 约 305 ms），会把推流节奏拉出一个
    /// 明显空档 —— 固件协议里已经写明「不要在 30 fps 推流路径里读色」。
    fn ensure_color_read_idle(&self) -> Result<()> {
        if self.state != DeviceState::Ready {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不能读当前灯色",
                self.state
            )));
        }
        if self.streaming.is_some() {
            return Err(Error::DeviceBusy(
                "律动推流中不能读当前灯色，请先停止律动".into(),
            ));
        }
        Ok(())
    }

    /// 写事务唯一出口。
    fn end_transaction(&mut self) {
        let next = if self.session.is_alive() {
            DeviceState::Ready
        } else {
            DeviceState::Disconnected
        };
        self.set_state(next);
    }

    /// 空闲节拍：断连时尝试重连，连接正常时按需发只读心跳。
    ///
    /// 只在有 `reopen` 的长驻连接里被调用；`Servicing` 期间线程被写事务占着，
    /// 天然不会插进来 —— 这是「重连不打断写事务」的结构性保证。
    fn tick(&mut self) {
        match self.state {
            DeviceState::Disconnected => {
                // 设备还没插回来是常态，失败不改变状态、不推进 revision，
                // 否则 GUI 每秒都会收到一条无意义事件。
                let _ = self.try_reconnect();
            }
            DeviceState::Ready => {
                if let Some(interval) = self.policy.heartbeat
                    && self.last_heartbeat.elapsed() >= interval
                {
                    self.heartbeat();
                }
            }
            DeviceState::Connecting | DeviceState::Servicing => {}
        }
    }

    /// 只读心跳：确认设备还在。
    ///
    /// 只有**传输层**错误才判定掉线。超时可能只是官方页面把响应读走了
    /// （WebHID 与 hidapi 共用同一个输入报告队列），误判会让 GUI 在页面
    /// 打开时反复闪断，所以超时与协议错误一律保持 `Ready`。
    fn heartbeat(&mut self) {
        self.last_heartbeat = Instant::now();
        let probe = [ViaCommand::GetProtocolVersion.code()];
        if let Err(Error::Transport(_)) = self.session.transact(&probe, HEARTBEAT_TIMEOUT_MS) {
            self.set_state(DeviceState::Disconnected);
        }
    }

    /// 重开设备并重新握手。
    ///
    /// 只做握手（纯读），**不重放任何写**：掉线时那次写事务已经以错误结束，
    /// 用户看到的是「写入失败」，自动补写会让状态更难解释。
    fn try_reconnect(&mut self) -> Result<Handshake> {
        if self.state != DeviceState::Disconnected {
            return Err(Error::DeviceBusy(format!(
                "当前状态 {:?}，不需要重连",
                self.state
            )));
        }
        let Some(reopen) = self.reopen.as_mut() else {
            return Err(Error::Transport("该连接不支持自动重连".into()));
        };
        let transport = reopen()?;
        self.set_state(DeviceState::Connecting);
        self.session.replace_transport(transport);
        self.probe()
    }

    /// 跑命令循环；返回即 actor 退出。
    ///
    /// 不支持重连的连接走阻塞 `recv`，空闲时零唤醒；支持重连的走
    /// `recv_timeout`，用超时驱动 [`Self::tick`]。
    fn drive(&mut self, rx: Receiver<Request>) {
        let Some(interval) = self.reopen.as_ref().map(|_| self.policy.poll_interval) else {
            while let Ok(request) = rx.recv() {
                if !self.handle(request) {
                    break;
                }
            }
            return;
        };
        loop {
            match rx.recv_timeout(interval) {
                Ok(request) => {
                    if !self.handle(request) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    /// 返回 `false` 表示收到 Shutdown。
    fn handle(&mut self, request: Request) -> bool {
        match request {
            Request::Probe(reply) => {
                let _ = reply.send(self.probe());
            }
            Request::Snapshot(reply) => {
                let _ = reply.send(self.snapshot());
            }
            Request::WriteSleep { value, reply } => {
                let _ = reply.send(self.write_sleep(value));
            }
            Request::Raw {
                label,
                bytes,
                reply,
            } => {
                let result = self
                    .session
                    .raw_transact(&bytes, nut108_core::protocol::DEFAULT_TIMEOUT_MS)
                    .map_err(|error| Error::Protocol(format!("原始命令 {label} 失败: {error}")));
                let _ = reply.send(result);
            }
            Request::ReadSleep(reply) => {
                let _ = reply.send(self.read_sleep());
            }
            Request::ReadLighting(reply) => {
                let _ = reply.send(self.read_lighting());
            }
            Request::WriteLighting { state, save, reply } => {
                let _ = reply.send(self.write_lighting(state, save));
            }
            Request::ReadRgbRecord { record, reply } => {
                let _ = reply.send(self.read_rgb_record(record));
            }
            Request::WriteRgbCell {
                record,
                row,
                col,
                color,
                save,
                reply,
            } => {
                let _ = reply.send(self.write_rgb_cell(record, row, col, color, save));
            }
            Request::FillRgbRecord {
                record,
                color,
                save,
                reply,
            } => {
                let _ = reply.send(self.fill_rgb_record(record, color, save));
            }
            Request::ApplyPaintLayer {
                mask,
                colors,
                enabled,
                reply,
            } => {
                let _ = reply.send(self.apply_paint_layer(mask, colors, enabled));
            }
            Request::ClearPaintLayer { enabled, reply } => {
                let _ = reply.send(self.clear_paint_layer(enabled));
            }
            Request::ReadMacros(reply) => {
                let _ = reply.send(self.read_macros());
            }
            Request::WriteMacros { bytes, reply } => {
                let _ = reply.send(self.write_macros(bytes));
            }
            Request::ReadKeymap(reply) => {
                let _ = reply.send(self.read_keymap());
            }
            Request::WriteLayer { layer, keys, reply } => {
                let _ = reply.send(self.write_layer(layer, keys));
            }
            Request::ApplyProfile {
                plan,
                progress,
                reply,
            } => {
                let _ = reply.send(self.apply_profile(plan, progress));
            }
            Request::StartStream {
                prefer_compact,
                reply,
            } => {
                let _ = reply.send(self.start_stream(prefer_compact));
            }
            Request::StreamFrame {
                colors,
                levels,
                reply,
            } => {
                let _ = reply.send(self.push_stream_frame(colors, levels));
            }
            Request::StopStream(reply) => {
                let _ = reply.send(self.stop_stream());
            }
            Request::PulseArrowLight { action, reply } => {
                let _ = reply.send(self.pulse_arrow_light(action));
            }
            Request::DeviceStatus(reply) => {
                let _ = reply.send(self.device_status());
            }
            Request::ReadLedColors {
                start,
                count,
                reply,
            } => {
                let _ = reply.send(self.read_led_colors(start, count));
            }
            Request::ReadAllLedColors(reply) => {
                let _ = reply.send(self.read_all_led_colors(1));
            }
            Request::ReadAllLedColorsPipelined { window, reply } => {
                let _ = reply.send(self.read_all_led_colors(usize::from(window)));
            }
            Request::Capabilities(reply) => {
                let _ = reply.send(Ok(self.capabilities.clone()));
            }
            Request::Reconnect(reply) => {
                let _ = reply.send(self.try_reconnect());
            }
            Request::Shutdown(reply) => {
                let _ = self.stop_stream();
                let _ = reply.send(());
                return false;
            }
        }
        true
    }
}

/// 前端/CLI 持有的客户端句柄。
///
/// `Clone` 共享同一个命令发送端，**不复制事件接收器**：事件仍归原句柄所有，
/// 后台任务（如律动线程）只发命令，不参与状态事件消费。
///
/// 发送端用 `Arc` 包一层，是为了让 `Drop` 只在**最后一个**句柄消失时才发
/// `Shutdown`。否则律动线程结束时它的 client 克隆会直接把 GUI 正在用的 actor
/// 关掉，后续命令报「actor 已退出」。
#[derive(Debug)]
pub struct RuntimeClient {
    tx: Arc<Sender<Request>>,
    /// 状态事件接收器；GUI 用 [`Self::take_events`] 交给转发线程后为 `None`。
    events: Option<Receiver<Snapshot>>,
}

impl Clone for RuntimeClient {
    fn clone(&self) -> Self {
        Self {
            tx: Arc::clone(&self.tx),
            events: None,
        }
    }
}

impl RuntimeClient {
    /// 在一个专用线程里跑 actor（传输是 `Send`，不要求 `Sync`）。
    ///
    /// 这条连接**不支持自动重连**：CLI 每个命令都是新进程，恢复靠重新运行即可。
    /// 长驻进程请用 [`Self::spawn_reconnecting`]。
    #[must_use]
    pub fn spawn<T: HidTransport + 'static>(transport: T) -> (Self, JoinHandle<()>) {
        let (tx, rx) = channel::<Request>();
        let (event_tx, event_rx) = channel::<Snapshot>();

        let handle = thread::spawn(move || {
            let mut actor = Actor::new(
                Session::new(transport),
                None,
                ReconnectPolicy::on_demand(),
                event_tx,
            );
            actor.drive(rx);
        });

        (
            Self {
                tx: Arc::new(tx),
                events: Some(event_rx),
            },
            handle,
        )
    }

    /// 起一个可自动重连的 actor：先用 `provider` 打开一次设备。
    ///
    /// 之后拔线由心跳/传输错误推到 `Disconnected`，actor 在空闲节拍里
    /// 自行重开设备并重新握手（不重放写）。打开失败直接返回错误，
    /// 不会留下孤儿线程。
    pub fn spawn_reconnecting<P>(
        mut provider: P,
        policy: ReconnectPolicy,
    ) -> Result<(Self, JoinHandle<()>)>
    where
        P: TransportProvider + 'static,
        P::Transport: 'static,
    {
        // 0 间隔会让 actor 空转变忙轮询；这里兜底到 1 ms
        let one_ms = Duration::from_millis(1);
        let policy = ReconnectPolicy {
            poll_interval: policy.poll_interval.max(one_ms),
            heartbeat: policy.heartbeat.map(|interval| interval.max(one_ms)),
        };
        let transport = provider.open()?;
        let (tx, rx) = channel::<Request>();
        let (event_tx, event_rx) = channel::<Snapshot>();

        let handle = thread::spawn(move || {
            let reopen: OpenFn<P::Transport> = Box::new(move || provider.open());
            let mut actor = Actor::new(Session::new(transport), Some(reopen), policy, event_tx);
            actor.drive(rx);
        });

        Ok((
            Self {
                tx: Arc::new(tx),
                events: Some(event_rx),
            },
            handle,
        ))
    }

    fn call<R>(&self, build: impl FnOnce(Sender<Result<R>>) -> Request) -> Result<R> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(build(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 握手并返回结果。
    pub fn probe(&self) -> Result<Handshake> {
        self.call(Request::Probe)
    }

    /// 取快照。
    pub fn snapshot(&self) -> Result<Snapshot> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::Snapshot(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))
    }

    /// 写休眠时间（完整写事务，含读回校验）。
    pub fn write_sleep(&self, value: u8) -> Result<()> {
        self.call(|reply| Request::WriteSleep { value, reply })
    }

    /// 读全部层键位。
    pub fn read_keymap(&self) -> Result<Keymap> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::ReadKeymap(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 读休眠时间（分钟）。
    pub fn read_sleep(&self) -> Result<u8> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::ReadSleep(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 读灯效状态。
    pub fn read_lighting(&self) -> Result<LightingState> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::ReadLighting(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 写灯效状态并读回。
    pub fn write_lighting(&self, state: LightingState, save: bool) -> Result<LightingState> {
        self.call(|reply| Request::WriteLighting { state, save, reply })
    }

    /// 读一个 RGB 记录。
    pub fn read_rgb_record(&self, record: u8) -> Result<Vec<HsColor>> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::ReadRgbRecord {
                record,
                reply: reply_tx,
            })
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 写单格颜色并读回（只允许固件渲染用的记录 0）。
    pub fn write_rgb_cell(
        &self,
        record: u8,
        row: u8,
        col: u8,
        color: HsColor,
        save: bool,
    ) -> Result<HsColor> {
        self.call(|reply| Request::WriteRgbCell {
            record,
            row,
            col,
            color,
            save,
            reply,
        })
    }

    /// 用同一颜色填满一个记录，返回读回不一致的格数。
    pub fn fill_rgb_record(&self, record: u8, color: HsColor, save: bool) -> Result<usize> {
        self.call(|reply| Request::FillRgbRecord {
            record,
            color,
            save,
            reply,
        })
    }

    /// 写入上色层（固件 69.2.0 起）。
    pub fn apply_paint_layer(
        &self,
        mask: Vec<u8>,
        colors: Vec<HsColor>,
        enabled: bool,
    ) -> Result<()> {
        self.call(|reply| Request::ApplyPaintLayer {
            mask,
            colors,
            enabled,
            reply,
        })
    }

    /// 清空上色层，并把图层开关恢复到 `enabled`。
    pub fn clear_paint_layer(&self, enabled: bool) -> Result<()> {
        self.call(|reply| Request::ClearPaintLayer { enabled, reply })
    }

    /// 发一帧原始命令并返回完整响应（排查用）。
    pub fn raw(&self, label: String, bytes: Vec<u8>) -> Result<Vec<u8>> {
        self.call(|reply| Request::Raw {
            label,
            bytes,
            reply,
        })
    }

    /// 读原始宏缓冲（含末尾补零）。
    pub fn read_macros(&self) -> Result<Vec<u8>> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(Request::ReadMacros(reply_tx))
            .map_err(|_| Error::Transport("actor 已退出".into()))?;
        reply_rx
            .recv()
            .map_err(|_| Error::Transport("actor 未回执".into()))?
    }

    /// 写宏缓冲并读回；`Ok(true)` 表示一致。
    pub fn write_macros(&self, bytes: Vec<u8>) -> Result<bool> {
        self.call(|reply| Request::WriteMacros { bytes, reply })
    }

    /// 写一层键位并读回；返回差异（空 = 一致）。
    pub fn write_layer(&self, layer: u8, keys: Vec<Keycode>) -> Result<Vec<KeyDiff>> {
        self.call(|reply| Request::WriteLayer { layer, keys, reply })
    }

    /// 应用整份方案；进度通过 `progress` 回调，返回逐阶段结果。
    pub fn apply_profile(
        &self,
        plan: ApplyPlan,
        progress: Sender<ApplyProgress>,
    ) -> Result<ApplyReport> {
        self.call(|reply| Request::ApplyProfile {
            plan,
            progress,
            reply,
        })
    }

    /// 开始律动推流，返回实际采用的模式。
    pub fn start_stream(&self, prefer_compact: bool) -> Result<StreamPlan> {
        self.call(|reply| Request::StartStream {
            prefer_compact,
            reply,
        })
    }

    /// 写一帧律动颜色，返回实际发出的 HID 帧数。
    pub fn stream_frame(
        &self,
        colors: Vec<[u8; 3]>,
        levels: Option<[u8; ANCHOR_COUNT as usize]>,
    ) -> Result<usize> {
        self.call(|reply| Request::StreamFrame {
            colors,
            levels,
            reply,
        })
    }

    /// 停止推流并交还固件灯效。
    pub fn stop_stream(&self) -> Result<()> {
        self.call(Request::StopStream)
    }

    /// 发一次方向键装饰灯脉冲（固件 69.0.3 起支持）。
    pub fn pulse_arrow_light(&self, action: ArrowLightAction) -> Result<()> {
        self.call(|reply| Request::PulseArrowLight { action, reply })
    }

    /// 读设备状态（`0x2E`，固件 69.1.0 起）。
    pub fn device_status(&self) -> Result<DeviceStatus> {
        self.call(Request::DeviceStatus)
    }

    /// 读一段当前灯色（`0x2D`，单包最多 9 颗，只读预览）。
    pub fn read_led_colors(&self, start: u8, count: u8) -> Result<Vec<[u8; 3]>> {
        self.call(|reply| Request::ReadLedColors {
            start,
            count,
            reply,
        })
    }

    /// 读全部 130 颗当前灯色（15 包；律动运行时会被拒绝）。
    pub fn read_all_led_colors(&self) -> Result<Vec<[u8; 3]>> {
        self.call(Request::ReadAllLedColors)
    }

    /// 读全部 130 颗当前灯色，允许先发后收（实时预览按帧率取用）。
    ///
    /// `window` 是在途未完成包上限，1 与 [`Self::read_all_led_colors`] 等价。
    pub fn read_all_led_colors_pipelined(&self, window: u8) -> Result<Vec<[u8; 3]>> {
        self.call(|reply| Request::ReadAllLedColorsPipelined { window, reply })
    }

    /// 取当前能力集合；未握手或已断开时为 `None`。
    ///
    /// 不重新握手：直接读 actor 里握手时缓存的那一份，UI 的开关据此渲染。
    pub fn capabilities(&self) -> Result<Option<DeviceCapabilities>> {
        self.call(Request::Capabilities)
    }

    /// 非阻塞取一条状态事件。
    #[must_use]
    pub fn try_event(&self) -> Option<Snapshot> {
        self.events.as_ref()?.try_recv().ok()
    }

    /// 阻塞等一条状态事件；超时返回 `None`。
    #[must_use]
    pub fn wait_event(&self, timeout: Duration) -> Option<Snapshot> {
        self.events.as_ref()?.recv_timeout(timeout).ok()
    }

    /// 把事件接收器交出去（GUI 用专用线程转发成 Tauri 事件）。
    ///
    /// 取走之后本句柄的 [`Self::try_event`] / [`Self::wait_event`] 永远返回 `None`；
    /// 事件只有一个消费者，避免两处抢读导致状态丢帧。
    pub fn take_events(&mut self) -> Option<Receiver<Snapshot>> {
        self.events.take()
    }

    /// 立刻尝试重连（只在 `Disconnected` 时有效）；返回新的握手结果。
    pub fn reconnect(&self) -> Result<Handshake> {
        self.call(Request::Reconnect)
    }
}

impl Drop for RuntimeClient {
    fn drop(&mut self) {
        // 只有最后一个句柄消失才关 actor。律动线程会在结束时丢掉自己的克隆，
        // 那不该影响 GUI 里仍活着的会话。
        if Arc::strong_count(&self.tx) != 1 {
            return;
        }
        let (reply_tx, _reply_rx) = channel();
        let _ = self.tx.send(Request::Shutdown(reply_tx));
    }
}
