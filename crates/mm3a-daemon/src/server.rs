//! 跨平台异步 NDJSON JSON-RPC 2.0 守护进程服务器：
//! - Linux / macOS：Unix Domain Socket（创建后强制 `0600` 权限，启动前清理陈旧 socket，退出时自动清理）；
//! - Windows：Named Pipe（基于 `tokio::net::windows::named_pipe`，无需额外第三方依赖）。

use std::collections::HashSet;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Semaphore, watch};

#[cfg(unix)]
use crate::protocol::current_effective_uid;
use crate::protocol::{
    DaemonError, EventTopic, MAX_NDJSON_LINE_BYTES, RequestId, RpcErrorCode, RpcErrorObject,
    RpcMethod, RpcRequest, RpcResponse,
};
use crate::runtime::{DaemonRuntime, parse_event_topics};

/// 服务端向单个客户端写入一行 NDJSON 帧的默认超时上限（超时即踢除慢读客户端并释放连接许可）。
pub const DEFAULT_SERVER_WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// `accept()` 遭遇瞬时系统资源不足（如 `EMFILE`/`ENFILE`）时的退避间隔，防止忙等刷屏。
#[cfg(unix)]
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_millis(50);

/// 接收单行帧缓冲区超过该容量且处理完毕后收缩，防止大帧后永久驻留高水位内存。
const LINE_BUF_SHRINK_THRESHOLD: usize = 16 * 1024;
const LINE_BUF_BASE_CAPACITY: usize = 1024;

/// 跨平台单拥有者守护进程异步监听服务器。
pub struct DaemonServer {
    runtime: Arc<DaemonRuntime>,
}

impl std::fmt::Debug for DaemonServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonServer")
            .field("endpoint", &self.runtime.config().endpoint)
            .field("max_clients", &self.runtime.config().max_clients)
            .finish()
    }
}

impl DaemonServer {
    pub fn new(runtime: Arc<DaemonRuntime>) -> Self {
        Self { runtime }
    }

    pub fn runtime(&self) -> &Arc<DaemonRuntime> {
        &self.runtime
    }

    /// 绑定本地端点并持续服务客户端连接，直到 `shutdown_rx` 收到 `true` 或通道关闭。
    pub async fn serve_until(&self, shutdown_rx: watch::Receiver<bool>) -> Result<(), DaemonError> {
        #[cfg(unix)]
        {
            self.serve_unix(shutdown_rx).await
        }
        #[cfg(windows)]
        {
            crate::server_windows::serve_windows_pipe(Arc::clone(&self.runtime), shutdown_rx).await
        }
    }

