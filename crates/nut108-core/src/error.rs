//! 错误分类。CLI、GUI 与日志都用这一套语义，避免上层各写一份。

/// 本 crate 与上层共用的错误类型。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 索引越界；`limit` 是该索引空间的上界（不含）。
    #[error("索引 {index} 超出上界 {limit}")]
    IndexOutOfRange { index: u16, limit: u16 },

    /// 协议层错误：帧长不对、命令号不匹配、`0xFE`/`0xFF` 等。
    #[error("协议错误: {0}")]
    Protocol(String),

    /// 传输层错误：打不开设备、读写失败。
    #[error("传输错误: {0}")]
    Transport(String),

    /// 设备在超时时间内没有回包。
    #[error("设备超时（{0} ms 无响应）")]
    Timeout(u64),

    /// 设备被另一个进程占用（fs4 租约未取得）。
    #[error("设备已被其他进程占用: {0}")]
    DeviceBusy(String),

    /// 没有设备访问权限：设备在，但当前用户打不开它。
    ///
    /// 与 [`Self::Transport`] 分开是因为**处置完全不同**：传输错误可以重试，
    /// 权限错误重试一万次也是一样的结果，必须给出可执行的修复步骤
    /// （Linux：装 udev 规则 + `udevadm trigger`；Windows：检查独占/提权）。
    /// 也不能和"未找到设备"混为一谈——设备明明插着，报"没插"只会让人拔插半天。
    #[error("没有设备访问权限: {0}")]
    Permission(String),

    /// 布局/索引映射不满足不变量。
    #[error("布局不变量被破坏: {0}")]
    Layout(String),

    /// 配置方案存储错误。
    #[error("配置错误: {0}")]
    Profile(String),

    /// 上色预设存储错误。
    #[error("预设错误: {0}")]
    Preset(String),

    /// 序列化/反序列化错误。
    #[error("序列化错误: {0}")]
    Serde(#[from] serde_json::Error),

    /// 文件系统错误（租约文件、配置落盘）。
    #[error("文件错误: {0}")]
    Io(String),

    /// 音频采集/分析错误。
    #[error("音频错误: {0}")]
    Audio(String),

    /// 刷机/固件错误（M8：DFU 备份、刷写、校验）。
    #[error("刷机错误: {0}")]
    Dfu(String),
}

/// 便捷别名。
pub type Result<T, E = Error> = core::result::Result<T, E>;

impl Error {
    /// 是否值得重试（只读查询可以重试，写入不可以）。
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(self, Self::Timeout(_) | Self::Transport(_))
    }

    /// 稳定的错误码，用于日志与前端文案映射。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::IndexOutOfRange { .. } => "index-out-of-range",
            Self::Protocol(_) => "protocol",
            Self::Transport(_) => "transport",
            Self::Timeout(_) => "timeout",
            Self::DeviceBusy(_) => "device-busy",
            Self::Permission(_) => "permission",
            Self::Layout(_) => "layout",
            Self::Profile(_) => "profile",
            Self::Preset(_) => "preset",
            Self::Serde(_) => "serde",
            Self::Io(_) => "io",
            Self::Audio(_) => "audio",
            Self::Dfu(_) => "dfu",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_timeout_and_transport_are_retryable() {
        assert!(Error::Timeout(300).is_retryable());
        assert!(Error::Transport("closed".into()).is_retryable());
        assert!(!Error::Protocol("cmd mismatch".into()).is_retryable());
        assert!(!Error::DeviceBusy("pid 42".into()).is_retryable());
        // 权限问题重试无用：同一条 udev 规则不会因为再试一次就生效
        assert!(!Error::Permission("no udev rule".into()).is_retryable());
    }

    #[test]
    fn codes_are_stable_strings() {
        assert_eq!(Error::Timeout(1).code(), "timeout");
        assert_eq!(Error::Permission("x".into()).code(), "permission");
        assert_eq!(
            Error::IndexOutOfRange { index: 9, limit: 3 }.code(),
            "index-out-of-range"
        );
    }
}
