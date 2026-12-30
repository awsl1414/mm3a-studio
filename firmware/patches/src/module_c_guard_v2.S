/* Module C — Guard v2 白名单（洞位 C4：0x1001C960..0x1001C9FF，160 B）
 * 仅改写 t3/t4，a4=buf, a5=len，通过 jr t1 返回 t3=0 放行 / t3=1 拒绝。
 * 非稳定 BT 背景态放行 F23/F30/F5 及 F31 op 0x01..0x0B 与 0x0F，严格拒绝 0x0C/0x0D/0x0E。
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL
.section .cave_c4, "ax"

.globl v2_bg_packet_allowlist
v2_bg_packet_allowlist:
    sltiu t3, a5, 4
    bnez t3, .Ldeny
    lbu  t3, 0(a4)
    bnez t3, .Ldeny
    lbu  t3, 1(a4)
    addi t3, t3, -0x1D
    bnez t3, .Ldeny

    lbu  t3, 2(a4)
    lbu  t4, 3(a4)
    addi t3, t3, -0x2E                 /* F23 (0x2E) */
    beqz t3, .Lf23
    addi t3, t3, -0x0E                 /* F30 (0x3C) */
    beqz t3, .Lf30
    addi t3, t3, -0x02                 /* F31 (0x3E) */
    beqz t3, .Lf31
    addi t3, t3, 0x34                  /* F5 (0x0A) -> 转发至 C3 尾部的 F5 校验 */
    beqz t3, .Lto_f5
.Ldeny:
    li   t3, 1
    jr   t1
.Lto_f5:
    j    v2_bg_allowlist_f5

.Lf23:
    li   t3, 5
    j    .Lf_pair
.Lf30:
    li   t3, 2
.Lf_pair:
    addi t4, t4, -1
    beqz t4, .Llen4
    addi t4, t4, -1
    bnez t4, .Ldeny
    addi t4, a5, -5
    bnez t4, .Ldeny
    lbu  t4, 4(a4)
    sltu t3, t4, t3
    c.j  .Lxori_ret
.Llen4:
    addi t3, a5, -4
    snez t3, t3
    jr   t1

.Lf31:
    sltiu t3, a5, 13
    beqz t3, .Ldeny
    addi t3, t4, -0x0F                 /* op 0x0F (ACOUSTIC_CAL) 与 op 0x10 (EQ_SAVE_FLASH) 放行 */
    sltiu t3, t3, 2
    bnez t3, .Lallow
    addi t3, t4, -1                    /* op 0x01..0x0B 放行，0x0C/0x0D/0x0E 严格拒绝 */
    sltiu t3, t3, 11
.Lxori_ret:
    xori t3, t3, 1
    jr   t1
.Lallow:
    li   t3, 0
    jr   t1
#endif