    #[cfg(unix)]
    async fn acquire_unix_endpoint_lock(
        endpoint: PathBuf,
    ) -> Result<(std::fs::File, bool), DaemonError> {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

        let lock_path = {
            let mut name = endpoint
                .file_name()
                .map_or_else(|| "mm3a-daemon".into(), ToOwned::to_owned);
            name.push(".lock");
            endpoint.with_file_name(name)
        };
        let endpoint_for_err = endpoint.display().to_string();
        let expected_uid = current_effective_uid();
        tokio::task::spawn_blocking(move || -> Result<(std::fs::File, bool), DaemonError> {
            if let Some(parent) = endpoint.parent()
                && !parent.as_os_str().is_empty()
            {
                if parent.exists() || std::fs::symlink_metadata(parent).is_ok() {
                    validate_unix_parent_dir(parent, expected_uid)?;
                } else {
                    // 自建父目录强制仅当前用户可访问（0700），防止多用户目录下被预占或窥探。
                    std::fs::DirBuilder::new()
                        .recursive(true)
                        .mode(0o700)
                        .create(parent)?;
                    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
                }
            }
            if let Ok(lock_meta) = std::fs::symlink_metadata(&lock_path) {
                validate_unix_lock_file_meta(&lock_path, &lock_meta, expected_uid)?;
            }
            let lock_file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(&lock_path)?;
            std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o600))?;
            // 启动检查、清理陈旧 socket 与整个监听生命周期均持有排他文件锁，杜绝双启删活 socket。
            match lock_file.try_lock() {
                Ok(()) => {}
                Err(std::fs::TryLockError::WouldBlock) => {
                    return Err(DaemonError::EndpointInUse {
                        endpoint: endpoint_for_err,
                    });
                }
                Err(std::fs::TryLockError::Error(err)) => return Err(DaemonError::Io(err)),
            }
            Ok((lock_file, endpoint.exists()))
        })
        .await
        .map_err(|err| DaemonError::Io(std::io::Error::other(err.to_string())))?
    }

    #[cfg(unix)]
    async fn serve_unix(&self, mut shutdown_rx: watch::Receiver<bool>) -> Result<(), DaemonError> {
        use tokio::net::{UnixListener, UnixStream};

        let endpoint = self.runtime.config().endpoint.clone();
        let (_lock_file, endpoint_exists) =
            Self::acquire_unix_endpoint_lock(endpoint.clone()).await?;

        // 启动前探测并清理陈旧 socket 文件；若已有存活实例在监听则拒绝覆盖。
        if endpoint_exists {
            if UnixStream::connect(&endpoint).await.is_ok() {
                return Err(DaemonError::EndpointInUse {
                    endpoint: endpoint.display().to_string(),
                });
            }
            let endpoint_for_remove = endpoint.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = std::fs::remove_file(&endpoint_for_remove);
            })
            .await;
        }

        let endpoint_for_bind = endpoint.clone();
        let std_listener =
            tokio::task::spawn_blocking(move || bind_unix_listener_0600(&endpoint_for_bind))
                .await
                .map_err(|err| DaemonError::Io(std::io::Error::other(err.to_string())))??;
        let _cleanup = UnixSocketCleanupGuard {
            path: endpoint.clone(),
        };
        let listener = UnixListener::from_std(std_listener)?;

        let permits = Arc::new(Semaphore::new(self.runtime.config().max_clients.max(1)));

        loop {
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _addr)) => {
                            let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                                drop(stream);
                                continue;
                            };
                            let runtime = Arc::clone(&self.runtime);
                            let conn_shutdown = shutdown_rx.clone();
                            tokio::spawn(async move {
                                let _permit = permit;
                                let _ = serve_ndjson_stream(stream, runtime, conn_shutdown).await;
                            });
                        }
                        Err(err) => {
                            if is_immediate_retry_accept_error(&err) {
                                continue;
                            }
                            eprintln!(
                                "[mm3a-daemon] Unix Socket accept 瞬时错误（保持服务并短暂退避）：{err}"
                            );
                            tokio::select! {
                                _ = shutdown_rx.changed() => {
                                    if *shutdown_rx.borrow() {
                                        break;
                                    }
                                }
                                () = tokio::time::sleep(ACCEPT_ERROR_BACKOFF) => {}
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }
}

/// 校验 Unix Domain Socket 已存在的父目录安全性，防范多用户主机上的预占或符号链接攻击：
/// - 私有用户运行目录必须是真实目录（非符号链接）、归属当前有效 UID 且禁止组/其他用户写权限；
/// - 仅对系统级粘滞位临时目录（`/tmp`、`/var/tmp`，由 root 拥有且带 `0o1000` 粘滞位）允许直接托管显式测试端点。
#[cfg(unix)]
pub(crate) fn validate_unix_parent_dir(
    parent: &std::path::Path,
    expected_uid: u32,
) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    let is_system_sticky_tmp = parent == std::path::Path::new("/tmp")
        || parent == std::path::Path::new("/var/tmp")
        || parent == std::path::Path::new("/private/tmp")
        || parent == std::path::Path::new("/private/var/tmp");
    if is_system_sticky_tmp {
        let meta = std::fs::metadata(parent)?;
        if meta.is_dir() && meta.uid() == 0 && (meta.mode() & 0o1000) != 0 {
            return Ok(());
        }
    }

    let meta = std::fs::symlink_metadata(parent)?;
    if !meta.file_type().is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "拒绝使用非真实目录（或符号链接）作为守护进程端点目录：{}",
                parent.display()
            ),
        ));
    }
    if meta.uid() != expected_uid {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "守护进程端点目录 `{}` 归属 UID {} 与当前有效 UID {} 不一致",
                parent.display(),
                meta.uid(),
                expected_uid
            ),
        ));
    }
    if (meta.mode() & 0o022) != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "守护进程端点目录 `{}` 权限过宽（mode={:04o}），禁止组或其他用户可写",
                parent.display(),
                meta.mode() & 0o7777
            ),
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn validate_unix_lock_file_meta(
    lock_path: &std::path::Path,
    meta: &std::fs::Metadata,
    expected_uid: u32,
) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    if !meta.file_type().is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "拒绝使用非普通文件（或符号链接）作为守护进程锁文件：{}",
                lock_path.display()
            ),
        ));
    }
    if meta.uid() != expected_uid {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "守护进程锁文件 `{}` 归属 UID {} 与当前有效 UID {} 不一致",
                lock_path.display(),
                meta.uid(),
                expected_uid
            ),
        ));
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn is_immediate_retry_accept_error(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::BrokenPipe
            | std::io::ErrorKind::Interrupted
            | std::io::ErrorKind::WouldBlock
    )
}

