//! Windows Named Pipe 监听加固：禁止远端 SMB 客户端（`reject_remote_clients(true)`）、
//! 绑定仅当前用户可访问的 DACL（`D:P(A;;GA;;;<current-user-sid>)`）与瞬时连接错误自愈循环。

#![allow(unsafe_code)]

use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::sync::{Semaphore, watch};

use crate::protocol::DaemonError;
use crate::runtime::DaemonRuntime;
use crate::server::{DEFAULT_SERVER_WRITE_TIMEOUT, serve_ndjson_stream_with_write_timeout};

const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_USER_CLASS: u32 = 1;
const SDDL_REVISION_1: u32 = 1;
const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_millis(50);

type Handle = *mut c_void;
type Bool = i32;

#[repr(C)]
struct SidAndAttributes {
    sid: *mut c_void,
    attributes: u32,
}

#[repr(C)]
struct TokenUser {
    user: SidAndAttributes,
}

#[repr(C)]
struct SecurityAttributes {
    n_length: u32,
    lp_security_descriptor: *mut c_void,
    b_inherit_handle: Bool,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn CloseHandle(h_object: Handle) -> Bool;
    fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(
        process_handle: Handle,
        desired_access: u32,
        token_handle: *mut Handle,
    ) -> Bool;

    fn GetTokenInformation(
        token_handle: Handle,
        token_information_class: u32,
        token_information: *mut c_void,
        token_information_length: u32,
        return_length: *mut u32,
    ) -> Bool;

    fn ConvertSidToStringSidW(sid: *mut c_void, string_sid: *mut *mut u16) -> Bool;

    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        string_security_descriptor: *const u16,
        string_sd_revision: u32,
        security_descriptor: *mut *mut c_void,
        security_descriptor_size: *mut u32,
    ) -> Bool;
}

struct OwnedHandle(Handle);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` 由 `OpenProcessToken` 成功返回且仅在此处关闭一次。
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct LocalAllocPtr(*mut c_void);

impl Drop for LocalAllocPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` 由 `ConvertSidToStringSidW` / `ConvertStringSecurityDescriptorToSecurityDescriptorW` 通过 LocalAlloc 分配。
            unsafe {
                let _ = LocalFree(self.0);
            }
        }
    }
}

fn current_user_sid_string() -> std::io::Result<String> {
    let mut raw_token: Handle = std::ptr::null_mut();
    // SAFETY: `GetCurrentProcess()` 返回伪句柄，`raw_token` 为有效栈指针。
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut raw_token) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let token = OwnedHandle(raw_token);

    let mut required_len: u32 = 0;
    // SAFETY: 首次传入空指针查询 `TokenUser` 所需字节数。
    let first_ok = unsafe {
        GetTokenInformation(
            token.0,
            TOKEN_USER_CLASS,
            std::ptr::null_mut(),
            0,
            &raw mut required_len,
        )
    };
    if first_ok == 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER) {
            return Err(err);
        }
    }
    if required_len < u32::try_from(std::mem::size_of::<TokenUser>()).unwrap_or(16) {
        return Err(std::io::Error::other("GetTokenInformation 返回非法长度"));
    }

    let mut buf = vec![0_u8; required_len as usize];
    // SAFETY: `buf` 长度严格等于 `required_len`，由系统填充 `TokenUser` 结构与 SID 字节。
    let second_ok = unsafe {
        GetTokenInformation(
            token.0,
            TOKEN_USER_CLASS,
            buf.as_mut_ptr().cast::<c_void>(),
            required_len,
            &raw mut required_len,
        )
    };
    if second_ok == 0 {
        return Err(std::io::Error::last_os_error());
    }

    // SAFETY: `buf` 已按系统返回的 `TokenUser` 布局成功填充，读取其中的 `sid` 指针。
    let user_sid = unsafe {
        std::ptr::read_unaligned(buf.as_ptr().cast::<TokenUser>())
            .user
            .sid
    };
    if user_sid.is_null() {
        return Err(std::io::Error::other("TokenUser.User.Sid 为空"));
    }

    let mut sid_wide_ptr: *mut u16 = std::ptr::null_mut();
    // SAFETY: `user_sid` 为有效 SID，`sid_wide_ptr` 由系统 LocalAlloc 分配并交由 `LocalAllocPtr` 释放。
    if unsafe { ConvertSidToStringSidW(user_sid, &raw mut sid_wide_ptr) } == 0
        || sid_wide_ptr.is_null()
    {
        return Err(std::io::Error::last_os_error());
    }
    let _sid_guard = LocalAllocPtr(sid_wide_ptr.cast::<c_void>());

    let mut len = 0_usize;
    // SAFETY: `ConvertSidToStringSidW` 保证返回以 NUL 结尾的 UTF-16 字符串。
    unsafe {
        while *sid_wide_ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(sid_wide_ptr, len);
        Ok(String::from_utf16_lossy(slice))
    }
}

