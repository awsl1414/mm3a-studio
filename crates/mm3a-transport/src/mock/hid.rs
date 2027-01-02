//! 模拟 `USB HID 0x4B` 协议分发、`ACM8625S` I2C 护栏与 `v2-debug` 调试代理。

use mm3a_protocol::constants::{
    BOOT_SOURCE_FOLLOW_LAST, HID_ACOUSTIC_SUBOP_LR_BALANCE, HID_ACOUSTIC_SUBOP_MONO_DOWNMIX,
    HID_BT_CTRL_SUBOP_CLEAR_PDL, HID_BT_CTRL_SUBOP_ENTER_PAIRING, HID_BT_CTRL_SUBOP_GAME_MODE,
    HID_BT_CTRL_SUBOP_MULTIPOINT_LABS, HID_CAP_FINE_VOL_100, HID_CAP_PEQ_18BAND,
    HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE, HID_HEADER_LEN,
    HID_MAX_PAYLOAD_LEN, HID_OP_READ, HID_OP_WRITE, HID_PEQ_BAND_PAYLOAD_LEN, HID_PRE_GAIN_RSP_LEN,
    HID_REPORT_ID, HID_REPORT_LEN, HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU,
    HID_SNAPSHOT_PAYLOAD_LEN, LR_BALANCE_MAX_STEPS, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX,
    Q88_SCALE_F32, Q88_SCALE_F64, SLEEP_TIMEOUT_MAX_SEC, SLEEP_TIMEOUT_MIN_SEC,
    STOCK_OFF_TIMER_DISABLED_BUG, SYS52_RATE_96K, V2_SNAPSHOT_PAGE0_MAGIC, V2_SNAPSHOT_PAGE1_MAGIC,
};
use mm3a_protocol::{
    EqPreset, FilterType, FirmwareTrack, HidCommand, InputSource, PeqBand,
    V2_EXT_FLAG_BT_GAME_MODE, V2_EXT_FLAG_MULTIPOINT_LABS, q88_to_sixtieth_db, sixtieth_db_to_q88,
};

use super::debug::{handle_hid_acm_i2c_read, handle_hid_acm_i2c_write, handle_hid_debug_agent};
use super::state::MockState;

pub(super) fn handle_hid_frame(st: &mut MockState, frame: &[u8; HID_REPORT_LEN]) {
    if frame[0] != HID_REPORT_ID {
        return;
    }
    let op = frame[1];
    let cmd = frame[2];

    if op == HID_OP_READ
        && let Some(collided) = st.hid_collision_injections.remove(&cmd)
    {
        st.hid_rx_queue.push_back(collided);
        return;
    }

    let mut reply = [0_u8; HID_REPORT_LEN];
    reply[0] = HID_REPORT_ID;
    reply[1] = HID_OP_READ;
    reply[2] = cmd;

    if handle_hid_eq_and_peq(st, op, cmd, frame, &mut reply)
        || handle_hid_system_config(st, op, cmd, frame, &mut reply)
        || handle_hid_status_snapshot(st, op, cmd, frame, &mut reply)
        || handle_hid_bt_control(st, op, cmd, frame, &mut reply)
        || handle_hid_acoustic_calib(st, op, cmd, frame, &mut reply)
    {
        return;
    }
    handle_hid_debug_agent(st, op, cmd, frame, &mut reply);
}

pub(super) fn push_reply(st: &mut MockState, reply: &mut [u8; HID_REPORT_LEN], payload: &[u8]) {
    #[allow(clippy::cast_possible_truncation)]
    {
        reply[3] = payload.len() as u8;
    }
    reply[HID_HEADER_LEN..HID_HEADER_LEN + payload.len()].copy_from_slice(payload);
    st.hid_rx_queue.push_back(*reply);
}

