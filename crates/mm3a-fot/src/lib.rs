//! 面向水月雨 MOONDROP MM3A 的纯 Rust Bluetrum `.fot` 容器解析、校验、重打包与 sans-I/O `BLE FF15` OTA 状态机。
//!
//! 零操作系统 I/O 依赖，仅操作内存字节切片，可在 macOS、Windows、Linux、Android 与 iOS 上编译。

pub mod crypto;
pub mod layout;
pub mod manifest;
pub mod ota;
pub mod patcher;
pub mod repack;
#[cfg(any(test, feature = "test-utils"))]
pub mod test_fixtures;
pub mod unpack;
pub mod xres;

pub use crypto::{crc16_ccitt_false, lfsr_crypt, lfsr_crypt_in_place, sha256_hex};
pub use layout::{
    BOOT_HDR_CODE_OFF_OFFSET, BOOT_HDR_CODE_SIZE_OFFSET, BOOT_HDR_CRC_OFFSET,
    BOOT_HEADER_CRC_OFFSET, BOOT_HEADER_SIZE, BOOT_KEY, BOOT_LOADER_OFFSET, BOOT_LOADER_SIZE,
    BOOT_OFFSET, BOOT_SIZE, CODE_FLASH_ADDR, CODE_HEADER, CODE_HEADER_SIZE, CODE_SIZE, CODE_START,
    CRC16_INIT, CRC16_POLY, EXPECTED_CODE_CAVE_COUNT, FOT_BLOCK_SIZE, FOT_BLOCKS,
    FOT_CRC_KEY_MULTIPLIER, FOT_HEADER_CRC_OFFSET, FOT_INFO_CRC_OFFSET, FOT_ROM_PRODUCT_ID_OFFSET,
    FOT_SIZE, FOT_TAG_HIGH_BIT, FotError, FotImage, FotInspection, INFO_BLOCK_END,
    INFO_BLOCK_OFFSET, LFSR_POLY, MIRROR_OFFSET, QUALCOMM_APPUHDR5_MAGIC, REGION_ENTRY_CRC_OFFSET,
    REGION_ENTRY_SIZE, REGION_TABLE_CRC_OFFSET, REGION_TABLE_KEY, REGION_TABLE_OFFSET,
    REGION_TABLE_SIZE, ROM_PRODUCT_ID, RegionDesc, SECTION_HEADER_CRC_OFFSET,
    SECTION_HEADER_META_SIZE, V2_NVRAM_PEQ_EXT_END, V2_NVRAM_PEQ_EXT_MAGIC, V2_NVRAM_PEQ_EXT_PAGE,
    V2_NVRAM_PEQ_EXT_RAM_MIRROR, V2_NVRAM_PEQ_EXT_SCHEMA_VER, V2_NVRAM_PEQ_EXT_SIZE,
    V2_NVRAM_PEQ_EXT_START, XCOD_KEY, XRES_BASE_ADDR, XRES_DIR_HEADER_SIZE, XRES_ENTRY_ADDR_OFFSET,
    XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN, XRES_ENTRY_SIZE, XRES_ENTRY_SIZE_OFFSET,
    XRES_FLASH_ADDR, XRES_HEADER, XRES_HEADER_SIZE, XRES_HIFI4_PROTECTED_ENTRIES, XRES_KEY,
    XRES_MAGIC, XRES_MAGIC_PREVIEW_LEN, XRES_PAD_SIZE, XRES_SILENT_PROMPT_TARGETS,
    XRES_SILENT_TARGET_FLASH_ADDR, XRES_SILENT_TARGET_NAME, XRES_SILENT_TARGET_SIZE, XRES_SIZE,
    XRES_START, XresEntry,
};
pub use manifest::{
    BaselineManifest, CodeCaveSpec, FirmwareVersionEntry, ForbiddenCommandSpec, NvramLayoutSpec,
    NvramPeqExtLayoutSpec, RejectedFirmwareEntry, V2FirmwareReleaseSpec, baseline_manifest,
    bundled_v2_build_revision, bundled_v2_release_tag, bundled_v2_released_at,
    known_official_version, match_rejected_firmware,
};
pub use ota::{
    BleFf15OtaMachine, OtaAction, OtaDeviceErrorCode, OtaMachineConfig, OtaMachineError,
    OtaMachineState, OtaStartReply, build_start_reply, parse_start_reply,
};
pub use patcher::{
    PatchBundleSpec, PatchChunk, PatchedFotArtifact, apply_patch_bundle, apply_xres_silent_pack,
    builtin_patch_bundle, detect_fot_profile_from_bytes,
};
pub use repack::repack_fot;
#[cfg(any(test, feature = "test-utils"))]
pub use test_fixtures::{build_default_synthetic_fot, build_synthetic_fot};
pub use unpack::{inspect_fot, unpack_fot};
pub use xres::parse_xres;

