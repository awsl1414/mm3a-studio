/* Module D — OTA 防蓝灯关机/假死复位守卫（全量驻留 iCache 锁定区 lock_code_fota [0x1001B200, 0x1001BC00)）
 * 洞位：C3（0x1001BA08..0x1001BBFF，Module D 占 36 B，较原 38 B 净省 2 B）
 * 钩子：
 *   - 0x01B6B6（6 B 原地）：将 90 8B FF 提交后复位延迟由 3000 ms 缩短至 250 ms
 *   - 0x01B6CA（14 B 原地）：先关全局中断 (PICCONCLR=1) 并屏蔽全部 32 路 IRQ (PICEN=0)，
 *                             再跳入 C3 调用 RAM 常驻 sw_reset_kick(4) (0x00028874)，
 *                             触发 LVDCON[24]=1 + sw_rst_flag=4 硬复位，绕过 MM3A power_on_check_do
 *                             关机门禁（xcfg_cb[0xBB]=0x21）实现全程免按键自动冷启
 *   - 0x01B702（4 B 跳板）：拦截断连清理，已提交时直接跳转至 0x01B6CA 共用关中断软复位路径
 */
#include "v2_common.inc"

.section .hook_01b6b6, "ax"
    c.nop
    addi a1, zero, 250

.section .hook_01b6ca, "ax"
.globl v2_ota_hard_wdt_reset
v2_ota_hard_wdt_reset:
    c.li a4, 1                          /* 2 B: BIT(0) */
    sw   a4, 0x430(zero)                /* 4 B: PICCONCLR = BIT(0) (GLOBAL_INT_DISABLE) */
    sw   zero, 0x444(zero)              /* 4 B: PICEN = 0 (屏蔽全部 32 路外设 IRQ) */
    j    v2_ota_sw_reset                /* 4 B: -> C3 调用 RAM sw_reset_kick(4) (0 XIP) */

.section .hook_01b702, "ax"
    jal  ra, v2_ota_disc_guard

.section .cave_c3, "ax"
.globl v2_ota_disc_guard
v2_ota_disc_guard:
    /* s0 = 0x40170 (fot_state)；检查 bit 1 (FOT_FLAG_SYS_RESET) 或 0x14498 (OTA_COMMITTED) */
    lbu  a5, 0x1f(s0)
    c.andi a5, 0x02
    c.lui a4, 0x14
    lbu  a4, 0x498(a4)
    c.or a5, a4
    bnez a5, v2_ota_hard_wdt_reset      /* 已提交后断连：严禁调用 0x100219CE/unlock_code_fota，先关中断再冷启 */
    j    stock_ota_disc_cleanup

.globl v2_ota_sw_reset
v2_ota_sw_reset:
    c.li a0, 4                          /* 2 B: SW_RST_FLAG = 4 (direct boot past power_on_check_do) */
    lui  a5, 0x29                       /* 4 B: 0x00029000 */
    jalr ra, a5, -0x78c                 /* 4 B: RAM-resident sw_reset_kick(4) @ 0x00028874 (0 XIP) */
.Lrst_halt:
    c.j  .Lrst_halt                     /* 2 B: halt until hardware reset asserts */
