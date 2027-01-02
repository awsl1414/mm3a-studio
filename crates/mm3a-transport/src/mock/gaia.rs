//! 模拟 `BLE GAIA` 协议分发与非蓝牙背景态 Guard v2 门控。

use mm3a_protocol::constants::{
    BLE_ATT_ERR_INSUFFICIENT_AUTH, BOOT_SOURCE_FOLLOW_LAST, COMPACT_CAP_FINE_VOL_100,
    COMPACT_CAP_PEQ_18BAND, COMPACT_LDAC_HIRES_BIT, GAIA_ERR_INVALID_PARAMETER,
    GAIA_ERR_NOT_SUPPORTED, GAIA_F30_STATUS_TAG, GAIA_OP_ERROR_BIT, GAIA_PDU_HEADER_LEN,
    HID_ACOUSTIC_SUBOP_LR_BALANCE, HID_ACOUSTIC_SUBOP_MONO_DOWNMIX, LR_BALANCE_MAX_STEPS,
    PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, Q12_SCALE_F64, SIXTIETH_DB_SCALE_F64,
    SLEEP_TIMEOUT_MAX_SEC, SLEEP_TIMEOUT_MIN_SEC, SYS52_RATE_96K, V2_COMPAT_FLAG_DEBUG_AGENT,
    V2_COMPAT_FLAG_FINE_VOL_100, V2_COMPAT_FLAG_PEQ_18BAND, V2_SNAPSHOT_PAGE0_MAGIC,
};
use mm3a_protocol::{
    EqPreset, FirmwareTrack, GaiaFeature, InputSource, PeqBand, V2_EXT_FLAG_BT_GAME_MODE,
    V2_EXT_FLAG_MULTIPOINT_LABS, encode_pre_gain_sixtieth_strict, gaia, gaia_ops,
};

use super::state::{GAIA_VENDOR_HI, GAIA_VENDOR_LO, MockState};
use crate::traits::TransportError;

/// 对齐固件非蓝牙背景态 Guard（`module_c_guard_v2.S` 与 `v2-lite` `module_b_shared.S`）：
/// 1) `F0 CORE` 仅放行严格 4 字节只读 op ∈ `{0x01, 0x04, 0x05}`，拒绝其它 op 或 `len != 4`（ATT `0x08`）；
/// 2) `v2-full` / `v2-debug` 严格拒绝 `F31 op 0x0C/0x0D/0x0E`（ATT `0x08`）。
pub(super) fn check_non_bt_guard_v2(st: &MockState, pdu: &[u8]) -> Result<(), TransportError> {
    if st.track == FirmwareTrack::Stock125
        || st.source == InputSource::Bluetooth
        || pdu.len() < GAIA_PDU_HEADER_LEN
        || pdu[0] != GAIA_VENDOR_HI
        || pdu[1] != GAIA_VENDOR_LO
    {
        return Ok(());
    }
    if pdu[2] == GaiaFeature::Core.request_byte() {
        let allowed_f0 = pdu.len() == GAIA_PDU_HEADER_LEN
            && matches!(
                pdu[3],
                gaia_ops::F0_GET_API_FEATURES
                    | gaia_ops::F0_GET_DEVICE_NAME
                    | gaia_ops::F0_GET_FIRMWARE_VERSION
            );
        if !allowed_f0 {
            return Err(TransportError::BleAttRejected {
                att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                operation: "GAIA F0 CORE",
                hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 仅放行严格 4 字节只读 GAIA F0 CORE (op 0x01/0x04/0x05)，拒绝其它 F0 指令或非 4 字节帧（ATT 0x08）",
            });
        }
    }
    if st.is_v2_full_like() && pdu[2] == GaiaFeature::UnifiedV2.request_byte() {
        let rejected_op = match pdu[3] {
            gaia_ops::F31_BT_ENTER_PAIRING => Some("GAIA F31 op 0x0C BT_ENTER_PAIRING"),
            gaia_ops::F31_BT_CLEAR_PDL => Some("GAIA F31 op 0x0D BT_CLEAR_PDL"),
            gaia_ops::F31_BT_MULTIPOINT_LABS => Some("GAIA F31 op 0x0E BT_MULTIPOINT_LABS"),
            _ => None,
        };
        if let Some(operation) = rejected_op {
            return Err(TransportError::BleAttRejected {
                att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                operation,
                hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 拒绝经 BLE 执行蓝牙控制操作（ATT 0x08）；请先切换至蓝牙输入源，或通过 USB HID 0x3C 执行",
            });
        }
    }
    Ok(())
}

