//! `mm3a-fot` 黑盒集成测试：合成 `.fot` 解析/重打包、损坏头/长度/CRC/E-10 误标 `1.2.2` Fail-Closed 拒收与离线补丁门禁。

mod common;

use mm3a_fot::layout::{
    BOOT_HEADER_CRC_OFFSET, BOOT_LOADER_OFFSET, BOOT_OFFSET, CODE_HEADER, CODE_SIZE, CODE_START,
    FOT_BLOCKS, FOT_HEADER_CRC_OFFSET, FOT_ROM_PRODUCT_ID_OFFSET, FOT_SIZE, MIRROR_OFFSET,
    QUALCOMM_APPUHDR5_MAGIC, REGION_TABLE_CRC_OFFSET, ROM_PRODUCT_ID, XRES_HIFI4_PROTECTED_ENTRIES,
    XRES_MAGIC, XRES_SILENT_PROMPT_TARGETS, XRES_SILENT_TARGET_FLASH_ADDR, XRES_SILENT_TARGET_SIZE,
    XRES_SIZE,
};
use mm3a_fot::{
    FotError, PatchBundleSpec, PatchChunk, apply_patch_bundle, apply_xres_silent_pack,
    baseline_manifest, crc16_ccitt_false, detect_fot_profile_from_bytes, inspect_fot, lfsr_crypt,
    parse_xres, repack_fot, sha256_hex, unpack_fot,
};

#[test]
fn crypto_primitives_and_synthetic_fot_roundtrip_stability() {
    assert_eq!(crc16_ccitt_false(b"123456789", 0xFFFF), 0x29B1);
    assert_eq!(crc16_ccitt_false(b"", 0xFFFF), 0xFFFF);

    let plain: Vec<u8> = (0_u8..=255).collect();
    let enc = lfsr_crypt(&plain, 0x1234_5678);
    assert_ne!(enc, plain);
    assert_eq!(lfsr_crypt(&enc, 0x1234_5678), plain);

    let xcod_v1 = vec![0xA5_u8; CODE_SIZE];
    let mut xres_v1 = vec![0x00_u8; XRES_SIZE];
    xres_v1[..4].copy_from_slice(&XRES_MAGIC);

    let stock_fot = common::synthesize_fot(&xcod_v1, &xres_v1);
    let info = inspect_fot(&stock_fot).unwrap();
    assert_eq!(info.size_bytes, FOT_SIZE);
    assert_eq!(info.block_count, FOT_BLOCKS);
    assert_eq!(info.rom_product_id, ROM_PRODUCT_ID);
    assert_eq!(info.boot_tag, "QUEN");
    assert!(info.integrity_ok);
    assert_eq!(info.xres_entry_count, Some(0));

    // 原样重打包必须逐字节相等。
    assert_eq!(
        repack_fot(&stock_fot, &xcod_v1, Some(&xres_v1)).unwrap(),
        stock_fot
    );

    // 修改单个 XCOD 字节后重打包与解包往返一致。
    let mut xcod_v2 = xcod_v1;
    xcod_v2[0x0C58A] = 0xD0;
    let repacked = repack_fot(&stock_fot, &xcod_v2, None).unwrap();
    assert_ne!(repacked, stock_fot);
    assert_eq!(unpack_fot(&repacked).unwrap().xcod[0x0C58A], 0xD0);

    // 非法替换长度被 Fail-Closed 拒绝。
    assert!(matches!(
        repack_fot(&stock_fot, &vec![0_u8; CODE_SIZE - 1], None),
        Err(FotError::InvalidReplacementSize { name: "XCOD", .. })
    ));
    assert!(matches!(
        repack_fot(&stock_fot, &xcod_v2, Some(&vec![0_u8; XRES_SIZE + 1])),
        Err(FotError::InvalidReplacementSize { name: "XRES", .. })
    ));
}

