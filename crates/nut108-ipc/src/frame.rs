//! 帧格式与编解码。
//!
//! ```text
//! +-----------+--------+---------------------------+
//! | u32 LE    | u8 tag | payload (len 字节)        |
//! +-----------+--------+---------------------------+
//! ```
//!
//! `len` 只算 payload，不含 4 字节前缀与 1 字节 tag。所有读写都必须按帧边界处理，
//! 不允许假设「一次 read 就是一条消息」——命名管道在负载高时会把一帧拆开。

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::{ApiError, IpcError};

/// 协议版本。改动帧结构或方法语义时必须 +1。
pub const PROTOCOL_VERSION: u16 = 1;

/// 单帧上限。键位 5×147×2 B、宏 1380 B、方案 < 256 KB，都远低于此。
pub const MAX_FRAME: usize = 4 * 1024 * 1024;

/// 头长度：4 字节长度 + 1 字节 tag。
const HEADER: usize = 5;

/// 帧类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Tag {
    /// 请求。
    Req = 0x01,
    /// 响应。
    Res = 0x02,
    /// 事件。
    Evt = 0x03,
    /// 二进制灯色帧（高频，不走 JSON）。
    Led = 0x10,
}

impl Tag {
    /// 从字节解析；未知 tag 返回 `None`（调用方应断连，不要猜）。
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(Self::Req),
            0x02 => Some(Self::Res),
            0x03 => Some(Self::Evt),
            0x10 => Some(Self::Led),
            _ => None,
        }
    }

    /// 转字节。
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        self as u8
    }
}

/// 一条帧。`body` 对 JSON 帧是 UTF-8 JSON，对 `Led` 是二进制。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// 帧类型。
    pub tag: Tag,
    /// 载荷。
    pub body: Vec<u8>,
}

impl Frame {
    /// 构造请求帧。
    pub fn req(id: u32, method: &str, params: &impl Serialize) -> Result<Self, IpcError> {
        let body = serde_json::to_vec(&Request {
            id,
            method: method.to_owned(),
            params: serde_json::to_value(params)?,
        })?;
        Ok(Self {
            tag: Tag::Req,
            body,
        })
    }

    /// 构造成功响应。
    pub fn ok(id: u32, value: &impl Serialize) -> Result<Self, IpcError> {
        let body = serde_json::to_vec(&Response {
            id,
            ok: true,
            result: Some(serde_json::to_value(value)?),
            error: None,
        })?;
        Ok(Self {
            tag: Tag::Res,
            body,
        })
    }

    /// 构造失败响应。
    pub fn err(id: u32, error: &ApiError) -> Self {
        // 错误帧必须能构造出来；序列化失败说明进程已经没救了，退回最小骨架。
        let response = Response {
            id,
            ok: false,
            result: None,
            error: Some(error.clone()),
        };
        let body = serde_json::to_vec(&response).unwrap_or_else(|_| {
            // 这里只能用 ASCII：byte string 字面量不允许非 ASCII 字符。
            br#"{"id":0,"ok":false,"error":{"code":"internal","message":"response encode failed"}}"#
                .to_vec()
        });
        Self {
            tag: Tag::Res,
            body,
        }
    }

    /// 构造事件帧。
    pub fn event(name: &str, seq: u64, data: &impl Serialize) -> Result<Self, IpcError> {
        let body = serde_json::to_vec(&Event {
            event: name.to_owned(),
            seq,
            data: serde_json::to_value(data)?,
        })?;
        Ok(Self {
            tag: Tag::Evt,
            body,
        })
    }

    /// 构造二进制灯色帧。
    #[must_use]
    pub fn led(frame: &LedFrame) -> Self {
        Self {
            tag: Tag::Led,
            body: frame.encode(),
        }
    }

    /// 按请求解析。tag 不是 `Req` 时返回协议错误。
    pub fn parse_request(&self) -> Result<Request, IpcError> {
        if self.tag != Tag::Req {
            return Err(IpcError::Protocol(format!(
                "期望请求帧，收到 {:?}",
                self.tag
            )));
        }
        Ok(serde_json::from_slice(&self.body)?)
    }

    /// 按响应解析。
    pub fn parse_response(&self) -> Result<Response, IpcError> {
        if self.tag != Tag::Res {
            return Err(IpcError::Protocol(format!(
                "期望响应帧，收到 {:?}",
                self.tag
            )));
        }
        Ok(serde_json::from_slice(&self.body)?)
    }

    /// 按事件解析。
    pub fn parse_event(&self) -> Result<Event, IpcError> {
        if self.tag != Tag::Evt {
            return Err(IpcError::Protocol(format!(
                "期望事件帧，收到 {:?}",
                self.tag
            )));
        }
        Ok(serde_json::from_slice(&self.body)?)
    }
}

/// 请求体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// 客户端单调递增的请求号。
    pub id: u32,
    /// 方法名，见 [`crate::api::method`]。
    pub method: String,
    /// 参数；无参数时为 `null`。
    #[serde(default)]
    pub params: Value,
}

