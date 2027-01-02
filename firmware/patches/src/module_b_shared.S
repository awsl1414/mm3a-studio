/* Module B/C 共享写入器（洞位 C5：0x1001CB28..0x1001CBFF，216 B）
 * - v2_gaia_f30_lr_hook (0x027D42) / v2_set_lr_reverse(rev, persist)：恒调 reinit 保分频安全
 * - v2_hid_30_lr_fix (HID JT 0x00C0F4)：修复 LEN=1 通过 Hub Gu()，v2-full+ 支持 [rev, persist?]
 * - v2_set_auto_sleep(en, persist)（v2-full+）：实时刷新休眠定时器，支持 persist=0 零写盘
 */
#include "v2_common.inc"

.section .hook_00c0f4, "a"
    .word v2_hid_30_lr_fix

.section .hook_027d42, "ax"
    jal  ra, v2_gaia_f30_lr_hook

.section .cave_c5, "ax"

.globl v2_gaia_f30_lr_hook
v2_gaia_f30_lr_hook:
    lbu  a0, 0x65(s0)
    c.li a1, 1
    /* 顺流进入 v2_set_lr_reverse(a0=rev, a1=persist) */

.globl v2_set_lr_reverse
v2_set_lr_reverse:
.Lset_lr_rev:
    jalr t0, tp, 0x8c                  /* ROM push ra */
    c.andi a0, 1
    lui  a5, SYS_HI
    sb   a0, LR_REV_LO(a5)
    c.mv a2, a1
    c.li a1, ~V2_FLAG_LR_REVERSE
    c.jal .Lupd_flag_opt_sync
    jal  ra, v2_acm_reload_safe        /* 仅软静音重载 ACM8625S + 平衡/单声道恢复，零触碰 I2S/时钟/SYS+0x52 */
    jalr zero, tp, 0xc2

/* 内部助手：a0=new_bit, a1=clear_mask, a2=persist(0=仅RAM/1=刷盘) */
.Lupd_flag_opt_sync:
    lui  a4, V2_RAM_HI
    lbu  a3, V2_CFG_FLAGS_OFF(a4)
    c.and a3, a1
    c.or a3, a0
    sb   a3, V2_CFG_FLAGS_OFF(a4)
    c.beqz a2, 1f
    j    v2_cfg_save_sync
1:
    ret

.globl v2_hid_30_lr_fix
v2_hid_30_lr_fix:
#ifdef V2_ENABLE_FULL
    c.li a1, 1
    jal  ra, v2_hid_op
    c.bnez a5, 1f
    jal  ra, v2_hid_parse_bool_persist
    c.jal .Lset_lr_rev
    j    stock_hid_return
1:
    lui  a5, SYS_HI
    lbu  a4, LR_REV_LO(a5)
    sb   a4, 0(a0)
    j    stock_hid_send
#else
    jal  ra, v2_hid_chk_s2
    lbu  a5, 1(s0)
    li   a4, 0x80
    beq  a5, a4, .Lh30_get
    c.addi a5, -1
    c.bnez a5, .Lh30_ret
    lbu  a4, 3(s0)
    c.beqz a4, .Lh30_ret
    lbu  a0, 4(s0)
    c.li a4, 2
    bgeu a0, a4, .Lh30_ret
    c.li a1, 1
    jal  ra, v2_set_lr_reverse
.Lh30_ret:
    j    stock_hid_return
.Lh30_get:
    li   a4, 0x0130804B                /* 4B 80 30 01（修复 Hub Gu()） */
    c.swsp a4, 0(sp)
    lui  a5, SYS_HI
    lbu  a4, LR_REV_LO(a5)
    sb   a4, 4(sp)
    j    stock_hid_send
#endif

#ifdef V2_ENABLE_FULL
/* v2_set_auto_sleep(a0=en, a1=persist) */
.globl v2_set_auto_sleep
v2_set_auto_sleep:
    jalr t0, tp, 0x84                  /* ROM push ra, s0 */
    c.andi a0, 1
    c.mv s0, a0
    c.mv a2, a1
    c.slli a0, 1
    c.li a1, ~V2_FLAG_AUTO_SLEEP
    c.jal .Lupd_flag_opt_sync

    lui  a4, SYS_HI
    c.lui a3, 0x14
    sh   zero, 0x244(a3)
    sh   zero, ANALOG_SILENCE_LO(a4)
    c.beqz s0, .Lslp_off
    li   a5, V2_STOCK_OFF_DEFAULT
    sw   a5, OFF_DEFAULT_LO(a4)
    lw   a3, OFF_TIMER_LO(a4)
    c.addi a3, 1
    c.bnez a3, .Lslp_done
    c.j  .Lslp_set_tmo