#[test]
fn fail_closed_rejection_for_e10_122_bad_size_magic_pid_mirror_and_xres() {
    // 1. E-10 误标 Qualcomm APPUHDR5 1.2.2 镜像。
    let mut fake_122 = vec![0_u8; 1_701_412];
    fake_122[..8].copy_from_slice(QUALCOMM_APPUHDR5_MAGIC);
    assert!(matches!(
        inspect_fot(&fake_122),
        Err(FotError::MislabeledQualcommImage { size: 1_701_412 })
    ));

    // 2. 空字节、截断与超长容器均拒收。
    for bad_len in [0_usize, 1024, FOT_SIZE - 1, FOT_SIZE + 1] {
        let mut buf = vec![0_u8; bad_len];
        if buf.len() >= 4 {
            buf[..4].copy_from_slice(b"FOT\0");
        }
        assert!(matches!(
            inspect_fot(&buf),
            Err(FotError::InvalidSize {
                actual,
                expected: FOT_SIZE
            }) if actual == bad_len
        ));
    }

    let valid = common::synthesize_default_fot();

    // 3. 损坏魔数。
    let mut bad_magic = valid.clone();
    bad_magic[0..4].copy_from_slice(b"NOPE");
    assert!(matches!(
        inspect_fot(&bad_magic),
        Err(FotError::InvalidMagic { actual }) if actual == *b"NOPE"
    ));

    // 4. 错误 ROM Product ID。
    let mut wrong_pid = valid.clone();
    wrong_pid[FOT_ROM_PRODUCT_ID_OFFSET..FOT_ROM_PRODUCT_ID_OFFSET + 4]
        .copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
    assert!(matches!(
        inspect_fot(&wrong_pid),
        Err(FotError::InvalidProductId {
            actual: 0xDEAD_BEEF,
            expected: ROM_PRODUCT_ID
        })
    ));

    // 5. 头与 Mirror 备份不一致。
    let mut bad_mirror = valid.clone();
    bad_mirror[MIRROR_OFFSET + 16] ^= 0xFF;
    assert!(matches!(
        inspect_fot(&bad_mirror),
        Err(FotError::HeaderMirrorMismatch)
    ));

    // 6. XRES 目录损坏绝不静默放行。
    let bad_xres_fot = common::synthesize_fot(&vec![0x11; CODE_SIZE], &vec![0x22; XRES_SIZE]);
    assert!(matches!(
        inspect_fot(&bad_xres_fot),
        Err(FotError::InvalidXres { .. })
    ));
}

