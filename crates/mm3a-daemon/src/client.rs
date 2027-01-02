//! 跨平台异步 NDJSON JSON-RPC 2.0 客户端（[`DaemonClient`]）与强类型高层封装（[`DaemonRpcBackend`]）。
//!
//! 供下游 `mm3a-cli`、`apps/studio/src-tauri` 与自动化脚本复用，支持单次请求/响应、
//! 乐观并发 `expectedRevision`、有界超时、响应 `id` 严格校验与有界事件缓存。

#[path = "client_rpc.rs"]
mod rpc_backend;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

use crate::protocol::{
    DaemonError, EventTopic, MAX_NDJSON_LINE_BYTES, RequestId, RpcEvent, RpcMethod, RpcRequest,
    RpcResponse, ServerFrame,
};
use crate::server::{ReadLineStatus, read_bounded_line};

pub use self::rpc_backend::DaemonRpcBackend;

/// 客户端建立本地 IPC 连接（UDS / Named Pipe）的默认超时上限。
pub const DEFAULT_CLIENT_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// 客户端单次常规 RPC 调用的默认超时上限。
pub const DEFAULT_CLIENT_CALL_TIMEOUT: Duration = Duration::from_secs(15);

/// `daemon.ping` 快速连通性探活的默认超时上限（确保 `--backend auto` 遇挂起守护进程快速失败）。
pub const DEFAULT_CLIENT_PING_TIMEOUT: Duration = Duration::from_secs(2);

/// `DaemonClient` 在等待 RPC 响应期间最多缓存的未消费推送事件条数（超出丢弃最旧事件防 OOM）。
pub const MAX_BUFFERED_EVENTS: usize = 256;

trait AsyncDuplexStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncDuplexStream for T {}

/// 长连接异步 NDJSON JSON-RPC 2.0 守护进程客户端。
pub struct DaemonClient {
    reader: BufReader<tokio::io::ReadHalf<Box<dyn AsyncDuplexStream>>>,
    writer: tokio::io::WriteHalf<Box<dyn AsyncDuplexStream>>,
    client_name: String,
    next_id: AtomicU64,
    buffered_events: VecDeque<RpcEvent>,
    call_timeout: Duration,
}

impl std::fmt::Debug for DaemonClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonClient")
            .field("client_name", &self.client_name)
            .field("buffered_events", &self.buffered_events.len())
            .field("call_timeout", &self.call_timeout)
            .finish_non_exhaustive()
    }
}

impl DaemonClient {
    /// 连接到本地单拥有者守护进程端点（附默认 [`DEFAULT_CLIENT_CONNECT_TIMEOUT`] 超时保护）。
    pub async fn connect(
        endpoint: impl AsRef<Path>,
        client_name: impl Into<String>,
    ) -> Result<Self, DaemonError> {
        Self::connect_with_timeout(endpoint, client_name, DEFAULT_CLIENT_CONNECT_TIMEOUT).await
    }

