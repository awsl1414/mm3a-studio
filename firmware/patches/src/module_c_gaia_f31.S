/* Module C — GAIA Feature 31 (0x3E/0x3F, op 0x01..0x0F, 严格 <=20 B) 与共享状态读写助手
 * - .cave_c2_helpers：短读助手 v2_read_boot_3b
 * - .cave_c3_helpers：Guard v2 F5 校验与共享配置写入器（sleep_tmo/led/boot，支持 persist=0/1）
 * - .cave_c4_copy：紧凑字节拷贝 v2_copy_bytes
 * - .cave_c6：状态快照（查表紧凑版）+ GAIA F31 op 0x01..0x09 分发器
 * - .cave_c9：GAIA F31 op 0x0A..0x0F 分发器 + HID/GAIA 共用 BT/声学/VU 控制助手
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL

.section .cave_c13_rd, "ax"

.globl v2_read_boot_3b
v2_read_boot_3b:
    lui  a2, V2_RAM_HI
    lbu  a4, V2_CFG_BOOT_SRC_OFF(a2)
    sb   a4, 0(a0)
    lbu  a4, V2_CFG_FLAGS_OFF(a2)
    sb   a4, 1(a0)
    lui  a3, SYS_HI
    lbu  a4, PROMPT_MUTE_LO(a3)
    sb   a4, 2(a0)
    ret

.section .cave_c3_helpers, "ax"

/* Guard v2 F5 (0x0A) 白名单校验：放行 op 1..4、op 5 (page=0|1) 与 op 6 (0..17)，拒绝 op==0 */
.globl v2_bg_allowlist_f5
v2_bg_allowlist_f5:
    addi t3, t4, -6
    beqz t3, .Lf5_peq
    addi t3, t4, -1
    sltiu t3, t3, 5
    beqz t3, .Lf5_no
    addi t3, t4, -3
    beqz t3, .Lf5_5b
    addi t3, a5, -4
    beqz t3, .Lf5_ret
    addi t3, t4, -5
    bnez t3, .Lf5_no
    addi t3, a5, -5
    bnez t3, .Lf5_no
    lbu  t3, 4(a4)
    sltiu t3, t3, 2
    c.j  .Lf5_inv
.Lf5_5b:
    addi t3, a5, -5
    snez t3, t3
.Lf5_ret:
    jr   t1
.Lf5_peq:
    addi t3, a5, -15
    sltiu t3, t3, 6
    beqz t3, .Lf5_no
    lbu  t3, 4(a4)
    lbu  t4, 5(a4)
    bne  t3, t4, .Lf5_no
    sltiu t3, t3, V2_PEQ_MAX_BANDS
.Lf5_inv:
    xori t3, t3, 1
    jr   t1
.Lf5_no:
    c.li t3, 1
    jr   t1

.section .cave_c3_helpers, "ax"

/* v2_apply_sleep_tmo_buf(a0=buf_ptr, a1=len) -> a0=0/1（支持 [lo, hi] 默认 persist=1 或 [lo, hi, persist]） */
.globl v2_apply_sleep_tmo_buf
v2_apply_sleep_tmo_buf:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.li s0, 1                         /* 默认 persist=1 */
    c.li a4, 3
    bltu a1, a4, 1f
    lbu  s0, 2(a0)
    c.li a4, 2
    bgeu s0, a4, .Lret1_c17
1:
    jal  ra, v2_set_sleep_tmo_ram
    c.bnez a0, .Lpop_c17
    c.beqz s0, .Lret0_c17
    jal  ra, v2_cfg_save_sync
.Lret0_c17:
    c.li a0, 0
.Lpop_c17:
    jalr zero, tp, 0xbe
.Lret1_c17:
    c.li a0, 1
    c.j  .Lpop_c17

.section .cave_c23_helpers, "ax"

/* v2_set_sleep_tmo_ram(a0=buf_ptr, a1=len) -> a0=0/1（校验写入 RAM 并清零静音计数器与 LED_BLANK，修 M-1；移入 C23 释放 C6 余量） */
.globl v2_set_sleep_tmo_ram
v2_set_sleep_tmo_ram:
    c.li a4, 2
    bltu a1, a4, .Lret1_leaf
    lbu  a5, 0(a0)
    lbu  a4, 1(a0)
    c.slli a4, 8
    c.or a5, a4
    c.beqz a5, 1f
    addi a4, a5, -60
    c.lui a2, 0x10
    addi a2, a2, -61                   /* 0xFFFF - 60 = 0xFFC3；合法范围 0 或 60..65534 */
    bgeu a4, a2, .Lret1_leaf