#[cfg(test)]
mod tests {
    use mm3a_protocol::constants::{
        OTA_AUTH_HANDSHAKE, OTA_FINAL_COMMIT_ACK, OTA_VERSION_QUERY, OTA_VERSION_REPLY,
    };

    use super::*;

    #[test]
    fn manifest_ssot_loads_all_code_caves_and_official_hashes() {
        let manifest = baseline_manifest().unwrap();
        assert_eq!(manifest.current_patch_baseline, "1.2.5");
        assert_eq!(manifest.code_caves.len(), EXPECTED_CODE_CAVE_COUNT);
        assert_eq!(
            manifest.cave_by_id("R2").unwrap().xcod_range().unwrap(),
            (0x0000_33B4, 0x0000_33FF)
        );
        assert_eq!(
            manifest.cave_by_id("C16").unwrap().xcod_range().unwrap(),
            (0x0002_FCD8, 0x0002_FDFF)
        );
        assert_eq!(
            manifest.cave_by_id("C17").unwrap().xcod_range().unwrap(),
            (0x0003_0098, 0x0003_01F3)
        );
        assert_eq!(
            manifest.cave_by_id("C18").unwrap().xcod_range().unwrap(),
            (0x0001_A6C4, 0x0001_A7FF)
        );
        assert_eq!(
            manifest.cave_by_id("C19").unwrap().xcod_range().unwrap(),
            (0x0002_F628, 0x0002_F6FF)
        );
        assert_eq!(
            manifest.nvram_layout_peq_ext.nvram_page,
            V2_NVRAM_PEQ_EXT_PAGE
        );
        assert_eq!(
            manifest.nvram_layout_peq_ext.size_bytes,
            V2_NVRAM_PEQ_EXT_SIZE
        );
        assert_eq!(manifest.forbidden_commands.len(), 2);
        assert_eq!(
            known_official_version(
                "e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e"
            ),
            Some("1.2.5")
        );
        assert!(
            match_rejected_firmware(
                "2627b736567cb342b4426242889615a5e9ba00e8c9eaf7d1c0668c2adf8a30f4"
            )
            .is_some()
        );
    }

    #[test]
    fn builtin_bundles_share_manifest_v2_release_revision_and_tag() {
        let manifest = baseline_manifest().unwrap();
        let rev = bundled_v2_build_revision();
        let tag = bundled_v2_release_tag();
        let released_at = bundled_v2_released_at();

        assert!(rev >= 1);
        assert_eq!(rev, manifest.v2_firmware_release.build_revision);
        assert_eq!(tag, manifest.v2_firmware_release.release_tag);
        assert_eq!(released_at, manifest.v2_firmware_release.released_at);
        assert_ne!(tag, "");
        assert_ne!(released_at, "");

        for profile in ["v2-lite", "v2-full", "v2-debug"] {
            let bundle = builtin_patch_bundle(profile, false).unwrap();
            assert_eq!(bundle.build_revision, rev, "{profile} build_revision 漂移");
            assert_eq!(bundle.release_tag, tag, "{profile} release_tag 漂移");
            assert_eq!(
                bundle.released_at, released_at,
                "{profile} released_at 漂移"
            );
        }
    }

    #[test]
    fn crc16_ccitt_false_standard_check_vector() {
        assert_eq!(crc16_ccitt_false(b"123456789", 0xFFFF), 0x29B1);
        assert_eq!(crc16_ccitt_false(b"", 0xFFFF), 0xFFFF);
    }

