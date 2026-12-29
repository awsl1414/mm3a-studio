/* MOONDROP MM3A 统一固件 v2/v2.1 洞位与钩子链接脚本（按 VMA 严格升序排列）
 * 所有洞位运行时虚拟地址严格对齐 firmware/baselines/manifest.json。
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
    .cave_r0     0x0002BB90 : { KEEP(*(.cave_r0)) }     :ram

    /* ===== XIP Flash 区（0x1000BE2C..0x10065DFF，按 VMA 严格升序）===== */
    .cave_c1     0x1000BE2C : { KEEP(*(.cave_c1)) KEEP(*(.cave_c1_vu)) } :xip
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
    .cave_c2     0x10019A14 : { KEEP(*(.cave_c2)) KEEP(*(.cave_c2_helpers)) KEEP(*(.cave_c2_acm)) } :xip
    .cave_c7     0x1001B038 : { KEEP(*(.cave_c7)) }     :xip
    .hook_01b6b6 0x1001B6B6 : { KEEP(*(.hook_01b6b6)) } :xip
    .hook_01b702 0x1001B702 : { KEEP(*(.hook_01b702)) } :xip
    .cave_c3     0x1001BA08 : { KEEP(*(.cave_c3)) KEEP(*(.cave_c3_helpers)) KEEP(*(.cave_c3_acm)) } :xip
    .cave_m1     0x1001C860 : { KEEP(*(.cave_m1)) }     :xip
    .cave_c4     0x1001C960 : { KEEP(*(.cave_c4)) KEEP(*(.cave_c4_copy)) } :xip
    .cave_m2     0x1001CA60 : { KEEP(*(.cave_m2)) }     :xip
    .cave_c5     0x1001CB28 : { KEEP(*(.cave_c5)) }     :xip
    .hook_01dddc 0x1001DDDC : { KEEP(*(.hook_01dddc)) } :xip
    .hook_01e1f0 0x1001E1F0 : { KEEP(*(.hook_01e1f0)) } :xip
    .hook_01e4ea 0x1001E4EA : { KEEP(*(.hook_01e4ea)) } :xip
    .hook_01e92c 0x1001E92C : { KEEP(*(.hook_01e92c)) } :xip
    .hook_01ec58 0x1001EC58 : { KEEP(*(.hook_01ec58)) } :xip
    .hook_01ee3c 0x1001EE3C : { KEEP(*(.hook_01ee3c)) } :xip
    .cave_m3     0x1001EE70 : { KEEP(*(.cave_m3)) }     :xip
    .cave_m4     0x1001EE80 : { KEEP(*(.cave_m4)) }     :xip
    .hook_0216b6 0x100216B6 : { KEEP(*(.hook_0216b6)) } :xip
    .hook_02186a 0x1002186A : { KEEP(*(.hook_02186a)) } :xip
    .hook_022648 0x10022648 : { KEEP(*(.hook_022648)) } :xip
    .cave_m5     0x100242E0 : { KEEP(*(.cave_m5)) }     :xip
    .hook_024c6e 0x10024C6E : { KEEP(*(.hook_024c6e)) } :xip
    .hook_024e34 0x10024E34 : { KEEP(*(.hook_024e34)) } :xip
    .hook_024edc 0x10024EDC : { KEEP(*(.hook_024edc)) } :xip
    .hook_027d42 0x10027D42 : { KEEP(*(.hook_027d42)) } :xip
    .hook_0281b0 0x100281B0 : { KEEP(*(.hook_0281b0)) } :xip
    .hook_028290 0x10028290 : { KEEP(*(.hook_028290)) } :xip
    .hook_0285b8 0x100285B8 : { KEEP(*(.hook_0285b8)) } :xip
    .cave_c8     0x1004271C : { KEEP(*(.cave_c8)) }     :xip
    .hook_0590bc 0x100590BC : { KEEP(*(.hook_0590bc)) } :xip
    .cave_c6     0x10065BF8 : { KEEP(*(.cave_c6)) KEEP(*(.cave_c6_helpers)) } :xip

    /DISCARD/ : {
        *(.comment)
        *(.riscv.attributes)
        *(.eh_frame*)
    }
}