1:
    lui  a2, V2_RAM_HI
    sh   a5, V2_CFG_SLEEP_TMO_OFF(a2)
    c.lui a3, 0x14
    sh   zero, 0x244(a3)               /* M-1: 重置数字静音计数 0x14244 */
    lui  a4, SYS_HI
    sh   zero, ANALOG_SILENCE_LO(a4)   /* M-1: 重置模拟静音计数 0x4E55E */
    sb   zero, LED_BLANK_LO(a4)        /* M-1: 清除 LED_BLANK 0x4E548 */
    c.li a0, 0
    ret
.Lret1_leaf:
    c.li a0, 1
    ret

.section .cave_c13_rd, "ax"

/* v2_read_vol_3b(a0=dst): [vol, mute, max_vol]（出口保留 a3=SYS_HI<<12） */
.globl v2_read_vol_3b
v2_read_vol_3b:
    lui  a3, SYS_HI
    lbu  a4, MASTER_VOL_LO(a3)
    sb   a4, 0(a0)
    lbu  a4, SYS_FLAGS_LO(a3)
    c.srli a4, 1
    c.andi a4, 1
    sb   a4, 1(a0)
.globl v2_read_vol_max_at_a0_plus_2
v2_read_vol_max_at_a0_plus_2:
    lui  a4, 0x40
    lbu  a4, 0x2b7(a4)
    sb   a4, 2(a0)
    ret

.section .cave_c3_helpers, "ax"

/* v2_apply_led(a0=payload_ptr, a1=len) -> a0=0/1（mode ∈ {0,1,2}，严格校验 persist<2 后再修改状态） */
.globl v2_apply_led
v2_apply_led:
    jalr t0, tp, 0x7a
    c.mv s0, a0
    c.mv s1, a1
    c.li a4, 2
    bltu s1, a4, .Lret1_ba
    lbu  a5, 0(s0)
    c.li a3, 3
    bgeu a5, a3, .Lret1_ba
    c.li a3, 1                         /* 默认 persist=1 */
    c.li a2, 6
    bltu s1, a2, 1f
    lbu  a3, 5(s0)
    bgeu a3, a4, .Lret1_ba
1:
    lui  a2, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a2)
    andi a4, a4, ~V2_FLAG_LED_MODE_MASK
    c.beqz a5, 10f
    c.addi a5, -1
    c.slli a5, 2
    c.li a1, V2_FLAG_LED_CUSTOM_RGB
    sll  a1, a1, a5                    /* mode=1 -> 0x04<<0 (RGB), mode=2 -> 0x04<<4 (0x40 VU) */
    c.or a4, a1
10:
    sb   a4, V2_CFG_FLAGS_OFF(a2)
    lbu  a4, 1(s0)
    sb   a4, V2_CFG_LED_BRI_OFF(a2)
    c.li a4, 5
    c.mv a1, s1
    c.mv s1, a3                        /* s1 复用保存 persist */
    bltu a1, a4, 2f
    addi a0, a2, V2_CFG_RGB_R_OFF
    addi a1, s0, 2
    c.li a2, 3
    jal  ra, v2_copy_bytes
2:
    jal  ra, stock_led_update
    c.beqz s1, .Lret0_ba
    jal  ra, v2_cfg_save_sync
.Lret0_ba:
    c.li a0, 0
.Lpop_ba:
    jalr zero, tp, 0xba
.Lret1_ba:
    c.li a0, 1
    c.j  .Lpop_ba

/* v2_apply_boot(a0=payload_ptr, a1=len) -> a0=0/1（LEN=1..3 默认 persist=1；LEN>=4 第 4 字节支持 persist=0/1） */
.globl v2_apply_boot
v2_apply_boot:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.beqz a1, .Lret1_be
    lbu  a5, 0(a0)
    li   a3, 0xFF
    beq  a5, a3, 1f
    c.li a4, 5
    bgeu a5, a4, .Lret1_be
1:
    c.li s0, 1                         /* 默认 persist=1 */
    c.li a4, 4
    bltu a1, a4, 2f
    lbu  s0, 3(a0)
    c.li a4, 2
    bgeu s0, a4, .Lret1_be
2:
    lui  a2, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a2)
    c.andi a4, ~V2_FLAG_BOOT_OVR
    beq  a5, a3, 3f
    ori  a4, a4, V2_FLAG_BOOT_OVR