impl Request {
    /// 反序列化参数。
    pub fn params<T: DeserializeOwned>(&self) -> Result<T, IpcError> {
        serde_json::from_value(self.params.clone())
            .map_err(|error| IpcError::Protocol(format!("参数不合法：{error}")))
    }
}

/// 响应体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    /// 对应请求号。
    pub id: u32,
    /// 是否成功。
    pub ok: bool,
    /// 成功时的返回值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// 失败时的错误。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

/// 事件体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// 事件名，与前端 `subscribe()` 的名字一致。
    pub event: String,
    /// 全局单调序号；前端据此丢弃乱序/旧帧。
    pub seq: u64,
    /// 载荷。
    pub data: Value,
}

/// 灯色帧来源。
///
/// 前端据此决定要不要叠上「上色层」预览：回读帧是固件真实输出，叠了会失真。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LedSource {
    /// 主机自己推的律动帧（镜像，不读设备）。
    #[default]
    Stream,
    /// 固件效果的 `0x2D` 回读帧。
    Readback,
}

impl LedSource {
    /// 线上编码用的标志位。
    #[must_use]
    const fn flag(self) -> u8 {
        match self {
            Self::Stream => 0,
            Self::Readback => 0b0000_0100,
        }
    }
}

/// 一帧灯色镜像。
///
/// `colors` 是 130 颗逻辑灯的扁平 sRGB（0–108 键、109–129 前灯条锚点），
/// 与固件 `0x2D` 回读索引一致。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LedFrame {
    /// 单调序号。
    pub seq: u64,
    /// 帧来源。
    pub source: LedSource,
    /// 服务端发帧时刻（Unix 毫秒）。
    pub at_ms: u64,
    /// 清屏信号，不是可显示的灯色。
    pub clear: bool,
    /// `compact` / `full` / `effect`。
    pub mode: String,
    /// 21 段电平；仅 compact 镜像帧有。
    pub levels: Option<[u8; 21]>,
    /// 灯色。
    pub colors: Vec<[u8; 3]>,
}

impl LedFrame {
    /// 编码为二进制载荷。
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mode = self.mode.as_bytes();
        let mode_len = mode.len().min(255);
        let mut flags = 0u8;
        if self.clear {
            flags |= 0b0000_0001;
        }
        if self.levels.is_some() {
            flags |= 0b0000_0010;
        }
        flags |= self.source.flag();

        let mut out =
            Vec::with_capacity(2 + 8 + 8 + 1 + 1 + mode_len + 21 + 1 + self.colors.len() * 3);
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&self.at_ms.to_le_bytes());
        out.push(flags);
        out.push(u8::try_from(mode_len).unwrap_or(u8::MAX));
        out.extend_from_slice(&mode[..mode_len]);
        if let Some(levels) = self.levels {
            out.extend_from_slice(&levels);
        }
        // 灯数超过 255 时按 255 截断：130 颗是固件常量，这里只是防御。
        let count = self.colors.len().min(255);
        out.push(u8::try_from(count).unwrap_or(u8::MAX));
        for color in &self.colors[..count] {
            out.extend_from_slice(color);
        }
        out
    }

    /// 从二进制载荷解码。
    pub fn decode(body: &[u8]) -> Result<Self, IpcError> {
        let mut cursor = Cursor::new(body);
        let seq = cursor.u64()?;
        let at_ms = cursor.u64()?;
        let flags = cursor.u8()?;
        let mode_len = usize::from(cursor.u8()?);
        let mode = String::from_utf8(cursor.take(mode_len)?.to_vec())
            .map_err(|error| IpcError::Protocol(format!("mode 不是 UTF-8：{error}")))?;
        let levels = if flags & 0b0000_0010 != 0 {
            let bytes = cursor.take(21)?;
            let mut levels = [0u8; 21];
            levels.copy_from_slice(bytes);
            Some(levels)
        } else {
            None
        };
        let count = usize::from(cursor.u8()?);
        let raw = cursor.take(count * 3)?;
        // 长度已按 count*3 精确切好，as_chunks 不会留下余数。
        let colors = raw.as_chunks::<3>().0.to_vec();
        Ok(Self {
            seq,
            source: if flags & 0b0000_0100 != 0 {
                LedSource::Readback
            } else {
                LedSource::Stream
            },
            at_ms,
            clear: flags & 0b0000_0001 != 0,
            mode,
            levels,
            colors,
        })
    }
}

