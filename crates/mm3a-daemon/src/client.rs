//! 跨平台异步 NDJSON JSON-RPC 2.0 客户端（[`DaemonClient`]）与强类型高层封装（[`DaemonRpcBackend`]）。
//!
//! 供下游 `mm3a-cli`、`apps/studio/src-tauri` 与自动化脚本复用，支持单次请求/响应、
//! 乐观并发 `expectedRevision` 与持续事件流订阅。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_core::{
    AcmI2cReadRequest, AcmI2cReadResult, AcmI2cWriteRequest, AcmI2cWriteResult, ImportedApoPeq,
    PreGainWritePurpose, RamSnapshotRegion, RamSnapshotResult,
};
use mm3a_protocol::{
    DebugAgentStatus, DeviceCapabilities, DeviceSnapshot, EqPreset, FirmwareTrack, FrPoint,
    InputSource, LedConfig, PeqBand, PersistenceMode, StereoVuTelemetry, TargetCurveProfile,
    VolumeCommand,
};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

use crate::protocol::{
    DaemonError, DaemonHealth, DaemonStatus, EventTopic, MAX_NDJSON_LINE_BYTES, OtaSessionStatus,
    RequestId, RpcEvent, RpcMethod, RpcRequest, RpcResponse, ServerFrame,
};
use crate::server::{ReadLineStatus, read_bounded_line};

trait AsyncDuplexStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncDuplexStream for T {}

/// 长连接异步 NDJSON JSON-RPC 2.0 守护进程客户端。
pub struct DaemonClient {
    reader: BufReader<tokio::io::ReadHalf<Box<dyn AsyncDuplexStream>>>,
    writer: tokio::io::WriteHalf<Box<dyn AsyncDuplexStream>>,
    client_name: String,
    next_id: AtomicU64,
    buffered_events: VecDeque<RpcEvent>,
}

impl std::fmt::Debug for DaemonClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonClient")
            .field("client_name", &self.client_name)
            .field("buffered_events", &self.buffered_events.len())
            .finish_non_exhaustive()
    }
}

impl DaemonClient {
    /// 连接到本地单拥有者守护进程端点（Linux/macOS Unix Domain Socket 或 Windows Named Pipe）。
    pub async fn connect(
        endpoint: impl AsRef<Path>,
        client_name: impl Into<String>,
    ) -> Result<Self, DaemonError> {
        let endpoint_path = endpoint.as_ref();
        #[cfg(unix)]
        let boxed: Box<dyn AsyncDuplexStream> = {
            let stream = tokio::net::UnixStream::connect(endpoint_path).await?;
            Box::new(stream)
        };
        #[cfg(windows)]
        let boxed: Box<dyn AsyncDuplexStream> = {
            tokio::task::yield_now().await;
            let name = endpoint_path.to_string_lossy().to_string();
            let stream = tokio::net::windows::named_pipe::ClientOptions::new().open(&name)?;
            Box::new(stream)
        };

        let (read_half, write_half) = tokio::io::split(boxed);
        Ok(Self {
            reader: BufReader::new(read_half),
            writer: write_half,
            client_name: client_name.into(),
            next_id: AtomicU64::new(1),
            buffered_events: VecDeque::new(),
        })
    }

    /// 发送单条标准 RPC 请求并等待对应 `RpcResponse`；期间到达的广播事件将缓存供 [`Self::next_event`] 读取。
    pub async fn call(
        &mut self,
        method: RpcMethod,
        params: Value,
        expected_revision: Option<u64>,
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
        self.writer.write_all(line.as_bytes()).await?;
        self.writer.flush().await?;

        loop {
            match self.read_next_frame().await? {
                Some(ServerFrame::Response(rsp)) => return Ok(rsp),
                Some(ServerFrame::Event(evt)) => {
                    self.buffered_events.push_back(evt);
                }
                None => return Err(DaemonError::ConnectionClosed),
            }
        }
    }

