//! `mm3a-fot` 黑盒集成测试：编译期 `manifest.json` 基线清单、29 个代码洞与内嵌补丁锚点不变量校验。

use std::collections::BTreeSet;

use mm3a_fot::{
    CODE_SIZE, EXPECTED_CODE_CAVE_COUNT, FOT_SIZE, FotError, ROM_PRODUCT_ID, V2_NVRAM_PEQ_EXT_PAGE,
    V2_NVRAM_PEQ_EXT_SIZE, baseline_manifest, builtin_patch_bundle, known_official_version,
    match_rejected_firmware,
};

#[test]
fn manifest_compile_time_product_nvram_and_version_invariants() {
    let manifest = baseline_manifest().unwrap();
    assert_eq!(manifest.current_patch_baseline, "1.2.5");
    assert_eq!(manifest.product.expected_fot_size_bytes, FOT_SIZE);
    assert_eq!(
        u32::from_str_radix(manifest.product.rom_product_id.trim_start_matches("0x"), 16).unwrap(),
        ROM_PRODUCT_ID
    );
    assert_eq!(manifest.product.boot_tag, "QUEN");

    assert_eq!(manifest.profile_name(1), Some("v2-lite"));
    assert_eq!(manifest.profile_name(2), Some("v2-full"));
    assert_eq!(manifest.profile_name(3), Some("v2-debug"));
    assert_eq!(manifest.profile_name(0), None);
    assert_eq!(manifest.profile_name(99), None);

    assert_eq!(manifest.nvram_layout_ext.size_bytes, 16);
    assert_eq!(
        manifest.nvram_layout_peq_ext.nvram_page,
        V2_NVRAM_PEQ_EXT_PAGE
    );
    assert_eq!(
        manifest.nvram_layout_peq_ext.size_bytes,
        V2_NVRAM_PEQ_EXT_SIZE
    );

    // 永久禁止的有线刷机命令台账（HID 0x3A + MSC 0xF0）。
    assert_eq!(manifest.forbidden_commands.len(), 2);
    assert!(
        manifest
            .forbidden_commands
            .iter()
            .all(|cmd| cmd.permanently_forbidden)
    );

    // 官方 1.2.5 版本匹配（大小写不敏感）与 E-10 1.2.2 Qualcomm 黑名单命中。
    let sha_125 = "e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e";
    assert_eq!(known_official_version(sha_125), Some("1.2.5"));
    assert_eq!(
        known_official_version(&sha_125.to_ascii_uppercase()),
        Some("1.2.5")
    );
    assert_eq!(known_official_version("0000"), None);

    let sha_122_rejected = "2627b736567cb342b4426242889615a5e9ba00e8c9eaf7d1c0668c2adf8a30f4";
    assert!(match_rejected_firmware(sha_122_rejected).is_some());
    assert!(match_rejected_firmware(sha_125).is_none());
}

#[test]
fn manifest_all_29_code_caves_are_unique_in_bounds_and_pairwise_disjoint() {
    let manifest = baseline_manifest().unwrap();
    assert_eq!(manifest.code_caves.len(), EXPECTED_CODE_CAVE_COUNT);

    let mut seen_ids = BTreeSet::new();
    let mut ranges: Vec<(usize, usize, &str)> = Vec::with_capacity(manifest.code_caves.len());
    for cave in &manifest.code_caves {
        assert!(
            seen_ids.insert(cave.id.as_str()),
            "存在重复代码洞 ID: {}",
            cave.id
        );
        let (start, end) = cave.xcod_range().unwrap();
        assert!(start <= end);
        assert!(end < CODE_SIZE);
        assert_eq!(end - start + 1, cave.size_bytes);
        ranges.push((start, end, cave.id.as_str()));
    }

    // 任意两个代码洞的 XCOD 区间绝对不可重叠。
    ranges.sort_unstable_by_key(|&(start, _, _)| start);
    for pair in ranges.windows(2) {
        let (_, prev_end, prev_id) = pair[0];
        let (next_start, _, next_id) = pair[1];
        assert!(
            prev_end < next_start,
            "代码洞重叠：{prev_id} (..=0x{prev_end:06X}) 与 {next_id} (0x{next_start:06X}..)"
        );
    }

    // 抽检关键代码洞精确边界（R2 / C16 / C17 / C18 / C19 / C20）。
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
        manifest.cave_by_id("C20").unwrap().xcod_range().unwrap(),
        (0x0002_3CBC, 0x0002_3DF3)
    );
}

#[test]
fn builtin_patch_bundles_satisfy_cave_and_anchor_invariants() {
    let manifest = baseline_manifest().unwrap();
    let expected_counts = [("v2-lite", 1_u8), ("v2-full", 2_u8), ("v2-debug", 3_u8)];

    let mut prev_patch_count = 0_usize;
    for (profile_id, expected_v2_id) in expected_counts {
        let bundle = builtin_patch_bundle(profile_id, false).unwrap();
        assert_eq!(bundle.profile_id, profile_id);
        assert_eq!(bundle.v2_profile_id, expected_v2_id);
        assert_ne!(bundle.patches.len(), 0);
        assert!(bundle.patches.len() >= prev_patch_count);
        prev_patch_count = bundle.patches.len();

        // 声明的所有洞位都必须登记在 manifest.json 中且不重复。
        let mut cave_ids = BTreeSet::new();
        for cid in &bundle.required_caves {
            assert!(cave_ids.insert(cid.as_str()));
            assert!(manifest.cave_by_id(cid).is_some(), "未知洞位 {cid}");
        }

        // 所有补丁块都必须在 XCOD 界内、expect/patch 等长且互不重叠。
        let mut spans: Vec<(usize, usize, &str)> = Vec::with_capacity(bundle.patches.len());
        for chunk in &bundle.patches {
            assert_ne!(chunk.patch_bytes.len(), 0);
            assert_eq!(chunk.expect_bytes.len(), chunk.patch_bytes.len());
            let start = chunk.xcod_offset as usize;
            let end = start + chunk.patch_bytes.len();
            assert!(end <= CODE_SIZE, "补丁块 {} 越界", chunk.id);
            spans.push((start, end, chunk.id.as_str()));
        }
        spans.sort_unstable_by_key(|&(start, _, _)| start);
        for pair in spans.windows(2) {
            assert!(
                pair[0].1 <= pair[1].0,
                "{profile_id} 补丁块重叠：{} 与 {}",
                pair[0].2,
                pair[1].2
            );
        }
    }

    assert!(matches!(
        builtin_patch_bundle("v2-unknown", false),
        Err(FotError::PatchRejected { .. })
    ));
}