3:
    /* M-3: 先将实时 0x4E54C (PROMPT_MUTE) 同步至 a4 bit3，避免短帧 v2_apply_boot 回滚原厂 GAIA F14 改动 */
    lui  a3, SYS_HI
    lbu  a3, PROMPT_MUTE_LO(a3)
    c.andi a4, ~V2_FLAG_PROMPT_MUTE
    c.beqz a3, 31f
    ori  a4, a4, V2_FLAG_PROMPT_MUTE
31:
    c.li a3, 3
    bltu a1, a3, 4f
    /* 保留位 bit7 (0x80) 必须在写 RAM/NVRAM 前零副作用拒收，严禁静默掩码 */
    lb   a3, 1(a0)
    bltz a3, .Lret1_be
    lb   a1, 2(a0)
    bltz a1, .Lret1_be
    c.xor a1, a4
    c.and a1, a3
    c.xor a4, a1
    /* 互斥校验：(flags & 0x44) == 0x44 必须在写 RAM/NVRAM 前零副作用拒收 */
    andi a1, a4, V2_FLAG_LED_MODE_MASK
    addi a1, a1, -V2_FLAG_LED_MODE_MASK
    c.beqz a1, .Lret1_be
    /* M-1: 显式清零 V2_FLAG_USB_KEEPALIVE (mask & 0x20 && !(new_flags & 0x20)) 时同步清除 POP_BLE_USB_KA_TMP */
    andi a1, a3, V2_FLAG_USB_KEEPALIVE
    c.beqz a1, 4f
    andi a1, a4, V2_FLAG_USB_KEEPALIVE
    c.bnez a1, 4f
    lbu  a1, V2_POP_FLAGS_OFF(a2)
    c.andi a1, ~POP_BLE_USB_KA_TMP
    sb   a1, V2_POP_FLAGS_OFF(a2)
4:
    sb   a5, V2_CFG_BOOT_SRC_OFF(a2)
    sb   a4, V2_CFG_FLAGS_OFF(a2)
    c.srli a4, 3
    c.andi a4, 1
    lui  a3, SYS_HI
    sb   a4, PROMPT_MUTE_LO(a3)
    c.beqz s0, .Lret0_be
    addi a0, a3, PROMPT_MUTE_LO
    jal  ra, v2_cfg_save_boot_sync
.Lret0_be:
    c.li a0, 0
.Lpop_be:
    jalr zero, tp, 0xbe
.Lret1_be:
    c.li a0, 1
    c.j  .Lpop_be

.section .cave_c13, "ax"

/* v2_fill_status_snapshot(a0=dst, a1=compact): 查表紧凑版 */
.globl v2_fill_status_snapshot
v2_fill_status_snapshot:
    jalr t0, tp, 0x7a
    c.mv s0, a0
    c.mv s1, a1
    li   a4, (V2_PROFILE_ID << 8) | V2_SNAPSHOT_MAGIC_P0
    sh   a4, 0(s0)
    addi a0, s0, 4
    jal  ra, v2_read_vol_3b
    addi a3, a3, 0x4C0
    la   a0, .Lsnp_map
    c.li a2, 4
    c.bnez s1, 1f
    c.li a2, 9
1:
    lbu  a4, 0(a0)
    lbu  a5, 1(a0)
    c.add a4, a3
    lbu  a4, 0(a4)
    c.add a5, s0
    sb   a4, 0(a5)
    c.addi a0, 2
    c.addi a2, -1
    c.bnez a2, 1b

    lui  a5, 0x25
    lhu  a4, -0x00e(a5)
    sb   a4, 7(s0)
    c.srli a4, 8
    sb   a4, 8(s0)
    lui  a2, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a2)
    sb   a4, 10(s0)

    addi a0, s0, 11
    c.bnez s1, .Lsnp_cmp
    addi a1, a2, V2_CFG_SLEEP_TMO_OFF
    c.li a2, 6
    jal  ra, v2_copy_bytes
    lbu  a4, 0(a1)
    sb   a4, 20(s0)
    c.lui a5, 0x14
    lbu  a4, 0x490(a5)
    sb   a4, 23(s0)
    c.j  4f
.Lsnp_cmp:
    addi a1, a2, V2_CFG_LED_BRI_OFF
    c.li a2, 4
    jal  ra, v2_copy_bytes
    lbu  a4, 0x7E(a3)
    c.andi a4, 0x0F
    lbu  a5, 0x7B(a3)
    c.beqz a5, 3f
    ori  a4, a4, 0x80
3:
    ori  a4, a4, V2_COMPACT_CAP_PEQ_18 | V2_COMPACT_CAP_FINE_VOL_100
    sb   a4, 15(s0)
4:
    jalr zero, tp, 0xba