fn push_reply_raw(st: &mut MockState, reply: &mut [u8; HID_REPORT_LEN], payload: &[u8]) {
    let n = payload.len().min(HID_MAX_PAYLOAD_LEN);
    reply[HID_HEADER_LEN..HID_HEADER_LEN + n].copy_from_slice(&payload[..n]);
    st.hid_rx_queue.push_back(*reply);
}

fn handle_hid_eq_and_peq(
    st: &mut MockState,
    op: u8,
    cmd: u8,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) -> bool {
    let max_peq_bands = if st.supports_18band() {
        PEQ_BAND_COUNT_MAX
    } else {
        PEQ_BAND_COUNT
    };
    match (op, cmd) {
        (HID_OP_WRITE, c) if c == HidCommand::EqSaveFlash.as_u8() => {
            if st.track != FirmwareTrack::Stock125 {
                st.nvram_peq_bands = st.peq_bands;
                st.nvram_write_count = st.nvram_write_count.saturating_add(1);
            }
        }
        (HID_OP_READ, c) if c == HidCommand::EqActive.as_u8() => {
            push_reply_raw(st, reply, &[st.eq_preset.as_u8()]);
        }
        (HID_OP_WRITE, c) if c == HidCommand::EqActive.as_u8() => {
            if let Ok(preset) = EqPreset::try_from(frame[4]) {
                st.eq_preset = preset;
            }
        }
        (HID_OP_READ, c) if c == HidCommand::PreGain.as_u8() => {
            push_reply(
                st,
                reply,
                &sixtieth_db_to_q88(st.pre_gain_60th).to_le_bytes(),
            );
        }
        (HID_OP_WRITE, c) if c == HidCommand::PreGain.as_u8() => {
            let raw_q88 = i16::from_le_bytes([frame[4], frame[5]]);
            if frame[3] >= HID_PRE_GAIN_RSP_LEN && raw_q88 <= 0 {
                st.pre_gain_60th = q88_to_sixtieth_db(raw_q88);
            }
        }
        (HID_OP_READ, c) if c == HidCommand::PeqBand.as_u8() => {
            let idx = usize::from(frame[5]);
            if frame[3] == 2 && idx < max_peq_bands {
                let band = st.peq_bands[idx];
                let freq = band.freq_hz.to_le_bytes();
                #[allow(clippy::cast_possible_truncation)]
                let q = ((f64::from(band.q) * Q88_SCALE_F64).round() as i16).to_le_bytes();
                #[allow(clippy::cast_possible_truncation)]
                let g = ((f64::from(band.gain_db) * Q88_SCALE_F64).round() as i16).to_le_bytes();
                let payload = [
                    0x00,
                    band.index,
                    0x00,
                    0x00,
                    freq[0],
                    freq[1],
                    q[0],
                    q[1],
                    g[0],
                    g[1],
                    band.filter_type.as_u8(),
                ];
                push_reply(st, reply, &payload);
            }
        }
        (HID_OP_WRITE, c) if c == HidCommand::PeqBand.as_u8() => {
            let idx = usize::from(frame[5]);
            if frame[3] == HID_PEQ_BAND_PAYLOAD_LEN
                && frame[6] <= 1
                && idx < max_peq_bands
                && let Ok(ft) = FilterType::try_from(frame[14])
            {
                st.eq_preset = EqPreset::CustomPeq;
                st.peq_bands[idx] = PeqBand {
                    index: frame[5],
                    freq_hz: u16::from_le_bytes([frame[8], frame[9]]),
                    q: f32::from(i16::from_le_bytes([frame[10], frame[11]])) / Q88_SCALE_F32,
                    gain_db: f32::from(i16::from_le_bytes([frame[12], frame[13]])) / Q88_SCALE_F32,
                    filter_type: ft,
                };
            }
        }
        _ => return false,
    }
    true
}