#[test]
fn fail_closed_rejection_for_header_info_boot_region_and_section_crc_corruption() {
    let valid = common::synthesize_default_fot();

    // 1. FOT Header CRC 错位（同步修改 Mirror 使先通过 Mirror 校验，命中 HeaderCrcMismatch）。
    let mut bad_hdr_crc = valid.clone();
    bad_hdr_crc[FOT_HEADER_CRC_OFFSET] ^= 0x01;
    bad_hdr_crc[MIRROR_OFFSET + FOT_HEADER_CRC_OFFSET] ^= 0x01;
    assert!(matches!(
        unpack_fot(&bad_hdr_crc),
        Err(FotError::HeaderCrcMismatch { .. })
    ));

    // 2. XCOD 载荷 1 bit 翻转触发 INFO 四元 CRC 失败。
    let mut bad_body = valid.clone();
    bad_body[CODE_START + 123] ^= 0x01;
    assert!(matches!(
        unpack_fot(&bad_body),
        Err(FotError::InfoCrcMismatch { .. })
    ));

    // 3. Boot Header / Region Table / Boot Loader 损坏在更新外层 INFO+Header CRC 后被内层 CRC 捕获。
    let resign_outer = |buf: &mut [u8]| {
        let boot_page = buf[BOOT_OFFSET..BOOT_OFFSET + 0x1000].to_vec();
        let c0 = crc16_ccitt_false(&boot_page[..512], 0xFFFF);
        let c1 = crc16_ccitt_false(&boot_page[512..1024], 0xFFFF);
        let c2 = crc16_ccitt_false(&buf[CODE_HEADER..MIRROR_OFFSET], 0xFFFF);
        let c3 = crc16_ccitt_false(&boot_page, 0xFFFF);
        buf[0x38..0x3A].copy_from_slice(&c0.to_le_bytes());
        buf[0x3A..0x3C].copy_from_slice(&c1.to_le_bytes());
        buf[0x3C..0x3E].copy_from_slice(&c2.to_le_bytes());
        buf[0x3E..0x40].copy_from_slice(&c3.to_le_bytes());
        let hcrc = crc16_ccitt_false(&buf[..FOT_HEADER_CRC_OFFSET], 0xFFFF);
        buf[FOT_HEADER_CRC_OFFSET..FOT_HEADER_CRC_OFFSET + 2].copy_from_slice(&hcrc.to_le_bytes());
        let hdr = buf[..512].to_vec();
        buf[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr);
    };

    let mut bad_boot_hdr = valid.clone();
    bad_boot_hdr[BOOT_OFFSET + BOOT_HEADER_CRC_OFFSET] ^= 0x01;
    resign_outer(&mut bad_boot_hdr);
    assert!(matches!(
        unpack_fot(&bad_boot_hdr),
        Err(FotError::BootHeaderCrcMismatch { .. })
    ));

    let mut bad_region_table = valid.clone();
    bad_region_table[BOOT_OFFSET + REGION_TABLE_CRC_OFFSET] ^= 0x01;
    resign_outer(&mut bad_region_table);
    assert!(matches!(
        unpack_fot(&bad_region_table),
        Err(FotError::RegionTableCrcMismatch { .. })
    ));

    let mut bad_loader = valid.clone();
    bad_loader[BOOT_OFFSET + BOOT_LOADER_OFFSET + 10] ^= 0x01;
    resign_outer(&mut bad_loader);
    assert!(matches!(
        unpack_fot(&bad_loader),
        Err(FotError::BootLoaderCrcMismatch { .. })
    ));

    let mut bad_sec = valid;
    bad_sec[CODE_START + 7] ^= 0x01;
    resign_outer(&mut bad_sec);
    assert!(matches!(
        unpack_fot(&bad_sec),
        Err(FotError::SectorCrcMismatch {
            name: "XCOD",
            sector: 0,
            ..
        })
    ));
}

