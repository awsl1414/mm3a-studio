//! 单拥有者异步串行会话调度、代际围栏核验、Fail-Closed 身份门控与完整时序配置。

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mm3a_protocol::constants::{
    GAIA_OP_CODE_MASK, GAIA_OP_ERROR_BIT, GAIA_PDU_HEADER_LEN, HID_OP_READ, HID_OP_WRITE,
    HID_REPORT_ID, HID_REPORT_LEN, HID_STALE_DRAIN_LIMIT,
};
use mm3a_protocol::{BootConfig, GaiaFeature, InputSource, gaia_ops};
use mm3a_transport::{
    ActivationFence, BleTransport, HidTransport, IdentityRejection, TransportError,
};
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::error::{CoreError, TransportChannel};

/// 单次 HID 读默认超时（ms）。
pub const DEFAULT_HID_READ_TIMEOUT_MS: u64 = 250;
/// 触发双片 `ACM8625S` I2C 重初始化（1,845 对寄存器写入）的 USB HID 指令读回超时（ms，实机常超 250 ms）。
pub const DEFAULT_HID_I2C_REINIT_TIMEOUT_MS: u64 = 1_500;
/// 触发双片 `ACM8625S` I2C 重初始化（1,845 对寄存器写入）的 BLE GAIA 指令专用超时（ms）。
pub const DEFAULT_BLE_I2C_REINIT_TIMEOUT_MS: u64 = 2_500;
/// 连续查询指令默认间隔（ms）。
pub const DEFAULT_QUERY_GAP_MS: u64 = 50;
/// 多段 `PEQ` 相邻频段写入默认间隔（ms）。
pub const DEFAULT_PEQ_BAND_DELAY_MS: u64 = 25;
/// 初始化多段 `PEQ` 回读（`HID 0x09`）相邻频段间的协作让步间隔（ms），避免打爆单核 RV32 音频主循环。
pub const DEFAULT_PEQ_READ_GAP_MS: u64 = 6;
/// 切换 `EQ_ACTIVE` 预设后默认稳定等待时长（ms）。
pub const DEFAULT_EQ_PRESET_SETTLE_MS: u64 = 150;
/// 连续 BLE `GAIA F23` 输入源切换间的默认最小硬件稳定冷却间隔（ms），匹配真实固件 `cm_sync + mp3_res_play + 1845 I2C` 窗口。
pub const DEFAULT_INPUT_SWITCH_SETTLE_MS: u64 = 900;
/// 切回蓝牙（`MODE 4`）后的硬件稳定冷却间隔（ms，额外覆盖 Classic BT 重连提示音窗口）。
pub const DEFAULT_BT_INPUT_SWITCH_SETTLE_MS: u64 = 1_150;
/// 切至非蓝牙源（USB/AUX/OPT/COAX）后的硬件稳定冷却间隔（ms）。
pub const DEFAULT_NON_BT_INPUT_SWITCH_SETTLE_MS: u64 = 850;
/// 触发 `HID 0x01` Flash 提交后默认稳定等待时长（ms）。
pub const DEFAULT_FLASH_COMMIT_SETTLE_MS: u64 = 200;
/// 设备打开或系统唤醒后默认稳定等待时长（ms）。
pub const DEFAULT_OPEN_OR_WAKE_SETTLE_MS: u64 = 1_000;
/// 原厂 `1.2.5` 上允许的低频 `PEQ` 余量提交（`HID 0x23`）最小间隔（ADR-002）。
pub const STOCK_PRE_GAIN_MIN_INTERVAL_MS: u64 = 500;
/// 用户实时交互写入后，后台 3 秒轮询自动退避让路的静默窗口（ms）。
pub const DEFAULT_USER_OP_BACKOFF_MS: u64 = 1_500;
/// 切源完成后的后台轮询静默保护窗（ms，防止后台快照/VU 刷新打满固件 4 槽 BLE RX 队列）。
pub const DEFAULT_INPUT_SWITCH_POLL_QUIET_MS: u64 = 2_200;
/// 离线单测模式下的 HID 读超时（ms）。
const TEST_HID_READ_TIMEOUT_MS: u64 = 50;

/// 返回当前 Unix 毫秒时间戳（时钟回退时饱和为 0，零 panic）。
#[inline]
pub fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|dur| u64::try_from(dur.as_millis()).ok())
        .unwrap_or(0)
}