.Lslp_off:
    c.li a5, -1
    sw   a5, OFF_DEFAULT_LO(a4)
    sb   zero, LED_BLANK_LO(a4)
    c.li a3, 1
    sb   a3, 0x56b(a4)                 /* H-4b: 置位 0x4E56B=1，若音箱已处于待机态则在 <=50 ms 内唤醒 */
    /* M-2: 仅清除系统自动休眠/BT 断连计时器 (OFF_DEFAULT=9000 或 180)，绝不抹除用户显式 HID 0x2E 倒计时 */
    lw   a3, OFF_TIMER_LO(a4)
    li   a2, V2_STOCK_OFF_DEFAULT
    beq  a3, a2, .Lslp_set_tmo
    addi a2, zero, 180
    bne  a3, a2, .Lslp_done
.Lslp_set_tmo:
    sw   a5, OFF_TIMER_LO(a4)
.Lslp_done:
    jalr zero, tp, 0xbe

.section .cave_c13_rd, "ax"
/* 短读助手：v2_read_sleep_3b ([auto_sleep, tmo_lo, tmo_hi]) 与 v2_read_led_5b ([mode(0/1/2), bri, r, g, b]) */
.globl v2_read_sleep_3b
v2_read_sleep_3b:
    lui  a1, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a1)
    c.srli a4, 1
    c.andi a4, 1
    addi a1, a1, V2_CFG_SLEEP_TMO_OFF
    c.li a2, 2
    c.j  .Lrd_cfg_tail

.globl v2_read_led_5b
v2_read_led_5b:
    lui  a1, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a1)
    andi a5, a4, V2_FLAG_LED_VU_RHYTHM
    c.bnez a5, 1f
    c.srli a4, 2
    c.andi a4, 1
    c.j  2f
1:
    c.li a4, 2
2:
    addi a1, a1, V2_CFG_LED_BRI_OFF
    c.li a2, 4
.Lrd_cfg_tail:
    sb   a4, 0(a0)
    c.addi a0, 1
    j    v2_copy_bytes
#else
.section .cave_c1, "ax"
/* v2-lite 非蓝牙背景态（AUX/OPT/COAX，USB 已由 usb_source_guard 拦截）白名单：
 * 仅放行 F23 (0x2E GET/SET) 与严格 4 B 只读 F0 CORE (0x00, op ∈ {0x01, 0x04, 0x05})。
 * 位于 C1 闲置区（v2-lite 下 C1 剩余 >290 B），避免挤占 M1/C5 洞位。
 */
.globl source_packet_f23_check
source_packet_f23_check:
    li   t3, 4
    bltu a5, t3, .Lsp_deny
    lbu  t3, 0(a4)
    bnez t3, .Lsp_deny
    lbu  t3, 1(a4)
    addi t3, t3, -0x1D
    bnez t3, .Lsp_deny
    lbu  t3, 2(a4)
    lbu  t4, 3(a4)
    beqz t3, .Lsp_f0
    addi t3, t3, -0x2E
    bnez t3, .Lsp_deny
    addi t3, a5, -4
    beqz t3, .Lf23_get_chk
    li   t3, 5
    bne  a5, t3, .Lsp_deny
    addi t4, t4, -2
    bnez t4, .Lsp_deny
    lbu  t3, 4(a4)
    sltiu t3, t3, 5
    xori t3, t3, 1
    jr   t1
.Lf23_get_chk:
    addi t4, t4, -1
    beqz t4, .Lsp_len4                 /* op 0x01 (GET_INPUT_SOURCE), a5 == 4 */
    addi t4, t4, -2
    snez t3, t4                        /* op 0x03 (GET_BUILD_INFO), a5 == 4 */
    jr   t1
.Lsp_f0:
    /* 1.2.5 反汇编实证（0x100278D0）：仅 op 0x01(特性表)/0x04(型号)/0x05(版本) 100% 纯只读 */
    addi t4, t4, -1
    beqz t4, .Lsp_len4
    addi t4, t4, -3
    sltiu t3, t4, 2
    bnez t3, .Lsp_len4
.Lsp_deny:
    li   t3, 1
    jr   t1
.Lsp_len4:
    addi t3, a5, -4
    snez t3, t3
    jr   t1
#endif