#[test]
fn offline_patcher_applies_silent_pack_and_enforces_security_gates() {
    let chunks = vec![PatchChunk {
        id: "uac1_fu2_sample".to_owned(),
        xcod_offset: 0x0000_C58A,
        expect_bytes: vec![0x93, 0x07, 0x30, 0x03],
        patch_bytes: vec![0x93, 0x07, 0xD0, 0x03],
    }];
    let stock = common::synthesize_patchable_stock_fot(&chunks);
    let baseline_sha = sha256_hex(&stock);

    let spec = PatchBundleSpec {
        profile_id: "v2-lite".to_owned(),
        v2_profile_id: 1,
        build_revision: 0,
        release_tag: String::new(),
        released_at: String::new(),
        baseline_sha256: baseline_sha.clone(),
        required_caves: vec!["C3".to_owned()],
        patches: chunks,
        enable_xres_silent_pack: true,
    };
    let artifact = apply_patch_bundle(&stock, &spec).unwrap();
    assert!(artifact.xres_silent_pack_applied);
    assert_eq!(artifact.modified_xcod_bytes, 1);

    // 验证 7 个提示音原地重定向至 0x11003240 (160 B) 且 HiFi4 固件零位移。
    let stock_img = unpack_fot(&stock).unwrap();
    let patched_img = unpack_fot(&artifact.fot_bytes).unwrap();
    let before = parse_xres(&stock_img.xres).unwrap();
    let after = parse_xres(&patched_img.xres).unwrap();
    assert_eq!(after.len(), 163);
    for target in XRES_SILENT_PROMPT_TARGETS {
        let e = after.iter().find(|x| x.name == target).unwrap();
        assert_eq!(e.flash_addr, XRES_SILENT_TARGET_FLASH_ADDR);
        assert_eq!(e.size, XRES_SILENT_TARGET_SIZE as usize);
    }
    for protected in XRES_HIFI4_PROTECTED_ENTRIES {
        let b = before.iter().find(|x| x.name == protected).unwrap();
        let a = after.iter().find(|x| x.name == protected).unwrap();
        assert_eq!(
            (b.index, b.flash_addr, b.offset, b.size),
            (a.index, a.flash_addr, a.offset, a.size)
        );
        assert_eq!(
            patched_img.xres[a.offset..a.offset + a.size],
            stock_img.xres[b.offset..b.offset + b.size]
        );
    }

    // 单独调用 apply_xres_silent_pack 校验与档位识别静音态检测。
    let standalone_silent = apply_xres_silent_pack(&stock_img.xres).unwrap();
    assert_eq!(standalone_silent, patched_img.xres);
    let (_, detected_silent) = detect_fot_profile_from_bytes(&artifact.fot_bytes).unwrap();
    assert!(detected_silent);

    // 拒绝：SHA 不匹配、expect 不匹配、洞位非零与禁止命令 0x3A / 0xF0。
    let mut bad_sha = spec.clone();
    bad_sha.baseline_sha256 = "deadbeef".to_owned();
    assert!(matches!(
        apply_patch_bundle(&stock, &bad_sha),
        Err(FotError::PatchRejected { .. })
    ));

    let mut bad_expect = spec.clone();
    bad_expect.patches[0].expect_bytes[0] ^= 0xFF;
    assert!(matches!(
        apply_patch_bundle(&stock, &bad_expect),
        Err(FotError::PatchRejected { .. })
    ));

    let mut dirty_xcod = stock_img.xcod;
    let (c3_start, _) = baseline_manifest()
        .unwrap()
        .cave_by_id("C3")
        .unwrap()
        .xcod_range()
        .unwrap();
    dirty_xcod[c3_start + 2] = 0xAA;
    let dirty_fot = repack_fot(&stock, &dirty_xcod, None).unwrap();
    let dirty_spec = PatchBundleSpec {
        baseline_sha256: sha256_hex(&dirty_fot),
        ..spec.clone()
    };
    assert!(matches!(
        apply_patch_bundle(&dirty_fot, &dirty_spec),
        Err(FotError::PatchRejected { .. })
    ));

    let mut forbidden_spec = spec;
    forbidden_spec.patches[0].id = "enable_hid_0x3a_wired_ota".to_owned();
    assert!(matches!(
        apply_patch_bundle(&stock, &forbidden_spec),
        Err(FotError::PatchRejected { .. })
    ));
}

#[test]
fn xres_enforces_duplicate_name_count_and_hifi4_layout_parity() {
    use mm3a_fot::{
        XRES_DIR_HEADER_SIZE, XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN, XRES_ENTRY_SIZE,
        XRES_ENTRY_SIZE_OFFSET,
    };

    // M-2: XRES 重复目录名、非 163 项、缺失 HiFi4 或 HiFi4 布局漂移均必须 fail-closed 拒收。
    let valid_xres = common::synthesize_163_entry_xres();
    let mut dup_xres = valid_xres.clone();
    let rec0 = XRES_DIR_HEADER_SIZE;
    let rec1 = XRES_DIR_HEADER_SIZE + XRES_ENTRY_SIZE;
    let rec0_name = dup_xres[rec0..rec0 + XRES_ENTRY_NAME_LEN].to_vec();
    dup_xres[rec1..rec1 + XRES_ENTRY_NAME_LEN].copy_from_slice(&rec0_name);
    assert!(matches!(
        parse_xres(&dup_xres),
        Err(FotError::InvalidXres { .. })
    ));

    let mut wrong_count_xres = valid_xres.clone();
    wrong_count_xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&162_u32.to_le_bytes());
    assert!(matches!(
        apply_xres_silent_pack(&wrong_count_xres),
        Err(FotError::InvalidXres { .. })
    ));

    let mut missing_hifi4 = valid_xres.clone();
    let rec161 = XRES_DIR_HEADER_SIZE + 161 * XRES_ENTRY_SIZE;
    missing_hifi4[rec161..rec161 + XRES_ENTRY_NAME_LEN].fill(0);
    missing_hifi4[rec161..rec161 + 11].copy_from_slice(b"renamed.bin");
    assert!(matches!(
        apply_xres_silent_pack(&missing_hifi4),
        Err(FotError::InvalidXres { .. })
    ));

    let mut wrong_hifi4_size = valid_xres;
    wrong_hifi4_size[rec161 + XRES_ENTRY_SIZE_OFFSET..rec161 + XRES_ENTRY_SIZE_OFFSET + 4]
        .copy_from_slice(&1_560_u32.to_le_bytes());
    assert!(matches!(
        apply_xres_silent_pack(&wrong_hifi4_size),
        Err(FotError::InvalidXres { .. })
    ));
}