/// 原子用户操作时间戳退避追踪器：防止后台定时轮询与用户高频滑块/控制写入争抢单拥有者会话锁。
#[derive(Debug, Default)]
pub struct UserOpBackoff {
    last_user_op_ms: AtomicU64,
}

impl UserOpBackoff {
    pub const fn new() -> Self {
        Self {
            last_user_op_ms: AtomicU64::new(0),
        }
    }

    /// 记录一次发生在当前时刻的用户控制写入。
    #[inline]
    pub fn record_now(&self) {
        self.record_at(current_unix_ms());
    }

    /// 使用单调不减语义记录用户控制写入时间戳（防止并发乱序把新时间戳覆盖回旧值）。
    #[inline]
    pub fn record_at(&self, now_ms: u64) {
        self.last_user_op_ms.fetch_max(now_ms, Ordering::AcqRel);
    }

    /// 读取最近一次用户控制写入时间戳（`0` 表示尚未发生）。
    #[inline]
    pub fn last_user_op_ms(&self) -> u64 {
        self.last_user_op_ms.load(Ordering::Acquire)
    }

    /// 判断在给定时刻 `now_ms` 下，是否仍处于 `window_ms` 退避窗口内（严格 `< window_ms` 退避）。
    #[inline]
    pub fn should_backoff_at(&self, now_ms: u64, window_ms: u64) -> bool {
        if window_ms == 0 {
            return false;
        }
        let last = self.last_user_op_ms.load(Ordering::Acquire);
        if last == 0 {
            return false;
        }
        now_ms.saturating_sub(last) < window_ms
    }

    /// 判断当前时刻后台轮询是否应退避让路。
    #[inline]
    pub fn should_backoff(&self, window_ms: u64) -> bool {
        self.should_backoff_at(current_unix_ms(), window_ms)
    }

    /// 重置时间戳（仅用于确定性单元测试隔离）。
    #[cfg(test)]
    pub fn reset(&self) {
        self.last_user_op_ms.store(0, Ordering::Release);
    }
}

static GLOBAL_USER_OP_BACKOFF: UserOpBackoff = UserOpBackoff::new();
static GLOBAL_INPUT_SWITCH_BACKOFF: UserOpBackoff = UserOpBackoff::new();

/// 记录一次进程级用户交互写入，令后台 3 秒轮询在 1.5 秒内自动退避。
#[inline]
pub fn record_user_control_op() {
    GLOBAL_USER_OP_BACKOFF.record_now();
}

/// 记录一次输入源切换操作，激活 `>= 2,000 ms` 的切源后后台轮询静默保护窗。
#[inline]
pub fn record_input_switch_op() {
    let now = current_unix_ms();
    GLOBAL_USER_OP_BACKOFF.record_at(now);
    GLOBAL_INPUT_SWITCH_BACKOFF.record_at(now);
}

/// 读取最近一次用户控制写入的毫秒时间戳。
#[inline]
pub fn last_user_control_op_ms() -> u64 {
    GLOBAL_USER_OP_BACKOFF.last_user_op_ms()
}

/// 判断后台 3 秒轮询当前是否应因最近用户控制写入或切源保护窗而退避让路。
#[inline]
pub fn should_backoff_background_poll() -> bool {
    GLOBAL_USER_OP_BACKOFF.should_backoff(DEFAULT_USER_OP_BACKOFF_MS)
        || GLOBAL_INPUT_SWITCH_BACKOFF.should_backoff(DEFAULT_INPUT_SWITCH_POLL_QUIET_MS)
}

/// 判断当前是否处于切源后的后台轮询静默保护窗内（`>= 2,000 ms`）。
#[inline]
pub fn should_backoff_input_switch_poll() -> bool {
    GLOBAL_INPUT_SWITCH_BACKOFF.should_backoff(DEFAULT_INPUT_SWITCH_POLL_QUIET_MS)
}

/// 按自定义窗口判断后台轮询是否应退避让路。
#[inline]
pub fn should_backoff_background_poll_within(window_ms: u64) -> bool {
    GLOBAL_USER_OP_BACKOFF.should_backoff(window_ms)
}