#[cfg(unix)]
const UNIX_SUN_PATH_SAFE_BYTES: usize = 100;

#[cfg(unix)]
static UNIX_BIND_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(unix)]
fn build_atomic_bind_tmp_path(endpoint: &std::path::Path) -> Option<PathBuf> {
    let parent = endpoint.parent()?;
    let seq = UNIX_BIND_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_name = format!(".mm3a-bind-{}-{seq}.sock", std::process::id());
    let tmp_path = parent.join(tmp_name);
    (tmp_path.as_os_str().as_encoded_bytes().len() <= UNIX_SUN_PATH_SAFE_BYTES).then_some(tmp_path)
}

#[cfg(unix)]
fn bind_unix_listener_0600(
    endpoint: &std::path::Path,
) -> std::io::Result<std::os::unix::net::UnixListener> {
    use std::os::unix::fs::PermissionsExt;

    let perm_0600 = std::fs::Permissions::from_mode(0o600);

    // 若同目录临时路径可容纳于 sockaddr_un.sun_path（macOS 为 104 B 含 NUL），
    // 先绑定并收紧临时 inode 至 0600，再原子 rename 发布，杜绝 bind->chmod TOCTOU。
    if let Some(tmp_path) = build_atomic_bind_tmp_path(endpoint) {
        if let Err(err) = std::fs::remove_file(&tmp_path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(err);
        }
        let listener = std::os::unix::net::UnixListener::bind(&tmp_path)?;
        if let Err(err) = std::fs::set_permissions(&tmp_path, perm_0600) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(err) = std::fs::rename(&tmp_path, endpoint) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(err) = listener.set_nonblocking(true) {
            let _ = std::fs::remove_file(endpoint);
            return Err(err);
        }
        return Ok(listener);
    }

    // 超长路径回退：在同一阻塞调用内紧接 bind 执行 chmod，消除跨调度器空窗。
    let listener = std::os::unix::net::UnixListener::bind(endpoint)?;
    if let Err(err) = std::fs::set_permissions(endpoint, perm_0600) {
        let _ = std::fs::remove_file(endpoint);
        return Err(err);
    }
    if let Err(err) = listener.set_nonblocking(true) {
        let _ = std::fs::remove_file(endpoint);
        return Err(err);
    }
    Ok(listener)
}

#[cfg(unix)]
struct UnixSocketCleanupGuard {
    path: PathBuf,
}

#[cfg(unix)]
impl Drop for UnixSocketCleanupGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// 面向任意双工字节流（Unix Socket / Windows Named Pipe / 内存测试通道）的 NDJSON 帧循环。
pub async fn serve_ndjson_stream<S>(
    stream: S,
    runtime: Arc<DaemonRuntime>,
    shutdown_rx: watch::Receiver<bool>,
) -> Result<(), DaemonError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_ndjson_stream_with_write_timeout(
        stream,
        runtime,
        shutdown_rx,
        DEFAULT_SERVER_WRITE_TIMEOUT,
    )
    .await
}