fn synthetic_bundle(
    profile_id: &str,
    v2_profile_id: u8,
    baseline_sha256: String,
    required_caves: Vec<String>,
    patches: Vec<PatchChunk>,
) -> PatchBundleSpec {
    PatchBundleSpec {
        profile_id: profile_id.to_owned(),
        v2_profile_id,
        build_revision: 0,
        release_tag: String::new(),
        released_at: String::new(),
        baseline_sha256,
        required_caves,
        patches,
        enable_xres_silent_pack: false,
    }
}

#[test]
fn patcher_enforces_cave_isolation_protected_regions_and_profile_tamper_detection() {
    use mm3a_fot::builtin_patch_bundle;

    // M-3: 未声明洞位、跨档洞位、lock_code_fota 越权与 ACM 分频表内部写入必须 fail-closed 拦截。
    let manifest = baseline_manifest().unwrap();
    let (c7_start, _) = manifest.cave_by_id("C7").unwrap().xcod_range().unwrap();
    let (c16_start, _) = manifest.cave_by_id("C16").unwrap().xcod_range().unwrap();
    let c7_off = u32::try_from(c7_start).unwrap();
    let c16_off = u32::try_from(c16_start).unwrap();

    // 1. v2-lite 仅声明 C1 却试图写入未声明的 C7 -> 拒收。
    let undeclared_cave_chunks = vec![PatchChunk {
        id: "sneaky_c7_write".to_owned(),
        xcod_offset: c7_off,
        expect_bytes: vec![0, 0, 0, 0],
        patch_bytes: vec![1, 2, 3, 4],
    }];
    let stock_c7 = common::synthesize_patchable_stock_fot(&undeclared_cave_chunks);
    let spec_undeclared = synthetic_bundle(
        "v2-lite",
        1,
        sha256_hex(&stock_c7),
        vec!["C1".to_owned()],
        undeclared_cave_chunks.clone(),
    );
    assert!(matches!(
        apply_patch_bundle(&stock_c7, &spec_undeclared),
        Err(FotError::PatchRejected { .. })
    ));

    // 2. v2-lite 即使显式声明 C16 或 v2-full 显式声明 C7 -> 档位隔离拒收。
    let spec_lite_c16 = synthetic_bundle(
        "v2-lite",
        1,
        sha256_hex(&stock_c7),
        vec!["C16".to_owned()],
        vec![PatchChunk {
            id: "lite_touch_c16".to_owned(),
            xcod_offset: c16_off,
            expect_bytes: vec![0, 0, 0, 0],
            patch_bytes: vec![1, 2, 3, 4],
        }],
    );
    assert!(matches!(
        apply_patch_bundle(&stock_c7, &spec_lite_c16),
        Err(FotError::PatchRejected { .. })
    ));

    let spec_full_c7 = synthetic_bundle(
        "v2-full",
        2,
        sha256_hex(&stock_c7),
        vec!["C7".to_owned()],
        undeclared_cave_chunks,
    );
    assert!(matches!(
        apply_patch_bundle(&stock_c7, &spec_full_c7),
        Err(FotError::PatchRejected { .. })
    ));

    // 3. 越权写入 lock_code_fota 与 ACM8625S 受保护分频表内部 -> 拒收。
    for (id, off) in [
        ("fota_tamper", 0x0001_B300_u32),
        ("acm_crossover_tamper", 0x0008_EE00_u32),
    ] {
        let chunks = vec![PatchChunk {
            id: id.to_owned(),
            xcod_offset: off,
            expect_bytes: vec![0x55, 0x55],
            patch_bytes: vec![0xAA, 0xBB],
        }];
        let stock_bad = common::synthesize_patchable_stock_fot(&chunks);
        let spec_bad = synthetic_bundle(
            "v2-full",
            2,
            sha256_hex(&stock_bad),
            vec!["C3".to_owned()],
            chunks,
        );
        assert!(matches!(
            apply_patch_bundle(&stock_bad, &spec_bad),
            Err(FotError::PatchRejected { .. })
        ));
    }

    // 4. L-3: v2-lite 镜像在未使用的 C7 洞位被注入非零字节后，档位识别不得误判为官方 v2-lite。
    let lite_bundle = builtin_patch_bundle("v2-lite", false).unwrap();
    let base_fot = common::synthesize_patchable_stock_fot(&lite_bundle.patches);
    let base_img = unpack_fot(&base_fot).unwrap();
    let mut lite_xcod = base_img.xcod;
    for chunk in &lite_bundle.patches {
        let start = chunk.xcod_offset as usize;
        lite_xcod[start..start + chunk.patch_bytes.len()].copy_from_slice(&chunk.patch_bytes);
    }
    let clean_lite_fot = repack_fot(&base_fot, &lite_xcod, None).unwrap();
    assert_eq!(
        detect_fot_profile_from_bytes(&clean_lite_fot).unwrap().0,
        Some("v2-lite")
    );
    lite_xcod[c7_start + 4] = 0xDE;
    let tampered_lite_fot = repack_fot(&base_fot, &lite_xcod, None).unwrap();
    assert_eq!(
        detect_fot_profile_from_bytes(&tampered_lite_fot).unwrap().0,
        None
    );
}

