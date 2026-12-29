/* 固件 v2.1 扩展：
 * - .cave_c1_vu（C1 尾部）：v2_fill_vu_core（62 B）
 * - .cave_c2_acm（C2 尾部）：v2_acm_p4（10 B）
 * - .cave_c3_acm（C3 尾部）：v2_acm_be32（32 B）
 * - .cave_c6_helpers（C6 尾部）：HID 0x3B VU/BT 遥测（66 B）
 * - .cave_c8（484 B）：HID 0x3C BT 控制 + HID 0x3D 0.05 dB 平衡与单声道 -3 dB 下混
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL

.section .cave_c1_vu, "ax"

/* 填充 8 B VU 核心 [L:u16, R:u16, avg:u16, sr:u8, clip:u8] 至 a0 */
.globl v2_fill_vu_core
v2_fill_vu_core:
    c.lui a5, 0x14
    lhu  a1, 0x366(a5)
    lhu  a2, 0x36a(a5)
    lhu  a3, 0x368(a5)
    sh   a1, 0(a0)
    sh   a2, 2(a0)
    sh   a3, 4(a0)
    lui  a5, SYS_HI
    lbu  a4, SAMPLE_RATE_LO(a5)
    sb   a4, 6(a0)
    li   a5, 0xFDFF
    sltu a1, a5, a1
    sltu a2, a5, a2
    c.slli a2, 1
    c.or a1, a2
    sb   a1, 7(a0)
    ret

.section .cave_c6_helpers, "ax"

/* HID 0x3B (VU_TELEMETRY, 只读, LEN=14) */
.globl v2_hid_3b_vu_telemetry
v2_hid_3b_vu_telemetry:
    c.li a1, 14
    jal  ra, v2_hid_op
    c.beqz a5, 1f
    jal  ra, v2_fill_vu_core
    jal  ra, stock_bt_conn_state
    sb   a0, 12(sp)
    jal  ra, stock_bt_link_count
    sb   a0, 13(sp)
    lui  a5, 0x21
    lbu  a4, 0x711(a5)
    sb   a4, 14(sp)
    lui  a5, 0x41
    lhu  a4, 0x774(a5)
    sb   a4, 15(sp)
    c.srli a4, 8
    sb   a4, 16(sp)
    jal  ra, stock_bt_game_get
    sb   a0, 17(sp)
    j    stock_hid_send
1:
    j    stock_hid_return

.section .cave_c2_acm, "ax"

/* ACM8625S Page 04 切换（s3=chip） */
.globl v2_acm_p4
v2_acm_p4:
    c.mv a0, s3
    c.li a1, 0
    c.li a2, 4
    j    stock_acm_i2c_write_reg

.section .cave_c3_acm, "ax"

/* ACM8625S 4 B 大端写寄存器（s3=chip, a1=reg, a2=val；返回 a1=reg+4） */
.globl v2_acm_be32
v2_acm_be32:
    jalr t0, tp, 0x6e
    c.mv s0, a1
    c.mv s1, a2
    addi s2, a1, 4
1:
    c.mv a0, s3
    c.mv a1, s0
    srli a2, s1, 24
    jal  ra, stock_acm_i2c_write_reg
    c.slli s1, 8
    c.addi s0, 1
    bne  s0, s2, 1b
    c.mv a1, s0
    jalr zero, tp, 0xb6

.section .cave_c8, "ax"

/* 单箱 0.05 dB 衰减（0..480 步，同步写 Ch1 0x7C 与 Ch2 0x80，严禁正增益） */
.Lacm_bal:
    jalr t0, tp, 0x60
    c.mv s3, a0
    lui  s0, 0x800
    li   a5, ACM_STEP_MUL_K
1:
    c.beqz a1, 2f
    mulhu s0, s0, a5
    c.addi a1, -1
    c.j  1b
2:
    jal  ra, v2_acm_p4
    li   a1, 0x7C
    c.mv a2, s0
    jal  ra, v2_acm_be32               /* 返回时 a1 == 0x80 */
    c.mv a2, s0
    jal  ra, v2_acm_be32
    jalr zero, tp, 0xb2

/* 双箱单声道 -3 dB 下混（尾跳 stock_hid_return，由调用方 0x1000C048 统一弹栈 s0..s3） */
.Lacm_mono_both:
    li   s3, ACM_RIGHT_ADDR
    li   s0, ACM_MONO_POS_Q923
.Lmb_c:
    jal  ra, v2_acm_p4
    li   s1, 0x20
.Lmb_r:
    c.mv a1, s1
    c.mv a2, s0
    andi a4, s1, 8
    c.beqz a4, 1f
    neg  a2, s0
1:
    jal  ra, v2_acm_be32
    c.addi s1, 4
    c.mv a4, s1
    c.andi a4, 0x10
    c.beqz a4, .Lmb_r
    c.addi s3, 4
    andi a4, s3, 8
    c.bnez a4, .Lmb_c
    c.j  .Lv21_r

/* 公共入参校验：a3 = sub_op - 1，a5=1(GET, 已写头与 sub_op)/0(SET, a1=arg0, a2=2, a4=len) */
.L3x_chk:
    lbu  a4, 3(s0)
    c.beqz a4, .Lv21_r
    lbu  a3, 4(s0)
    lbu  a5, 1(s0)
    li   a2, 0x80
    beq  a5, a2, 1f
    c.addi a5, -1
    c.bnez a5, .Lv21_r
    c.li a2, 2
    bltu a4, a2, .Lv21_r
    lbu  a1, 5(s0)
    c.addi a3, -1
    ret