fn handle_hid_system_config(
    st: &mut MockState,
    op: u8,
    cmd: u8,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) -> bool {
    if handle_hid_v2_device_config(st, op, cmd, frame, reply) {
        return true;
    }
    match (op, cmd) {
        (HID_OP_READ, c) if c == HidCommand::FirmwareVersion.as_u8() => {
            let ver = st.firmware_version.clone();
            push_reply_raw(st, reply, ver.as_bytes());
        }
        (HID_OP_READ, c) if c == HidCommand::LrReverse.as_u8() => {
            if st.track == FirmwareTrack::Stock125 {
                push_reply_raw(st, reply, &[u8::from(st.lr_reverse)]);
            } else {
                push_reply(st, reply, &[u8::from(st.lr_reverse)]);
            }
        }
        (HID_OP_WRITE, c) if c == HidCommand::LrReverse.as_u8() => {
            st.lr_reverse = frame[4] != 0;
            // 固件契约：v2-lite 仅实现持久写（忽略第 2 字节 persist），v2-full+ 支持 persist=0/1。
            let persist = st.track == FirmwareTrack::V2Lite || frame[3] < 2 || frame[5] != 0;
            if persist && st.track != FirmwareTrack::Stock125 {
                st.persist_nvram_cfg();
            }
        }
        (HID_OP_READ, c) if c == HidCommand::InputSource.as_u8() => {
            if st.track != FirmwareTrack::Stock125 {
                push_reply_raw(st, reply, &[st.source.as_u8()]);
            }
        }
        (HID_OP_WRITE, c) if c == HidCommand::InputSource.as_u8() => {
            if st.track != FirmwareTrack::Stock125
                && let Ok(src) = InputSource::try_from(frame[4])
                && src != st.source
            {
                st.source = src;
                st.internal_mode = src.internal_mode();
            }
        }
        (HID_OP_READ, c) if c == HidCommand::OffTimer.as_u8() => {
            if st.is_v2_full_like() {
                let min = if st.off_timer_enabled {
                    st.off_timer_minutes
                } else {
                    0
                };
                push_reply(st, reply, &[u8::from(st.off_timer_enabled), min]);
            } else if st.off_timer_enabled {
                push_reply_raw(st, reply, &[1, st.off_timer_minutes]);
            } else {
                push_reply_raw(
                    st,
                    reply,
                    &[
                        STOCK_OFF_TIMER_DISABLED_BUG.0,
                        STOCK_OFF_TIMER_DISABLED_BUG.1,
                    ],
                );
            }
        }
        (HID_OP_WRITE, c) if c == HidCommand::OffTimer.as_u8() => {
            // 纯 RAM 倒计时关机（0 次 Flash 写入）。
            st.off_timer_enabled = frame[4] != 0;
            st.off_timer_minutes = if st.off_timer_enabled { frame[5] } else { 0 };
        }
        (HID_OP_READ, c) if c == HidCommand::PromptTone.as_u8() => {
            let vol = if st.prompt_tone_muted { 0 } else { 100 };
            push_reply_raw(st, reply, &[u8::from(st.prompt_tone_muted), vol]);
        }
        (HID_OP_WRITE, c) if c == HidCommand::PromptTone.as_u8() => {
            // 原厂 HID 0x2B 仅改运行态 RAM 提示音静音（极性 1=静音，E-12），不写 NVRAM。
            st.prompt_tone_muted = frame[4] != 0;
        }
        _ => return false,
    }
    true
}