    #[test]
    fn lfsr_stream_cipher_is_symmetric() {
        let plain: Vec<u8> = (0_u8..=255).collect();
        let enc = lfsr_crypt(&plain, XCOD_KEY ^ 0x1234);
        assert_ne!(enc, plain);
        let dec = lfsr_crypt(&enc, XCOD_KEY ^ 0x1234);
        assert_eq!(dec, plain);
    }

    #[test]
    fn rejects_mislabeled_qualcomm_122_wrong_pid_and_corrupt_xres() {
        let mut fake_122 = vec![0_u8; 1_701_412];
        fake_122[..8].copy_from_slice(QUALCOMM_APPUHDR5_MAGIC);
        assert!(matches!(
            inspect_fot(&fake_122),
            Err(FotError::MislabeledQualcommImage { size: 1_701_412 })
        ));

        let mut wrong_size = vec![0_u8; 1024];
        wrong_size[..4].copy_from_slice(b"FOT\0");
        assert!(matches!(
            inspect_fot(&wrong_size),
            Err(FotError::InvalidSize {
                actual: 1024,
                expected: FOT_SIZE
            })
        ));

        let mut wrong_pid = build_default_synthetic_fot();
        wrong_pid[0x20..0x24].copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
        assert!(matches!(
            inspect_fot(&wrong_pid),
            Err(FotError::InvalidProductId {
                actual: 0xDEAD_BEEF,
                expected: ROM_PRODUCT_ID
            })
        ));

        // XRES 目录损坏时 inspect_fot 必须显式报错，严禁 .ok() 静默放行。
        let bad_xres_fot = build_synthetic_fot(&vec![0x11; CODE_SIZE], &vec![0x22; XRES_SIZE]);
        assert!(matches!(
            inspect_fot(&bad_xres_fot),
            Err(FotError::InvalidXres { .. })
        ));
    }

    #[test]
    fn synthetic_fot_unpack_inspect_and_repack_roundtrip() {
        let xcod_v1 = vec![0xA5_u8; CODE_SIZE];
        let mut xres_v1 = vec![0x00_u8; XRES_SIZE];
        xres_v1[..4].copy_from_slice(&XRES_MAGIC);
        xres_v1[0x1C..0x20].copy_from_slice(&0_u32.to_le_bytes());

        let stock_fot = build_synthetic_fot(&xcod_v1, &xres_v1);
        let info = inspect_fot(&stock_fot).unwrap();
        assert_eq!(info.size_bytes, FOT_SIZE);
        assert_eq!(info.block_count, FOT_BLOCKS);
        assert_eq!(info.rom_product_id, ROM_PRODUCT_ID);
        assert_eq!(info.boot_tag, "QUEN");
        assert!(info.integrity_ok);
        assert_eq!(info.xres_entry_count, Some(0));

        let same = repack_fot(&stock_fot, &xcod_v1, Some(&xres_v1)).unwrap();
        assert_eq!(same, stock_fot);

        let mut xcod_v2 = xcod_v1;
        xcod_v2[0x0C58A] = 0xD0;
        let patched_fot = repack_fot(&stock_fot, &xcod_v2, None).unwrap();
        assert_ne!(patched_fot, stock_fot);
        let unpacked = unpack_fot(&patched_fot).unwrap();
        assert_eq!(unpacked.xcod[0x0C58A], 0xD0);

        let mut corrupted = patched_fot;
        corrupted[CODE_START + 123] ^= 0x01;
        assert!(matches!(
            unpack_fot(&corrupted),
            Err(FotError::InfoCrcMismatch { .. })
        ));
    }

