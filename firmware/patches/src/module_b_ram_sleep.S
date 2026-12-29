/* Module B — 无信号自动休眠门控
 * - v2-lite：静态绕过无信号待机（0x0038DE）、静态禁用 180 s BT 断连关机（0x01E92C）与保留 OFF_DEFAULT=-1（0x024C6E），不占用 R0。
 * - v2-full / v2-debug：RAM 重定位洞位 R0（0x0002BB90..0x0002BBDF, 80 B）实现动态可切换无信号休眠与自定义超时秒数。
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL

.section .hook_0038de, "ax"
    j    sleep_tick_gate

.section .hook_003914, "ax"
    jal  t0, load_tmo_a1

.section .hook_003986, "ax"
    jal  t0, load_tmo_a3

.section .hook_01e92c, "ax"
    jal  ra, v2_bt_disc_timeout

.section .cave_r0, "ax"
.globl sleep_tick_gate
sleep_tick_gate:
    /* 原指令：bne a4, a5, stock_sleep_exit（检查 SYS+0x6E == 1） */
    bne  a4, a5, .Lskip_standby
    lui  t1, V2_RAM_HI
    lbu  t2, V2_CFG_FLAGS_OFF(t1)
    andi t2, t2, V2_FLAG_AUTO_SLEEP
    beqz t2, .Lskip_standby
    j    stock_sleep_resume
.Lskip_standby:
    j    stock_sleep_exit

.globl load_tmo_a1
load_tmo_a1:
    lui  a1, V2_RAM_HI
    lhu  a1, V2_CFG_SLEEP_TMO_OFF(a1)
    bnez a1, 1f
    li   a1, V2_STOCK_SLEEP_TMO
1:
    jr   t0

.globl load_tmo_a3
load_tmo_a3:
    lui  a3, V2_RAM_HI
    lhu  a3, V2_CFG_SLEEP_TMO_OFF(a3)
    bnez a3, 1f
    li   a3, V2_STOCK_SLEEP_TMO
1:
    jr   t0

#else

/* v2-lite：静态禁休眠（对齐 mm3a-switch no-idle，零 R0 洞位占用） */
.section .hook_0038de, "ax"
.option norvc
    beq  zero, zero, . + 0x46
.option rvc

.section .hook_01e92c, "ax"
.option norvc
    addi a4, zero, -1
.option rvc

.section .hook_024c6e, "ax"
    c.nop

#endif