fn handle_hid_v2_device_config(
    st: &mut MockState,
    op: u8,
    cmd: u8,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) -> bool {
    if !st.is_v2_full_like() {
        return false;
    }
    let len = usize::from(frame[3]).min(HID_MAX_PAYLOAD_LEN);
    let payload = &frame[HID_HEADER_LEN..HID_HEADER_LEN + len];
    match (op, cmd) {
        (HID_OP_READ, c) if c == HidCommand::MasterVol.as_u8() => {
            push_reply(
                st,
                reply,
                &[st.master_volume, u8::from(st.muted), st.master_vol_max],
            );
        }
        (HID_OP_WRITE, c) if c == HidCommand::MasterVol.as_u8() => {
            st.apply_volume_payload(payload);
        }
        (HID_OP_READ, c) if c == HidCommand::LedCtrl.as_u8() => {
            let data = [
                st.led.effective_mode().as_u8(),
                st.led.brightness,
                st.led.r,
                st.led.g,
                st.led.b,
            ];
            push_reply(st, reply, &data);
        }
        (HID_OP_WRITE, c) if c == HidCommand::LedCtrl.as_u8() => {
            let _ = st.apply_led_payload(payload);
        }
        (HID_OP_READ, c) if c == HidCommand::BootConfig.as_u8() => {
            let src = st
                .boot_default_source
                .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
            push_reply(
                st,
                reply,
                &[src, st.compute_v2_flags(), u8::from(st.prompt_tone_muted)],
            );
        }
        (HID_OP_WRITE, c) if c == HidCommand::BootConfig.as_u8() => {
            let _ = st.apply_boot_config(payload);
        }
        (HID_OP_READ, c) if c == HidCommand::SleepTimeout.as_u8() => {
            let tmo = st.sleep_timeout_sec.to_le_bytes();
            push_reply(
                st,
                reply,
                &[u8::from(st.auto_sleep_enabled), tmo[0], tmo[1]],
            );
        }
        (HID_OP_WRITE, c) if c == HidCommand::SleepTimeout.as_u8() => {
            if frame[3] >= 2 {
                let tmo = u16::from_le_bytes([frame[4], frame[5]]);
                let valid_tmo =
                    tmo == 0 || (SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&tmo);
                if valid_tmo && (frame[3] < 3 || frame[6] <= 1) {
                    st.sleep_timeout_sec = tmo;
                    if frame[3] < 3 || frame[6] != 0 {
                        st.persist_nvram_cfg();
                    }
                }
            }
        }
        (HID_OP_READ, c) if c == HidCommand::AutoSleep.as_u8() => {
            push_reply(st, reply, &[u8::from(st.auto_sleep_enabled)]);
        }
        (HID_OP_WRITE, c) if c == HidCommand::AutoSleep.as_u8() => {
            st.auto_sleep_enabled = frame[4] != 0;
            if frame[3] < 2 || frame[5] != 0 {
                st.persist_nvram_cfg();
            }
        }
        _ => return false,
    }
    true
}