/// 可配置单帧写入超时的 NDJSON 服务循环（保证 `tokio::select!` 取消安全并限时驱逐慢读客户端）。
pub async fn serve_ndjson_stream_with_write_timeout<S>(
    stream: S,
    runtime: Arc<DaemonRuntime>,
    mut shutdown_rx: watch::Receiver<bool>,
    write_timeout: Duration,
) -> Result<(), DaemonError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let mut event_rx = runtime.subscribe_events();
    let mut subscribed_topics: HashSet<EventTopic> = HashSet::new();
    let mut buf = Vec::with_capacity(LINE_BUF_BASE_CAPACITY);

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        // 严禁在此处调用 `buf.clear()`：`read_bounded_line` 在多次 `fill_buf().await` 之间
        // 会把已消费字节累积到 `buf`，若广播事件抢先唤醒 `select!`，必须保留未完成行前缀以确保取消安全。
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            read_res = read_bounded_line(&mut reader, &mut buf, MAX_NDJSON_LINE_BYTES) => {
                let status = read_res.map_err(DaemonError::Io)?;
                if !handle_read_line_status(
                    status,
                    &mut buf,
                    &runtime,
                    &mut subscribed_topics,
                    &mut write_half,
                    &mut shutdown_rx,
                    write_timeout,
                )
                .await?
                {
                    break;
                }
            }
            event_res = event_rx.recv(), if !subscribed_topics.is_empty() => {
                if !handle_broadcast_event(
                    event_res,
                    &runtime,
                    &subscribed_topics,
                    &mut write_half,
                    &mut shutdown_rx,
                    write_timeout,
                )
                .await?
                {
                    break;
                }
            }
        }
    }

    Ok(())
}

async fn handle_read_line_status<W: AsyncWrite + Unpin>(
    status: ReadLineStatus,
    buf: &mut Vec<u8>,
    runtime: &DaemonRuntime,
    subscribed_topics: &mut HashSet<EventTopic>,
    write_half: &mut W,
    shutdown_rx: &mut watch::Receiver<bool>,
    write_timeout: Duration,
) -> Result<bool, DaemonError> {
    match status {
        ReadLineStatus::Eof => {
            buf.clear();
            Ok(false)
        }
        ReadLineStatus::TooLarge => {
            buf.clear();
            let rsp = RpcResponse::err(
                RequestId::unattributed_error(),
                runtime.current_revision(),
                RpcErrorObject {
                    code: RpcErrorCode::ProtocolError,
                    message: format!("单行 NDJSON 请求超过最大限制 {MAX_NDJSON_LINE_BYTES} 字节"),
                    recoverable: false,
                    details: None,
                },
            );
            let _ = write_json_line_bounded(write_half, &rsp, shutdown_rx, write_timeout).await;
            Ok(false)
        }
        ReadLineStatus::Line => {
            let line_owned = match std::str::from_utf8(buf) {
                Ok(text) => text.trim().to_owned(),
                Err(err) => {
                    buf.clear();
                    shrink_line_buf(buf);
                    let rsp = RpcResponse::err(
                        RequestId::unattributed_error(),
                        runtime.current_revision(),
                        RpcErrorObject {
                            code: RpcErrorCode::ProtocolError,
                            message: format!("请求包含非法 UTF-8 字节：{err}"),
                            recoverable: false,
                            details: None,
                        },
                    );
                    return write_json_line_bounded(write_half, &rsp, shutdown_rx, write_timeout)
                        .await;
                }
            };
            buf.clear();
            shrink_line_buf(buf);
            if line_owned.is_empty() {
                return Ok(true);
            }
            let rsp = handle_connection_line(&line_owned, runtime, subscribed_topics).await;
            write_json_line_bounded(write_half, &rsp, shutdown_rx, write_timeout).await
        }
    }
}

async fn handle_broadcast_event<W: AsyncWrite + Unpin>(
    event_res: Result<crate::protocol::RpcEvent, tokio::sync::broadcast::error::RecvError>,
    runtime: &DaemonRuntime,
    subscribed_topics: &HashSet<EventTopic>,
    write_half: &mut W,
    shutdown_rx: &mut watch::Receiver<bool>,
    write_timeout: Duration,
) -> Result<bool, DaemonError> {
    match event_res {
        Ok(event) => {
            if subscribed_topics.contains(&event.topic) {
                return write_json_line_bounded(write_half, &event, shutdown_rx, write_timeout)
                    .await;
            }
            Ok(true)
        }
        Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
            let warning = crate::protocol::RpcEvent::new(
                EventTopic::DaemonWarning,
                runtime.current_revision(),
                json!({
                    "reason": "event_stream_lagged",
                    "skippedEvents": skipped,
                }),
            );
            if subscribed_topics.contains(&EventTopic::DaemonWarning) {
                return write_json_line_bounded(write_half, &warning, shutdown_rx, write_timeout)
                    .await;
            }
            Ok(true)
        }
        Err(tokio::sync::broadcast::error::RecvError::Closed) => Ok(false),
    }
}

