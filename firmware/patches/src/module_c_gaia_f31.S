/* Module C — GAIA Feature 31 (0x3E/0x3F, 严格 <=20 B) 与共享状态读写助手
 * - .cave_c2_helpers：短读助手 v2_read_boot_3b
 * - .cave_c3_helpers：共享写入助手与 F5 校验（紧跟 iCache 锁定 v2_ota_disc_guard 之后）
 * - .cave_c6：状态快照（查表紧凑版）+ GAIA F31 主分发器 + 短读助手
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL

.section .cave_c2_helpers, "ax"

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

/* Guard v2 F5 (0x0A) 白名单校验 */
.globl v2_bg_allowlist_f5
v2_bg_allowlist_f5:
    addi t3, t4, -6
    beqz t3, .Lf5_peq
    addi t3, t4, -3
    beqz t3, .Lf5_5b
    sltiu t3, t4, 6
    beqz t3, .Lf5_no
    li   t3, 4
    j    .Lf5_len
.Lf5_5b:
    li   t3, 5
.Lf5_len:
    sub  t3, a5, t3
    snez t3, t3
    jr   t1
.Lf5_peq:
    addi t3, a5, -15
    sltiu t3, t3, 6
    beqz t3, .Lf5_no
    lbu  t3, 4(a4)
    lbu  t4, 5(a4)
    bne  t3, t4, .Lf5_no
    sltiu t3, t3, 8
    xori t3, t3, 1
    jr   t1
.Lf5_no:
    li   t3, 1
    jr   t1

.section .cave_c4_copy, "ax"

/* 紧凑字节拷贝辅助（18 B，放于 C4 尾部空闲区）：a0=dst, a1=src, a2=count */
.globl v2_copy_bytes
v2_copy_bytes:
    lbu  a4, 0(a1)
    sb   a4, 0(a0)
    c.addi a0, 1
    c.addi a1, 1
    c.addi a2, -1
    c.bnez a2, v2_copy_bytes
    ret

.section .cave_c3_helpers, "ax"

/* v2_apply_sleep_tmo_buf(a0=buf_ptr, a1=len) -> a0=0/1 */
.globl v2_apply_sleep_tmo_buf
v2_apply_sleep_tmo_buf:
    jalr t0, tp, 0x8c
    c.li a4, 2
    bltu a1, a4, .Lret1_c2
    lbu  a4, 0(a0)
    lbu  a5, 1(a0)
    c.slli a5, 8
    or   a0, a4, a5
    c.beqz a0, 1f
    li   a4, 60
    bltu a0, a4, .Lret1_c2
    li   a4, 0xFFFF
    beq  a0, a4, .Lret1_c2
1:
    lui  a2, V2_RAM_HI
    sh   a0, V2_CFG_SLEEP_TMO_OFF(a2)
.Lsave_ret0:
    jal  ra, v2_cfg_save_sync
    c.li a0, 0
    jalr zero, tp, 0xc2
.Lret1_c2:
    c.li a0, 1
    jalr zero, tp, 0xc2

/* v2_read_vol_3b(a0=dst): [vol, mute, 16]（出口保留 a3=SYS_HI<<12） */
.globl v2_read_vol_3b
v2_read_vol_3b:
    lui  a3, SYS_HI
    lbu  a4, MASTER_VOL_LO(a3)
    sb   a4, 0(a0)
    lbu  a4, SPK_MUTE_LO(a3)
    lui  a5, 0x62
    lbu  a5, 0x00c(a5)
    c.or a4, a5
    snez a4, a4
    sb   a4, 1(a0)
    c.li a4, 16
    sb   a4, 2(a0)
    ret

/* v2_apply_vol(a0=payload_ptr, a1=len) -> a0=0/1 */
.globl v2_apply_vol
v2_apply_vol:
    jalr t0, tp, 0x7a
    c.mv s0, a0
    c.mv s1, a1
    c.beqz s1, .Lret1_ba
    lbu  a0, 0(s0)
    c.li a4, 17
    bgeu a0, a4, .Lret1_ba
    jal  ra, stock_bsp_set_volume
    c.li a4, 2
    bltu s1, a4, .Lret0_ba
    lbu  a0, 1(s0)
    bgeu a0, a4, .Lret0_ba
    lui  a5, 0x62
    sb   a0, 0x00c(a5)
    jal  ra, stock_uac_mute
.Lret0_ba:
    c.li a0, 0
    jalr zero, tp, 0xba
.Lret1_ba:
    c.li a0, 1
    jalr zero, tp, 0xba

/* v2_apply_led(a0=payload_ptr, a1=len) -> a0=0/1 */
.globl v2_apply_led
v2_apply_led:
    jalr t0, tp, 0x7a
    c.mv s0, a0
    c.mv s1, a1
    c.li a4, 2
    bltu s1, a4, .Lret1_ba
    lbu  a5, 0(s0)
    bgeu a5, a4, .Lret1_ba
    lui  a2, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a2)
    c.andi a4, ~V2_FLAG_LED_CUSTOM_RGB
    c.slli a5, 2
    c.or a4, a5
    sb   a4, V2_CFG_FLAGS_OFF(a2)
    lbu  a4, 1(s0)
    sb   a4, V2_CFG_LED_BRI_OFF(a2)
    c.li a4, 5
    bltu s1, a4, 1f
    addi a0, a2, V2_CFG_RGB_R_OFF
    addi a1, s0, 2
    c.li a2, 3
    jal  ra, v2_copy_bytes