#[test]
fn patch_chunk_hex_serde_roundtrips_lowercase_and_rejects_malformed_or_legacy_arrays() {
    let chunk = PatchChunk {
        id: "hex_ssot_test".to_owned(),
        xcod_offset: 0x0000_38DE,
        expect_bytes: vec![0x63, 0x13, 0xF7, 0x04],
        patch_bytes: vec![0x63, 0x03, 0x00, 0x04],
    };

    let json_val = serde_json::to_value(&chunk).unwrap();
    assert_eq!(json_val["expectBytesHex"], "6313f704");
    assert_eq!(json_val["patchBytesHex"], "63030004");
    assert!(json_val.get("expectBytes").is_none());
    assert!(json_val.get("patchBytes").is_none());
    assert!(json_val.get("expect_bytes").is_none());
    assert!(json_val.get("patch_bytes").is_none());

    let decoded: PatchChunk = serde_json::from_value(json_val).unwrap();
    assert_eq!(decoded, chunk);

    // 严格 fail-closed：拒绝奇数长度、非十六进制字符、内嵌空白、整数数组以及已移除的旧字段名。
    let bad_payloads = [
        r#"{"id":"odd","xcodOffset":1,"expectBytesHex":"abc","patchBytesHex":"00"}"#,
        r#"{"id":"nonhex","xcodOffset":1,"expectBytesHex":"zzzz","patchBytesHex":"0000"}"#,
        r#"{"id":"space","xcodOffset":1,"expectBytesHex":"00 11","patchBytesHex":"0011"}"#,
        r#"{"id":"array","xcodOffset":1,"expectBytesHex":[1,2],"patchBytesHex":"0102"}"#,
        r#"{"id":"legacy","xcodOffset":1,"expectBytes":[1,2],"patchBytes":[3,4]}"#,
    ];
    for raw in bad_payloads {
        assert!(
            serde_json::from_str::<PatchChunk>(raw).is_err(),
            "非法或遗留 PatchChunk JSON 必须 fail-closed 拒收：{raw}"
        );
    }
}