.Lsnp_map:
    .byte 0x97, 2, 0x00, 3, 0x34, 6, 0x91, 9
    .byte 0x7E, 17, 0x7B, 18, 0x8C, 19, 0x87, 21, 0x9A, 22

.section .cave_c6, "ax"
.balign 2
/* ===== GAIA Feature 31 (0x3E/0x3F) 统一控制面分发器（op 0x01..0x0F）===== */
.globl v2_gaia_f31_mux
v2_gaia_f31_mux:
    li   a4, 0x3E
    beq  a5, a4, .Lf31_in
    j    stock_gaia_dispatch_resume

.Lf31_in:
    c.li a4, 2
    bgeu s2, a4, .Lf31_done
    bnez s2, 1f                        /* C-1: Classic SPP (s2==0) 传入 payload_len，归一化为 4+payload_len */
    c.addi s1, 4
1:
    c.li a4, 4
    bltu s1, a4, .Lf31_done
    lbu  a4, 0(s0)
    c.bnez a4, .Lf31_done
    lbu  a4, 1(s0)
    addi a4, a4, -0x1D
    c.bnez a4, .Lf31_done
    /* 丢弃通知位（bit 7 置位，如 0x80..0xFF） */
    lb   a5, 3(s0)
    bltz a5, .Lf31_done

    c.addi sp, -32
    li   a4, 0x000004FF
    c.swsp a4, 0(sp)
    slli a3, a5, 24
    li   a4, 0x003F1D00
    c.or a4, a3
    c.swsp a4, 4(sp)

    c.addi a5, -1
    c.li a4, 16
    bgeu a5, a4, .Lf_err_unsup

    addi a0, s0, 4
    addi a1, s1, -4
    c.li a4, 9
    bgeu a5, a4, .Lf_to_v21

    c.beqz a5, .Lf_gslp
    c.addi a5, -1
    c.beqz a5, .Lf_sslp
    c.addi a5, -1
    c.beqz a5, .Lf_gvol
    c.addi a5, -1
    c.beqz a5, .Lf_svol
    c.addi a5, -1
    c.beqz a5, .Lf_gled
    c.addi a5, -1
    c.beqz a5, .Lf_sled
    c.addi a5, -1
    c.beqz a5, .Lf_snap
    c.addi a5, -1
    c.beqz a5, .Lf_gbt

    jal  ra, v2_apply_boot
    c.bnez a0, .Lf_err_p
    c.j  .Lf_rbt
.Lf_gbt:
    c.bnez a1, .Lf_err_p
.Lf_rbt:
    addi a0, sp, 8
    jal  ra, v2_read_boot_3b
    c.j  .Lf_send3

.Lf_to_v21:
    j    v2_gaia_f31_v21_dispatch

.Lf_svol:
    jal  ra, v2_apply_vol
    c.bnez a0, .Lf_err_p
    c.li a1, 2
    c.j  1f
.Lf_gvol:
    c.bnez a1, .Lf_err_p
    c.li a1, 3
1:
    addi a0, sp, 8
    jal  ra, v2_read_vol_3b
    c.j  .Lf_snd

.Lf_sled:
    jal  ra, v2_apply_led
    c.bnez a0, .Lf_err_p
    c.j  .Lf_rled
.Lf_gled:
    c.bnez a1, .Lf_err_p
.Lf_rled:
    addi a0, sp, 8
    jal  ra, v2_read_led_5b
    c.li a1, 5
    c.j  .Lf_snd

.Lf_snap:
    c.bnez a1, .Lf_err_p
    addi a0, sp, 8
    c.li a1, 1
    jal  ra, v2_fill_status_snapshot
    c.li a1, 16
    c.j  .Lf_snd

/* op 0x02 SET_SLEEP：[en](1) / [en, persist](2) / [en, tmo_lo, tmo_hi](3) / [en, tmo_lo, tmo_hi, persist](4) */
.Lf_sslp:
    c.beqz a1, .Lf_err_p
    c.li a4, 5
    bgeu a1, a4, .Lf_err_p
    lbu  a3, 0(a0)
    c.li a4, 2
    bgeu a3, a4, .Lf_err_p
    c.li a5, 1                         /* 默认 persist=1（奇数长度 1/3）；偶数长度 2/4 末字节为 persist */
    andi a4, a1, 1
    c.bnez a4, .Lss_chk_tmo
    add  a4, a0, a1
    lbu  a5, -1(a4)
    c.li a4, 2
    bgeu a5, a4, .Lf_err_p
.Lss_chk_tmo:
    sb   a5, 28(sp)                    /* 暂存 persist */
    c.li a4, 3
    bltu a1, a4, 2f
    c.addi a0, 1
    c.li a1, 2
    jal  ra, v2_set_sleep_tmo_ram
    c.bnez a0, .Lf_err_p