fn handle_hid_status_snapshot(
    st: &mut MockState,
    op: u8,
    cmd: u8,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) -> bool {
    if op != HID_OP_READ || st.track == FirmwareTrack::Stock125 {
        return false;
    }
    if cmd == HidCommand::StatusSnapshot.as_u8() {
        let page = if frame[3] >= 1 {
            frame[4]
        } else {
            HID_SNAPSHOT_PAGE_STATUS
        };
        if page > HID_SNAPSHOT_PAGE_VU {
            return true;
        }
        if st.track == FirmwareTrack::V2Lite {
            // v2-lite 仅在 v2-r2+ 实现 HID 0x26 page=1 构建修订自报；page=0 与旧版 v2-lite 无响应。
            if page != HID_SNAPSHOT_PAGE_VU || st.firmware_build_rev == 0 {
                return true;
            }
            reply[3] = HID_SNAPSHOT_PAYLOAD_LEN;
            reply[4] = V2_SNAPSHOT_PAGE1_MAGIC;
            reply[5] = HID_SNAPSHOT_PAGE_VU;
            if st.supports_fine_vol_100() {
                reply[16] = HID_CAP_FINE_VOL_100;
                reply[17] = st.master_vol_max;
            }
            reply[18..20].copy_from_slice(&st.firmware_build_rev.to_le_bytes());
            reply[20] = st.profile_id();
            st.hid_rx_queue.push_back(*reply);
            return true;
        }
        reply[3] = HID_SNAPSHOT_PAYLOAD_LEN;
        if page == HID_SNAPSHOT_PAGE_VU {
            reply[4] = V2_SNAPSHOT_PAGE1_MAGIC;
            reply[5] = HID_SNAPSHOT_PAGE_VU;
            reply[6..8].copy_from_slice(&8_192_u16.to_le_bytes());
            reply[8..10].copy_from_slice(&9_216_u16.to_le_bytes());
            reply[10..12].copy_from_slice(&8_704_u16.to_le_bytes());
            reply[12] = SYS52_RATE_96K;
            reply[13] = 0;
            reply[14] = 1;
            let mut cap_lo = 0_u8;
            let mut cap_hi = 0_u8;
            if st.supports_18band() {
                #[allow(clippy::cast_possible_truncation)]
                {
                    reply[15] = PEQ_BAND_COUNT_MAX as u8;
                    cap_lo |= HID_CAP_PEQ_18BAND as u8;
                }
            }
            if st.supports_fine_vol_100() {
                cap_lo |= HID_CAP_FINE_VOL_100;
                cap_hi = st.master_vol_max;
            }
            reply[16] = cap_lo;
            reply[17] = cap_hi;
            if st.firmware_build_rev > 0 {
                reply[18..20].copy_from_slice(&st.firmware_build_rev.to_le_bytes());
                reply[20] = st.profile_id();
            }
        } else {
            reply[4] = V2_SNAPSHOT_PAGE0_MAGIC;
            reply[5] = st.profile_id();
            reply[6] = st.source.as_u8();
            reply[7] = st.internal_mode;
            reply[8] = st.master_volume;
            reply[9] = u8::from(st.muted);
            reply[10] = st.eq_preset.as_u8();
            reply[11..13].copy_from_slice(&st.pre_gain_60th.to_be_bytes());
            reply[13] = u8::from(st.lr_reverse);
            reply[14] = st.compute_v2_flags();
            reply[15..17].copy_from_slice(&st.sleep_timeout_sec.to_le_bytes());
            reply[17] = st.led.brightness;
            reply[18] = st.led.r;
            reply[19] = st.led.g;
            reply[20] = st.led.b;
            reply[21] = SYS52_RATE_96K;
            reply[22] = u8::from(st.ldac_enabled);
            reply[23] = u8::from(st.prompt_tone_muted);
            reply[24] = st
                .boot_default_source
                .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8);
            reply[25] = 2; // led_state
            reply[26] = 1;
            reply[27] = 0;
        }
        st.hid_rx_queue.push_back(*reply);
        return true;
    }
    if st.is_v2_full_like() && cmd == HidCommand::VuTelemetry.as_u8() {
        let vu = st.encode_vu_v21_payload();
        push_reply(st, reply, &vu);
        return true;
    }
    false
}

