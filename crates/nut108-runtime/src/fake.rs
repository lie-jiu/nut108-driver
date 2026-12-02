//! 脚本化 fake 传输：让 M1a 在没有硬件的情况下跑完全部协议分支。
//!
//! 每个 `write` 消费脚本里的一步，`read` 把这一步的结果交出去。
//! 脚本用尽后读操作返回超时 —— 多读一帧就是 bug，测试会立刻暴露。

use std::collections::VecDeque;

use nut108_core::error::{Error, Result};
use nut108_core::protocol::{REPORT_SIZE, WRITE_SIZE};
use nut108_core::transport::{HidTransport, TransportInfo, TransportProvider};

/// 一次读的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// 正常 32 字节响应。
    Response(Vec<u8>),
    /// 短帧/长帧，用来测长度校验。
    Malformed(Vec<u8>),
    /// 超时。
    Timeout,
    /// 传输层错误（模拟拔线）。
    TransportError(String),
}

impl Step {
    /// 构造一个 32 字节响应：`response[0] = cmd`，其余按 `fields` 填。
    #[must_use]
    pub fn response(cmd: u8, fields: &[(usize, u8)]) -> Self {
        let mut bytes = vec![0u8; REPORT_SIZE];
        bytes[0] = cmd;
        for (index, value) in fields {
            if let Some(slot) = bytes.get_mut(*index) {
                *slot = *value;
            }
        }
        Self::Response(bytes)
    }
}

/// 按脚本应答的假设备。
#[derive(Debug)]
pub struct ScriptedTransport {
    info: TransportInfo,
    script: VecDeque<Step>,
    written: Vec<[u8; WRITE_SIZE]>,
    /// 已发出、未读走的响应。用队列而不是单槽：先发后收（流水线）时同一个
    /// 写序列里会有多包在途，单槽会被后一次 `write` 覆盖成错误的回包。
    pending: VecDeque<Step>,
}

impl ScriptedTransport {
    /// 新建。
    #[must_use]
    pub fn new(script: impl IntoIterator<Item = Step>) -> Self {
        Self {
            info: TransportInfo::new("fake://nut108", "NUT108 (fake)", 0x342D, 0xE554, 1),
            script: script.into_iter().collect(),
            written: Vec::new(),
            pending: VecDeque::new(),
        }
    }

    /// 带产品名的新建：重连测试用它区分「换了个句柄」。
    #[must_use]
    pub fn with_product_name(name: &str, script: impl IntoIterator<Item = Step>) -> Self {
        let mut transport = Self::new(script);
        transport.info.product_name = name.to_string();
        transport
    }

    /// 已收到的写帧。
    #[must_use]
    pub fn written(&self) -> &[[u8; WRITE_SIZE]] {
        &self.written
    }

    /// 还剩多少步没消费。
    #[must_use]
    pub fn remaining_steps(&self) -> usize {
        self.script.len()
    }
}

impl HidTransport for ScriptedTransport {
    fn info(&self) -> &TransportInfo {
        &self.info
    }

    fn write(&mut self, frame: &[u8; WRITE_SIZE]) -> Result<()> {
        self.written.push(*frame);
        if let Some(step) = self.script.pop_front() {
            if matches!(step, Step::TransportError(_)) {
                return Err(Error::Transport(match &step {
                    Step::TransportError(message) => message.clone(),
                    _ => unreachable!(),
                }));
            }
            self.pending.push_back(step);
        }
        Ok(())
    }

    fn read(&mut self, timeout_ms: u64) -> Result<Vec<u8>> {
        match self.pending.pop_front() {
            Some(Step::Response(bytes)) | Some(Step::Malformed(bytes)) => Ok(bytes),
            Some(Step::Timeout) | None => Err(Error::Timeout(timeout_ms)),
            Some(Step::TransportError(message)) => Err(Error::Transport(message)),
        }
    }
}

/// 一次「打开设备」的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenStep {
    /// 打开成功，并给出这个句柄的应答脚本。
    Device {
        /// 产品名，用来在快照里区分第几次打开。
        product_name: String,
        /// 该句柄的读写脚本。
        script: Vec<Step>,
    },
    /// 打开失败（设备未插入 / 被占用 / 路径失效）。
    Unavailable(String),
}

impl OpenStep {
    /// 打开成功，产品名固定。
    #[must_use]
    pub fn device(script: impl IntoIterator<Item = Step>) -> Self {
        Self::Device {
            product_name: "NUT108 (fake)".into(),
            script: script.into_iter().collect(),
        }
    }

    /// 打开一个带产品名的句柄。
    #[must_use]
    pub fn named(product_name: &str, script: impl IntoIterator<Item = Step>) -> Self {
        Self::Device {
            product_name: product_name.into(),
            script: script.into_iter().collect(),
        }
    }

    /// 打开失败。
    #[must_use]
    pub fn unavailable(reason: &str) -> Self {
        Self::Unavailable(reason.into())
    }
}

/// 按脚本「重新打开设备」的假来源。
///
/// 脚本用尽后一律返回失败，等价于设备一直没插回来 —— 这样长时间轮询的
/// 用例不会因为脚本耗尽而意外成功。
#[derive(Debug)]
pub struct ScriptedProvider {
    steps: VecDeque<OpenStep>,
    opened: usize,
}

impl ScriptedProvider {
    /// 新建。
    #[must_use]
    pub fn new(steps: impl IntoIterator<Item = OpenStep>) -> Self {
        Self {
            steps: steps.into_iter().collect(),
            opened: 0,
        }
    }

    /// 成功打开过几次。
    #[must_use]
    pub fn opened(&self) -> usize {
        self.opened
    }
}

impl TransportProvider for ScriptedProvider {
    type Transport = ScriptedTransport;

    fn open(&mut self) -> Result<Self::Transport> {
        match self.steps.pop_front() {
            Some(OpenStep::Device {
                product_name,
                script,
            }) => {
                self.opened += 1;
                Ok(ScriptedTransport::with_product_name(&product_name, script))
            }
            Some(OpenStep::Unavailable(reason)) => Err(Error::Transport(reason)),
            None => Err(Error::Transport("设备未就绪（脚本已用尽）".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_builder_fills_command_and_fields() {
        let Step::Response(bytes) = Step::response(0x22, &[(1, 1), (3, 6)]) else {
            panic!("必须是 Response");
        };
        assert_eq!(bytes.len(), 32);
        assert_eq!(&bytes[..4], &[0x22, 1, 0, 6]);
    }

    #[test]
    fn script_exhaustion_reads_as_timeout() {
        let mut transport = ScriptedTransport::new([]);
        let frame = [0u8; WRITE_SIZE];
        transport.write(&frame).unwrap();
        assert!(matches!(transport.read(10), Err(Error::Timeout(10))));
    }

    #[test]
    fn transport_error_is_reported_on_write() {
        let mut transport = ScriptedTransport::new([Step::TransportError("unplugged".into())]);
        let frame = [0u8; WRITE_SIZE];
        assert!(matches!(transport.write(&frame), Err(Error::Transport(_))));
    }
}