1:
    jal  ra, stock_led_update
    c.li a4, 6
    bltu s1, a4, 2f
    lbu  a4, 5(s0)
    c.beqz a4, .Lret0_ba
2:
    jal  ra, v2_cfg_save_sync
    c.j  .Lret0_ba

/* v2_apply_boot(a0=payload_ptr, a1=len) -> a0=0/1 */
.globl v2_apply_boot
v2_apply_boot:
    jalr t0, tp, 0x8c
    c.beqz a1, .Lret1_c2
    lbu  a5, 0(a0)
    li   a3, 0xFF
    beq  a5, a3, 1f
    c.li a4, 5
    bgeu a5, a4, .Lret1_c2
1:
    lui  a2, V2_RAM_HI
    sb   a5, V2_CFG_BOOT_SRC_OFF(a2)
    lbu  a4, V2_CFG_FLAGS_OFF(a2)
    c.andi a4, ~V2_FLAG_BOOT_OVR
    beq  a5, a3, 2f
    ori  a4, a4, V2_FLAG_BOOT_OVR
2:
    c.li a3, 3
    bltu a1, a3, 3f
    lbu  a3, 1(a0)
    andi a3, a3, V2_FLAG_VALID_MASK
    lbu  a5, 2(a0)
    c.and a5, a3
    not  a3, a3
    c.and a4, a3
    c.or a4, a5
3:
    sb   a4, V2_CFG_FLAGS_OFF(a2)
    c.srli a4, 3
    c.andi a4, 1
    lui  a3, SYS_HI
    sb   a4, PROMPT_MUTE_LO(a3)
    c.j  .Lsave_ret0

.section .cave_c6, "ax"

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
    /* v2_copy_bytes 结束后 a1 正好指向 V2_CFG_BOOT_SRC (0x2BBEA) */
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
    sb   a4, 15(s0)
4:
    jalr zero, tp, 0xba

.Lsnp_map:
    .byte 0x97, 2, 0x00, 3, 0x34, 6, 0x91, 9
    .byte 0x7E, 17, 0x7B, 18, 0x8C, 19, 0x87, 21, 0x9A, 22

.balign 2
/* ===== GAIA Feature 31 (0x3E/0x3F) 统一控制面分发器 ===== */
.globl v2_gaia_f31_mux
v2_gaia_f31_mux:
    li   a4, 0x3E
    beq  a5, a4, .Lf31_in
    j    stock_gaia_dispatch_resume

.Lf31_in:
    c.li a4, 2
    bgeu s2, a4, .Lf31_done
    c.li a4, 4
    bltu s1, a4, .Lf31_done
    lbu  a4, 0(s0)
    c.bnez a4, .Lf31_done
    lbu  a4, 1(s0)
    addi a4, a4, -0x1D
    c.bnez a4, .Lf31_done
    lbu  a5, 3(s0)
    slli a3, a5, 24
    c.addi a5, -1
    c.li a4, 9
    bgeu a5, a4, .Lf31_done

    c.addi sp, -32
    li   a4, 0x000004FF
    c.swsp a4, 0(sp)
    li   a4, 0x003F1D00
    c.or a4, a3
    c.swsp a4, 4(sp)

    addi a0, s0, 4
    addi a1, s1, -4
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
    c.bnez a0, .Lf_err
.Lf_gbt:
    addi a0, sp, 8
    jal  ra, v2_read_boot_3b
    c.j  .Lf_send3

.Lf_svol:
    jal  ra, v2_apply_vol
    c.bnez a0, .Lf_err
    c.li a1, 2
    c.j  1f
.Lf_gvol:
    c.li a1, 3
1:
    /* v2_read_vol_3b 仅改写 a3/a4/a5，原样保留 a1 响应长度 */
    addi a0, sp, 8
    jal  ra, v2_read_vol_3b
    c.j  .Lf_send

.Lf_sled:
    jal  ra, v2_apply_led
    c.bnez a0, .Lf_err
.Lf_gled:
    addi a0, sp, 8
    jal  ra, v2_read_led_5b
    c.li a1, 5
    c.j  .Lf_send

.Lf_snap:
    addi a0, sp, 8
    c.li a1, 1
    jal  ra, v2_fill_status_snapshot
    c.li a1, 16
    c.j  .Lf_send

.Lf_sslp:
    c.beqz a1, .Lf_err
    lbu  a3, 0(a0)
    c.li a4, 2
    bgeu a3, a4, .Lf_err
    c.li a4, 3
    bltu a1, a4, 1f
    c.addi a0, 1
    jal  ra, v2_apply_sleep_tmo_buf
    c.bnez a0, .Lf_err
1:
    lbu  a0, 4(s0)
    jal  ra, v2_set_auto_sleep
.Lf_gslp:
    addi a0, sp, 8
    jal  ra, v2_read_sleep_3b
.Lf_send3:
    c.li a1, 3
    c.j  .Lf_send

.Lf_err:
    lbu  a4, 7(sp)
    ori  a4, a4, 0x80
    sb   a4, 7(sp)
    c.li a4, 5
    sb   a4, 8(sp)
    c.li a1, 1
.Lf_send:
    sb   a1, 3(sp)
    c.addi a1, 8
    c.mv a0, sp
    jal  ra, stock_gaia_send
    c.addi16sp sp, 32
.Lf31_done:
    j    stock_gaia_done
#endif