/// 完整实测控制器时序基线（`50/25/150/200/250/500/1000 ms`），允许离线单测设为 0 ms 延迟。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerTiming {
    /// 单次 HID 读超时（默认 `250 ms`）。
    pub hid_read_timeout_ms: u64,
    /// 触发双 `ACM8625S` I2C 重初始化的 USB HID 指令读回超时（默认 `1_500 ms`）。
    pub hid_i2c_reinit_timeout_ms: u64,
    /// 触发双 `ACM8625S` I2C 重初始化的 BLE GAIA 指令超时（默认 `2_500 ms`）。
    pub ble_i2c_reinit_timeout_ms: u64,
    /// 连续查询指令间隔（默认 `50 ms`）。
    pub query_gap_ms: u64,
    /// 多段 `PEQ` 相邻频段写入间隔（默认 `25 ms`）。
    pub peq_band_delay_ms: u64,
    /// 初始化多段 `PEQ` 回读相邻频段协作让步间隔（默认 `6 ms`，离线单测为 `0 ms`）。
    pub peq_read_gap_ms: u64,
    /// 切换 `EQ_ACTIVE` 预设后稳定等待时长（默认 `150 ms`）。
    pub eq_preset_settle_ms: u64,
    /// 连续 BLE `GAIA F23` 输入源切换间的最小硬件冷却间隔（默认 `900 ms`）。
    pub input_switch_settle_ms: u64,
    /// 触发 `HID 0x01` Flash 提交后稳定等待时长（默认 `200 ms`）。
    pub flash_commit_settle_ms: u64,
    /// 设备打开或系统唤醒后稳定等待时长（默认 `1_000 ms`）。
    pub open_or_wake_settle_ms: u64,
    /// 原厂 `1.2.5` 上允许的 `HID 0x23` 最小写入间隔（默认 `500 ms`）。
    pub stock_pre_gain_min_interval_ms: u64,
}

impl Default for ControllerTiming {
    fn default() -> Self {
        Self {
            hid_read_timeout_ms: DEFAULT_HID_READ_TIMEOUT_MS,
            hid_i2c_reinit_timeout_ms: DEFAULT_HID_I2C_REINIT_TIMEOUT_MS,
            ble_i2c_reinit_timeout_ms: DEFAULT_BLE_I2C_REINIT_TIMEOUT_MS,
            query_gap_ms: DEFAULT_QUERY_GAP_MS,
            peq_band_delay_ms: DEFAULT_PEQ_BAND_DELAY_MS,
            peq_read_gap_ms: DEFAULT_PEQ_READ_GAP_MS,
            eq_preset_settle_ms: DEFAULT_EQ_PRESET_SETTLE_MS,
            input_switch_settle_ms: DEFAULT_INPUT_SWITCH_SETTLE_MS,
            flash_commit_settle_ms: DEFAULT_FLASH_COMMIT_SETTLE_MS,
            open_or_wake_settle_ms: DEFAULT_OPEN_OR_WAKE_SETTLE_MS,
            stock_pre_gain_min_interval_ms: STOCK_PRE_GAIN_MIN_INTERVAL_MS,
        }
    }
}

impl ControllerTiming {
    /// 供离线单元测试使用的零等待时序配置（保留磨损限频间隔）。
    pub const fn fast_for_tests() -> Self {
        Self {
            hid_read_timeout_ms: TEST_HID_READ_TIMEOUT_MS,
            hid_i2c_reinit_timeout_ms: TEST_HID_READ_TIMEOUT_MS,
            ble_i2c_reinit_timeout_ms: TEST_HID_READ_TIMEOUT_MS,
            query_gap_ms: 0,
            peq_band_delay_ms: 0,
            peq_read_gap_ms: 0,
            eq_preset_settle_ms: 0,
            input_switch_settle_ms: 0,
            flash_commit_settle_ms: 0,
            open_or_wake_settle_ms: 0,
            stock_pre_gain_min_interval_ms: STOCK_PRE_GAIN_MIN_INTERVAL_MS,
        }
    }
}

/// 会话级 `v2.1 HID 0x3B`（VU 遥测）探测缓存状态。
pub(crate) const HID_VU_V21_UNKNOWN: u8 = 0;
pub(crate) const HID_VU_V21_SUPPORTED: u8 = 1;
pub(crate) const HID_VU_V21_UNSUPPORTED: u8 = 2;

