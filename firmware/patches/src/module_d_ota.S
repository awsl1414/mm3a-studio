/* Module D — OTA 防蓝灯死机复位守卫（全量驻留 iCache 锁定区 lock_code_fota）
 * 洞位：C3（0x1001BA08..0x1001BBFF，位于 [0x1001B200, 0x1001BC00) 内）
 * 钩子：
 *   - 0x01B6B6（6 B 原地）：将 90 8B FF 提交后看门狗复位延迟由 3000 ms 缩短至 250 ms
 *   - 0x01B702（4 B 跳板）：拦截断连清理，已提交时直接写 WDTCON=0x0A000110 冷启
 */
#include "v2_common.inc"

.section .hook_01b6b6, "ax"
    c.nop
    addi a1, zero, 250

.section .hook_01b702, "ax"
    jal  ra, v2_ota_disc_guard

.section .cave_c3, "ax"
.globl v2_ota_disc_guard
v2_ota_disc_guard:
    /* s0 = 0x40170 (fot_state)；检查 bit 1 (待重启) 或 0x14498 (OTA_COMMITTED) */
    lbu  a5, 0x1f(s0)
    andi a5, a5, 0x02
    bnez a5, .Lforce_clean_wdt_reset
    lui  a4, 0x14
    lbu  a5, 0x498(a4)
    bnez a5, .Lforce_clean_wdt_reset
    /* 未提交的中途断连：Flash 完整，安全回退原厂清理路径 */
    j    stock_ota_disc_cleanup

.Lforce_clean_wdt_reset:
    /* 已提交后主机立即断连：绝不调用 0x100219CE / unlock_code_fota，直接触发硬件看门狗冷启 */
    lui  a5, 0x0a000
    addi a5, a5, 0x110
    sw   a5, 0x68(zero)
.Lwdt_halt:
    j    .Lwdt_halt
