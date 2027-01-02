/* mm3a-switch USB 输入源直切与自动激活（洞位 M2：0x01CA60..0x01CB23，M3：0x01EE70..0x01EE7F）
 * - M2：usb_source_handler（HID 0x2D @ 0x00C0E8）、source_to_mode 表与 usb_source_guard
 * - M3：activate_if_still_waiting（USB Mode 19 -> 6 自动激活，钩子 0x01EE3C）
 */
#include "v2_common.inc"

.section .hook_00c0e8, "a"
    .word usb_source_handler

.section .hook_01ee3c, "ax"
    /* 原指令：09 e9 (c.bnez a0, +0x12 -> 0x1EE4E) 改为 15 e9 (c.bnez a0, +0x34 -> 0x1EE70) */
    c.bnez a0, . + 0x34

.section .cave_m2, "ax"
.globl usb_source_handler
usb_source_handler:
    /* s0 = input_buf, s2 = transfer_len, sp = 64 B reply buf */
    addi a4, s2, -4
    li   a3, 61
    bgeu a4, a3, .Lusb2d_ret
    lbu  a5, 1(s0)
    li   a4, 0x80
    beq  a5, a4, .Lusb2d_get
    c.addi a5, -1
    c.bnez a5, .Lusb2d_ret
    /* SET：要求 s2>=5, in[3]==1, in[4]<5 */
    c.li a3, 5
    bltu s2, a3, .Lusb2d_ret
    lbu  a4, 3(s0)
    c.addi a4, -1
    c.bnez a4, .Lusb2d_ret
    lbu  a5, 4(s0)
    bgeu a5, a3, .Lusb2d_ret
    /* 目标为 USB (1) 且当前已在 Mode 6 或 19 时幂等返回，避免重启 USB 控制器 */
    addi a4, a5, -1
    c.bnez a4, .Lusb2d_switch
    lui  a4, SYS_HI
    lbu  a3, MODE_LO(a4)
    c.addi a3, -6
    c.beqz a3, .Lusb2d_ret
    c.addi a3, -13
    c.beqz a3, .Lusb2d_ret
.Lusb2d_switch:
    la   a4, source_to_mode
    c.add a4, a5
    lbu  a5, 0(a4)
    lui  a4, SYS_HI
    sb   a5, MODE_LO(a4)
.Lusb2d_ret:
    j    stock_hid_return

.Lusb2d_get:
    lbu  a4, 3(s0)
    c.bnez a4, .Lusb2d_ret
    lui  a4, SYS_HI
    lbu  a5, SOURCE_LO(a4)
    c.li a4, 5
    bgeu a5, a4, .Lusb2d_ret
    li   a4, 0x002D804B                /* 4B 80 2D 00（保持与 mm3a-switch 兼容） */
    c.swsp a4, 0(sp)
    sb   a5, 4(sp)
    j    stock_hid_send

#ifndef V2_ENABLE_FULL
/* v2-lite USB 隐私守卫：USB 模式下拒绝无线源切包 */
.globl usb_source_guard
usb_source_guard:
    lui  t3, SYS_HI
    lbu  t4, MODE_LO(t3)
    addi t4, t4, -6
    beqz t4, .Lusg_deny
    lbu  t4, MODE_LO(t3)
    addi t4, t4, -19
    beqz t4, .Lusg_deny
    lbu  t4, SOURCE_LO(t3)
    addi t4, t4, -1
    beqz t4, .Lusg_deny
    j    source_packet_f23_check
.Lusg_deny:
    li   t3, 1
    jr   t1
#else
/* v2-full+ 背景模式判定：AUX/Coax/Opt 常驻，USB {6,19} 联动持久 0x2BBE3 bit5 或易失 0x2BBDF bit3 */
.globl v2_is_background_full
v2_is_background_full:
    addi a4, a5, -7
    sltiu t1, a4, 3
    bnez t1, .Lka_ret
    addi a4, a5, -6
    c.beqz a4, 1f
    c.addi a4, -13
    c.bnez a4, .Lka_ret
1:
    lui  a4, V2_RAM_HI
    lbu  t1, V2_CFG_FLAGS_OFF(a4)
    andi t1, t1, V2_FLAG_USB_KEEPALIVE
    bnez t1, .Lka_yes
    lbu  t1, V2_POP_FLAGS_OFF(a4)
    andi t1, t1, POP_BLE_USB_KA_TMP
    beqz t1, .Lka_ret
.Lka_yes:
    c.li t1, 1
.Lka_ret:
    ret
#endif

.globl source_to_mode
source_to_mode:
    .byte 4, 19, 7, 9, 8

.section .cave_m3, "ax"
.globl activate_if_still_waiting
activate_if_still_waiting:
    lbu    a5, 0(s0)
    c.addi a5, -19
    c.bnez a5, 1f
    c.li   a4, 6
    sb     a4, 0(s0)
1:
    /* 0x1001EE7E - 0x30 = 0x1001EE4E (stock_usb_compare_request)，精确 2 B RVC 跳转使 M3 == 16 B */
    c.j    . - 0x30