/// 纯 BLE 连接代际内的静态/低频配置缓存（消除后台轮询对不自变配置项的重复 GATT 往返）。
///
/// 失效边界：断连、休眠/唤醒代际推进（`generation`）、传输热插拔、固件轨道复探、手动强制刷新，
/// 以及任何修改对应配置字段的写命令（含写失败路径先清空防脏读）。
#[derive(Debug, Clone, Default)]
pub(crate) struct BleStaticConfigCache {
    pub generation: u64,
    /// `v2-full+` `F31 op 0x01` 自动休眠静态配置 `(auto_sleep_enabled, timeout_sec)`。
    pub v2_auto_sleep: Option<(bool, u16)>,
    /// `v2-full+` `F31 op 0x08` 开机配置（`boot_default_source`/`prompt_tone_muted`/`usb_keepalive`）。
    pub v2_boot_config: Option<BootConfig>,
    /// `Stock125` / `V2Lite` `F0` 固件版本字符串。
    pub legacy_firmware_version: Option<String>,
    /// `Stock125` / `V2Lite` `F30` 左右声道反转开关。
    pub legacy_lr_reverse: Option<bool>,
    /// `Stock125` / `V2Lite` `F14` 提示音静音状态（`true` = muted）。
    pub legacy_prompt_tone_muted: Option<bool>,
    /// `Stock125` / `V2Lite` `F16` Sony LDAC 开关。
    pub legacy_ldac_hires: Option<bool>,
}

impl BleStaticConfigCache {
    /// 校验会话代际：系统休眠/重连推进代际后自动清空旧代际缓存。
    pub fn ensure_generation(&mut self, generation: u64) {
        if self.generation != generation {
            *self = Self {
                generation,
                ..Self::default()
            };
        }
    }

    pub fn clear(&mut self) {
        let generation = self.generation;
        *self = Self {
            generation,
            ..Self::default()
        };
    }

    pub fn clear_legacy_controls(&mut self) {
        self.legacy_lr_reverse = None;
        self.legacy_prompt_tone_muted = None;
        self.legacy_ldac_hires = None;
    }
}

/// 由单拥有者异步互斥锁保护的动态传输句柄、限频与互斥护栏状态。
pub(crate) struct SessionState {
    pub hid: Option<Arc<dyn HidTransport>>,
    pub ble: Option<Arc<dyn BleTransport>>,
    pub last_stock_pre_gain_write: Option<Instant>,
    pub last_ble_input_switch_at: Option<Instant>,
    pub last_ble_input_switch_target: Option<InputSource>,
    /// 本连接代际内是否已确认固件 RAM `V2_FLAG_USB_KEEPALIVE` 处于激活态（建链/断连/重启后清零）。
    pub usb_keepalive_ram_armed: bool,
    pub multipoint_labs_enabled: bool,
    pub ldac_enabled: Option<bool>,
    /// 纯 BLE 连接代际内的静态/低频配置缓存。
    pub ble_static_cache: BleStaticConfigCache,
    /// 最近一次能力探测顺带解析的一次性初始快照缓存（消费或任意写命令立即清空）。
    pub probed_snapshot: Option<crate::probe::ProbedSnapshotCache>,
    /// 本次 USB HID 会话内对 `v2.1 HID 0x3B` 的探测缓存（`UNKNOWN`/`SUPPORTED`/`UNSUPPORTED`）。
    pub hid_vu_v21_support: AtomicU8,
}

impl SessionState {
    pub fn invalidate_probed_snapshot(&mut self) {
        self.probed_snapshot = None;
    }

    pub fn invalidate_ble_static_cache(&mut self) {
        self.ble_static_cache.clear();
        self.probed_snapshot = None;
    }

    /// 驱逐异常 USB HID 句柄并重置 HID 侧瞬态缓存，严禁触碰健康 BLE 句柄。
    pub fn evict_hid(&mut self) {
        self.hid = None;
        self.invalidate_ble_static_cache();
        self.hid_vu_v21_support
            .store(HID_VU_V21_UNKNOWN, Ordering::Release);
    }

    /// 传输热插拔、断连、OTA 或重启边界统一清空易失蓝牙会话状态与纯 BLE 静态配置缓存。
    pub fn reset_volatile_bt_session_state(&mut self) {
        self.usb_keepalive_ram_armed = false;
        self.multipoint_labs_enabled = false;
        self.ldac_enabled = None;
        self.invalidate_ble_static_cache();
    }
}

