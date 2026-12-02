//! Windows 系统输出回环。采集逻辑参考 `wasapi-rs` 官方 `loopback`/`record`
//! 示例：在 Render 端点上用 `Direction::Capture` 打开共享流，即 WASAPI loopback。

use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode,
    WaveFormat, initialize_mta,
};

use crate::engine::Capture;
use crate::{AudioError, Result};

/// 律动页设备下拉项；`id` 是 WASAPI 端点 ID，`name` 是友好名。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    /// 友好名，传给 [`WasapiLoopback::open`] 按名字精确匹配。
    pub name: String,
    /// 端点 ID，用于判断是否跟随系统默认输出。
    pub id: String,
    /// 当前是否为系统默认输出。
    pub is_default: bool,
}

/// 默认输出设备的回环采集。
pub struct WasapiLoopback {
    client: AudioClient,
    capture: AudioCaptureClient,
    blockalign: usize,
    sample_rate: u32,
    channels: u16,
    name: String,
    device_id: String,
    buffer: Vec<u8>,
}

impl std::fmt::Debug for WasapiLoopback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WasapiLoopback")
            .field("name", &self.name)
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .finish_non_exhaustive()
    }
}

impl WasapiLoopback {
    /// 打开默认输出设备，或按友好名精确匹配一个输出设备。
    pub fn open(device_name: Option<&str>) -> Result<Self> {
        let _ = initialize_mta();
        let enumerator = DeviceEnumerator::new()
            .map_err(|error| AudioError::Capture(format!("初始化 WASAPI 失败: {error}")))?;
        let device = match device_name {
            Some(name) => {
                let collection = enumerator
                    .get_device_collection(Direction::Render)
                    .map_err(|error| AudioError::Capture(error.to_string()))?;
                let mut found = None;
                for device in &collection {
                    let device = device.map_err(|error| AudioError::Capture(error.to_string()))?;
                    if device
                        .get_friendlyname()
                        .is_ok_and(|friendly| friendly == name)
                    {
                        found = Some(device);
                        break;
                    }
                }
                found.ok_or_else(|| AudioError::DeviceNotFound(name.to_string()))?
            }
            None => enumerator
                .get_default_device(Direction::Render)
                .map_err(|error| AudioError::Capture(format!("没有默认输出设备: {error}")))?,
        };
        let name = device
            .get_friendlyname()
            .unwrap_or_else(|_| "默认输出".into());
        let device_id = device
            .get_id()
            .map_err(|error| AudioError::Capture(format!("读取输出设备 ID 失败: {error}")))?;
        let mix = device
            .get_iaudioclient()
            .and_then(|client| client.get_mixformat())
            .map_err(|error| AudioError::Capture(format!("读取混音格式失败: {error}")))?;
        let sample_rate = mix.get_samplespersec();
        let channels = mix.get_nchannels();
        // 统一请求 32-bit float、原采样率；采样率交给 rubato，格式交给 WASAPI。
        let desired = WaveFormat::new(
            32,
            32,
            SampleType::Float,
            sample_rate as usize,
            channels as usize,
            None,
        );
        let mut client = device
            .get_iaudioclient()
            .map_err(|error| AudioError::Capture(error.to_string()))?;
        let (default_period, _) = client
            .get_device_period()
            .map_err(|error| AudioError::Capture(error.to_string()))?;
        client
            .initialize_client(
                &desired,
                Direction::Capture,
                StreamMode::PollingShared {
                    autoconvert: true,
                    // 默认周期只有 ~10 ms，调试构建里一次 FFT/调度抖动就会覆盖丢包。
                    // 50 ms 足够吸收抖动，又把律动延迟压在可感知阈值附近。
                    buffer_duration_hns: default_period.max(500_000),
                },
                None,
            )
            .map_err(|error| AudioError::Capture(format!("打开回环流失败: {error}")))?;
        let capture = client
            .get_audiocaptureclient()
            .map_err(|error| AudioError::Capture(error.to_string()))?;
        client
            .start_stream()
            .map_err(|error| AudioError::Capture(format!("启动回环流失败: {error}")))?;
        Ok(Self {
            client,
            capture,
            blockalign: desired.get_blockalign() as usize,
            sample_rate,
            channels,
            name,
            device_id,
            buffer: Vec::new(),
        })
    }

    /// 当前采集的输出端点 ID。Windows 输出切换后它与默认端点不再相同。
    #[must_use]
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// 当前系统默认输出端点 ID。
    pub fn default_render_device_id() -> Result<String> {
        let _ = initialize_mta();
        let enumerator = DeviceEnumerator::new()
            .map_err(|error| AudioError::Capture(format!("初始化 WASAPI 失败: {error}")))?;
        let device = enumerator
            .get_default_device(Direction::Render)
            .map_err(|error| AudioError::Capture(format!("没有默认输出设备: {error}")))?;
        device
            .get_id()
            .map_err(|error| AudioError::Capture(format!("读取默认输出设备 ID 失败: {error}")))
    }

    /// 枚举可选的输出回环设备；默认输出排第一并打标。
    pub fn list_render_devices() -> Result<Vec<AudioDeviceInfo>> {
        let _ = initialize_mta();
        let enumerator = DeviceEnumerator::new()
            .map_err(|error| AudioError::Capture(format!("初始化 WASAPI 失败: {error}")))?;
        let default_id = enumerator
            .get_default_device(Direction::Render)
            .ok()
            .and_then(|device| device.get_id().ok());
        let collection = enumerator
            .get_device_collection(Direction::Render)
            .map_err(|error| AudioError::Capture(error.to_string()))?;
        let mut devices = Vec::new();
        for device in &collection {
            let device = device.map_err(|error| AudioError::Capture(error.to_string()))?;
            let name = device
                .get_friendlyname()
                .unwrap_or_else(|_| "未知输出设备".into());
            let id = device
                .get_id()
                .map_err(|error| AudioError::Capture(format!("读取输出设备 ID 失败: {error}")))?;
            devices.push(AudioDeviceInfo {
                name,
                is_default: default_id.as_deref() == Some(id.as_str()),
                id,
            });
        }
        devices.sort_by(|left, right| {
            right
                .is_default
                .cmp(&left.is_default)
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(devices)
    }
}

impl Capture for WasapiLoopback {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn description(&self) -> String {
        format!(
            "{}（{} Hz / {} ch）",
            self.name, self.sample_rate, self.channels
        )
    }

    fn read_block(&mut self) -> Result<Vec<f32>> {
        let mut samples = Vec::new();
        loop {
            let frames = self
                .capture
                .get_next_packet_size()
                .map_err(|error| AudioError::Capture(format!("读取回环包长失败: {error}")))?;
            let Some(frames) = frames else { break };
            if frames == 0 {
                break;
            }
            let bytes = frames as usize * self.blockalign;
            if self.buffer.len() < bytes {
                self.buffer.resize(bytes, 0);
            }
            let (read_frames, _) = self
                .capture
                .read_from_device(&mut self.buffer[..bytes])
                .map_err(|error| AudioError::Capture(format!("读取回环数据失败: {error}")))?;
            let read_bytes = read_frames as usize * self.blockalign;
            samples.extend(
                self.buffer[..read_bytes]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|bytes| f32::from_le_bytes(*bytes)),
            );
        }
        if samples.is_empty() {
            // PollingShared 没有事件可等；短睡避免 30 fps 循环空转烧 CPU。
            thread::sleep(Duration::from_millis(4));
        }
        Ok(samples)
    }
}

impl Drop for WasapiLoopback {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}