    /// 发送原始 JSON 文本行（供集成测试验证未知方法或畸形帧拦截）。
    pub async fn send_raw_line(&mut self, raw_line: &str) -> Result<RpcResponse, DaemonError> {
        let mut line = raw_line.to_owned();
        if !line.ends_with('\n') {
            line.push('\n');
        }
        self.writer.write_all(line.as_bytes()).await?;
        self.writer.flush().await?;

        loop {
            match self.read_next_frame().await? {
                Some(ServerFrame::Response(rsp)) => return Ok(rsp),
                Some(ServerFrame::Event(evt)) => self.buffered_events.push_back(evt),
                None => return Err(DaemonError::ConnectionClosed),
            }
        }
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

/// 面向下游 `apps/studio/src-tauri` 与 `mm3a-cli` 的强类型异步守护进程客户端后端。
#[derive(Debug, Clone)]
pub struct DaemonRpcBackend {
    endpoint: PathBuf,
    client_name: String,
}

impl DaemonRpcBackend {
    pub fn new(endpoint: impl Into<PathBuf>, client_name: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            client_name: client_name.into(),
        }
    }

    pub fn endpoint(&self) -> &Path {
        &self.endpoint
    }

    /// 打开一条持久事件订阅连接。
    pub async fn connect_client(&self) -> Result<DaemonClient, DaemonError> {
        DaemonClient::connect(&self.endpoint, self.client_name.clone()).await
    }

    /// 发送单次 RPC 调用并解包 `(revision, result)`，遇到业务错误直接返回 `DaemonError::Rpc`。
    pub async fn call_value(
        &self,
        method: RpcMethod,
        params: Value,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        let mut client = self.connect_client().await?;
        let rsp = client.call(method, params, expected_revision).await?;
        if rsp.ok {
            let result = rsp.result.unwrap_or_else(|| json!({}));
            Ok((rsp.revision, result))
        } else {
            let err = rsp
                .error
                .unwrap_or_else(|| crate::protocol::RpcErrorObject {
                    code: crate::protocol::RpcErrorCode::InternalError,
                    message: "守护进程返回 ok=false 但缺少 error 对象".to_owned(),
                    recoverable: false,
                    details: None,
                });
            Err(DaemonError::from(err))
        }
    }

    pub async fn ping(&self) -> Result<(u64, Value), DaemonError> {
        self.call_value(RpcMethod::DaemonPing, json!({}), None)
            .await
    }

    pub async fn health(&self) -> Result<DaemonHealth, DaemonError> {
        let (_, val) = self
            .call_value(RpcMethod::DaemonHealth, json!({}), None)
            .await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn status(&self) -> Result<DaemonStatus, DaemonError> {
        let (_, val) = self
            .call_value(RpcMethod::DaemonStatus, json!({}), None)
            .await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn probe(&self) -> Result<(u64, FirmwareTrack, DeviceCapabilities), DaemonError> {
        let (rev, val) = self
            .call_value(RpcMethod::DeviceProbe, json!({}), None)
            .await?;
        let track: FirmwareTrack =
            serde_json::from_value(val.get("track").cloned().unwrap_or(Value::Null))?;
        let caps: DeviceCapabilities =
            serde_json::from_value(val.get("capabilities").cloned().unwrap_or(Value::Null))?;
        Ok((rev, track, caps))
    }

    pub async fn snapshot(&self) -> Result<(u64, DeviceSnapshot), DaemonError> {
        let (rev, val) = self
            .call_value(RpcMethod::DeviceSnapshot, json!({}), None)
            .await?;
        Ok((rev, serde_json::from_value(val)?))
    }

    pub async fn read_vu_telemetry(&self) -> Result<(u64, StereoVuTelemetry), DaemonError> {
        let (rev, val) = self
            .call_value(RpcMethod::DeviceReadVuTelemetry, json!({}), None)
            .await?;
        Ok((rev, serde_json::from_value(val)?))
    }

    pub async fn read_peq_bands(&self) -> Result<(u64, Vec<PeqBand>), DaemonError> {
        let (rev, val) = self
            .call_value(RpcMethod::DeviceReadPeqBands, json!({}), None)
            .await?;
        let bands: Vec<PeqBand> =
            serde_json::from_value(val.get("bands").cloned().unwrap_or(Value::Null))?;
        Ok((rev, bands))
    }

    pub async fn set_input_source(
        &self,
        source: InputSource,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetInputSource,
            json!({ "source": source }),
            expected_revision,
        )
        .await
    }

    pub async fn set_master_volume(
        &self,
        volume: u8,
        mute: Option<bool>,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetMasterVolume,
            json!({ "volume": volume, "mute": mute }),
            expected_revision,
        )
        .await
    }

    pub async fn apply_volume_command(
        &self,
        cmd: VolumeCommand,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceApplyVolumeCommand,
            serde_json::to_value(cmd)?,
            expected_revision,
        )
        .await
    }