/// 只读游标：越界一律报协议错误，不 panic。
struct Cursor<'a> {
    body: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    const fn new(body: &'a [u8]) -> Self {
        Self { body, at: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], IpcError> {
        let end = self
            .at
            .checked_add(len)
            .ok_or_else(|| IpcError::Protocol("灯色帧长度溢出".into()))?;
        if end > self.body.len() {
            return Err(IpcError::Protocol(format!(
                "灯色帧截断：需要 {len} 字节，剩余 {}",
                self.body.len() - self.at
            )));
        }
        let slice = &self.body[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, IpcError> {
        Ok(self.take(1)?[0])
    }

    fn u64(&mut self) -> Result<u64, IpcError> {
        let bytes = self.take(8)?;
        let mut array = [0u8; 8];
        array.copy_from_slice(bytes);
        Ok(u64::from_le_bytes(array))
    }
}

/// 读一帧。连接正常关闭返回 `Ok(None)`；读到半帧返回错误。
pub async fn read_frame<R>(reader: &mut R) -> Result<Option<Frame>, IpcError>
where
    R: AsyncRead + Unpin,
{
    let mut head = [0u8; HEADER];
    // 先读 1 字节判断 EOF：read_exact 分不清「干净关闭」和「帧头被截断」。
    if reader.read(&mut head[..1]).await? == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut head[1..]).await?;

    let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if len > MAX_FRAME {
        return Err(IpcError::Protocol(format!(
            "帧超限：{len} 字节，上限 {MAX_FRAME}"
        )));
    }
    let tag = Tag::from_u8(head[4])
        .ok_or_else(|| IpcError::Protocol(format!("未知帧类型 0x{:02X}", head[4])))?;

    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    Ok(Some(Frame { tag, body }))
}

/// 写一帧。整帧一次写出，避免头部与载荷分两次系统调用被别的帧插队。
pub async fn write_frame<W>(writer: &mut W, frame: &Frame) -> Result<(), IpcError>
where
    W: AsyncWrite + Unpin,
{
    let len = u32::try_from(frame.body.len())
        .map_err(|_| IpcError::Protocol("帧超过 u32 长度上限".into()))?;
    if frame.body.len() > MAX_FRAME {
        return Err(IpcError::Protocol(format!(
            "帧超限：{} 字节，上限 {MAX_FRAME}",
            frame.body.len()
        )));
    }
    let mut buffer = Vec::with_capacity(HEADER + frame.body.len());
    buffer.extend_from_slice(&len.to_le_bytes());
    buffer.push(frame.tag.to_u8());
    buffer.extend_from_slice(&frame.body);
    writer.write_all(&buffer).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn request_roundtrip_over_duplex() {
        let (mut a, mut b) = tokio::io::duplex(4096);
        let frame = Frame::req(7, "read_keymap", &serde_json::json!({"layer": 0})).unwrap();
        write_frame(&mut a, &frame).await.unwrap();
        let read = read_frame(&mut b).await.unwrap().unwrap();
        let request = read.parse_request().unwrap();
        assert_eq!(request.id, 7);
        assert_eq!(request.method, "read_keymap");
        assert_eq!(request.params["layer"], 0);
    }

    #[tokio::test]
    async fn clean_eof_is_not_an_error() {
        let (a, mut b) = tokio::io::duplex(64);
        drop(a);
        assert!(read_frame(&mut b).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn oversized_frame_is_rejected_before_allocating() {
        let (mut a, mut b) = tokio::io::duplex(64);
        let len = u32::try_from(MAX_FRAME + 1).unwrap().to_le_bytes();
        a.write_all(&len).await.unwrap();
        a.write_all(&[Tag::Req.to_u8()]).await.unwrap();
        let error = read_frame(&mut b).await.unwrap_err();
        assert!(matches!(error, IpcError::Protocol(_)), "{error:?}");
    }

    #[tokio::test]
    async fn led_frame_roundtrip_keeps_levels_and_colors() {
        let frame = LedFrame {
            seq: 42,
            source: LedSource::Stream,
            at_ms: 1_700_000_000_000,
            clear: false,
            mode: "compact".into(),
            levels: Some([3; 21]),
            colors: vec![[1, 2, 3], [255, 0, 128]],
        };
        let decoded = LedFrame::decode(&frame.encode()).unwrap();
        assert_eq!(decoded, frame);
    }

    #[test]
    fn readback_source_survives_the_wire() {
        let frame = LedFrame {
            seq: 7,
            source: LedSource::Readback,
            at_ms: 1,
            clear: false,
            mode: "effect".into(),
            levels: None,
            colors: vec![[9; 3]; 130],
        };
        assert_eq!(LedFrame::decode(&frame.encode()).unwrap(), frame);
        // 默认值是 Stream：老发送方不写这一位时不能被误判成回读帧。
        assert_eq!(LedSource::default(), LedSource::Stream);
    }

    #[test]
    fn truncated_led_frame_reports_protocol_error() {
        let frame = LedFrame {
            seq: 1,
            source: LedSource::Stream,
            at_ms: 0,
            clear: true,
            mode: "full".into(),
            levels: None,
            colors: vec![[9; 3]; 4],
        };
        let body = frame.encode();
        let error = LedFrame::decode(&body[..body.len() - 2]).unwrap_err();
        assert!(matches!(error, IpcError::Protocol(_)), "{error:?}");
    }

    #[test]
    fn unknown_tag_is_not_guessed() {
        assert!(Tag::from_u8(0x7f).is_none());
    }
}
