//! 后端输入源切换单飞 latest-wins 合并器（覆盖主窗、托盘、全局快捷键与前台自动化全部调用方）。
//!
//! 不变量：
//! - `std::sync::Mutex` 仅在纯内存状态读写期短持（`< 1 µs`），严禁跨越任何 `.await`；
//! - 任一时刻至多 1 次真实硬件切源在途；并发到达的新目标覆写 `latest_target`，前序未执行中间目标自动折叠；
//! - Leader 异常取消/Drop 时由 RAII 守卫释放 `in_flight` 并唤醒等待者无缝接管，绝不死锁或泄漏。

use std::future::Future;
use std::sync::Mutex;

use mm3a_protocol::InputSource;
use serde_json::Value;
use tokio::sync::Notify;

use crate::error::{
    CommandError, ErrorCode, TransportErrorChannel, infer_transport_channel_from_message,
};
use crate::snapshot::StudioSnapshotDto;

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

#[derive(Default)]
struct CoalescerInner {
    in_flight: bool,
    generation: u64,
    latest_target: Option<InputSource>,
    completed_generation: u64,
    last_result: Option<Result<StudioSnapshotDto, CommandError>>,
}

/// 进程内单飞 latest-wins 输入源切换调度器。
#[derive(Default)]
pub(crate) struct InputSwitchCoalescer {
    state: Mutex<CoalescerInner>,
    notify: Notify,
}

enum JoinDecision {
    BecomeLeader { target: InputSource, batch_gen: u64 },
    Wait { my_gen: u64 },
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
        let mut registered_gen: Option<u64> = None;

        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);

            let decision = {
                let mut guard = self
                    .state
                    .lock()
                    .map_err(|_| CommandError::internal("输入源切换合并器状态锁已损坏"))?;

                if let Some(my_gen) = registered_gen {
                    if guard.completed_generation >= my_gen {
                        let result = guard.last_result.clone().unwrap_or_else(|| {
                            Err(CommandError::internal("输入源切换合并器缺少完成结果"))
                        });
                        JoinDecision::AlreadyCompleted(Box::new(result))
                    } else if guard.in_flight {
                        notified.as_mut().enable();
                        JoinDecision::Wait { my_gen }
                    } else {
                        // 原 leader 提前取消后由唤醒的等待者无缝接管剩余最新目标。
                        let target = guard.latest_target.take().unwrap_or(requested);
                        guard.in_flight = true;
                        let batch_gen = guard.generation;
                        JoinDecision::BecomeLeader { target, batch_gen }
                    }
                } else {
                    guard.generation = guard.generation.saturating_add(1);
                    let my_gen = guard.generation;
                    if guard.in_flight {
                        guard.latest_target = Some(requested);
                        notified.as_mut().enable();
                        JoinDecision::Wait { my_gen }
                    } else {
                        guard.in_flight = true;
                        guard.latest_target = None;
                        JoinDecision::BecomeLeader {
                            target: requested,
                            batch_gen: my_gen,
                        }
                    }
                }
            };

            match decision {
                JoinDecision::AlreadyCompleted(res) => return *res,
                JoinDecision::Wait { my_gen } => {
                    registered_gen = Some(my_gen);
                    notified.await;
                }
                JoinDecision::BecomeLeader {
                    mut target,
                    mut batch_gen,
                } => {
                    return self
                        .drive_as_leader(
                            &mut target,
                            &mut batch_gen,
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
                    guard.latest_target = None;
                    guard.completed_generation = guard.generation;
                    guard.last_result = Some(res.clone());
                    guard.in_flight = false;
                    leader_guard.armed = false;
                    drop(guard);
                    self.notify.notify_waiters();
                    return res;
                }

                if let Some(pending) = guard.latest_target.take() {
                    *batch_gen = guard.generation;
                    Some(pending)
                } else {
                    guard.completed_generation = (*batch_gen).max(guard.completed_generation);
                    guard.last_result = Some(res.clone());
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