pub(super) fn handle_gaia_pdu(st: &mut MockState, pdu: &[u8]) {
    if st.ble_gaia_timeout
        || pdu.len() < GAIA_PDU_HEADER_LEN
        || pdu[0] != GAIA_VENDOR_HI
        || pdu[1] != GAIA_VENDOR_LO
    {
        return;
    }
    if let Some(err_code) = st.gaia_error_injections.remove(&(pdu[2], pdu[3])) {
        st.gaia_rx_queue.push_back(vec![
            GAIA_VENDOR_HI,
            GAIA_VENDOR_LO,
            pdu[2] | 0x01,
            pdu[3] | GAIA_OP_ERROR_BIT,
            err_code,
        ]);
        return;
    }
    let feature = pdu[2];
    let op = pdu[3];
    if feature == GaiaFeature::Core.request_byte() {
        handle_gaia_core(st, op);
    } else if feature == GaiaFeature::Eq.request_byte() {
        handle_gaia_eq(st, op, pdu);
    } else if feature == GaiaFeature::UnifiedV2.request_byte() {
        handle_gaia_f31(st, op, pdu);
    } else {
        handle_gaia_basic_features(st, feature, op, pdu);
    }
}

fn push_gaia_rsp(st: &mut MockState, feature: GaiaFeature, op: u8, payload: &[u8]) {
    let mut rsp = Vec::with_capacity(GAIA_PDU_HEADER_LEN + payload.len());
    rsp.extend_from_slice(&[GAIA_VENDOR_HI, GAIA_VENDOR_LO, feature.response_byte(), op]);
    rsp.extend_from_slice(payload);
    st.gaia_rx_queue.push_back(rsp);
}

fn push_gaia_err(st: &mut MockState, feature: GaiaFeature, op: u8, err_code: u8) {
    push_gaia_rsp(st, feature, op | GAIA_OP_ERROR_BIT, &[err_code]);
}

fn handle_gaia_core(st: &mut MockState, op: u8) {
    match op {
        // 对齐 ROM 0x100932A8 23 字节只读特性表响应长度。
        gaia_ops::F0_GET_API_FEATURES => push_gaia_rsp(st, GaiaFeature::Core, op, &[0u8; 23]),
        gaia_ops::F0_GET_DEVICE_NAME => {
            let name = st.device_model_name.clone();
            push_gaia_rsp(st, GaiaFeature::Core, op, name.as_bytes());
        }
        gaia_ops::F0_GET_FIRMWARE_VERSION => {
            let ver = st.firmware_version.clone();
            push_gaia_rsp(st, GaiaFeature::Core, op, ver.as_bytes());
        }
        _ => {}
    }
}

fn encode_band_7b(band: &PeqBand, out: &mut Vec<u8>) {
    out.extend_from_slice(&band.freq_hz.to_be_bytes());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let q_q12 = (f64::from(band.q) * Q12_SCALE_F64)
        .round()
        .clamp(0.0, f64::from(u16::MAX)) as u16;
    out.extend_from_slice(&q_q12.to_be_bytes());
    out.push(band.filter_type.to_internal_byte());
    #[allow(clippy::cast_possible_truncation)]
    let gain_60th = (f64::from(band.gain_db) * SIXTIETH_DB_SCALE_F64)
        .round()
        .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
    out.extend_from_slice(&gain_60th.to_be_bytes());
}

fn push_peq_page(st: &mut MockState, start: usize, end: usize) {
    #[allow(clippy::cast_possible_truncation)]
    let mut payload = vec![start as u8, (end - 1) as u8];
    payload.extend_from_slice(&st.pre_gain_60th.to_be_bytes());
    for band in &st.peq_bands[start..end] {
        encode_band_7b(band, &mut payload);
    }
    push_gaia_rsp(st, GaiaFeature::Eq, gaia_ops::F5_GET_PEQ_ALL, &payload);
}