    pub async fn step_pre_gain(
        &self,
        delta_db: f32,
        purpose: PreGainWritePurpose,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        let purpose_str = match purpose {
            PreGainWritePurpose::InteractiveVolume => "volume",
            PreGainWritePurpose::PeqHeadroom => "peq_headroom",
        };
        self.call_value(
            RpcMethod::DeviceStepPreGain,
            json!({ "deltaDb": delta_db, "purpose": purpose_str }),
            expected_revision,
        )
        .await
    }

    pub async fn set_eq_preset(
        &self,
        preset: EqPreset,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetEqPreset,
            json!({ "preset": preset }),
            expected_revision,
        )
        .await
    }

    pub async fn set_pre_gain(
        &self,
        db: f32,
        purpose: PreGainWritePurpose,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        let purpose_str = match purpose {
            PreGainWritePurpose::InteractiveVolume => "volume",
            PreGainWritePurpose::PeqHeadroom => "peq_headroom",
        };
        self.call_value(
            RpcMethod::DeviceSetPreGain,
            json!({ "db": db, "purpose": purpose_str }),
            expected_revision,
        )
        .await
    }

    pub async fn set_lr_reverse(
        &self,
        reversed: bool,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetLrReverse,
            json!({ "reversed": reversed }),
            expected_revision,
        )
        .await
    }

    pub async fn set_lr_reverse_with_persistence(
        &self,
        reversed: bool,
        persistence: PersistenceMode,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetLrReverse,
            json!({ "reversed": reversed, "persistence": persistence }),
            expected_revision,
        )
        .await
    }

    pub async fn set_lr_balance(
        &self,
        left_attenuation_db: f32,
        right_attenuation_db: f32,
        persist: bool,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetLrBalance,
            json!({
                "leftAttenuationDb": left_attenuation_db,
                "rightAttenuationDb": right_attenuation_db,
                "persist": persist,
                "persistence": PersistenceMode::from_bool(persist),
            }),
            expected_revision,
        )
        .await
    }

    pub async fn set_mono_downmix(
        &self,
        enabled: bool,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetMonoDownmix,
            json!({ "enabled": enabled }),
            expected_revision,
        )
        .await
    }

    pub async fn set_led_config(
        &self,
        cfg: &LedConfig,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetLedConfig,
            serde_json::to_value(cfg)?,
            expected_revision,
        )
        .await
    }

    pub async fn set_auto_sleep(
        &self,
        enabled: bool,
        timeout_sec: Option<u16>,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        let params = match timeout_sec {
            Some(tmo) => json!({ "enabled": enabled, "timeoutSec": tmo }),
            None => json!({ "enabled": enabled }),
        };
        self.call_value(RpcMethod::DeviceSetAutoSleep, params, expected_revision)
            .await
    }

    pub async fn set_auto_sleep_with_persistence(
        &self,
        enabled: bool,
        timeout_sec: Option<u16>,
        persistence: PersistenceMode,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        let params = match timeout_sec {
            Some(tmo) => {
                json!({ "enabled": enabled, "timeoutSec": tmo, "persistence": persistence })
            }
            None => json!({ "enabled": enabled, "persistence": persistence }),
        };
        self.call_value(RpcMethod::DeviceSetAutoSleep, params, expected_revision)
            .await
    }

    /// 设置纯 RAM 临时定时关机（`HID 0x2E`，零 NVRAM 写入，绝不借道 `device.set_auto_sleep`）。
    pub async fn set_off_timer(
        &self,
        enabled: bool,
        minutes: u8,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetOffTimer,
            json!({ "enabled": enabled, "minutes": minutes }),
            expected_revision,
        )
        .await
    }

    pub async fn set_prompt_tone_with_persistence(
        &self,
        muted: bool,
        volume: u8,
        persistence: PersistenceMode,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetPromptTone,
            json!({
                "muted": muted,
                "volume": volume,
                "persistence": persistence,
            }),
            expected_revision,
        )
        .await
    }

    pub async fn set_bt_game_mode(
        &self,
        enabled: bool,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetBtGameMode,
            json!({ "enabled": enabled }),
            expected_revision,
        )
        .await
    }

    pub async fn set_bt_game_mode_with_persistence(
        &self,
        enabled: bool,
        persistence: PersistenceMode,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetBtGameMode,
            json!({ "enabled": enabled, "persistence": persistence }),
            expected_revision,
        )
        .await
    }

    pub async fn set_multipoint_labs(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetMultipointLabs,
            json!({
                "enabled": enabled,
                "acknowledgeLabsRisk": acknowledge_labs_risk,
                "disableLdacAutomatically": disable_ldac_automatically,
            }),
            expected_revision,
        )
        .await
    }

    pub async fn set_multipoint_labs_with_persistence(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceSetMultipointLabs,
            json!({
                "enabled": enabled,
                "acknowledgeLabsRisk": acknowledge_labs_risk,
                "disableLdacAutomatically": disable_ldac_automatically,
                "persistence": persistence,
            }),
            expected_revision,
        )
        .await
    }

    pub async fn clear_bt_pair_and_power_off(
        &self,
        confirmed: bool,
        expected_revision: Option<u64>,
    ) -> Result<(u64, Value), DaemonError> {
        self.call_value(
            RpcMethod::DeviceClearBtPairAndPowerOff,
            json!({ "confirmed": confirmed }),
            expected_revision,
        )
        .await
    }

    pub async fn solve_autoeq(
        &self,
        measured_curve: &[FrPoint],
        target_profile: TargetCurveProfile,
        sample_rate_hz: f64,
        max_boost_db: f32,
    ) -> Result<Value, DaemonError> {
        let curve: Vec<Value> = measured_curve
            .iter()
            .map(|p| json!({ "freqHz": p.freq_hz, "splDb": p.spl_db }))
            .collect();
        let (_, val) = self
            .call_value(
                RpcMethod::PeqSolveAutoEq,
                json!({
                    "measuredCurve": curve,
                    "targetProfile": target_profile,
                    "sampleRateHz": sample_rate_hz,
                    "maxBoostDb": max_boost_db,
                }),
                None,
            )
            .await?;
        Ok(val)
    }

    pub async fn solve_autoeq_with_bands(
        &self,
        measured_curve: &[FrPoint],
        target_profile: TargetCurveProfile,
        sample_rate_hz: f64,
        max_boost_db: f32,
        band_count: usize,
    ) -> Result<Value, DaemonError> {
        let curve: Vec<Value> = measured_curve
            .iter()
            .map(|p| json!({ "freqHz": p.freq_hz, "splDb": p.spl_db }))
            .collect();
        let (_, val) = self
            .call_value(
                RpcMethod::PeqSolveAutoEq,
                json!({
                    "measuredCurve": curve,
                    "targetProfile": target_profile,
                    "sampleRateHz": sample_rate_hz,
                    "maxBoostDb": max_boost_db,
                    "bandCount": band_count,
                }),
                None,
            )
            .await?;
        Ok(val)
    }

    pub async fn import_apo(&self, text: &str) -> Result<ImportedApoPeq, DaemonError> {
        let (_, val) = self
            .call_value(RpcMethod::PeqImportApo, json!({ "text": text }), None)
            .await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn import_apo_with_limit(
        &self,
        text: &str,
        max_bands: usize,
    ) -> Result<ImportedApoPeq, DaemonError> {
        let (_, val) = self
            .call_value(
                RpcMethod::PeqImportApo,
                json!({ "text": text, "maxBands": max_bands }),
                None,
            )
            .await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn export_apo(
        &self,
        bands: &[PeqBand],
        preamp_db: Option<f32>,
    ) -> Result<String, DaemonError> {
        let (_, val) = self
            .call_value(
                RpcMethod::PeqExportApo,
                json!({ "bands": bands, "preampDb": preamp_db }),
                None,
            )
            .await?;
        Ok(val
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned())
    }

    pub async fn ota_status(&self) -> Result<OtaSessionStatus, DaemonError> {
        let (_, val) = self
            .call_value(RpcMethod::OtaStatus, json!({}), None)
            .await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn debug_agent_status(&self) -> Result<DebugAgentStatus, DaemonError> {
        let (_, val) = self
            .call_value(RpcMethod::DebugAgentStatus, json!({}), None)
            .await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn debug_agent_arm(
        &self,
        armed: bool,
        expected_revision: Option<u64>,
    ) -> Result<(u64, DebugAgentStatus), DaemonError> {
        let (rev, val) = self
            .call_value(
                RpcMethod::DebugAgentArm,
                json!({ "armed": armed }),
                expected_revision,
            )
            .await?;
        Ok((rev, serde_json::from_value(val)?))
    }

    pub async fn debug_ring_log(&self) -> Result<Value, DaemonError> {
        let (_, val) = self
            .call_value(RpcMethod::DebugRingLog, json!({}), None)
            .await?;
        Ok(val)
    }

    pub async fn debug_ram_peek(&self, addr: u32, len: u8) -> Result<Value, DaemonError> {
        let (_, val) = self
            .call_value(
                RpcMethod::DebugRamPeek,
                json!({ "addr": addr, "len": len }),
                None,
            )
            .await?;
        Ok(val)
    }

    pub async fn debug_acm_i2c_read(
        &self,
        req: AcmI2cReadRequest,
    ) -> Result<AcmI2cReadResult, DaemonError> {
        let (_, val) = self
            .call_value(RpcMethod::DebugAcmI2cRead, serde_json::to_value(req)?, None)
            .await?;
        Ok(serde_json::from_value(val)?)
    }

    pub async fn debug_acm_i2c_write(
        &self,
        req: &AcmI2cWriteRequest,
        expected_revision: Option<u64>,
    ) -> Result<(u64, AcmI2cWriteResult), DaemonError> {
        let (rev, val) = self
            .call_value(
                RpcMethod::DebugAcmI2cWrite,
                serde_json::to_value(req)?,
                expected_revision,
            )
            .await?;
        Ok((rev, serde_json::from_value(val)?))
    }

    pub async fn debug_ram_snapshot(
        &self,
        regions: &[RamSnapshotRegion],
    ) -> Result<RamSnapshotResult, DaemonError> {
        let (_, val) = self
            .call_value(
                RpcMethod::DebugRamSnapshot,
                json!({ "regions": regions }),
                None,
            )
            .await?;
        Ok(serde_json::from_value(val)?)
    }
}