2:
    lbu  a0, 4(s0)
    lbu  a1, 28(sp)
    jal  ra, v2_set_auto_sleep
    c.j  .Lf_rslp
.Lf_gslp:
    c.bnez a1, .Lf_err_p
.Lf_rslp:
    addi a0, sp, 8
    jal  ra, v2_read_sleep_3b
.Lf_send3:
    c.li a1, 3
    c.j  .Lf_snd

.Lf_err_unsup:
    c.li a2, 1                         /* COMMAND_NOT_SUPPORTED */
    c.j  .Lf_err_code
.globl v2_gaia_f31_err_param
v2_gaia_f31_err_param:
.Lf_err_p:
    c.li a2, 5                         /* INVALID_PARAMETER */
.Lf_err_code:
    lbu  a4, 7(sp)
    ori  a4, a4, 0x80
    sb   a4, 7(sp)
    sb   a2, 8(sp)
    c.li a1, 1
.globl v2_gaia_f31_send
v2_gaia_f31_send:
.Lf_snd:
    sb   a1, 3(sp)
    c.addi a1, 8
    c.mv a0, sp
    jal  ra, stock_gaia_send
    c.addi16sp sp, 32
.Lf31_done:
    j    stock_gaia_done

/* GAIA F31 op 0x10 (EQ_SAVE_FLASH, len==4)：写 0xF3 + Page 8 0x800/0x840 单次 cm_sync，回 00 1D 3F 10 01 */
.globl v2_gaia_f31_op10_save
v2_gaia_f31_op10_save:
    c.bnez a1, .Lf_err_p
    lui  a0, SYS_HI
    addi a0, a0, EQ_ACTIVE_LO
    li   a1, V2_EQ_ACTIVE_NVRAM_KEY
    c.li a2, 1
    jal  ra, stock_cm_write
    jal  ra, v2_peq_save_all_sync
    c.li a4, 1
    sb   a4, 8(sp)
    c.li a1, 1
    c.j  .Lf_snd

/* GAIA F31 op 0x0E SET (s0=0 -> ACL 断连) / op 0x0C (s0=1 -> 真配对) 专用尾部：先发 ACK 再执行 BT 动作 */
.globl v2_gaia_f31_send_then_mp
v2_gaia_f31_send_then_mp:
    sb   a1, 3(sp)
    c.addi a1, 8
    c.mv a0, sp
    jal  ra, stock_gaia_send
    c.addi16sp sp, 32
    jal  ra, v2_bt_post_gaia_s0
    c.j  .Lf31_done

.section .cave_c17_helpers, "ax"
/* USB HID 0x09 GET（0x1001FE26）：严格校验 in[3]==2 且 s3 < 18 -> 跳回 0x1001FE38 */
.globl v2_hid09_get_hook
v2_hid09_get_hook:
    lbu  a4, 3(s0)
    c.addi a4, -2
    c.bnez a4, 1f
    c.li a4, V2_PEQ_MAX_BANDS
    bgeu s3, a4, 1f
    c.mv a0, s3
    jal  ra, v2_peq_band_base
    c.mv s0, a0
    c.mv a5, a1
    j    stock_hid09_get_resume
1:
    j    stock_hid09_epilogue

.section .cave_c9, "ax"

/* ===== 洞位 C9（0x1004422C..0x100443FF，468 B）：GAIA F31 op 0x0A..0x0F 与共享控制助手 ===== */

/* 共享 14 B VU + BT 遥测填充器（HID 0x3B 与 GAIA F31 op 0x0A 共用） */
.globl v2_fill_vu_14b
v2_fill_vu_14b:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.mv s0, a0
    jal  ra, v2_fill_vu_core
    jal  ra, stock_bt_conn_state
    sb   a0, 8(s0)
    jal  ra, stock_bt_link_count
    sb   a0, 9(s0)
    lui  a5, 0x21
    lbu  a4, 0x711(a5)
    sb   a4, 10(s0)
    jal  ra, stock_bt_latency_get
    sb   a0, 11(s0)
    c.srli a0, 8
    sb   a0, 12(s0)
    jal  ra, v2_bt_game_get_live
    sb   a0, 13(s0)
    jalr zero, tp, 0xbe

.section .cave_c14, "ax"

/* 共享 BT 游戏模式控制：a0=en(0/1), a1=persist(0/1) -> a0=0/1
 * H-2: 当 BT 栈关闭 (0x4003E==0) 时跳过 stock_bt_send_msg 与 20 ms 轮询，仅写运行态 V2_RUN_BT_GAME (+可选 NVRAM)。
 */