fn handle_gaia_eq(st: &mut MockState, op: u8, pdu: &[u8]) {
    let supports_18band = st.supports_18band();
    let max_peq_bands = if supports_18band {
        PEQ_BAND_COUNT_MAX
    } else {
        PEQ_BAND_COUNT
    };
    match op {
        gaia_ops::F5_GET_EQ_PRESET => {
            let preset = st.eq_preset.as_u8();
            push_gaia_rsp(st, GaiaFeature::Eq, op, &[preset]);
        }
        gaia_ops::F5_SET_EQ_PRESET if pdu.len() >= 5 => {
            if let Ok(preset) = EqPreset::try_from(pdu[4]) {
                st.eq_preset = preset;
            }
            push_gaia_rsp(st, GaiaFeature::Eq, op, &[0x01]);
        }
        gaia_ops::F5_GET_PEQ_ALL => match pdu.len() {
            4 => push_peq_page(st, 0, PEQ_BAND_COUNT),
            5 if pdu[4] == 0 => push_peq_page(st, 0, PEQ_BAND_COUNT),
            5 if pdu[4] == 1 && supports_18band => {
                push_peq_page(st, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX);
            }
            _ => push_gaia_err(st, GaiaFeature::Eq, op, GAIA_ERR_INVALID_PARAMETER),
        },
        gaia_ops::F5_SET_PEQ_BAND => match gaia::decode_f5_peq_band_request_ext(pdu) {
            Ok((pre_gain_db, band, _apply_now)) if usize::from(band.index) < max_peq_bands => {
                if let Ok(pg_60th) = encode_pre_gain_sixtieth_strict(pre_gain_db) {
                    st.pre_gain_60th = pg_60th;
                    st.peq_bands[usize::from(band.index)] = band;
                    st.eq_preset = EqPreset::CustomPeq;
                } else {
                    push_gaia_err(st, GaiaFeature::Eq, op, GAIA_ERR_INVALID_PARAMETER);
                }
            }
            _ => push_gaia_err(st, GaiaFeature::Eq, op, GAIA_ERR_INVALID_PARAMETER),
        },
        _ => {}
    }
}

fn handle_gaia_basic_features(st: &mut MockState, feature: u8, op: u8, pdu: &[u8]) {
    match (feature, op) {
        // F14 PromptTone (E-12: enabled = !muted, 恒持久化)
        (f, gaia_ops::F14_GET_PROMPT_TONE) if f == GaiaFeature::PromptTone.request_byte() => {
            let enabled = !st.prompt_tone_muted;
            let vol = if enabled { 100 } else { 0 };
            push_gaia_rsp(
                st,
                GaiaFeature::PromptTone,
                op,
                &[u8::from(enabled), vol, 0],
            );
        }
        (f, gaia_ops::F14_SET_PROMPT_TONE)
            if f == GaiaFeature::PromptTone.request_byte() && pdu.len() >= 7 =>
        {
            let enabled = pdu[4] != 0;
            st.prompt_tone_muted = !enabled;
            st.persist_nvram_cfg();
            push_gaia_rsp(
                st,
                GaiaFeature::PromptTone,
                op,
                &[u8::from(enabled), pdu[5], pdu[6]],
            );
        }
        // F16 LDAC
        (f, gaia_ops::F16_GET_LDAC) if f == GaiaFeature::Ldac.request_byte() => {
            let en = u8::from(st.ldac_enabled);
            push_gaia_rsp(st, GaiaFeature::Ldac, op, &[en]);
        }
        (f, gaia_ops::F16_SET_LDAC) if f == GaiaFeature::Ldac.request_byte() && pdu.len() >= 5 => {
            st.ldac_enabled = pdu[4] != 0;
            let en = u8::from(st.ldac_enabled);
            push_gaia_rsp(st, GaiaFeature::Ldac, op, &[en]);
        }
        // F23 InputSource (v2-lite / v2-full / v2-debug)
        (f, gaia_ops::F23_GET_INPUT_SOURCE)
            if f == GaiaFeature::AudioResource.request_byte()
                && st.track != FirmwareTrack::Stock125 =>
        {
            let src = st.source.as_u8();
            push_gaia_rsp(st, GaiaFeature::AudioResource, op, &[src]);
        }
        (f, gaia_ops::F23_SET_INPUT_SOURCE)
            if f == GaiaFeature::AudioResource.request_byte()
                && st.track != FirmwareTrack::Stock125
                && pdu.len() >= 5 =>
        {
            if let Ok(src) = InputSource::try_from(pdu[4]) {
                // 对齐 W73 固件 mm3a_switch_gaia.S 同源幂等护栏：目标输入源与当前一致时保持原 MODE，
                // 防止 USB MODE 6 被误回写 MODE 19 重启 USB 控制器。
                if src != st.source {
                    st.source = src;
                    st.internal_mode = src.internal_mode();
                }
                // 对齐实机固件 mm3a_switch_gaia.S (.Lf23_set)：返回 4 字节空载荷 ACK (00 1D 2F 02)。
                push_gaia_rsp(st, GaiaFeature::AudioResource, op, &[]);
            }
        }
        (f, gaia_ops::F23_GET_BUILD_INFO)
            if f == GaiaFeature::AudioResource.request_byte()
                && st.track != FirmwareTrack::Stock125 =>
        {
            if st.firmware_build_rev == 0 {
                push_gaia_err(st, GaiaFeature::AudioResource, op, GAIA_ERR_NOT_SUPPORTED);
            } else {
                let mut compat_flags = 0_u8;
                if st.supports_18band() {
                    compat_flags |= V2_COMPAT_FLAG_PEQ_18BAND;
                }
                if st.supports_fine_vol_100() {
                    compat_flags |= V2_COMPAT_FLAG_FINE_VOL_100;
                }
                if st.track == FirmwareTrack::V2Debug {
                    compat_flags |= V2_COMPAT_FLAG_DEBUG_AGENT;
                }
                let rev_le = st.firmware_build_rev.to_le_bytes();
                push_gaia_rsp(
                    st,
                    GaiaFeature::AudioResource,
                    op,
                    &[st.profile_id(), rev_le[0], rev_le[1], compat_flags],
                );
            }
        }
        // F30 L/R Reverse
        (f, gaia_ops::F30_GET_LR_REVERSE) if f == GaiaFeature::LrReverse.request_byte() => {
            let lr = u8::from(st.lr_reverse);
            push_gaia_rsp(st, GaiaFeature::LrReverse, op, &[GAIA_F30_STATUS_TAG, lr]);
        }
        (f, gaia_ops::F30_SET_LR_REVERSE)
            if f == GaiaFeature::LrReverse.request_byte() && pdu.len() >= 5 =>
        {
            st.lr_reverse = pdu[4] != 0;
            // 对齐固件 module_b_shared.S::v2_gaia_f30_lr_hook：纯 BLE F30 恒定写 NVRAM (persist=1)。
            st.persist_nvram_cfg();
            let lr = u8::from(st.lr_reverse);
            push_gaia_rsp(st, GaiaFeature::LrReverse, op, &[GAIA_F30_STATUS_TAG, lr]);
        }
        _ => {}
    }
}