fn build_user_only_security_descriptor() -> std::io::Result<LocalAllocPtr> {
    let sid = current_user_sid_string()?;
    // D:P = 保护性 DACL（阻断继承），(A;;GA;;;<sid>) = 仅允许当前用户完全控制。
    let sddl = format!("D:P(A;;GA;;;{sid})");
    let wide_sddl: Vec<u16> = OsStr::new(&sddl).encode_wide().chain(Some(0)).collect();
    let mut sd_ptr: *mut c_void = std::ptr::null_mut();
    // SAFETY: `wide_sddl` 以 NUL 结尾，`sd_ptr` 由系统通过 LocalAlloc 分配并由 `LocalAllocPtr` 释放。
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide_sddl.as_ptr(),
            SDDL_REVISION_1,
            &raw mut sd_ptr,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || sd_ptr.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    Ok(LocalAllocPtr(sd_ptr))
}

fn create_secured_pipe(pipe_name: &str, first_instance: bool) -> std::io::Result<NamedPipeServer> {
    let sd_guard = build_user_only_security_descriptor()?;
    let mut sa = SecurityAttributes {
        n_length: u32::try_from(std::mem::size_of::<SecurityAttributes>())
            .map_err(|err| std::io::Error::other(err.to_string()))?,
        lp_security_descriptor: sd_guard.0,
        b_inherit_handle: 0,
    };
    let mut opts = ServerOptions::new();
    opts.first_pipe_instance(first_instance)
        .reject_remote_clients(true);
    // SAFETY: `sa` 指向当前调用帧内有效的 `SECURITY_ATTRIBUTES`，其 `lp_security_descriptor`
    // 在 `create_with_security_attributes_raw` 返回前一直由 `sd_guard` 保持有效。
    unsafe { opts.create_with_security_attributes_raw(pipe_name, (&raw mut sa).cast::<c_void>()) }
}

pub(crate) async fn serve_windows_pipe(
    runtime: Arc<DaemonRuntime>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<(), DaemonError> {
    let endpoint = runtime.config().endpoint.clone();
    let pipe_name = endpoint.to_string_lossy().to_string();
    let permits = Arc::new(Semaphore::new(runtime.config().max_clients.max(1)));

    let mut server = create_secured_pipe(&pipe_name, true)?;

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
            connect_res = server.connect() => {
                if let Err(err) = connect_res {
                    eprintln!("[mm3a-daemon] Windows Named Pipe 客户端连接异常（已隔离并重建监听实例）：{err}");
                    drop(server);
                    server = loop {
                        match create_secured_pipe(&pipe_name, false) {
                            Ok(next) => break next,
                            Err(create_err) => {
                                eprintln!("[mm3a-daemon] 重建 Windows Named Pipe 实例失败，稍后重试：{create_err}");
                                tokio::select! {
                                    _ = shutdown_rx.changed() => {
                                        if *shutdown_rx.borrow() {
                                            return Ok(());
                                        }
                                    }
                                    () = tokio::time::sleep(ACCEPT_ERROR_BACKOFF) => {}
                                }
                            }
                        }
                    };
                    continue;
                }

                let connected = server;
                server = loop {
                    match create_secured_pipe(&pipe_name, false) {
                        Ok(next) => break next,
                        Err(create_err) => {
                            eprintln!("[mm3a-daemon] 创建下一条 Windows Named Pipe 实例失败，稍后重试：{create_err}");
                            tokio::select! {
                                _ = shutdown_rx.changed() => {
                                    if *shutdown_rx.borrow() {
                                        return Ok(());
                                    }
                                }
                                () = tokio::time::sleep(ACCEPT_ERROR_BACKOFF) => {}
                            }
                        }
                    }
                };

                let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                    drop(connected);
                    continue;
                };
                let conn_runtime = Arc::clone(&runtime);
                let conn_shutdown = shutdown_rx.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ = serve_ndjson_stream_with_write_timeout(
                        connected,
                        conn_runtime,
                        conn_shutdown,
                        DEFAULT_SERVER_WRITE_TIMEOUT,
                    )
                    .await;
                });
            }
        }
    }
    Ok(())
}
