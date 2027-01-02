//! 后端输入源切换单飞 latest-wins 合并器（覆盖主窗、托盘、全局快捷键与前台自动化全部调用方）。
//!
//! 不变量：
//! - `std::sync::Mutex` 仅在纯内存状态读写期短持（`< 1 µs`），严禁跨越任何 `.await`；
//! - 任一时刻至多 1 次真实硬件切源在途；并发到达的新目标覆写 `latest_target`，前序未执行中间目标自动折叠；
//! - Leader 异常取消/Drop 时由 RAII 守卫释放 `in_flight` 并唤醒等待者无缝接管，绝不死锁或泄漏。

use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock};

use mm3a_protocol::InputSource;
use serde_json::Value;
use tokio::sync::Notify;

use crate::error::{
    CommandError, ErrorCode, TransportErrorChannel, infer_transport_channel_from_message,
};
use crate::snapshot::StudioSnapshotDto;

pub(crate) fn build_transport_io_details(message: &str, is_timeout: bool) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("reason".to_owned(), serde_json::json!("transport_io"));
    if let Some(ch) = infer_transport_channel_from_message(message) {
        let label = match ch {
            TransportErrorChannel::Hid => "hid",
            TransportErrorChannel::Ble => "ble",
        };
        obj.insert("channel".to_owned(), serde_json::json!(label));
    }
    if is_timeout {
        obj.insert("transientTimeout".to_owned(), serde_json::json!(true));
    }
    Value::Object(obj)
}

impl CommandError {
    pub(crate) fn detail_reason(&self) -> Option<&str> {
        self.details.as_ref()?.get("reason")?.as_str()
    }

    pub(crate) fn is_ble_timeout(&self) -> bool {
        let details = self.details.as_ref();
        details
            .and_then(|v| v.get("reason"))
            .and_then(Value::as_str)
            == Some("ble_timeout")
            || details.and_then(|v| v.get("cause")).and_then(Value::as_str) == Some("ble_timeout")
    }

    /// 判定错误是否为传输层单次瞬态超时（覆盖 `BleResponseTimeout` 与 `TransportError::Timeout`）。
    pub(crate) fn is_transient_timeout(&self) -> bool {
        self.is_ble_timeout()
            || self
                .details
                .as_ref()
                .and_then(|d| d.get("transientTimeout"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
    }

    /// 识别传输错误归属通道：优先读取 `details.channel`，再按 `reason` 与错误文案兜底推断。
    pub(crate) fn transport_channel(&self) -> Option<TransportErrorChannel> {
        if let Some(ch) = self
            .details
            .as_ref()
            .and_then(|d| d.get("channel"))
            .and_then(Value::as_str)
        {
            match ch.trim().to_ascii_lowercase().as_str() {
                "hid" | "usb_hid" | "usb" => return Some(TransportErrorChannel::Hid),
                "ble" | "ble_gaia" | "gatt" => return Some(TransportErrorChannel::Ble),
                _ => {}
            }
        }
        match self.detail_reason() {
            Some("ble_timeout" | "ble_not_connected" | "ble_guard_non_bt_rejected") => {
                Some(TransportErrorChannel::Ble)
            }
            Some("hid_not_connected" | "hid_command_collision") => Some(TransportErrorChannel::Hid),
            _ => infer_transport_channel_from_message(&self.message),
        }
    }

    /// 切源宽限期内发生瞬态 I/O 错时标注 `details.reason = "switch_handoff_pending"`（保留 `channel`/`cause`）。
    pub(crate) fn mark_switch_handoff_pending(&mut self) {
        self.recoverable = true;
        let inferred = infer_transport_channel_from_message(&self.message);
        if !matches!(self.details, Some(Value::Object(_))) {
            self.details = Some(Value::Object(serde_json::Map::new()));
        }
        let Some(Value::Object(map)) = self.details.as_mut() else {
            return;
        };
        if let Some(prev) = map.get("reason").and_then(Value::as_str).map(str::to_owned)
            && prev != "switch_handoff_pending"
        {
            map.entry("cause".to_owned())
                .or_insert_with(|| Value::String(prev));
        }
        if !map.contains_key("channel")
            && let Some(ch) = inferred
        {
            let tag = match ch {
                TransportErrorChannel::Hid => "hid",
                TransportErrorChannel::Ble => "ble",
            };
            map.insert("channel".to_owned(), Value::String(tag.to_owned()));
        }
        map.insert(
            "reason".to_owned(),
            Value::String("switch_handoff_pending".to_owned()),
        );
    }
}

type SharedBatchResult = Arc<OnceLock<Result<StudioSnapshotDto, CommandError>>>;

#[derive(Default)]
struct CoalescerInner {
    in_flight: bool,
    generation: u64,
    active_target: Option<InputSource>,
    latest_target: Option<InputSource>,
    current_batch_result: Option<SharedBatchResult>,
}

/// 进程内单飞 latest-wins 输入源切换调度器。
#[derive(Default)]
pub(crate) struct InputSwitchCoalescer {
    state: Mutex<CoalescerInner>,
    notify: Notify,
}

enum JoinDecision {
    BecomeLeader {
        target: InputSource,
        batch_gen: u64,
        batch_result: SharedBatchResult,
    },
    Wait {
        batch_result: SharedBatchResult,
    },
    AlreadyCompleted(Box<Result<StudioSnapshotDto, CommandError>>),
}

struct LeaderGuard<'a> {
    coalescer: &'a InputSwitchCoalescer,
    armed: bool,
}

impl Drop for LeaderGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Ok(mut guard) = self.coalescer.state.lock() {
            // Leader 被取消时若尚无更新目标覆盖，必须把正在执行但未落定的目标还回 `latest_target`，
            // 防止被唤醒的早期等待者误用自己已过时的 `requested` 目标覆盖新意图。
            if guard.latest_target.is_none() {
                guard.latest_target = guard.active_target.take();
            } else {
                guard.active_target = None;
            }
            guard.in_flight = false;
        }
        self.coalescer.notify.notify_waiters();
    }
}