    #[test]
    fn ble_ff15_ota_machine_full_1674_block_run_and_low_mtu() {
        let fot = build_default_synthetic_fot();
        // 使用低 MTU（local=20 B, peer=244 B）验证动态分片上限与 seq 从 2 起按片 mod 256 递增。
        let cfg = OtaMachineConfig {
            local_mtu_payload: 20,
            ..OtaMachineConfig::default()
        };
        let mut fsm = BleFf15OtaMachine::new(fot, cfg).unwrap();

        let step12 = fsm.start().unwrap();
        assert_eq!(
            step12,
            OtaAction::SendAuthAndVersion {
                auth_packet: OTA_AUTH_HANDSHAKE.to_vec(),
                version_packet: OTA_VERSION_QUERY.to_vec(),
            }
        );

        let step3 = fsm.on_notification(&OTA_VERSION_REPLY).unwrap();
        assert_eq!(
            step3,
            OtaAction::SendStart {
                packet: vec![0x91, 0x01, 0x02, 0x40, 0x00, 0xFF, 0xFF, 0xFF, 0xFF],
            }
        );

        let start_rsp = build_start_reply(0, 512, 244, 1);
        let mut action = fsm.on_notification(&start_rsp).unwrap();
        let mut expected_frag_seq = 2_u8;

        for blk in 0..FOT_BLOCKS {
            let OtaAction::SendBlockFragments {
                block_index,
                payload_limit,
                fragments,
                ..
            } = action
            else {
                panic!("第 {blk} 块期望 SendBlockFragments");
            };
            assert_eq!(block_index, blk);
            assert_eq!(payload_limit, 20);
            let mut total_data = 0_usize;
            for (fi, frag) in fragments.iter().enumerate() {
                assert!(frag.len() <= 20);
                if fi == 0 {
                    assert_eq!(frag[0], 0xA0);
                    total_data += frag.len() - 10;
                } else {
                    assert_eq!(frag[0], 0x20);
                    total_data += frag.len() - 2;
                }
                assert_eq!(frag[1], expected_frag_seq);
                expected_frag_seq = expected_frag_seq.wrapping_add(1);
            }
            assert_eq!(total_data, FOT_BLOCK_SIZE);

            #[allow(clippy::cast_possible_truncation)]
            let blk_seq = ((blk + 2) & 0xFF) as u8;
            let ack = if blk + 1 == FOT_BLOCKS {
                assert_eq!(blk_seq, 0x8B);
                OTA_FINAL_COMMIT_ACK.to_vec()
            } else {
                vec![0x90, blk_seq, 0x00]
            };
            action = fsm.on_notification(&ack).unwrap();
        }

        assert_eq!(
            action,
            OtaAction::HoldPostCommit {
                min_hold_ms: 5_000,
                final_ack: OTA_FINAL_COMMIT_ACK,
            }
        );
        assert!(matches!(
            fsm.state(),
            OtaMachineState::HoldingPostCommit {
                min_hold_ms: 5_000,
                ..
            }
        ));
    }

    #[test]
    fn ble_ff15_ota_machine_rejects_wrong_seq_and_maps_error_codes() {
        let fot = build_default_synthetic_fot();
        let start_rsp = build_start_reply(0, 512, 244, 1);

        // 1. 错序 ACK（第 0 块期望 blk_seq = 0x02，收到 0x03）。
        let mut fsm = BleFf15OtaMachine::new(fot.clone(), OtaMachineConfig::default()).unwrap();
        let _ = fsm.start().unwrap();
        let _ = fsm.on_notification(&OTA_VERSION_REPLY).unwrap();
        let _ = fsm.on_notification(&start_rsp).unwrap();
        assert!(matches!(
            fsm.on_notification(&[0x90, 0x03, 0x00]),
            Err(OtaMachineError::BlockSeqMismatch {
                block: 0,
                expected: 0x02,
                actual: 0x03
            })
        ));

        // 2. 全部设备错误码 0x01 / 0x03 / 0x0B / 0x40 强类型映射。
        let cases = [
            (0x01, OtaDeviceErrorCode::SameVersionRejected),
            (0x03, OtaDeviceErrorCode::HeaderCorrupted),
            (0x0B, OtaDeviceErrorCode::ReadbackCrcMismatch),
            (0x40, OtaDeviceErrorCode::SequenceError),
        ];
        for (raw_code, expected_err) in cases {
            let mut m = BleFf15OtaMachine::new(fot.clone(), OtaMachineConfig::default()).unwrap();
            let _ = m.start().unwrap();
            let _ = m.on_notification(&OTA_VERSION_REPLY).unwrap();
            let _ = m.on_notification(&start_rsp).unwrap();
            assert!(matches!(
                m.on_notification(&[0x90, 0x02, raw_code]),
                Err(OtaMachineError::DeviceError {
                    block: Some(0),
                    code
                }) if code == expected_err
            ));
        }

        // 3. ready == 0 忙态拒绝与 cursor != 0 跨端续传拒绝。
        let mut busy_m = BleFf15OtaMachine::new(fot.clone(), OtaMachineConfig::default()).unwrap();
        let _ = busy_m.start().unwrap();
        let _ = busy_m.on_notification(&OTA_VERSION_REPLY).unwrap();
        assert!(matches!(
            busy_m.on_notification(&build_start_reply(0, 512, 0, 0)),
            Err(OtaMachineError::DeviceNotReady {
                ready: 0,
                peer_limit: 0
            })
        ));

        let mut resume_m = BleFf15OtaMachine::new(fot, OtaMachineConfig::default()).unwrap();
        let _ = resume_m.start().unwrap();
        let _ = resume_m.on_notification(&OTA_VERSION_REPLY).unwrap();
        assert!(matches!(
            resume_m.on_notification(&build_start_reply(512, 512, 244, 1)),
            Err(OtaMachineError::UnexpectedResumeCursor { cursor: 512 })
        ));
    }