.globl v2_apply_bt_game_mode
v2_apply_bt_game_mode:
    c.li a4, 2
    bgeu a0, a4, .Lc9_ret1
    bgeu a1, a4, .Lc9_ret1
    jalr t0, tp, 0x7a                  /* push ra, s0, s1 */
    c.mv s0, a0
    addi s1, a1, 20                    /* 低位存 persist(0/1)，高位计数 10 次退避轮询 */
    lui  a4, 0x40
    lbu  a4, 0x03e(a4)
    c.beqz a4, .Lgm_synced             /* H-2: BT 栈停止 -> 零阻塞直接落运行态与可选 NVRAM */
    addi a0, zero, 0x2C
    c.sub a0, s0                       /* s0=1 -> 0x2B (LOW_LATENCY_EN), s0=0 -> 0x2C (LOW_LATENCY_DIS) */
    jal  ra, stock_bt_send_msg
.Lgm_poll:
    jal  ra, stock_bt_game_get
    beq  a0, s0, .Lgm_synced
    c.addi s1, -2
    bltz s1, .Lgm_synced
    c.li a0, 2
    lui  t0, %hi(stock_rt_thread_mdelay)
    jalr ra, %lo(stock_rt_thread_mdelay)(t0)
    c.j  .Lgm_poll
.Lgm_synced:
    c.andi s1, 1
    addi a3, s1, 4                     /* persist=0 -> 0x08 (RUN_BT_GAME); persist=1 -> 0x0A (+EXT_FLAG_BT_GAME) */
    c.slli a3, 1
    c.j  .Lext_flag_commit

/* 共享 BT 一拖二 Labs 控制：a0=en, a1=force_disable_ldac, a2=persist -> a0=0/1
 * H-3: 若当前 bt_game_mode==1，热切一拖二同步重算 0x40ACC 延迟基底 (+40 ms / +20 ms AAC)。
 */
.globl v2_apply_bt_multipoint
v2_apply_bt_multipoint:
    c.li a4, 2
    bgeu a0, a4, .Lc9_ret1
    bgeu a1, a4, .Lc9_ret1
    bgeu a2, a4, .Lc9_ret1
    c.beqz a0, 1f
    c.beqz a1, .Lc9_ret1
1:
    jalr t0, tp, 0x7a                  /* push ra, s0, s1 */
    c.mv s0, a0
    c.mv s1, a2
    c.beqz s0, 2f
    lui  a4, SYS_HI
    sb   zero, LDAC_EN_LO(a4)
    c.beqz s1, 2f
    addi a0, a4, LDAC_EN_LO
    li   a1, V2_LDAC_NVRAM_KEY
    c.li a2, 1
    jal  ra, stock_cm_write
2:
    addi a4, s0, 1
    c.lui a5, 0x18
    sb   a4, -0x1ac(a5)                /* *(u8*)0x17E54 = en + 1 */
    lui  a3, 0x21
    sb   a4, 0x748(a3)                 /* *(u8*)0x21748 = en + 1（同步活体 max_acl_link，修 BUG-FW1） */
    c.beqz s0, 22f
    lhu  a4, -0x1b2(a5)
    andi a4, a4, -0x41                 /* 同步清除 A2DP LDAC 能力位 0x17E4E bit6 */
    sh   a4, -0x1b2(a5)
22:
    jal  ra, v2_mp_refresh_latency_s0  /* H-3: 游戏模式激活时实时刷新 0x40ACC */
    /* FW-3 (E-28): 0x14 = V2_RUN_BT_PAIR2 | V2_RUN_MULTIPOINT (+persist -> 0x15)：开一拖二同步置位 PAIR2，关一拖二同步清除 */
    addi a3, s1, (V2_RUN_BT_PAIR2 | V2_RUN_MULTIPOINT)
/* 共享 0x2BBF1 会话/持久位提交：s0=en(0/1), s1=persist(0/1), a3=位掩码 */
.Lext_flag_commit:
    lui  a5, V2_RAM_HI
    lbu  a4, V2_VOL_EXT_FLAGS_OFF(a5)
    not  a1, a3
    c.and a4, a1
    c.beqz s0, 31f
    c.or a4, a3
31:
    sb   a4, V2_VOL_EXT_FLAGS_OFF(a5)
    c.beqz s1, 3f
    jal  ra, v2_cfg_ext_save_sync
3:
    c.li a0, 0
    jalr zero, tp, 0xba

.Lc9_ret1:
    c.li a0, 1
    ret