const fn is_fatal_switch_error(err: &CommandError) -> bool {
    matches!(
        err.code,
        ErrorCode::OtaInProgressBlocked
            | ErrorCode::UnsupportedCapability
            | ErrorCode::InvalidArgs
            | ErrorCode::IdentityRejected
            | ErrorCode::FlashProtectionBlocked
    )
}

impl InputSwitchCoalescer {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 排他单飞执行输入源切换：若当前已有切源在途，仅保留最新目标并在最终目标落定后共同返回结果。
    pub(crate) async fn run<F, Fut, R, Rfut>(
        &self,
        requested: InputSource,
        mut execute: F,
        mut on_intermediate_error: R,
    ) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnMut(InputSource) -> Fut,
        Fut: Future<Output = Result<StudioSnapshotDto, CommandError>>,
        R: FnMut(CommandError) -> Rfut,
        Rfut: Future<Output = ()>,
    {
        let mut joined_batch: Option<SharedBatchResult> = None;

        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);

            let decision = {
                let mut guard = self
                    .state
                    .lock()
                    .map_err(|_| CommandError::internal("输入源切换合并器状态锁已损坏"))?;

                if let Some(ref batch_slot) = joined_batch {
                    if let Some(result) = batch_slot.get() {
                        JoinDecision::AlreadyCompleted(Box::new(result.clone()))
                    } else if guard.in_flight {
                        notified.as_mut().enable();
                        JoinDecision::Wait {
                            batch_result: Arc::clone(batch_slot),
                        }
                    } else {
                        // 原 leader 提前取消后由唤醒的等待者无缝接管剩余最新目标，复用同一批次结果槽位。
                        let target = guard.latest_target.take().unwrap_or(requested);
                        guard.in_flight = true;
                        guard.active_target = Some(target);
                        let batch_gen = guard.generation;
                        let batch_result = guard
                            .current_batch_result
                            .clone()
                            .unwrap_or_else(|| Arc::clone(batch_slot));
                        guard.current_batch_result = Some(Arc::clone(&batch_result));
                        JoinDecision::BecomeLeader {
                            target,
                            batch_gen,
                            batch_result,
                        }
                    }
                } else {
                    guard.generation = guard.generation.saturating_add(1);
                    let my_gen = guard.generation;
                    if guard.in_flight {
                        guard.latest_target = Some(requested);
                        let batch_result = guard
                            .current_batch_result
                            .clone()
                            .unwrap_or_else(|| Arc::new(OnceLock::new()));
                        guard.current_batch_result = Some(Arc::clone(&batch_result));
                        notified.as_mut().enable();
                        JoinDecision::Wait { batch_result }
                    } else {
                        let batch_result = Arc::new(OnceLock::new());
                        guard.in_flight = true;
                        guard.active_target = Some(requested);
                        guard.latest_target = None;
                        guard.current_batch_result = Some(Arc::clone(&batch_result));
                        JoinDecision::BecomeLeader {
                            target: requested,
                            batch_gen: my_gen,
                            batch_result,
                        }
                    }
                }
            };

            match decision {
                JoinDecision::AlreadyCompleted(res) => return *res,
                JoinDecision::Wait { batch_result } => {
                    joined_batch = Some(batch_result);
                    notified.await;
                }
                JoinDecision::BecomeLeader {
                    mut target,
                    mut batch_gen,
                    batch_result,
                } => {
                    return self
                        .drive_as_leader(
                            &mut target,
                            &mut batch_gen,
                            &batch_result,
                            &mut execute,
                            &mut on_intermediate_error,
                        )
                        .await;
                }
            }
        }
    }

    async fn drive_as_leader<F, Fut, R, Rfut>(
        &self,
        target: &mut InputSource,
        batch_gen: &mut u64,
        batch_result: &SharedBatchResult,
        execute: &mut F,
        on_intermediate_error: &mut R,
    ) -> Result<StudioSnapshotDto, CommandError>
    where
        F: FnMut(InputSource) -> Fut,
        Fut: Future<Output = Result<StudioSnapshotDto, CommandError>>,
        R: FnMut(CommandError) -> Rfut,
        Rfut: Future<Output = ()>,
    {
        let mut leader_guard = LeaderGuard {
            coalescer: self,
            armed: true,
        };

        loop {
            let res = execute(*target).await;
            let next_target = {
                let mut guard = self
                    .state
                    .lock()
                    .map_err(|_| CommandError::internal("输入源切换合并器状态锁已损坏"))?;

                if let Err(ref err) = res
                    && is_fatal_switch_error(err)
                {
                    guard.active_target = None;
                    guard.latest_target = None;
                    guard.current_batch_result = None;
                    let _ = batch_result.set(res.clone());
                    guard.in_flight = false;
                    leader_guard.armed = false;
                    drop(guard);
                    self.notify.notify_waiters();
                    return res;
                }

                if let Some(pending) = guard.latest_target.take() {
                    *batch_gen = guard.generation;
                    guard.active_target = Some(pending);
                    Some(pending)
                } else {
                    guard.active_target = None;
                    guard.current_batch_result = None;
                    let _ = batch_result.set(res.clone());
                    guard.in_flight = false;
                    leader_guard.armed = false;
                    None
                }
            };

            if let Some(next) = next_target {
                if let Err(err) = res {
                    on_intermediate_error(err).await;
                }
                *target = next;
                continue;
            }

            self.notify.notify_waiters();
            return res;
        }
    }
}
