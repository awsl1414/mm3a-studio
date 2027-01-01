#![allow(unused_imports)]
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mm3a_core::{
    AmbientEffectIntensity, AmbientVisualEffect, CoreError, NotificationCategoryPreferences,
    NotificationPreferences, OtaError, StudioLocale, StudioTheme,
};
use mm3a_fot::FotError;
use mm3a_protocol::{
    DebugRingLog, DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig,
    LedMode, PeqBand, ProtocolError, SleepConfig,
};
use serde::{Deserialize, Serialize};

use crate::dto::{
    AiStatusDto, CommunityRegionDto, CommunityRegisterResultDto, DebugRamSnapshotDto,
    DebugRingEventDto, MaintenanceReportDto, NotificationCategoryDto, NotificationPermissionDto,
    NotificationSkipReasonDto, PlatformCapabilities, PlatformFormFactor,
    SendSystemNotificationRequest,
};
use crate::error::{CommandError, ErrorCode};
use crate::notifications::{
    DEVICE_CONNECTION_COOLDOWN_MS, NotificationRuntimeState, TRAY_MINIMIZE_HINT_DEDUPE_KEY,
    evaluate_dispatch_gate,
};
use crate::prefs_store::FilePreferenceStore;
use crate::state::{
    StorageMaintenanceState, StudioSnapshotDto, StudioState, VisualPreferencesDto,
    default_peq_bands, require_daemon_rpc_bool, require_daemon_rpc_u8, require_daemon_rpc_u16,
    volume_step_to_db,
};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};
#[cfg(desktop)]
use crate::tray::{
    CloseOrQuitDecision, POPOVER_BLUR_DEBOUNCE, POPOVER_BLUR_DEBOUNCE_WAYLAND, POPOVER_WINDOW_SIZE,
    PopoverAction, PopoverToggleTracker, decide_close_or_quit, popover_blur_debounce, tray_strings,
};

use mm3a_fot::{
    BOOT_HDR_CODE_OFF_OFFSET, BOOT_HDR_CODE_SIZE_OFFSET, BOOT_HDR_CRC_OFFSET,
    BOOT_HEADER_CRC_OFFSET, BOOT_HEADER_SIZE, BOOT_KEY, BOOT_LOADER_OFFSET, BOOT_LOADER_SIZE,
    BOOT_OFFSET, BOOT_SIZE, CODE_FLASH_ADDR, CODE_HEADER, CODE_HEADER_SIZE, CODE_SIZE, CODE_START,
    CRC16_INIT, FOT_BLOCK_SIZE, FOT_CRC_KEY_MULTIPLIER, FOT_HEADER_CRC_OFFSET, FOT_INFO_CRC_OFFSET,
    FOT_ROM_PRODUCT_ID_OFFSET, FOT_SIZE, FOT_TAG_HIGH_BIT, MIRROR_OFFSET, REGION_ENTRY_CRC_OFFSET,
    REGION_ENTRY_SIZE, REGION_TABLE_CRC_OFFSET, REGION_TABLE_KEY, REGION_TABLE_OFFSET,
    REGION_TABLE_SIZE, ROM_PRODUCT_ID, SECTION_HEADER_CRC_OFFSET, SECTION_HEADER_META_SIZE,
    XCOD_KEY, XRES_BASE_ADDR, XRES_DIR_HEADER_SIZE, XRES_ENTRY_ADDR_OFFSET,
    XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN, XRES_ENTRY_SIZE, XRES_ENTRY_SIZE_OFFSET,
    XRES_FLASH_ADDR, XRES_HEADER, XRES_HEADER_SIZE, XRES_KEY, XRES_MAGIC, XRES_PAD_SIZE,
    XRES_SILENT_TARGET_FLASH_ADDR, XRES_SILENT_TARGET_NAME, XRES_SILENT_TARGET_SIZE, XRES_SIZE,
    XRES_START, baseline_manifest, crc16_ccitt_false, lfsr_crypt,
};