fn shrink_line_buf(buf: &mut Vec<u8>) {
    if buf.capacity() > LINE_BUF_SHRINK_THRESHOLD {
        buf.shrink_to(LINE_BUF_BASE_CAPACITY);
    }
}

async fn handle_connection_line(
    line: &str,
    runtime: &DaemonRuntime,
    subscribed_topics: &mut HashSet<EventTopic>,
) -> RpcResponse {
    // 优先检测本连接专属的 events.subscribe / events.unsubscribe，同步维护连接订阅集。
    if let Ok(req) = serde_json::from_str::<RpcRequest>(line)
        && matches!(
            req.method,
            RpcMethod::EventsSubscribe | RpcMethod::EventsUnsubscribe
        )
    {
        let rsp = runtime.dispatch_request_async(&req).await;
        if rsp.ok
            && let Ok(topics) = parse_event_topics(&req.params)
        {
            match req.method {
                RpcMethod::EventsSubscribe => {
                    for topic in topics {
                        subscribed_topics.insert(topic);
                    }
                }
                RpcMethod::EventsUnsubscribe => {
                    let raw_empty = req
                        .params
                        .get("topics")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty);
                    if raw_empty {
                        subscribed_topics.clear();
                    } else {
                        for topic in topics {
                            subscribed_topics.remove(&topic);
                        }
                    }
                }
                _ => {}
            }
        }
        return rsp;
    }

    runtime.handle_ndjson_line_async(line).await
}

pub(crate) enum ReadLineStatus {
    Line,
    Eof,
    TooLarge,
}

pub(crate) async fn read_bounded_line<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> std::io::Result<ReadLineStatus> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if out.is_empty() {
                Ok(ReadLineStatus::Eof)
            } else {
                Ok(ReadLineStatus::Line)
            };
        }
        if let Some(newline_pos) = available.iter().position(|&b| b == b'\n') {
            let chunk_len = newline_pos + 1;
            if out.len() + chunk_len > max_bytes {
                reader.consume(chunk_len);
                return Ok(ReadLineStatus::TooLarge);
            }
            out.extend_from_slice(&available[..chunk_len]);
            reader.consume(chunk_len);
            return Ok(ReadLineStatus::Line);
        }
        let len = available.len();
        if out.len() + len > max_bytes {
            reader.consume(len);
            return Ok(ReadLineStatus::TooLarge);
        }
        out.extend_from_slice(available);
        reader.consume(len);
    }
}

/// 在有界超时与停机信号监听下写出单行 NDJSON；返回 `Ok(false)` 表示收到停机或写入超时应断开慢读客户端。
async fn write_json_line_bounded<W, T>(
    writer: &mut W,
    value: &T,
    shutdown_rx: &mut watch::Receiver<bool>,
    write_timeout: Duration,
) -> Result<bool, DaemonError>
where
    W: AsyncWrite + Unpin,
    T: serde::Serialize,
{
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    let bytes = line.as_bytes();
    tokio::select! {
        _ = shutdown_rx.changed() => {
            if *shutdown_rx.borrow() {
                return Ok(false);
            }
            // 收到非 true 更新后继续写出。
            match tokio::time::timeout(write_timeout, async {
                writer.write_all(bytes).await?;
                writer.flush().await
            })
            .await
            {
                Ok(Ok(())) => Ok(true),
                Ok(Err(err)) => Err(DaemonError::Io(err)),
                Err(_) => Ok(false),
            }
        }
        write_res = tokio::time::timeout(write_timeout, async {
            writer.write_all(bytes).await?;
            writer.flush().await
        }) => {
            match write_res {
                Ok(Ok(())) => Ok(true),
                Ok(Err(err)) => Err(DaemonError::Io(err)),
                Err(_) => Ok(false),
            }
        }
    }
}

#[cfg(all(test, unix))]
#[path = "server_tests.rs"]
mod tests;
