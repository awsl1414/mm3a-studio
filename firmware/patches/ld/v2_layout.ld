/* MOONDROP MM3A 统一固件 v2/v2.1/v2-debug 洞位与钩子链接脚本（按 VMA 严格升序排列）
 * 所有洞位与钩子运行时虚拟地址严格对齐 firmware/baselines/manifest.json。
 */

INCLUDE stock_125_symbols.ld

PHDRS {
    ram PT_LOAD FLAGS(7);
    xip PT_LOAD FLAGS(5);
}

SECTIONS {
    /* ===== RAM 重定位区（0x000244DE..0x0002BBDF，对应 XCOD 0x0038DE..0x00AFDF）===== */
    .hook_0038de 0x000244DE : { KEEP(*(.hook_0038de)) } :ram
    .hook_003914 0x00024514 : { KEEP(*(.hook_003914)) } :ram
    .hook_003986 0x00024586 : { KEEP(*(.hook_003986)) } :ram
    .hook_003a58 0x00024658 : { KEEP(*(.hook_003a58)) } :ram
    .cave_r0     0x0002BB90 : { KEEP(*(.cave_r0)) }     :ram

    /* ===== XIP Flash 区（0x1000BE2C..0x10065DFF，按 VMA 严格升序）===== */
    .cave_c1     0x1000BE2C : { KEEP(*(.cave_c1)) KEEP(*(.cave_c1_vu)) KEEP(*(.cave_c1_helpers)) } :xip
    .hook_00c076 0x1000C076 : { KEEP(*(.hook_00c076)) } :xip
    .hook_00c094 0x1000C094 : { KEEP(*(.hook_00c094)) } :xip
    .hook_00c0c4 0x1000C0C4 : { KEEP(*(.hook_00c0c4)) } :xip
    .hook_00c0c8 0x1000C0C8 : { KEEP(*(.hook_00c0c8)) } :xip
    .hook_00c0cc 0x1000C0CC : { KEEP(*(.hook_00c0cc)) } :xip
    .hook_00c0d8 0x1000C0D8 : { KEEP(*(.hook_00c0d8)) } :xip
    .hook_00c0dc 0x1000C0DC : { KEEP(*(.hook_00c0dc)) } :xip
    .hook_00c0e8 0x1000C0E8 : { KEEP(*(.hook_00c0e8)) } :xip
    .hook_00c0ec 0x1000C0EC : { KEEP(*(.hook_00c0ec)) } :xip
    .hook_00c0f4 0x1000C0F4 : { KEEP(*(.hook_00c0f4)) } :xip
    .hook_00ce4c 0x1000CE4C : { KEEP(*(.hook_00ce4c)) } :xip
    .hook_00ce60 0x1000CE60 : { KEEP(*(.hook_00ce60)) } :xip
    .hook_00d186 0x1000D186 : { KEEP(*(.hook_00d186)) } :xip
    .hook_00d194 0x1000D194 : { KEEP(*(.hook_00d194)) } :xip
    .hook_00d29c 0x1000D29C : { KEEP(*(.hook_00d29c)) } :xip
    .hook_00d2a0 0x1000D2A0 : { KEEP(*(.hook_00d2a0)) } :xip
    .hook_00da08 0x1000DA08 : { KEEP(*(.hook_00da08)) } :xip
    .hook_00dce4 0x1000DCE4 : { KEEP(*(.hook_00dce4)) } :xip
    .cave_c22    0x10019500 : { KEEP(*(.cave_c22)) KEEP(*(.cave_c22_vol)) KEEP(*(.cave_c22_peq)) KEEP(*(.cave_c22_full)) } :xip
    .cave_c2     0x10019A14 : { KEEP(*(.cave_c2)) KEEP(*(.cave_c2_helpers)) } :xip
    .cave_c18    0x1001A6C4 : { KEEP(*(.cave_c18)) KEEP(*(.cave_c18_peq)) KEEP(*(.cave_c18_full)) } :xip
    .cave_c7     0x1001B038 : { KEEP(*(.cave_c7)) }     :xip
    .hook_01b6b6 0x1001B6B6 : { KEEP(*(.hook_01b6b6)) } :xip
    .hook_01b6ca 0x1001B6CA : { KEEP(*(.hook_01b6ca)) } :xip
    .hook_01b702 0x1001B702 : { KEEP(*(.hook_01b702)) } :xip
    .cave_c3     0x1001BA08 : { KEEP(*(.cave_c3)) KEEP(*(.cave_c3_helpers)) KEEP(*(.cave_c3_peq)) } :xip
    .cave_c10    0x1001BC44 : { KEEP(*(.cave_c10)) }    :xip
    .cave_c15    0x1001C0B0 : { KEEP(*(.cave_c15)) KEEP(*(.cave_c15_dbg)) KEEP(*(.cave_c14_dbg)) } :xip
    .cave_m1     0x1001C860 : { KEEP(*(.cave_m1)) }     :xip
    .cave_c4     0x1001C960 : { KEEP(*(.cave_c4)) }     :xip
    .cave_m2     0x1001CA60 : { KEEP(*(.cave_m2)) }     :xip
    .cave_c5     0x1001CB28 : { KEEP(*(.cave_c5)) KEEP(*(.cave_c5_peq)) KEEP(*(.cave_c5_full)) } :xip
    .hook_01d6da 0x1001D6DA : { KEEP(*(.hook_01d6da)) } :xip
    .hook_01d6fc 0x1001D6FC : { KEEP(*(.hook_01d6fc)) } :xip
    .hook_01d704 0x1001D704 : { KEEP(*(.hook_01d704)) } :xip
    .hook_01d73c 0x1001D73C : { KEEP(*(.hook_01d73c)) } :xip
    .hook_01d9ec 0x1001D9EC : { KEEP(*(.hook_01d9ec)) } :xip
    .hook_01da88 0x1001DA88 : { KEEP(*(.hook_01da88)) } :xip
    .hook_01dddc 0x1001DDDC : { KEEP(*(.hook_01dddc)) } :xip
    .hook_01e1dc 0x1001E1DC : { KEEP(*(.hook_01e1dc)) } :xip
    .hook_01e1f0 0x1001E1F0 : { KEEP(*(.hook_01e1f0)) } :xip
    .hook_01e326 0x1001E326 : { KEEP(*(.hook_01e326)) } :xip
    .hook_01e460 0x1001E460 : { KEEP(*(.hook_01e460)) } :xip
    .hook_01e4ea 0x1001E4EA : { KEEP(*(.hook_01e4ea)) } :xip
    .hook_01e5fa 0x1001E5FA : { KEEP(*(.hook_01e5fa)) } :xip
    .hook_01e606 0x1001E606 : { KEEP(*(.hook_01e606)) } :xip
    .hook_01e92c 0x1001E92C : { KEEP(*(.hook_01e92c)) } :xip
    .hook_01ec50 0x1001EC50 : { KEEP(*(.hook_01ec50)) } :xip
    .hook_01ec58 0x1001EC58 : { KEEP(*(.hook_01ec58)) } :xip
    .hook_01ee3c 0x1001EE3C : { KEEP(*(.hook_01ee3c)) } :xip
    .cave_m3     0x1001EE70 : { KEEP(*(.cave_m3)) }     :xip
    .cave_m4     0x1001EE80 : { KEEP(*(.cave_m4_helpers)) KEEP(*(.cave_m4)) } :xip
    .hook_01fa00 0x1001FA00 : { KEEP(*(.hook_01fa00)) } :xip
    .hook_01faa8 0x1001FAA8 : { KEEP(*(.hook_01faa8)) } :xip
    .hook_01fac6 0x1001FAC6 : { KEEP(*(.hook_01fac6)) } :xip
    .hook_01fcb6 0x1001FCB6 : { KEEP(*(.hook_01fcb6)) } :xip
    .hook_01fccc 0x1001FCCC : { KEEP(*(.hook_01fccc)) } :xip
    .hook_01fd0e 0x1001FD0E : { KEEP(*(.hook_01fd0e)) } :xip
    .hook_01fe26 0x1001FE26 : { KEEP(*(.hook_01fe26)) } :xip
    .hook_01fee8 0x1001FEE8 : { KEEP(*(.hook_01fee8)) } :xip
    .hook_01ff5a 0x1001FF5A : { KEEP(*(.hook_01ff5a)) } :xip
    .hook_020556 0x10020556 : { KEEP(*(.hook_020556)) } :xip
    .hook_020f8e 0x10020F8E : { KEEP(*(.hook_020f8e)) } :xip
    .hook_02107e 0x1002107E : { KEEP(*(.hook_02107e)) } :xip
    .hook_021092 0x10021092 : { KEEP(*(.hook_021092)) } :xip
    .hook_0216b6 0x100216B6 : { KEEP(*(.hook_0216b6)) } :xip
    .hook_02186a 0x1002186A : { KEEP(*(.hook_02186a)) } :xip
    .hook_021f02 0x10021F02 : { KEEP(*(.hook_021f02)) } :xip
    .hook_021f52 0x10021F52 : { KEEP(*(.hook_021f52)) } :xip
    .hook_022648 0x10022648 : { KEEP(*(.hook_022648)) } :xip
    .hook_0236d6 0x100236D6 : { KEEP(*(.hook_0236d6)) } :xip
    .cave_c20    0x10023CBC : { KEEP(*(.cave_c20)) KEEP(*(.cave_c20_full)) } :xip
    .cave_m5     0x100242E0 : { KEEP(*(.cave_m5)) KEEP(*(.cave_m5_pop)) KEEP(*(.cave_m5_f23)) KEEP(*(.cave_m5_full)) } :xip
    .cave_c21    0x100244BC : { KEEP(*(.cave_c21)) KEEP(*(.cave_c21_shared)) } :xip
    .hook_024742 0x10024742 : { KEEP(*(.hook_024742)) } :xip
    .hook_02474a 0x1002474A : { KEEP(*(.hook_02474a)) } :xip
    .hook_0247f8 0x100247F8 : { KEEP(*(.hook_0247f8)) } :xip
    .hook_024c14 0x10024C14 : { KEEP(*(.hook_024c14)) } :xip
    .hook_024c6e 0x10024C6E : { KEEP(*(.hook_024c6e)) } :xip
    .hook_024e34 0x10024E34 : { KEEP(*(.hook_024e34)) } :xip
    .hook_024edc 0x10024EDC : { KEEP(*(.hook_024edc)) } :xip
    .hook_026794 0x10026794 : { KEEP(*(.hook_026794)) } :xip
    .hook_0267ae 0x100267AE : { KEEP(*(.hook_0267ae)) } :xip
    .hook_0267c6 0x100267C6 : { KEEP(*(.hook_0267c6)) } :xip
    .hook_0268b8 0x100268B8 : { KEEP(*(.hook_0268b8)) } :xip
    .hook_026918 0x10026918 : { KEEP(*(.hook_026918)) } :xip
    .hook_026980 0x10026980 : { KEEP(*(.hook_026980)) } :xip
    .hook_0269a2 0x100269A2 : { KEEP(*(.hook_0269a2)) } :xip
    .hook_027022 0x10027022 : { KEEP(*(.hook_027022)) } :xip
    .hook_027654 0x10027654 : { KEEP(*(.hook_027654)) } :xip
    .hook_027d42 0x10027D42 : { KEEP(*(.hook_027d42)) } :xip
    .hook_027f88 0x10027F88 : { KEEP(*(.hook_027f88)) } :xip
    .hook_027fdc 0x10027FDC : { KEEP(*(.hook_027fdc)) } :xip
    .hook_0281b0 0x100281B0 : { KEEP(*(.hook_0281b0)) } :xip
    .hook_028290 0x10028290 : { KEEP(*(.hook_028290)) } :xip
    .hook_0285b8 0x100285B8 : { KEEP(*(.hook_0285b8)) } :xip
    .hook_0285bc 0x100285BC : { KEEP(*(.hook_0285bc)) } :xip
    .cave_c19    0x1002F628 : { KEEP(*(.cave_c19)) KEEP(*(.cave_c19_full)) KEEP(*(.cave_c19_peq)) } :xip
    .cave_c16    0x1002FCD8 : { KEEP(*(.cave_c16)) KEEP(*(.cave_c16_helpers)) } :xip
    .cave_c17    0x10030098 : { KEEP(*(.cave_c17)) KEEP(*(.cave_c17_helpers)) } :xip
    .cave_c14    0x1003EA98 : { KEEP(*(.cave_c14)) KEEP(*(.cave_c14_bal)) } :xip
    .cave_c23    0x1003EE90 : { KEEP(*(.cave_c23)) KEEP(*(.cave_c23_bt)) KEEP(*(.cave_c23_vol)) KEEP(*(.cave_c23_acm)) KEEP(*(.cave_c23_helpers)) } :xip
    .cave_c11    0x1004194C : { KEEP(*(.cave_c11)) KEEP(*(.cave_c11_acm)) } :xip
    .cave_c8     0x1004271C : { KEEP(*(.cave_c8)) KEEP(*(.cave_c8_peq)) } :xip
    .cave_c9     0x1004422C : { KEEP(*(.cave_c9)) KEEP(*(.cave_c9_helpers)) } :xip
    .cave_c24    0x10048850 : { KEEP(*(.cave_c24)) KEEP(*(.cave_c24_peq)) KEEP(*(.cave_c24_vol)) } :xip
    .hook_054e56 0x10054E56 : { KEEP(*(.hook_054e56)) } :xip
    .hook_054fa6 0x10054FA6 : { KEEP(*(.hook_054fa6)) } :xip
    .hook_0590bc 0x100590BC : { KEEP(*(.hook_0590bc)) } :xip
    .hook_05b1a0 0x1005B1A0 : { KEEP(*(.hook_05b1a0)) } :xip
    .hook_05b46a 0x1005B46A : { KEEP(*(.hook_05b46a)) } :xip
    .hook_05ccb0 0x1005CCB0 : { KEEP(*(.hook_05ccb0)) } :xip
    .cave_c13    0x10063ABC : { KEEP(*(.cave_c13)) KEEP(*(.cave_c13_rd)) } :xip
    .cave_c12    0x10064C5C : { KEEP(*(.cave_c12)) KEEP(*(.cave_c12_vol)) KEEP(*(.cave_c12_led)) } :xip
    .cave_c6     0x10065BF8 : { KEEP(*(.cave_c6)) KEEP(*(.cave_c6_vu)) KEEP(*(.cave_c6_helpers)) } :xip
    .hook_08fb35 0x1008FB35 : { KEEP(*(.hook_08fb35)) } :xip
    .hook_0909a1 0x100909A1 : { KEEP(*(.hook_0909a1)) } :xip
    .hook_09180d 0x1009180D : { KEEP(*(.hook_09180d)) } :xip
    .hook_092679 0x10092679 : { KEEP(*(.hook_092679)) } :xip
    .hook_092dfa 0x10092DFA : { KEEP(*(.hook_092dfa)) } :xip

    /DISCARD/ : {
        *(.comment)
        *(.riscv.attributes)
        *(.eh_frame*)
    }
}