1:
    c.mv a2, ra
    jal  ra, v2_hid_write_hdr
    sb   a3, 4(sp)
    c.addi a3, -1
    c.li a5, 1
    jr   a2

.L3x_snd:
    sb   a1, 3(sp)
    j    stock_hid_send
.Lv21_r:
    j    stock_hid_return

/* HID 0x3D (ACOUSTIC_CAL, R/W) */
.globl v2_hid_3d_acoustic_cal
v2_hid_3d_acoustic_cal:
    jal  ra, .L3x_chk
    c.bnez a5, .L3d_g
    c.beqz a3, .L3d_bal
    c.addi a3, -1
    c.bnez a3, .Lv21_r
    bgeu a1, a2, .Lv21_r
    lui  a4, V2_RAM_HI
    sb   a1, V2_VOL_MONO_EN_OFF(a4)
    c.bnez a1, .Lacm_mono_both
    jal  ra, stock_acm_i2s_reinit
    c.j  .Lv21_r

.L3d_bal:
    c.li a2, 5
    bltu a4, a2, .Lv21_r
    lbu  a2, 6(s0)
    c.slli a2, 8
    c.or a1, a2
    lbu  s1, 7(s0)
    lbu  a3, 8(s0)
    c.slli a3, 8
    c.or s1, a3
    li   a3, ACM_MAX_BALANCE_STEPS
    bltu a3, a1, .Lv21_r
    bltu a3, s1, .Lv21_r
    lui  a4, V2_RAM_HI
    sh   a1, V2_VOL_L_TRIM_OFF(a4)
    sh   s1, V2_VOL_R_TRIM_OFF(a4)
    li   a0, ACM_LEFT_ADDR
    jal  ra, .Lacm_bal
    c.mv a1, s1
    li   a0, ACM_RIGHT_ADDR
    jal  ra, .Lacm_bal
    c.j  .Lv21_r

.L3d_g:
    c.beqz a3, 1f
    c.addi a3, -1
    c.bnez a3, .Lv21_r
    lui  a4, V2_RAM_HI
    lbu  a2, V2_VOL_MONO_EN_OFF(a4)
    sb   a2, 5(sp)
    c.li a1, 2
    c.j  .L3x_snd
1:
    addi a0, sp, 5
    lui  a1, V2_RAM_HI
    addi a1, a1, V2_VOL_L_TRIM_OFF
    c.li a2, 4
    jal  ra, v2_copy_bytes
    c.li a1, 5
    c.j  .L3x_snd

/* HID 0x3C (BT_CTRL, R/W) */
.globl v2_hid_3c_bt_ctrl
v2_hid_3c_bt_ctrl:
    jal  ra, .L3x_chk
    c.bnez a5, .L3c_g
    c.beqz a3, .L3c_gm
    c.addi a3, -1
    c.beqz a3, .L3c_pr
    c.addi a3, -1
    c.beqz a3, .L3c_pd
    c.addi a3, -1
    c.bnez a3, .Lv21_r
    /* sub_op=4: 一拖二 Labs + 强制清零 SYS+0x4F LDAC 互斥 */
    c.li a3, 3
    bltu a4, a3, .Lv21_r
    bgeu a1, a2, .Lv21_r
    c.beqz a1, 1f
    lbu  a2, 6(s0)
    c.addi a2, -1
    c.bnez a2, .Lv21_r
    lui  a4, SYS_HI
    sb   zero, LDAC_EN_LO(a4)
1:
    c.addi a1, 1
    c.lui a5, 0x18
    sb   a1, -0x1ac(a5)
    c.j  .Lv21_r
.L3c_pr:
    c.addi a1, -1
    c.bnez a1, .Lv21_r
    c.li a0, 0x0C
    jal  ra, stock_bt_enter_pairing
    c.j  .Lv21_r
.L3c_pd:
    c.addi a1, -1
    c.bnez a1, .Lv21_r
    jal  ra, stock_bt_clear_pdl
    c.j  .Lv21_r
.L3c_gm:
    bgeu a1, a2, .Lv21_r
    c.beqz a1, 2f
    jal  ra, stock_bt_game_enable
    c.j  .Lv21_r
2:
    jal  ra, stock_bt_game_disable
    c.j  .Lv21_r

.L3c_g:
    c.beqz a3, 1f
    c.addi a3, -3
    c.bnez a3, .Lv21_r
    c.lui a5, 0x18
    lbu  a4, -0x1ac(a5)
    c.addi a4, -1
    snez a4, a4
    sb   a4, 5(sp)
    lui  a5, SYS_HI
    lbu  a4, LDAC_EN_LO(a5)
    sb   a4, 6(sp)
    c.li a1, 3
    c.j  .L3x_snd
1:
    jal  ra, stock_bt_game_get
    sb   a0, 5(sp)
    lui  a5, 0x41
    lhu  a4, 0x774(a5)
    sh   a4, 6(sp)
    c.li a1, 4
    c.j  .L3x_snd
#endif