fn handle_gaia_f31(st: &mut MockState, op: u8, pdu: &[u8]) {
    if !st.is_v2_full_like() {
        return;
    }
    if handle_f31_config(st, op, pdu) || handle_f31_snapshot_and_vu(st, op) {
        return;
    }
    handle_f31_bt_and_calib(st, op, pdu);
}

fn parse_f31_auto_sleep_payload(payload: &[u8]) -> Option<(bool, Option<u16>, bool)> {
    // 线协议契约：支持 4 种合法长度 5 B [en]、6 B [en, persist]、7 B [en, lo, hi]、8 B [en, lo, hi, persist]。
    match payload {
        [en] if *en <= 1 => Some((*en != 0, None, true)),
        [en, p] if *en <= 1 && *p <= 1 => Some((*en != 0, None, *p != 0)),
        [en, lo, hi] if *en <= 1 => {
            let tmo = u16::from_le_bytes([*lo, *hi]);
            (tmo == 0 || (SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&tmo))
                .then_some((*en != 0, Some(tmo), true))
        }
        [en, lo, hi, p] if *en <= 1 && *p <= 1 => {
            let tmo = u16::from_le_bytes([*lo, *hi]);
            (tmo == 0 || (SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&tmo))
                .then_some((*en != 0, Some(tmo), *p != 0))
        }
        _ => None,
    }
}

fn push_f31_led(st: &mut MockState, op: u8) {
    let payload = [
        st.led.effective_mode().as_u8(),
        st.led.brightness,
        st.led.r,
        st.led.g,
        st.led.b,
    ];
    push_gaia_rsp(st, GaiaFeature::UnifiedV2, op, &payload);
}

fn push_f31_boot(st: &mut MockState, op: u8) {
    let payload = [
        st.boot_default_source
            .map_or(BOOT_SOURCE_FOLLOW_LAST, InputSource::as_u8),
        st.compute_v2_flags(),
        u8::from(st.prompt_tone_muted),
    ];
    push_gaia_rsp(st, GaiaFeature::UnifiedV2, op, &payload);
}

