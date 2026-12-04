//! 采集块 → 单声道 → 重采样 → 21 段分析。

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Async, FixedAsync, PolynomialDegree, Resampler};

use crate::analysis::{Analyzer, AudioConfig, Frame};
use crate::{AudioError, Result, SAMPLE_RATE};

/// 一块系统音频。WASAPI 回环输出交错的 f32。
pub trait Capture {
    /// 原生采样率。
    fn sample_rate(&self) -> u32;
    /// 声道数。
    fn channels(&self) -> u16;
    /// 设备描述，用于日志与 UI。
    fn description(&self) -> String;
    /// 读一块交错样本；没有数据时返回空 Vec。
    fn read_block(&mut self) -> Result<Vec<f32>>;
}

/// 实时处理器。测试可直接用 [`Processor::push_interleaved`] 喂固定 PCM。
pub struct Processor {
    analyzer: Analyzer,
    channels: usize,
    resampler: Option<StreamResampler>,
}

impl std::fmt::Debug for Processor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Processor")
            .field("channels", &self.channels)
            .field("resampling", &self.resampler.is_some())
            .finish_non_exhaustive()
    }
}

impl Processor {
    /// 按采集格式创建。非 48 kHz 时用 rubato 多项式异步重采样。
    pub fn new(sample_rate: u32, channels: u16, config: AudioConfig) -> Result<Self> {
        if channels == 0 {
            return Err(AudioError::Config("声道数不能为 0".into()));
        }
        if sample_rate == 0 {
            return Err(AudioError::Config("采样率不能为 0".into()));
        }
        let resampler = if sample_rate == SAMPLE_RATE {
            None
        } else {
            Some(StreamResampler::new(sample_rate, config.hop_size())?)
        };
        Ok(Self {
            analyzer: Analyzer::new(config),
            channels: usize::from(channels),
            resampler,
        })
    }

    /// 喂交错 PCM，返回凑满 hop 的帧。
    pub fn push_interleaved(&mut self, samples: &[f32]) -> Result<Vec<Frame>> {
        if samples.is_empty() {
            return Ok(Vec::new());
        }
        let frames = samples.len() / self.channels;
        let mut mono = Vec::with_capacity(frames);
        for frame in samples.chunks_exact(self.channels) {
            let sum: f32 = frame.iter().sum();
            mono.push(sum / self.channels as f32);
        }
        let mono = match &mut self.resampler {
            Some(resampler) => resampler.push(&mono)?,
            None => mono,
        };
        Ok(self.analyzer.push_mono(&mono))
    }
}

/// rubato 5.1 的固定输出块重采样器。
struct StreamResampler {
    inner: Async<f32>,
    pending: Vec<f32>,
    /// 输出块复用缓冲：每次迭代只 clear + resize，不重新分配。
    chunk: Vec<f32>,
}

impl StreamResampler {
    fn new(input_rate: u32, output_chunk: usize) -> Result<Self> {
        let ratio = SAMPLE_RATE as f64 / f64::from(input_rate);
        let inner = Async::<f32>::new_poly(
            ratio,
            1.1,
            PolynomialDegree::Septic,
            output_chunk,
            1,
            FixedAsync::Output,
        )
        .map_err(|error| AudioError::Resample(error.to_string()))?;
        Ok(Self {
            inner,
            pending: Vec::with_capacity(output_chunk * 2),
            chunk: Vec::new(),
        })
    }

    fn push(&mut self, mono: &[f32]) -> Result<Vec<f32>> {
        self.pending.extend_from_slice(mono);
        let mut output = Vec::with_capacity(self.pending.len() + 256);
        loop {
            let needed = self.inner.input_frames_next();
            if self.pending.len() < needed {
                break;
            }
            let input = InterleavedSlice::new(&self.pending[..needed], 1, needed)
                .map_err(|error| AudioError::Resample(error.to_string()))?;
            let capacity = self.inner.output_frames_next();
            self.chunk.clear();
            self.chunk.resize(capacity, 0.0);
            let mut adapter = InterleavedSlice::new_mut(&mut self.chunk, 1, capacity)
                .map_err(|error| AudioError::Resample(error.to_string()))?;
            let (_, produced) = self
                .inner
                .process_into_buffer(&input, &mut adapter, None)
                .map_err(|error| AudioError::Resample(error.to_string()))?;
            output.extend_from_slice(&self.chunk[..produced]);
            self.pending.drain(..needed);
        }
        Ok(output)
    }
}
