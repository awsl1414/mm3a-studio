/* Module B/C 共享写入器（洞位 C5：0x1001CB28..0x1001CBFF，216 B）
 * - v2_gaia_f30_lr_hook (0x027D42) / v2_set_lr_reverse：恒调 0x1001D6DA 保分频安全
 * - v2_hid_30_lr_fix (HID JT 0x00C0F4)：修复 LEN=1 通过 Hub Gu()
 * - v2_set_auto_sleep（v2-full+）：实时刷新休眠定时器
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
    /* 顺流进入 v2_set_lr_reverse */

.globl v2_set_lr_reverse
v2_set_lr_reverse:
    jalr t0, tp, 0x8c                  /* ROM push ra */
    c.andi a0, 1
    lui  a5, SYS_HI
    sb   a0, LR_REV_LO(a5)
    c.li a1, ~V2_FLAG_LR_REVERSE
    jal  ra, .Lupd_flag_sync
    jal  ra, stock_acm_i2s_reinit
    jalr zero, tp, 0xc2

.Lupd_flag_sync:
    lui  a4, V2_RAM_HI
    lbu  a3, V2_CFG_FLAGS_OFF(a4)
    c.and a3, a1
    c.or a3, a0
    sb   a3, V2_CFG_FLAGS_OFF(a4)
    j    v2_cfg_save_sync

.globl v2_hid_30_lr_fix
v2_hid_30_lr_fix:
#ifdef V2_ENABLE_FULL
    c.li a1, 1
    jal  ra, v2_hid_op
    c.bnez a5, 1f
    c.beqz a1, 2f
    lbu  a0, 0(a0)
    c.li a4, 2
    bgeu a0, a4, 2f
    jal  ra, v2_set_lr_reverse
2:
    j    stock_hid_return
1:
    lui  a5, SYS_HI
    lbu  a4, LR_REV_LO(a5)
    sb   a4, 0(a0)
    j    stock_hid_send
#else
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
.globl v2_set_auto_sleep
v2_set_auto_sleep:
    jalr t0, tp, 0x84                  /* ROM push ra, s0 */
    c.andi a0, 1
    c.mv s0, a0
    c.slli a0, 1
    c.li a1, ~V2_FLAG_AUTO_SLEEP
    jal  ra, .Lupd_flag_sync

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
.Lslp_set_tmo:
    sw   a5, OFF_TIMER_LO(a4)
.Lslp_done:
    jalr zero, tp, 0xbe

/* 短读助手放于 C5 尾端（a2=1: sleep 3B; a2=2: led 5B） */
.globl v2_read_sleep_3b
v2_read_sleep_3b:
    c.li a2, 1
    c.j  .Lrd_cfg_bit
.globl v2_read_led_5b
v2_read_led_5b:
    c.li a2, 2
.Lrd_cfg_bit:
    lui  a1, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a1)
    srl  a4, a4, a2
    c.andi a4, 1
    sb   a4, 0(a0)
    c.addi a0, 1
    c.slli a2, 1
    addi a1, a1, V2_CFG_SLEEP_TMO_OFF - 2
    c.add a1, a2
    j    v2_copy_bytes
#else
/* v2-lite F23 校验（放于 C5 闲置空间，保持 M1 <= 252 B） */
.globl source_packet_f23_check
source_packet_f23_check:
    lbu  t3, 0(a4)
    bnez t3, .Lsp_deny
    lbu  t3, 1(a4)
    addi t3, t3, -0x1D
    bnez t3, .Lsp_deny
    lbu  t3, 2(a4)
    addi t3, t3, -0x2E
    bnez t3, .Lsp_deny
    lbu  t3, 3(a4)
    addi t4, a5, -4
    beqz t4, .Lf23_get_chk
    addi t4, a5, -5
    bnez t4, .Lsp_deny
    addi t3, t3, -2
    bnez t3, .Lsp_deny
    lbu  t3, 4(a4)
    sltiu t3, t3, 5
    xori t3, t3, 1
    jr   t1
.Lf23_get_chk:
    addi t3, t3, -1
    snez t3, t3
    jr   t1
.Lsp_deny:
    li   t3, 1
    jr   t1
#endif