/// 代际绑定句柄，用于在休眠或热插拔后拦截旧代际在途请求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionGeneration(pub u64);

/// 封装 `ActivationFence` 与单拥有者异步串行互斥锁的底层会话管理器。
pub(crate) struct SessionManager {
    pub state: Mutex<SessionState>,
    pub fence: ActivationFence,
    pub bound_generation: AtomicU64,
    /// 序列化 `fence.activate()` 与 `bound_generation` 更新及读取，消除并发 `reactivate()` 倒退与半更新窗口。
    reactivate_lock: std::sync::Mutex<()>,
}

impl SessionManager {
    pub fn new(hid: Option<Arc<dyn HidTransport>>, ble: Option<Arc<dyn BleTransport>>) -> Self {
        let fence = ActivationFence::new();
        let initial_gen = fence.activate();
        Self {
            state: Mutex::new(SessionState {
                hid,
                ble,
                last_stock_pre_gain_write: None,
                last_ble_input_switch_at: None,
                last_ble_input_switch_target: None,
                usb_keepalive_ram_armed: false,
                multipoint_labs_enabled: false,
                ldac_enabled: None,
                ble_static_cache: BleStaticConfigCache {
                    generation: initial_gen,
                    ..BleStaticConfigCache::default()
                },
                probed_snapshot: None,
                hid_vu_v21_support: AtomicU8::new(HID_VU_V21_UNKNOWN),
            }),
            fence,
            bound_generation: AtomicU64::new(initial_gen),
            reactivate_lock: std::sync::Mutex::new(()),
        }
    }

    pub fn current_bound_generation(&self) -> u64 {
        self.bound_generation.load(Ordering::Acquire)
    }

    pub fn reactivate(&self) -> u64 {
        let _guard = self
            .reactivate_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next = self.fence.activate();
        self.bound_generation.fetch_max(next, Ordering::AcqRel);
        next
    }

    /// 校验当前绑定代际或显式代际令牌是否仍然活跃，失效立即返回 `CoreError::StaleGeneration`。
    pub fn verify_live(&self, expected_gen: u64) -> Result<(), CoreError> {
        if !self.fence.is_live(expected_gen) {
            let current = self.fence.state().generation;
            return Err(CoreError::StaleGeneration {
                expected: expected_gen,
                current,
            });
        }
        Ok(())
    }

    pub fn verify_current_live(&self) -> Result<(), CoreError> {
        let _guard = self
            .reactivate_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.verify_live(self.current_bound_generation())
    }
}

/// 每次 USB HID I/O 前强制执行 Fail-Closed 物理身份校验，彻底根除 `identity() == None` 静默放行。
pub(crate) fn verify_hid_identity(hid: &dyn HidTransport) -> Result<(), CoreError> {
    let identity = hid.identity().ok_or(TransportError::IdentityRejected(
        IdentityRejection::MissingIdentity,
    ))?;
    identity
        .verify_usb_device_fail_closed()
        .map_err(TransportError::IdentityRejected)?;
    Ok(())
}

/// 每次 BLE I/O 前强制执行 Fail-Closed 身份校验。
pub(crate) fn verify_ble_identity(ble: &dyn BleTransport) -> Result<(), CoreError> {
    let identity = ble.identity().ok_or(TransportError::IdentityRejected(
        IdentityRejection::MissingIdentity,
    ))?;
    identity
        .verify_ble_fail_closed()
        .map_err(TransportError::IdentityRejected)?;
    Ok(())
}