fn write_u16_le(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn build_synthetic_xcod() -> Vec<u8> {
    let mut xcod_plain = vec![0x55_u8; CODE_SIZE];
    let manifest = baseline_manifest().unwrap();
    for cave in &manifest.code_caves {
        let (start, end) = cave.xcod_range().unwrap();
        xcod_plain[start..=end].fill(0);
    }
    let module_a_expect: &[(usize, &[u8])] = &[
        (0x0000_C58A, &[0x93, 0x07, 0x30, 0x03]),
        (0x0000_C59E, &[0xB7, 0xC5, 0x00, 0x10]),
        (0x0000_C5A2, &[0x55, 0x46]),
        (0x0000_C5A4, &[0x93, 0x85, 0x85, 0x79]),
        (0x0000_C5BA, &[0x13, 0x05, 0x54, 0x01]),
        (0x0000_C5C4, &[0xA3, 0x0B, 0x24, 0x01]),
        (0x0000_C5C8, &[0x23, 0x00, 0x24, 0x03]),
        (0x0000_C5CC, &[0x23, 0x0A, 0x24, 0x05]),
        (0x0000_C5D4, &[0x13, 0x04, 0x64, 0x08]),
        (0x0000_C62A, &[0xD5, 0x47]),
    ];
    for &(off, bytes) in module_a_expect {
        xcod_plain[off..off + bytes.len()].copy_from_slice(bytes);
    }
    xcod_plain
}

fn build_synthetic_xres() -> Vec<u8> {
    let mut xres_plain = vec![0_u8; XRES_SIZE];
    xres_plain[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
    xres_plain[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&163_u32.to_le_bytes());
    let silent_off = (XRES_SILENT_TARGET_FLASH_ADDR - XRES_BASE_ADDR) as usize;
    xres_plain[silent_off..silent_off + XRES_SILENT_TARGET_SIZE as usize].fill(0xFE);
    let mut cursor = 0x0_4000_u32;
    for idx in 0..163_usize {
        let (name, flash_addr, size): (String, u32, u32) = match idx {
            6 => (
                XRES_SILENT_TARGET_NAME.to_owned(),
                XRES_SILENT_TARGET_FLASH_ADDR,
                XRES_SILENT_TARGET_SIZE,
            ),
            15 => ("en_connected.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            17 => ("en_disconnect.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            24 => ("en_max_vol.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            25 => (
                "en_mode_change.mp3".to_owned(),
                XRES_BASE_ADDR + cursor,
                256,
            ),
            37 => ("en_pairing.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            39 => ("en_poweroff.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            40 => ("en_poweron.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            161 => (
                "hifi4_iram.bin".to_owned(),
                XRES_BASE_ADDR + 0x1_BF60,
                1_568,
            ),
            162 => (
                "hifi4_sram.bin".to_owned(),
                XRES_BASE_ADDR + 0x1_C580,
                108_320,
            ),
            _ => (format!("res_{idx:03}.bin"), XRES_BASE_ADDR + 0x0_2000, 32),
        };
        if matches!(idx, 15 | 17 | 24 | 25 | 37 | 39 | 40) {
            cursor += 256;
        }
        let rec_start = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE;
        let nb = name.as_bytes();
        let copy_len = nb.len().min(XRES_ENTRY_NAME_LEN);
        xres_plain[rec_start..rec_start + copy_len].copy_from_slice(&nb[..copy_len]);
        xres_plain[rec_start + XRES_ENTRY_ADDR_OFFSET..rec_start + XRES_ENTRY_ADDR_OFFSET + 4]
            .copy_from_slice(&flash_addr.to_le_bytes());
        xres_plain[rec_start + XRES_ENTRY_SIZE_OFFSET..rec_start + XRES_ENTRY_SIZE_OFFSET + 4]
            .copy_from_slice(&size.to_le_bytes());
    }
    xres_plain
}

#[allow(clippy::cast_possible_truncation)]
fn write_fot_section(
    out: &mut [u8],
    tag: [u8; 4],
    hdr_off: usize,
    hdr_size: usize,
    data_off: usize,
    plain: &[u8],
    key: u32,
) {
    let mut hdr = [0_u8; SECTION_HEADER_META_SIZE];
    hdr[0..4].copy_from_slice(&tag.map(|b| b | FOT_TAG_HIGH_BIT));
    hdr[4..8].copy_from_slice(&(hdr_size as u32).to_le_bytes());
    hdr[8..12].copy_from_slice(&(plain.len() as u32).to_le_bytes());
    hdr[12..14].copy_from_slice(&(SECTION_HEADER_META_SIZE as u16).to_le_bytes());
    let hdr_crc = crc16_ccitt_false(&hdr[..SECTION_HEADER_CRC_OFFSET], CRC16_INIT);
    hdr[SECTION_HEADER_CRC_OFFSET..SECTION_HEADER_META_SIZE]
        .copy_from_slice(&hdr_crc.to_le_bytes());
    out[hdr_off..hdr_off + SECTION_HEADER_META_SIZE].copy_from_slice(&hdr);

    for i in 0..(plain.len() / FOT_BLOCK_SIZE) {
        let sec = &plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
        write_u16_le(out, hdr_off + SECTION_HEADER_META_SIZE + 2 * i, sec_crc);
        let enc = lfsr_crypt(sec, key ^ u32::from(sec_crc));
        let pos = data_off + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn build_synthetic_boot_page(xcod_plain: &[u8], xres_plain: &[u8]) -> Vec<u8> {
    let mut boot_page = vec![0_u8; BOOT_SIZE];
    let loader_plain = vec![0x42_u8; BOOT_LOADER_SIZE];
    let boot_crc = crc16_ccitt_false(&loader_plain, CRC16_INIT);

    let mut boot_header = [0_u8; BOOT_HEADER_SIZE];
    boot_header[4..8].copy_from_slice(b"QUEN");
    boot_header[BOOT_HDR_CODE_OFF_OFFSET..BOOT_HDR_CODE_OFF_OFFSET + 4]
        .copy_from_slice(&(BOOT_LOADER_OFFSET as u32).to_le_bytes());
    boot_header[BOOT_HDR_CODE_SIZE_OFFSET..BOOT_HDR_CODE_SIZE_OFFSET + 4]
        .copy_from_slice(&(BOOT_LOADER_SIZE as u32).to_le_bytes());
    boot_header[BOOT_HDR_CRC_OFFSET..BOOT_HDR_CRC_OFFSET + 2]
        .copy_from_slice(&boot_crc.to_le_bytes());
    let bh_crc = crc16_ccitt_false(&boot_header[..BOOT_HEADER_CRC_OFFSET], CRC16_INIT);
    boot_header[BOOT_HEADER_CRC_OFFSET..BOOT_HEADER_SIZE].copy_from_slice(&bh_crc.to_le_bytes());
    boot_page[..BOOT_HEADER_SIZE].copy_from_slice(&lfsr_crypt(&boot_header, BOOT_KEY));

    let mut xres_padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
    xres_padded.extend_from_slice(xres_plain);
    xres_padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);

    let mut region_table = [0_u8; REGION_TABLE_SIZE];
    region_table[0..4].copy_from_slice(&CODE_FLASH_ADDR.to_le_bytes());
    region_table[4..8].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
    write_u16_le(
        &mut region_table,
        REGION_ENTRY_CRC_OFFSET,
        crc16_ccitt_false(xcod_plain, CRC16_INIT),
    );
    region_table[REGION_ENTRY_CRC_OFFSET + 2..REGION_ENTRY_CRC_OFFSET + 4].copy_from_slice(&[0, 1]);
    region_table[REGION_ENTRY_SIZE..REGION_ENTRY_SIZE + 4]
        .copy_from_slice(&XRES_FLASH_ADDR.to_le_bytes());
    region_table[REGION_ENTRY_SIZE + 4..REGION_ENTRY_SIZE + 8]
        .copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
    write_u16_le(
        &mut region_table,
        REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET,
        crc16_ccitt_false(&xres_padded, CRC16_INIT),
    );
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 2
        ..REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 4]
        .copy_from_slice(&[1, 1]);

    let table_crc = crc16_ccitt_false(&region_table, CRC16_INIT);
    let table_key = REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(table_crc)));
    boot_page[REGION_TABLE_OFFSET..REGION_TABLE_OFFSET + REGION_TABLE_SIZE]
        .copy_from_slice(&lfsr_crypt(&region_table, table_key));
    write_u16_le(&mut boot_page, REGION_TABLE_CRC_OFFSET, table_crc);

    for chunk_idx in 0..(BOOT_LOADER_SIZE / FOT_BLOCK_SIZE) {
        let off = BOOT_LOADER_OFFSET + chunk_idx * FOT_BLOCK_SIZE;
        let sector_key = BOOT_KEY
            ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(boot_crc)))
            ^ ((off / FOT_BLOCK_SIZE - 1) as u32);
        let enc = lfsr_crypt(
            &loader_plain[chunk_idx * FOT_BLOCK_SIZE..(chunk_idx + 1) * FOT_BLOCK_SIZE],
            sector_key,
        );
        boot_page[off..off + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
    boot_page
}

pub(super) fn build_synthetic_stock_fot_for_tests() -> Vec<u8> {
    let xcod_plain = build_synthetic_xcod();
    let xres_plain = build_synthetic_xres();
    let mut out = vec![0_u8; FOT_SIZE];
    out[..4].copy_from_slice(b"FOT\0");
    out[FOT_ROM_PRODUCT_ID_OFFSET..FOT_ROM_PRODUCT_ID_OFFSET + 4]
        .copy_from_slice(&ROM_PRODUCT_ID.to_le_bytes());

    write_fot_section(
        &mut out,
        *b"XCOD",
        CODE_HEADER,
        CODE_HEADER_SIZE,
        CODE_START,
        &xcod_plain,
        XCOD_KEY,
    );
    write_fot_section(
        &mut out,
        *b"XRES",
        XRES_HEADER,
        XRES_HEADER_SIZE,
        XRES_START,
        &xres_plain,
        XRES_KEY,
    );
    let zero_sector = [0_u8; FOT_BLOCK_SIZE];
    for pad_idx in (XRES_SIZE / FOT_BLOCK_SIZE)..((XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE) {
        let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&lfsr_crypt(&zero_sector, XRES_KEY));
    }

    let boot_page = build_synthetic_boot_page(&xcod_plain, &xres_plain);
    out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE].copy_from_slice(&boot_page);
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET,
        crc16_ccitt_false(&boot_page[..FOT_BLOCK_SIZE], CRC16_INIT),
    );
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET + 2,
        crc16_ccitt_false(&boot_page[FOT_BLOCK_SIZE..BOOT_LOADER_OFFSET], CRC16_INIT),
    );
    let body_crc = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
    write_u16_le(&mut out, FOT_INFO_CRC_OFFSET + 4, body_crc);
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET + 6,
        crc16_ccitt_false(&boot_page, CRC16_INIT),
    );
    let hdr_crc = crc16_ccitt_false(&out[..FOT_HEADER_CRC_OFFSET], CRC16_INIT);
    write_u16_le(&mut out, FOT_HEADER_CRC_OFFSET, hdr_crc);

    let hdr = out[..FOT_BLOCK_SIZE].to_vec();
    out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr);
    out
}