    fn build_163_entry_synthetic_xres() -> Vec<u8> {
        let mut xres = vec![0_u8; XRES_SIZE];
        xres[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
        xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
            .copy_from_slice(&163_u32.to_le_bytes());

        // 在 0x03240 写入 160 B 静音样本，并在 0x1BF60 / 0x1C580 写入受保护的 HiFi4 样本。
        let silent_off = (XRES_SILENT_TARGET_FLASH_ADDR - XRES_BASE_ADDR) as usize;
        xres[silent_off..silent_off + XRES_SILENT_TARGET_SIZE as usize].fill(0xFE);
        let iram_offset = 0x1_BF60_u32;
        let iram_len = 1_568_u32;
        xres[iram_offset as usize..(iram_offset + iram_len) as usize].fill(0x33);
        let sram_offset = 0x1_C580_u32;
        let sram_len = 108_320_u32;
        xres[sram_offset as usize..(sram_offset + sram_len) as usize].fill(0x77);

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
                    XRES_BASE_ADDR + iram_offset,
                    iram_len,
                ),
                162 => (
                    "hifi4_sram.bin".to_owned(),
                    XRES_BASE_ADDR + sram_offset,
                    sram_len,
                ),
                _ => (format!("res_{idx:03}.bin"), XRES_BASE_ADDR + 0x0_2000, 32),
            };
            if matches!(idx, 15 | 17 | 24 | 25 | 37 | 39 | 40) {
                cursor += 256;
            }
            let rec_start = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE;
            let name_bytes = name.as_bytes();
            let copy_len = name_bytes.len().min(XRES_ENTRY_NAME_LEN);
            xres[rec_start..rec_start + copy_len].copy_from_slice(&name_bytes[..copy_len]);
            xres[rec_start + XRES_ENTRY_ADDR_OFFSET..rec_start + XRES_ENTRY_ADDR_OFFSET + 4]
                .copy_from_slice(&flash_addr.to_le_bytes());
            xres[rec_start + XRES_ENTRY_SIZE_OFFSET..rec_start + XRES_ENTRY_SIZE_OFFSET + 4]
                .copy_from_slice(&size.to_le_bytes());
        }
        xres
    }

    fn v2_lite_module_a_chunks() -> Vec<PatchChunk> {
        vec![
            PatchChunk {
                id: "uac1_fu2_ac_len".to_owned(),
                xcod_offset: 0x0000_C58A,
                expect_bytes: vec![0x93, 0x07, 0x30, 0x03],
                patch_bytes: vec![0x93, 0x07, 0xD0, 0x03],
            },
            PatchChunk {
                id: "uac1_fu2_lui_src".to_owned(),
                xcod_offset: 0x0000_C59E,
                expect_bytes: vec![0xB7, 0xC5, 0x00, 0x10],
                patch_bytes: vec![0xB7, 0xF5, 0x00, 0x10],
            },
            PatchChunk {
                id: "uac1_fu2_chain_len".to_owned(),
                xcod_offset: 0x0000_C5A2,
                expect_bytes: vec![0x55, 0x46],
                patch_bytes: vec![0x7D, 0x46],
            },
            PatchChunk {
                id: "uac1_fu2_src_addr".to_owned(),
                xcod_offset: 0x0000_C5A4,
                expect_bytes: vec![0x93, 0x85, 0x85, 0x79],
                patch_bytes: vec![0x93, 0x85, 0xC5, 0xC9],
            },
            PatchChunk {
                id: "uac1_fu2_as_dst".to_owned(),
                xcod_offset: 0x0000_C5BA,
                expect_bytes: vec![0x13, 0x05, 0x54, 0x01],
                patch_bytes: vec![0x13, 0x05, 0xF4, 0x01],
            },
            PatchChunk {
                id: "uac1_fu2_as_alt0_ifnum".to_owned(),
                xcod_offset: 0x0000_C5C4,
                expect_bytes: vec![0xA3, 0x0B, 0x24, 0x01],
                patch_bytes: vec![0xA3, 0x00, 0x24, 0x03],
            },
            PatchChunk {
                id: "uac1_fu2_as_alt1_ifnum".to_owned(),
                xcod_offset: 0x0000_C5C8,
                expect_bytes: vec![0x23, 0x00, 0x24, 0x03],
                patch_bytes: vec![0x23, 0x05, 0x24, 0x03],
            },
            PatchChunk {
                id: "uac1_fu2_as_alt2_ifnum".to_owned(),
                xcod_offset: 0x0000_C5CC,
                expect_bytes: vec![0x23, 0x0A, 0x24, 0x05],
                patch_bytes: vec![0x23, 0x0F, 0x24, 0x05],
            },
            PatchChunk {
                id: "uac1_fu2_cursor_advance".to_owned(),
                xcod_offset: 0x0000_C5D4,
                expect_bytes: vec![0x13, 0x04, 0x64, 0x08],
                patch_bytes: vec![0x13, 0x04, 0x04, 0x09],
            },
            PatchChunk {
                id: "uac1_fu2_ac_wtotal".to_owned(),
                xcod_offset: 0x0000_C62A,
                expect_bytes: vec![0xD5, 0x47],
                patch_bytes: vec![0xFD, 0x47],
            },
        ]
    }

    fn build_synthetic_stock_for_module_a() -> Vec<u8> {
        // 默认全部字节填 0x55，再将 manifest.json 中全部 15 个代码洞清零并写入 Module A 原字节。
        let mut xcod = vec![0x55_u8; CODE_SIZE];
        let manifest = baseline_manifest().unwrap();
        for cave in &manifest.code_caves {
            let (s, e) = cave.xcod_range().unwrap();
            xcod[s..=e].fill(0);
        }
        for chunk in v2_lite_module_a_chunks() {
            let off = chunk.xcod_offset as usize;
            xcod[off..off + chunk.expect_bytes.len()].copy_from_slice(&chunk.expect_bytes);
        }
        let xres = build_163_entry_synthetic_xres();
        build_synthetic_fot(&xcod, &xres)
    }

    #[test]
    fn offline_patcher_v2_lite_module_a_13b_roundtrip_and_xres_silent_pack() {
        let stock = build_synthetic_stock_for_module_a();
        let baseline_sha = sha256_hex(&stock);

        // 1. 标准 v2-lite Module A 13 B 差分构建（XRES 零改动）
        let spec = PatchBundleSpec {
            profile_id: "v2-lite".to_owned(),
            v2_profile_id: 1,
            build_revision: 0,
            release_tag: String::new(),
            released_at: String::new(),
            baseline_sha256: baseline_sha.clone(),
            required_caves: vec!["C3".to_owned()],
            patches: v2_lite_module_a_chunks(),
            enable_xres_silent_pack: false,
        };
        let artifact = apply_patch_bundle(&stock, &spec).unwrap();
        assert_eq!(artifact.modified_xcod_bytes, 13);
        assert!(!artifact.xres_silent_pack_applied);
        assert_eq!(artifact.baseline_sha256, baseline_sha);
        assert_eq!(artifact.fot_bytes.len(), FOT_SIZE);
        let inspected = inspect_fot(&artifact.fot_bytes).unwrap();
        assert_eq!(inspected.fot_sha256, artifact.output_sha256);
        assert_eq!(inspected.xres_entry_count, Some(163));

        // 2. 启用可选 XRES 静音包：163 项零位移、7 个提示音全部指向 0x11003240 (160 B)、HiFi4 零位移
        let silent_spec = PatchBundleSpec {
            enable_xres_silent_pack: true,
            ..spec
        };
        let silent_artifact = apply_patch_bundle(&stock, &silent_spec).unwrap();
        assert!(silent_artifact.xres_silent_pack_applied);
        let stock_img = unpack_fot(&stock).unwrap();
        let silent_img = unpack_fot(&silent_artifact.fot_bytes).unwrap();
        let before_entries = parse_xres(&stock_img.xres).unwrap();
        let after_entries = parse_xres(&silent_img.xres).unwrap();
        assert_eq!(after_entries.len(), 163);
        for target in XRES_SILENT_PROMPT_TARGETS {
            let e = after_entries.iter().find(|x| x.name == target).unwrap();
            assert_eq!(e.flash_addr, XRES_SILENT_TARGET_FLASH_ADDR);
            assert_eq!(e.size, XRES_SILENT_TARGET_SIZE as usize);
        }
        for protected in XRES_HIFI4_PROTECTED_ENTRIES {
            let b = before_entries.iter().find(|x| x.name == protected).unwrap();
            let a = after_entries.iter().find(|x| x.name == protected).unwrap();
            assert_eq!(
                (b.index, b.flash_addr, b.offset, b.size),
                (a.index, a.flash_addr, a.offset, a.size)
            );
            assert_eq!(
                silent_img.xres[a.offset..a.offset + a.size],
                stock_img.xres[b.offset..b.offset + b.size]
            );
        }
    }

    #[test]
    fn offline_patcher_rejects_expect_mismatch_nonzero_cave_forbidden_and_mislabeled_122() {
        let stock = build_synthetic_stock_for_module_a();
        let baseline_sha = sha256_hex(&stock);

        // 1. 误标 Qualcomm 1.2.2 拒收
        let mut fake_122 = vec![0_u8; 1_701_412];
        fake_122[..8].copy_from_slice(QUALCOMM_APPUHDR5_MAGIC);
        let valid_spec = PatchBundleSpec {
            profile_id: "v2-lite".to_owned(),
            v2_profile_id: 1,
            build_revision: 0,
            release_tag: String::new(),
            released_at: String::new(),
            baseline_sha256: baseline_sha.clone(),
            required_caves: vec!["C3".to_owned()],
            patches: v2_lite_module_a_chunks(),
            enable_xres_silent_pack: false,
        };
        assert!(matches!(
            apply_patch_bundle(&fake_122, &valid_spec),
            Err(FotError::MislabeledQualcommImage { size: 1_701_412 })
        ));

        // 2. expect_bytes 不匹配拒收
        let mut bad_expect = valid_spec.clone();
        bad_expect.patches[0].expect_bytes[0] ^= 0xFF;
        assert!(matches!(
            apply_patch_bundle(&stock, &bad_expect),
            Err(FotError::PatchRejected { .. })
        ));

        // 3. 洞位非零拒收（在 C3 内写入 1 字节非零数据）
        let mut stock_img = unpack_fot(&stock).unwrap();
        let c3 = baseline_manifest().unwrap().cave_by_id("C3").unwrap();
        let (c3_start, _) = c3.xcod_range().unwrap();
        stock_img.xcod[c3_start + 4] = 0xAA;
        let dirty_cave_fot = repack_fot(&stock, &stock_img.xcod, None).unwrap();
        let dirty_spec = PatchBundleSpec {
            baseline_sha256: sha256_hex(&dirty_cave_fot),
            ..valid_spec.clone()
        };
        assert!(matches!(
            apply_patch_bundle(&dirty_cave_fot, &dirty_spec),
            Err(FotError::PatchRejected { .. })
        ));

        // 4. 命中禁止有线刷机 HID 0x3A / MSC 0xF0 拒收
        let mut forbidden_spec = valid_spec;
        forbidden_spec.patches[0].id = "enable_hid_0x3a_wired_ota".to_owned();
        assert!(matches!(
            apply_patch_bundle(&stock, &forbidden_spec),
            Err(FotError::PatchRejected { .. })
        ));
    }
}