.section .cave_c14_bal, "ax"

/* 共享 L/R 0.05 dB 平衡控制：a0=left_steps, a1=right_steps, a2=persist -> a0=0/1
 * 独立调用时自动嵌套持锁 POP_DEFER_UNMUTE + 软静音 (0x0F->15ms->0x0E) + 写双箱 P04:7C..83 并归位 P00:00=0 + 受控解静音。
 */
.globl v2_apply_lr_balance
v2_apply_lr_balance:
    li   a4, ACM_MAX_BALANCE_STEPS
    bltu a4, a0, .Lc11_ret1
    bltu a4, a1, .Lc11_ret1
    c.li a4, 2
    bgeu a2, a4, .Lc11_ret1
    jalr t0, tp, 0x60                  /* push ra, s0..s3 */
    c.mv s0, a0
    c.mv s1, a1
    c.mv s2, a2
    lui  a4, V2_RAM_HI
    sh   s0, V2_VOL_L_TRIM_OFF(a4)
    sh   s1, V2_VOL_R_TRIM_OFF(a4)
    jal  t1, v2_pop_defer_enter_t1
    c.mv s3, a3                        /* s3 = 外层是否已持锁 POP_DEFER_UNMUTE */
    jal  ra, v2_acm_soft_mute_delay
    c.mv a1, s0
    c.mv a2, s1
    jal  ra, v2_acm_apply_bal_both
    c.mv a0, s3
    jal  ra, v2_pop_defer_exit
    beqz s2, 1f
    jal  ra, v2_cfg_ext_save_sync
1:
    c.li a0, 0
    jalr zero, tp, 0xb2                /* pop ra, s0..s3, ret */
.Lc11_ret1:
    c.li a0, 1
    ret

.section .cave_c9, "ax"

/* GAIA F31 op 0x0A..0x0F 分发入口（a5 = op - 1 ∈ 9..14, a0=payload, a1=len） */
.globl v2_gaia_f31_v21_dispatch
v2_gaia_f31_v21_dispatch:
    addi a5, a5, -9
    c.beqz a5, .Lf_vu                  /* op 0x0A */
    c.addi a5, -1
    c.beqz a5, .Lf_gm                  /* op 0x0B */
    c.addi a5, -1
    c.beqz a5, .Lf_pair                /* op 0x0C */
    c.addi a5, -1
    c.beqz a5, .Lf_pdl                 /* op 0x0D */
    c.addi a5, -1
    c.beqz a5, .Lf_mp                  /* op 0x0E */
    c.addi a5, -1
    c.beqz a5, 1f                      /* op 0x0F */
    j    v2_gaia_f31_op10_save         /* op 0x10 (EQ_SAVE_FLASH) */
1:
    /* op 0x0F: ACOUSTIC_CAL (sub 0x01=LR_BALANCE, sub 0x02=MONO_DOWNMIX) */
    c.beqz a1, .Lf_err_j
    lbu  a3, 0(a0)
    sb   a3, 8(sp)
    c.addi a3, -1
    c.beqz a3, .Lf_bal
    c.addi a3, -1
    c.bnez a3, .Lf_err_j
    /* sub 0x02: MONO_DOWNMIX */
    c.li a4, 1
    beq  a1, a4, .Lf_mono_rd
    c.li a4, 2
    bne  a1, a4, .Lf_err_j
    lbu  a0, 1(a0)
    jal  ra, v2_apply_mono_downmix
    c.bnez a0, .Lf_err_j
.Lf_mono_rd:
    lui  a4, V2_RAM_HI
    lbu  a4, V2_VOL_MONO_EN_OFF(a4)
    sb   a4, 9(sp)
    c.li a1, 2
    c.j  .Lf_snd_j

.Lf_bal:
    /* sub 0x01: LR_BALANCE (len=1 GET, len=5 SET persist=0, len=6 SET persist) */
    c.li a4, 1
    beq  a1, a4, .Lf_bal_rd
    c.li a4, 5
    bltu a1, a4, .Lf_err_j
    c.li a3, 7
    bgeu a1, a3, .Lf_err_j
    c.li a2, 0                         /* 默认 persist=0 */
    beq  a1, a4, 1f
    lbu  a2, 5(a0)
1:
    lbu  a4, 1(a0)
    lbu  a5, 2(a0)
    c.slli a5, 8
    c.or a4, a5
    lbu  a1, 3(a0)
    lbu  a5, 4(a0)
    c.slli a5, 8
    c.or a1, a5
    c.mv a0, a4
    jal  ra, v2_apply_lr_balance
    c.bnez a0, .Lf_err_j