    /// 使用显式连接超时连接到本地单拥有者守护进程端点。
    pub async fn connect_with_timeout(
        endpoint: impl AsRef<Path>,
        client_name: impl Into<String>,
        connect_timeout: Duration,
    ) -> Result<Self, DaemonError> {
        let endpoint_path = endpoint.as_ref().to_path_buf();
        let boxed: Box<dyn AsyncDuplexStream> = tokio::time::timeout(connect_timeout, async move {
            #[cfg(unix)]
            {
                let stream = tokio::net::UnixStream::connect(&endpoint_path).await?;
                Ok::<Box<dyn AsyncDuplexStream>, std::io::Error>(Box::new(stream))
            }
            #[cfg(windows)]
            {
                tokio::task::yield_now().await;
                let name = endpoint_path.to_string_lossy().to_string();
                let stream = tokio::net::windows::named_pipe::ClientOptions::new().open(&name)?;
                Ok::<Box<dyn AsyncDuplexStream>, std::io::Error>(Box::new(stream))
            }
        })
        .await
        .map_err(|_| {
            DaemonError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("连接本地守护进程超时（{} ms）", connect_timeout.as_millis()),
            ))
        })??;

        Ok(Self::from_stream(boxed, client_name))
    }

    /// 从任意已连接的双工字节流构造客户端（供内存通道测试与自定义传输复用）。
    pub(crate) fn from_stream<S>(stream: S, client_name: impl Into<String>) -> Self
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let boxed: Box<dyn AsyncDuplexStream> = Box::new(stream);
        let (read_half, write_half) = tokio::io::split(boxed);
        Self {
            reader: BufReader::new(read_half),
            writer: write_half,
            client_name: client_name.into(),
            next_id: AtomicU64::new(1),
            buffered_events: VecDeque::new(),
            call_timeout: DEFAULT_CLIENT_CALL_TIMEOUT,
        }
    }

    /// 调整本连接后续 [`Self::call`] 调用的默认超时上限。
    pub fn set_call_timeout(&mut self, timeout: Duration) {
        self.call_timeout = timeout;
    }

    /// 返回当前已缓存但尚未被 [`Self::next_event`] 消费的事件数量。
    pub fn buffered_event_count(&self) -> usize {
        self.buffered_events.len()
    }

    /// 发送单条标准 RPC 请求并等待匹配 `req_id` 的 `RpcResponse`；
    /// 期间到达的广播事件将有界缓存（上限 [`MAX_BUFFERED_EVENTS`]）供 [`Self::next_event`] 读取。
    pub async fn call(
        &mut self,
        method: RpcMethod,
        params: Value,
        expected_revision: Option<u64>,
    ) -> Result<RpcResponse, DaemonError> {
        self.call_with_timeout(method, params, expected_revision, self.call_timeout)
            .await
    }

    /// 使用显式超时发送单条标准 RPC 请求并严格校验响应 `id == req_id`。
    pub async fn call_with_timeout(
        &mut self,
        method: RpcMethod,
        params: Value,
        expected_revision: Option<u64>,
        call_timeout: Duration,
    ) -> Result<RpcResponse, DaemonError> {
        let req_id = RequestId::Integer(self.next_id.fetch_add(1, Ordering::SeqCst));
        let request = RpcRequest::new(
            req_id.clone(),
            method,
            params,
            Some(self.client_name.clone()),
            expected_revision,
        );
        let mut line = serde_json::to_string(&request)?;
        line.push('\n');

        tokio::time::timeout(call_timeout, async {
            self.writer.write_all(line.as_bytes()).await?;
            self.writer.flush().await?;

            loop {
                match self.read_next_frame().await? {
                    Some(ServerFrame::Response(rsp)) => {
                        if rsp.id == req_id {
                            return Ok(rsp);
                        }
                        if !rsp.ok && rsp.id.is_unattributed_error() {
                            return Ok(rsp);
                        }
                        // 忽略来自旧请求或异常乱序的过期响应帧，绝不将其误归属到当前 req_id。
                        eprintln!(
                            "[mm3a-daemon-client:{}] 丢弃不匹配响应 id={:?}（期望 {:?}）",
                            self.client_name, rsp.id, req_id
                        );
                    }
                    Some(ServerFrame::Event(evt)) => {
                        self.push_buffered_event(evt);
                    }
                    None => return Err(DaemonError::ConnectionClosed),
                }
            }
        })
        .await
        .map_err(|_| {
            DaemonError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "守护进程 RPC `{}` 调用超时（{} ms）",
                    method.as_str(),
                    call_timeout.as_millis()
                ),
            ))
        })?
    }

    /// 发送原始 JSON 文本行（供集成测试验证未知方法或畸形帧拦截）。
    pub async fn send_raw_line(&mut self, raw_line: &str) -> Result<RpcResponse, DaemonError> {
        let mut line = raw_line.to_owned();
        if !line.ends_with('\n') {
            line.push('\n');
        }
        let call_timeout = self.call_timeout;
        tokio::time::timeout(call_timeout, async {
            self.writer.write_all(line.as_bytes()).await?;
            self.writer.flush().await?;

            loop {
                match self.read_next_frame().await? {
                    Some(ServerFrame::Response(rsp)) => return Ok(rsp),
                    Some(ServerFrame::Event(evt)) => self.push_buffered_event(evt),
                    None => return Err(DaemonError::ConnectionClosed),
                }
            }
        })
        .await
        .map_err(|_| {
            DaemonError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("发送原始 RPC 帧超时（{} ms）", call_timeout.as_millis()),
            ))
        })?
    }

    /// 订阅指定事件主题列表（传空切片表示订阅全部主题）。
    pub async fn subscribe(&mut self, topics: &[EventTopic]) -> Result<RpcResponse, DaemonError> {
        self.call(
            RpcMethod::EventsSubscribe,
            json!({ "topics": topics }),
            None,
        )
        .await
    }

    /// 取消订阅指定事件主题列表（传空切片表示取消全部订阅）。
    pub async fn unsubscribe(&mut self, topics: &[EventTopic]) -> Result<RpcResponse, DaemonError> {
        self.call(
            RpcMethod::EventsUnsubscribe,
            json!({ "topics": topics }),
            None,
        )
        .await
    }

    /// 读取下一条守护进程推送的实时事件帧。
    pub async fn next_event(&mut self) -> Result<Option<RpcEvent>, DaemonError> {
        if let Some(evt) = self.buffered_events.pop_front() {
            return Ok(Some(evt));
        }
        loop {
            match self.read_next_frame().await? {
                Some(ServerFrame::Event(evt)) => return Ok(Some(evt)),
                Some(ServerFrame::Response(_)) => {}
                None => return Ok(None),
            }
        }
    }

    fn push_buffered_event(&mut self, evt: RpcEvent) {
        if self.buffered_events.len() >= MAX_BUFFERED_EVENTS {
            let _ = self.buffered_events.pop_front();
            eprintln!(
                "[mm3a-daemon-client:{}] 未消费事件缓存已达上限 {MAX_BUFFERED_EVENTS}，已丢弃最旧事件",
                self.client_name
            );
        }
        self.buffered_events.push_back(evt);
    }

    async fn read_next_frame(&mut self) -> Result<Option<ServerFrame>, DaemonError> {
        let mut buf = Vec::with_capacity(1024);
        loop {
            buf.clear();
            match read_bounded_line(&mut self.reader, &mut buf, MAX_NDJSON_LINE_BYTES).await? {
                ReadLineStatus::Eof => return Ok(None),
                ReadLineStatus::TooLarge => {
                    return Err(DaemonError::LineTooLarge {
                        max_bytes: MAX_NDJSON_LINE_BYTES,
                    });
                }
                ReadLineStatus::Line => {
                    let text = std::str::from_utf8(&buf).map_err(|err| {
                        DaemonError::Io(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!("响应包含非法 UTF-8 字节：{err}"),
                        ))
                    })?;
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    return ServerFrame::parse_ndjson_line(trimmed).map(Some);
                }
            }
        }
    }
}