/// 在已持有单拥有者会话锁的前提下执行一次 `HID 0x4B` 写-读交换。
///
/// 1. 强制校验 USB Fail-Closed 物理身份；
/// 2. 最多执行 64 次非阻塞排空读；
/// 3. 收到合法 `4B 80` 响应但 `buf[2] != request[2]` 时显式返回 `CoreError::HidCommandCollision`（`WebHID` 串包告警）。
pub(crate) async fn hid_exchange_locked(
    hid: &dyn HidTransport,
    request: &[u8; HID_REPORT_LEN],
    timeout_ms: u64,
) -> Result<Option<[u8; HID_REPORT_LEN]>, CoreError> {
    verify_hid_identity(hid)?;
    if request[1] == HID_OP_WRITE {
        record_user_control_op();
    }
    let _ = hid
        .drain_stale_reports(HID_STALE_DRAIN_LIMIT)
        .await
        .map_err(|err| CoreError::transport_on(TransportChannel::Hid, err))?;
    hid.write_report(request)
        .await
        .map_err(|err| CoreError::transport_on(TransportChannel::Hid, err))?;
    let reply = hid
        .read_report(timeout_ms)
        .await
        .map_err(|err| CoreError::transport_on(TransportChannel::Hid, err))?;
    if let Some(buf) = reply {
        let expected_cmd = request[2];
        if buf[0] == HID_REPORT_ID && buf[1] == HID_OP_READ && buf[2] != expected_cmd {
            tracing::warn!(
                expected = format_args!("0x{expected_cmd:02X}"),
                actual = format_args!("0x{:02X}", buf[2]),
                "检测到 USB HID 命令串包"
            );
            return Err(CoreError::HidCommandCollision {
                expected: expected_cmd,
                actual: buf[2],
            });
        }
    } else {
        tracing::debug!(
            cmd = format_args!("0x{:02X}", request[2]),
            timeout_ms,
            "USB HID 读回超时"
        );
    }
    Ok(reply)
}

/// 在已持有单拥有者会话锁的前提下执行一次 `HID 0x4B` 纯写入。
pub(crate) async fn hid_write_locked(
    hid: &dyn HidTransport,
    request: &[u8; HID_REPORT_LEN],
) -> Result<(), CoreError> {
    verify_hid_identity(hid)?;
    record_user_control_op();
    hid.write_report(request)
        .await
        .map_err(|err| CoreError::transport_on(TransportChannel::Hid, err))?;
    Ok(())
}

/// 在已持有单拥有者会话锁的前提下执行一次 BLE GAIA 纯写入（如 `F14`/`F16`/`F24`）。
pub(crate) async fn ble_gaia_write_locked(
    ble: &dyn BleTransport,
    pdu: &[u8],
) -> Result<(), CoreError> {
    verify_ble_identity(ble)?;
    if !ble.is_connected() {
        return Err(CoreError::Transport(TransportError::Disconnected));
    }
    record_user_control_op();
    ble.write_gaia(pdu)
        .await
        .map_err(|err| CoreError::transport_on(TransportChannel::Ble, err))?;
    Ok(())
}

/// 在已持有单拥有者会话锁的前提下执行一次 BLE GAIA 控制写入-确认交换，并记录用户操作退避时间戳。
pub(crate) async fn ble_gaia_write_exchange_locked(
    ble: &dyn BleTransport,
    pdu: &[u8],
    timeout_ms: u64,
) -> Result<Option<Vec<u8>>, CoreError> {
    record_user_control_op();
    ble_gaia_exchange_locked(ble, pdu, timeout_ms).await
}

/// 判断收到的 BLE GAIA 下行通知是否与当前在途请求的 `(vendor, feature, op[, sub_op])` 匹配。
///
/// 用于丢弃前序超时指令迟到的回包或无关异步通知，防止通知队列串包污染后续指令；
/// 同 `(feature, op)` 的固件错误帧（`op | 0x80`）仍视为匹配并交由上层解码器显式报错。
pub(crate) fn gaia_response_matches_request(request: &[u8], response: &[u8]) -> bool {
    if request.len() < GAIA_PDU_HEADER_LEN || response.len() < GAIA_PDU_HEADER_LEN {
        return false;
    }
    if response[0] != request[0] || response[1] != request[1] {
        return false;
    }
    if response[2] != (request[2] | 0x01) {
        return false;
    }
    if (response[3] & GAIA_OP_CODE_MASK) != (request[3] & GAIA_OP_CODE_MASK) {
        return false;
    }
    // F31 op 0x0F 复用 LR_BALANCE (0x01) 与 MONO_DOWNMIX (0x02) 两个子操作码，
    // 非错误响应需额外核对子操作码，防止两者迟到回包互相串包。
    if request[2] == GaiaFeature::UnifiedV2.request_byte()
        && request[3] == gaia_ops::F31_ACOUSTIC_CAL
        && request.len() >= 5
        && (response[3] & GAIA_OP_ERROR_BIT) == 0
    {
        return response.get(4) == Some(&request[4]);
    }
    true
}