fn handle_f31_config(st: &mut MockState, op: u8, pdu: &[u8]) -> bool {
    let f = GaiaFeature::UnifiedV2;
    match op {
        gaia_ops::F31_GET_AUTO_SLEEP => {
            let tmo = st.sleep_timeout_sec.to_le_bytes();
            push_gaia_rsp(
                st,
                f,
                op,
                &[u8::from(st.auto_sleep_enabled), tmo[0], tmo[1]],
            );
        }
        gaia_ops::F31_SET_AUTO_SLEEP => {
            if let Some((enabled, maybe_tmo, persist)) =
                parse_f31_auto_sleep_payload(&pdu[GAIA_PDU_HEADER_LEN..])
            {
                st.auto_sleep_enabled = enabled;
                if let Some(tmo) = maybe_tmo {
                    st.sleep_timeout_sec = tmo;
                }
                if persist {
                    st.persist_nvram_cfg();
                }
                let tmo = st.sleep_timeout_sec.to_le_bytes();
                push_gaia_rsp(
                    st,
                    f,
                    op,
                    &[u8::from(st.auto_sleep_enabled), tmo[0], tmo[1]],
                );
            } else {
                push_gaia_err(st, f, op, GAIA_ERR_INVALID_PARAMETER);
            }
        }
        gaia_ops::F31_GET_MASTER_VOL => {
            push_gaia_rsp(
                st,
                f,
                op,
                &[st.master_volume, u8::from(st.muted), st.master_vol_max],
            );
        }
        gaia_ops::F31_SET_MASTER_VOL if pdu.len() >= 5 => {
            if st.apply_volume_payload(&pdu[GAIA_PDU_HEADER_LEN..]) {
                push_gaia_rsp(st, f, op, &[st.master_volume, u8::from(st.muted)]);
            } else {
                push_gaia_err(st, f, op, GAIA_ERR_INVALID_PARAMETER);
            }
        }
        gaia_ops::F31_GET_LED_CTRL => push_f31_led(st, op),
        gaia_ops::F31_SET_LED_CTRL => {
            if st.apply_led_payload(&pdu[GAIA_PDU_HEADER_LEN..]) {
                push_f31_led(st, op);
            } else {
                push_gaia_err(st, f, op, GAIA_ERR_INVALID_PARAMETER);
            }
        }
        gaia_ops::F31_GET_BOOT_CONFIG => push_f31_boot(st, op),
        gaia_ops::F31_SET_BOOT_CONFIG if pdu.len() >= 5 => {
            if st.apply_boot_config(&pdu[GAIA_PDU_HEADER_LEN..]) {
                push_f31_boot(st, op);
            } else {
                push_gaia_err(st, f, op, GAIA_ERR_INVALID_PARAMETER);
            }
        }
        _ => return false,
    }
    true
}

fn handle_f31_snapshot_and_vu(st: &mut MockState, op: u8) -> bool {
    let f = GaiaFeature::UnifiedV2;
    match op {
        gaia_ops::F31_GET_COMPACT_SNAPSHOT => {
            let pg = st.pre_gain_60th.to_be_bytes();
            let mut sr_ldac = if st.ldac_enabled {
                COMPACT_LDAC_HIRES_BIT | SYS52_RATE_96K
            } else {
                SYS52_RATE_96K
            };
            if st.supports_18band() {
                sr_ldac |= COMPACT_CAP_PEQ_18BAND;
            }
            if st.supports_fine_vol_100() {
                sr_ldac |= COMPACT_CAP_FINE_VOL_100;
            }
            let payload = [
                V2_SNAPSHOT_PAGE0_MAGIC,
                st.profile_id(),
                st.source.as_u8(),
                st.internal_mode,
                st.master_volume,
                u8::from(st.muted),
                st.eq_preset.as_u8(),
                pg[0],
                pg[1],
                u8::from(st.lr_reverse),
                st.compute_v2_flags(),
                st.led.brightness,
                st.led.r,
                st.led.g,
                st.led.b,
                sr_ldac,
            ];
            push_gaia_rsp(st, f, op, &payload);
            true
        }
        gaia_ops::F31_GET_VU_TELEMETRY => {
            let vu = st.encode_vu_v21_payload();
            push_gaia_rsp(st, f, op, &vu);
            true
        }
        _ => false,
    }
}