fn handle_hid_bt_control(
    st: &mut MockState,
    op: u8,
    cmd: u8,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) -> bool {
    if !st.is_v2_full_like() || cmd != HidCommand::BtControl.as_u8() {
        return false;
    }
    match op {
        HID_OP_READ => match frame[4] {
            HID_BT_CTRL_SUBOP_GAME_MODE => {
                let lat = st.current_bt_latency_ms().to_le_bytes();
                push_reply(
                    st,
                    reply,
                    &[
                        HID_BT_CTRL_SUBOP_GAME_MODE,
                        u8::from(st.bt_game_mode),
                        lat[0],
                        lat[1],
                    ],
                );
            }
            HID_BT_CTRL_SUBOP_MULTIPOINT_LABS => {
                // 冻结固件线协议：[0x04, multipoint_en, ldac_en]（1=LDAC 开，0=LDAC 关）。
                push_reply(
                    st,
                    reply,
                    &[
                        HID_BT_CTRL_SUBOP_MULTIPOINT_LABS,
                        u8::from(st.bt_multipoint_labs),
                        u8::from(st.ldac_enabled),
                    ],
                );
            }
            _ => {}
        },
        HID_OP_WRITE => match frame[4] {
            HID_BT_CTRL_SUBOP_GAME_MODE if frame[3] >= 2 => {
                st.bt_game_mode = frame[5] != 0;
                if frame[3] >= 3 && frame[6] != 0 {
                    st.set_ext_flag(V2_EXT_FLAG_BT_GAME_MODE, st.bt_game_mode);
                    st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                }
            }
            HID_BT_CTRL_SUBOP_ENTER_PAIRING if frame[3] >= 2 && frame[5] == 1 => {
                st.bt_pairing_trigger_count += 1;
            }
            HID_BT_CTRL_SUBOP_CLEAR_PDL if frame[3] >= 2 && frame[5] == 1 => {
                st.bt_pdl_clear_count += 1;
            }
            HID_BT_CTRL_SUBOP_MULTIPOINT_LABS if frame[3] >= 3 => {
                let enable = frame[5] != 0;
                if !enable || frame[6] != 0 {
                    st.bt_multipoint_labs = enable;
                    if enable {
                        st.ldac_enabled = false;
                    }
                    if frame[3] < 4 || frame[7] != 0 {
                        st.set_ext_flag(V2_EXT_FLAG_MULTIPOINT_LABS, st.bt_multipoint_labs);
                        st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
    true
}

fn handle_hid_acoustic_calib(
    st: &mut MockState,
    op: u8,
    cmd: u8,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) -> bool {
    if !st.is_v2_full_like() || cmd != HidCommand::AcousticCalib.as_u8() {
        return false;
    }
    match (op, frame[4]) {
        (HID_OP_READ, HID_ACOUSTIC_SUBOP_LR_BALANCE) => {
            let l = st.lr_balance_left_steps.to_le_bytes();
            let r = st.lr_balance_right_steps.to_le_bytes();
            push_reply(
                st,
                reply,
                &[HID_ACOUSTIC_SUBOP_LR_BALANCE, l[0], l[1], r[0], r[1]],
            );
        }
        (HID_OP_READ, HID_ACOUSTIC_SUBOP_MONO_DOWNMIX) => {
            push_reply(
                st,
                reply,
                &[
                    HID_ACOUSTIC_SUBOP_MONO_DOWNMIX,
                    u8::from(st.mono_downmix_enabled),
                ],
            );
        }
        (HID_OP_READ, HID_DEBUG_SUBOP_ACM_I2C_READ)
            if st.track == FirmwareTrack::V2Debug && st.debug_armed =>
        {
            handle_hid_acm_i2c_read(st, frame, reply);
        }
        // 线协议契约：LEN=5 省略 persist 默认 0（仅 RAM）；LEN=6 第 6 字节为 persist(0|1)。
        (HID_OP_WRITE, HID_ACOUSTIC_SUBOP_LR_BALANCE) if frame[3] == 5 || frame[3] == 6 => {
            let left_steps = u16::from_le_bytes([frame[5], frame[6]]);
            let right_steps = u16::from_le_bytes([frame[7], frame[8]]);
            let persist_raw = if frame[3] == 6 { frame[9] } else { 0 };
            if left_steps <= LR_BALANCE_MAX_STEPS
                && right_steps <= LR_BALANCE_MAX_STEPS
                && persist_raw <= 1
            {
                st.lr_balance_left_steps = left_steps;
                st.lr_balance_right_steps = right_steps;
                if persist_raw != 0 {
                    st.nvram_ext.left_trim_steps = left_steps;
                    st.nvram_ext.right_trim_steps = right_steps;
                    st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                }
            }
        }
        (HID_OP_WRITE, HID_ACOUSTIC_SUBOP_MONO_DOWNMIX) if frame[3] >= 2 => {
            st.mono_downmix_enabled = frame[5] != 0;
        }
        (HID_OP_WRITE, HID_DEBUG_SUBOP_ACM_I2C_WRITE)
            if st.track == FirmwareTrack::V2Debug && st.debug_armed =>
        {
            handle_hid_acm_i2c_write(st, frame);
        }
        _ => {}
    }
    true
}
