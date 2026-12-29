/* v2-debug 按需 RAM 诊断代理（洞位 C7：0x1001B038..0x1001B1FF，456 B）
 * 开机默认休眠（v2_debug_armed @ 0x2BBF4 == 0）；永久严禁 HID 0x3A / MSC 0xF0 (E-15)。
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_DEBUG
.section .cave_c7, "ax"

.globl v2_hid_3e_debug_agent
v2_hid_3e_debug_agent:
    lbu  a4, 3(s0)
    c.beqz a4, .Ldbg_r
    lbu  a5, 1(s0)
    lbu  a3, 4(s0)
    lui  a2, V2_RAM_HI

    c.beqz a3, .Ldbg_arm
    lbu  a1, V2_VOL_DEBUG_ARMED_OFF(a2)
    c.beqz a1, .Ldbg_r
    c.addi a3, -1
    c.beqz a3, .Ldbg_ring
    c.addi a3, -1
    c.beqz a3, .Ldbg_peek
.Ldbg_r:
    j    stock_hid_return

.Ldbg_arm:
    li   a1, 0x80
    beq  a5, a1, .Larm_g
    c.addi a5, -1
    c.bnez a5, .Ldbg_r
    c.li a1, 2
    bltu a4, a1, .Ldbg_r
    lbu  a0, 5(s0)
    bgeu a0, a1, .Ldbg_r
    sb   a0, V2_VOL_DEBUG_ARMED_OFF(a2)
    j    stock_hid_return
.Larm_g:
    li   a0, 0x3E
    c.li a1, 3
    jal  ra, v2_hid_write_hdr
    sb   zero, 4(sp)
    lbu  a4, V2_VOL_DEBUG_ARMED_OFF(a2)
    sb   a4, 5(sp)
    lbu  a4, V2_VOL_DBG_HEAD_OFF(a2)
    sb   a4, 6(sp)
    j    stock_hid_send

.Ldbg_ring:
    li   a1, 0x80
    beq  a5, a1, .Lrng_g
    c.addi a5, -1
    c.bnez a5, .Ldbg_r
    c.li a1, 2
    bltu a4, a1, .Ldbg_r
    lbu  a0, 5(s0)
    lbu  a1, V2_VOL_DBG_HEAD_OFF(a2)
    addi a3, a2, V2_VOL_DBG_RING_OFF
    c.add a3, a1
    sb   a0, 0(a3)
    c.addi a1, 1
    c.li a4, 5
    bltu a1, a4, 1f
    c.li a1, 0
1:
    sb   a1, V2_VOL_DBG_HEAD_OFF(a2)
    j    stock_hid_return
.Lrng_g:
    li   a0, 0x3E
    c.li a1, 7
    jal  ra, v2_hid_write_hdr
    c.li a4, 1
    sb   a4, 4(sp)
    lbu  a4, V2_VOL_DBG_HEAD_OFF(a2)
    sb   a4, 5(sp)
    addi a3, a2, V2_VOL_DBG_RING_OFF
    addi a1, sp, 6
    c.li a0, 5
2:
    lbu  a4, 0(a3)
    sb   a4, 0(a1)
    c.addi a3, 1
    c.addi a1, 1
    c.addi a0, -1
    c.bnez a0, 2b
    j    stock_hid_send

.Ldbg_peek:
    li   a1, 0x80
    bne  a5, a1, .Ldbg_r
    c.li a1, 6
    bltu a4, a1, .Ldbg_r
    /* 按字节拼装 32-bit LE 地址（避免非对齐 lw） */
    lbu  a0, 8(s0)
    c.slli a0, 8
    lbu  a1, 7(s0)
    c.or a0, a1
    c.slli a0, 8
    lbu  a1, 6(s0)
    c.or a0, a1
    c.slli a0, 8
    lbu  a1, 5(s0)
    c.or a0, a1
    lbu  a1, 9(s0)
    c.beqz a1, .Ldbg_r
    c.li a4, 17
    bgeu a1, a4, .Ldbg_r
    add  a2, a0, a1
    bltu a2, a0, .Ldbg_r

    /* 遍历 4 个安全只读 RAM 白名单窗口 */
    la   a5, .Lpeek_win_tbl
    c.li a3, 4
3:
    c.lw a4, 0(a5)                     /* win_start */
    bltu a0, a4, 4f
    c.lw a4, 4(a5)                     /* win_end */
    bgeu a4, a2, .Lpeek_ok
4:
    c.addi a5, 8
    c.addi a3, -1
    c.bnez a3, 3b
    j    stock_hid_return

.Lpeek_ok:
    c.mv a2, a0                        /* 保存源地址 */
    c.mv a3, a1                        /* 保存长度 */
    li   a0, 0x3E
    c.addi a1, 2
    jal  ra, v2_hid_write_hdr
    c.li a4, 2
    sb   a4, 4(sp)
    sb   a3, 5(sp)
    addi a5, sp, 6
5:
    lbu  a4, 0(a2)
    sb   a4, 0(a5)
    c.addi a2, 1
    c.addi a5, 1
    c.addi a3, -1
    c.bnez a3, 5b
    j    stock_hid_send

.balign 4
.Lpeek_win_tbl:
    .word 0x0002BBE0, 0x0002BC00       /* R1 v2 RAM 镜像 */
    .word 0x0004E4C0, 0x0004E5C0       /* MODE / SYS / SOURCE */
    .word 0x00014240, 0x00014500       /* VU / ATT / OTA 标志 */
    .word 0x00041700, 0x00041800       /* BT 延迟与 A2DP 遥测 */
#endif