fn handle_f31_bt_and_calib(st: &mut MockState, op: u8, pdu: &[u8]) {
    let f = GaiaFeature::UnifiedV2;
    match op {
        gaia_ops::F31_BT_GAME_MODE => {
            if pdu.len() >= 5 {
                st.bt_game_mode = pdu[4] != 0;
                if pdu.len() >= 6 && pdu[5] != 0 {
                    st.set_ext_flag(V2_EXT_FLAG_BT_GAME_MODE, st.bt_game_mode);
                    st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                }
            }
            let lat = st.current_bt_latency_ms().to_le_bytes();
            push_gaia_rsp(st, f, op, &[u8::from(st.bt_game_mode), lat[0], lat[1]]);
        }
        gaia_ops::F31_BT_ENTER_PAIRING => {
            st.bt_pairing_trigger_count += 1;
            push_gaia_rsp(st, f, op, &[0x01]);
        }
        gaia_ops::F31_BT_CLEAR_PDL => {
            st.bt_pdl_clear_count += 1;
            push_gaia_rsp(st, f, op, &[0x01]);
        }
        gaia_ops::F31_BT_MULTIPOINT_LABS => {
            if pdu.len() >= 6 {
                let enable = pdu[4] != 0;
                let force_disable_ldac = pdu[5] != 0;
                if !enable || force_disable_ldac {
                    st.bt_multipoint_labs = enable;
                    if enable {
                        st.ldac_enabled = false;
                    }
                    if pdu.len() < 7 || pdu[6] != 0 {
                        st.set_ext_flag(V2_EXT_FLAG_MULTIPOINT_LABS, st.bt_multipoint_labs);
                        st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                    }
                }
            }
            let payload = [u8::from(st.bt_multipoint_labs), u8::from(!st.ldac_enabled)];
            push_gaia_rsp(st, f, op, &payload);
        }
        gaia_ops::F31_ACOUSTIC_CAL if pdu.len() >= 5 => handle_f31_acoustic_cal(st, pdu),
        gaia_ops::F31_EQ_SAVE_FLASH if st.supports_18band() => {
            if pdu.len() == GAIA_PDU_HEADER_LEN {
                st.nvram_peq_bands = st.peq_bands;
                st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                push_gaia_rsp(st, f, op, &[0x01]);
            } else {
                push_gaia_err(st, f, op, GAIA_ERR_INVALID_PARAMETER);
            }
        }
        _ => {}
    }
}

fn handle_f31_acoustic_cal(st: &mut MockState, pdu: &[u8]) {
    let f = GaiaFeature::UnifiedV2;
    let op = gaia_ops::F31_ACOUSTIC_CAL;
    match pdu[4] {
        HID_ACOUSTIC_SUBOP_LR_BALANCE => {
            // 线协议契约：9 B 省略 persist 默认 0（仅 RAM）；10 B 显式 persist(0|1)。
            let mut param_err = false;
            if pdu.len() == 9 || pdu.len() == 10 {
                let l = u16::from_le_bytes([pdu[5], pdu[6]]);
                let r = u16::from_le_bytes([pdu[7], pdu[8]]);
                let persist_raw = if pdu.len() == 10 { pdu[9] } else { 0 };
                if l <= LR_BALANCE_MAX_STEPS && r <= LR_BALANCE_MAX_STEPS && persist_raw <= 1 {
                    st.lr_balance_left_steps = l;
                    st.lr_balance_right_steps = r;
                    if persist_raw != 0 {
                        st.nvram_ext.left_trim_steps = l;
                        st.nvram_ext.right_trim_steps = r;
                        st.nvram_write_count = st.nvram_write_count.saturating_add(1);
                    }
                } else {
                    param_err = true;
                }
            } else if pdu.len() != 5 {
                param_err = true;
            }
            if param_err {
                push_gaia_err(st, f, op, GAIA_ERR_INVALID_PARAMETER);
            } else {
                let l = st.lr_balance_left_steps.to_le_bytes();
                let r = st.lr_balance_right_steps.to_le_bytes();
                let payload = [HID_ACOUSTIC_SUBOP_LR_BALANCE, l[0], l[1], r[0], r[1]];
                push_gaia_rsp(st, f, op, &payload);
            }
        }
        HID_ACOUSTIC_SUBOP_MONO_DOWNMIX => {
            if pdu.len() >= 6 {
                st.mono_downmix_enabled = pdu[5] != 0;
            }
            let payload = [
                HID_ACOUSTIC_SUBOP_MONO_DOWNMIX,
                u8::from(st.mono_downmix_enabled),
            ];
            push_gaia_rsp(st, f, op, &payload);
        }
        _ => {}
    }
}