/// 在已持有单拥有者会话锁的前提下执行一次 BLE GAIA 写-读交换。
///
/// 1. 写入前先排空最多 `HID_STALE_DRAIN_LIMIT` 条历史残留通知；
/// 2. 读取响应时在总截止时间 `timeout_ms` 与有界次数内跳过不匹配 `(feature, op)` 的迟到包，
///    杜绝慢速 I2C 指令迟到 ACK 污染下一条命令。
pub(crate) async fn ble_gaia_exchange_locked(
    ble: &dyn BleTransport,
    pdu: &[u8],
    timeout_ms: u64,
) -> Result<Option<Vec<u8>>, CoreError> {
    verify_ble_identity(ble)?;
    if !ble.is_connected() {
        return Err(CoreError::Transport(TransportError::Disconnected));
    }
    let _ = ble
        .drain_stale_gaia_notifications(HID_STALE_DRAIN_LIMIT)
        .await
        .map_err(|err| CoreError::transport_on(TransportChannel::Ble, err))?;
    ble.write_gaia(pdu)
        .await
        .map_err(|err| CoreError::transport_on(TransportChannel::Ble, err))?;

    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    for attempt in 0..HID_STALE_DRAIN_LIMIT {
        let wait_ms = if timeout_ms == 0 {
            if attempt > 0 {
                break;
            }
            0
        } else {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remaining = deadline.saturating_duration_since(now);
            u64::try_from(remaining.as_millis())
                .unwrap_or(u64::MAX)
                .max(1)
        };

        let Some(rsp) = ble
            .read_gaia_notification(wait_ms)
            .await
            .map_err(|err| CoreError::transport_on(TransportChannel::Ble, err))?
        else {
            tracing::debug!(
                feature = format_args!("0x{:02X}", pdu.get(2).copied().unwrap_or(0)),
                op = format_args!("0x{:02X}", pdu.get(3).copied().unwrap_or(0)),
                timeout_ms,
                "BLE GAIA 通知等待超时"
            );
            return Ok(None);
        };
        if gaia_response_matches_request(pdu, &rsp) {
            return Ok(Some(rsp));
        }
    }
    tracing::debug!(
        feature = format_args!("0x{:02X}", pdu.get(2).copied().unwrap_or(0)),
        op = format_args!("0x{:02X}", pdu.get(3).copied().unwrap_or(0)),
        timeout_ms,
        "BLE GAIA 通知在排空窗口内未收到匹配回包"
    );
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_op_backoff_yields_within_window_and_resumes_at_boundary() {
        let backoff = UserOpBackoff::new();
        assert_eq!(backoff.last_user_op_ms(), 0);
        assert!(!backoff.should_backoff_at(10_000, DEFAULT_USER_OP_BACKOFF_MS));

        backoff.record_at(10_000);
        assert_eq!(backoff.last_user_op_ms(), 10_000);
        assert!(backoff.should_backoff_at(10_000, DEFAULT_USER_OP_BACKOFF_MS));
        assert!(backoff.should_backoff_at(11_499, DEFAULT_USER_OP_BACKOFF_MS));
        assert!(!backoff.should_backoff_at(11_500, DEFAULT_USER_OP_BACKOFF_MS));
        assert!(!backoff.should_backoff_at(12_000, DEFAULT_USER_OP_BACKOFF_MS));

        // 并发乱序写入更旧时间戳时保持单调不倒退。
        backoff.record_at(9_000);
        assert_eq!(backoff.last_user_op_ms(), 10_000);

        // 零窗口始终不退避；重置后恢复空闲态。
        assert!(!backoff.should_backoff_at(10_100, 0));
        backoff.reset();
        assert_eq!(backoff.last_user_op_ms(), 0);
        assert!(!backoff.should_backoff_at(10_100, DEFAULT_USER_OP_BACKOFF_MS));
    }

    #[test]
    fn global_user_op_backoff_records_monotonic_timestamp() {
        let before = last_user_control_op_ms();
        record_user_control_op();
        let after = last_user_control_op_ms();
        assert!(after >= before);
        assert!(after > 0);
        assert!(should_backoff_background_poll_within(
            DEFAULT_USER_OP_BACKOFF_MS
        ));
    }
}