.Lf_bal_rd:
    addi a0, sp, 9
    lui  a1, V2_RAM_HI
    addi a1, a1, V2_VOL_L_TRIM_OFF
    c.li a2, 4
    jal  ra, v2_copy_bytes
    c.li a1, 5
    c.j  .Lf_snd_j

.Lf_vu:
    c.bnez a1, .Lf_err_j
    addi a0, sp, 8
    c.jal v2_fill_vu_14b
    c.li a1, 14
    c.j  .Lf_snd_j

.Lf_gm:
    c.beqz a1, .Lf_gm_rd
    c.li a4, 3
    bgeu a1, a4, .Lf_err_j
    c.li a4, 1
    c.li a3, 0                         /* 默认 persist=0 */
    beq  a1, a4, 1f
    lbu  a3, 1(a0)
1:
    lbu  a0, 0(a0)
    c.mv a1, a3
    jal  ra, v2_apply_bt_game_mode
    c.bnez a0, .Lf_err_j
.Lf_gm_rd:
    jal  ra, v2_bt_game_get_live
    sb   a0, 8(sp)
    jal  ra, stock_bt_latency_get
    sb   a0, 9(sp)
    c.srli a0, 8
    sb   a0, 10(sp)
    c.li a1, 3
    c.j  .Lf_snd_j

.Lf_pair:
    c.li a2, 1
    c.j  .Lf_one_chk
.Lf_pdl:
    c.li a2, 0
.Lf_one_chk:
    c.li a4, 1
    bne  a1, a4, .Lf_err_j
    lbu  a3, 0(a0)
    bne  a3, a4, .Lf_err_j
    sb   a4, 8(sp)
    c.beqz a2, 1f
    c.li a1, 1
    c.li s0, 1                         /* FW-4 (E-28): 先发 GAIA ACK 再执行 v2_bt_enter_pairing_safe，避免满槽断连拖慢 ATT 响应 */
    j    v2_gaia_f31_send_then_mp
1:
    jal  ra, v2_bt_clear_pdl_safe      /* F-06: 非 TWS 真实 ACL 断连 + PDL 清除 */
    c.li a1, 1
.Lf_snd_j:
    j    v2_gaia_f31_send

.Lf_mp:
    c.beqz a1, .Lf_mp_rd
    c.li a4, 2
    bltu a1, a4, .Lf_err_j
    c.li a3, 4
    bgeu a1, a3, .Lf_err_j
    c.li a2, 1                         /* 默认 persist=1 */
    beq  a1, a4, 1f
    lbu  a2, 2(a0)
1:
    lbu  a1, 1(a0)
    lbu  a0, 0(a0)
    jal  ra, v2_apply_bt_multipoint
    c.bnez a0, .Lf_err_j
.Lf_mp_rd:
    c.lui a5, 0x18
    lbu  a4, -0x1ac(a5)
    c.addi a4, -1
    snez a4, a4
    sb   a4, 8(sp)
    lui  a5, SYS_HI
    lbu  a4, LDAC_EN_LO(a5)
    seqz a4, a4                        /* GAIA F31 op 0x0E 字节 5 = ldac_forced_off */
    sb   a4, 9(sp)
    c.li a1, 2
    c.li a4, 4
    beq  s1, a4, .Lf_snd_j
    c.li s0, 0                         /* s0=0 -> ACK 后调用 v2_bt_disconnect_acl_safe */
    j    v2_gaia_f31_send_then_mp

.Lf_err_j:
    j    v2_gaia_f31_err_param

/* H-3: 热切一拖二时若 bt_game_mode==1 则立即重算 *(u16*)0x40ACC = *(u16*)0x17EC4 + (s0?40:0) + (codec==2?20:0) */
.section .cave_c23_bt, "ax"
.globl v2_mp_refresh_latency_s0
v2_mp_refresh_latency_s0:
    jalr t0, tp, 0x8c
    jal  ra, stock_bt_game_get
    c.beqz a0, 3f
    c.lui a5, 0x18
    lhu  a4, -0x13c(a5)                /* *(u16*)0x17EC4 (60 ms) */
    c.beqz s0, 1f
    addi a4, a4, 40
1:
    lui  a5, 0x21
    lbu  a5, 0x711(a5)                 /* codec == 2 (AAC) -> +20 ms */
    c.addi a5, -2
    c.bnez a5, 2f
    addi a4, a4, 20
2:
    lui  a5, 0x41
    sh   a4, -0x534(a5)                /* *(u16*)0x40ACC */
3:
    jalr zero, tp, 0xc2

#endif
