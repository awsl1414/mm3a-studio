/* mm3a-switch 背景安全守卫（洞位 M1：0x1001C860..0x1001C95B，252 B）
 * 严格保持稳定蓝牙（MODE==4 && SOURCE==0）外拦截 FF15 OTA、Classic 隧道与非法 ATT/队列写入。
 */
#include "v2_common.inc"

.section .hook_0216b6, "ax"
    j    ota_guard

.section .hook_02186a, "ax"
    j    queue_guard

.section .hook_022648, "ax"
    j    classic_guard

.section .hook_0590bc, "ax"
    j    attr_guard

.section .cave_m1, "ax"

/* is_bt（仅改写 t3/t4，通过 jr t1 返回；t3==0 表示处于稳定蓝牙态） */
.globl is_bt
is_bt:
    lui  t3, SYS_HI
    lbu  t4, MODE_LO(t3)
    addi t4, t4, -4
    lbu  t3, SOURCE_LO(t3)
    or   t3, t3, t4
    jr   t1

/* source_packet（入参 a4=buf, a5=len，仅改写 t3/t4，通过 jr t1 返回 t3=0 放行 / t3=1 拒绝） */
.globl source_packet
source_packet:
#ifdef V2_ENABLE_FULL
    lui  t3, SYS_HI
    lbu  t4, SOURCE_LO(t3)
    addi t4, t4, -1
    beqz t4, .Lsp_ka
    lbu  t4, MODE_LO(t3)
    addi t4, t4, -6
    beqz t4, .Lsp_ka
    addi t4, t4, -13
    bnez t4, .Lsp_go_c4
.Lsp_ka:
    lui  t3, V2_RAM_HI
    lbu  t4, V2_CFG_FLAGS_OFF(t3)
    andi t4, t4, V2_FLAG_USB_KEEPALIVE
    bnez t4, .Lsp_go_c4
    lbu  t4, V2_POP_FLAGS_OFF(t3)
    andi t4, t4, POP_BLE_USB_KA_TMP
    beqz t4, .Lsp_deny_full
.Lsp_go_c4:
    j    v2_bg_packet_allowlist
.Lsp_deny_full:
    c.li t3, 1
    jr   t1
#else
    j    usb_source_guard
#endif

/* attr_guard（钩子 0x0590BC：a1=handle, a2=phase, a3=offset, a4=buf, a5=len） */
.globl attr_guard
attr_guard:
    jal  t1, is_bt
    beqz t3, .Lattr_allow
    addi t3, a2, -3
    or   t3, t3, a1
    beqz t3, .Lattr_allow
    or   t3, a2, a3
    bnez t3, .Lattr_deny
    lui  t3, 0x14
    lbu  t4, 0x280(t3)
    addi t4, t4, 1
    bne  a1, t4, .Lattr_rx
    addi t4, a5, -2
    bnez t4, .Lattr_deny
    lbu  t4, 1(a4)
    bnez t4, .Lattr_deny
    lbu  t4, 0(a4)
    sltiu t4, t4, 2
    bnez t4, .Lattr_allow
    j    .Lattr_deny
.Lattr_rx:
    lbu  t4, 0x284(t3)
    bne  a1, t4, .Lattr_deny
    jal  t1, source_packet
    beqz t3, .Lattr_allow
.Lattr_deny:
    c.li a0, 8
    ret
.Lattr_allow:
    jalr t0, tp, 0x2a
    j    stock_att_write_resume

/* ota_guard（钩子 0x0216B6：非稳定 BT 态严格封锁 BLE FF15 OTA） */
.globl ota_guard
ota_guard:
    jal  t1, is_bt
    bnez t3, .Lret_zero
    jalr t0, tp, 0x84
    j    stock_ota_cb_resume

/* queue_guard（钩子 0x02186A：出队前二次校验） */
.globl queue_guard
queue_guard:
    jal  t1, is_bt
    beqz t3, .Lq_allow
    c.mv a4, a0
    c.mv a5, a1
    jal  t1, source_packet
    bnez t3, .Lq_drop
.Lq_allow:
    sb   a2, 0x428(a3)
    j    stock_queue_resume
.Lq_drop:
    ret

/* classic_guard（钩子 0x022648：非稳定 BT 态严格封锁 Classic SPP/Vendor 隧道） */
.globl classic_guard
classic_guard:
    jal  t1, is_bt
    bnez t3, .Lret_zero
    jalr t0, tp, 0x7a
    j    stock_classic_cb_resume

.Lret_zero:
    c.li a0, 0
    ret
