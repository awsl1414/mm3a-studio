/* Module C — Guard v2 白名单（洞位 C4：0x1001C960..0x1001C9FF，160 B）
 * 仅改写 t3/t4，a4=buf, a5=len，通过 jr t1 返回 t3=0 放行 / t3=1 拒绝。
 * 非稳定 BT 背景态放行 F0 CORE 严格 4 B 只读 op ∈ {0x01, 0x04, 0x05}、F23/F30/F5 及
 * F31 op 0x01..0x0B 与 0x0F..0x10，严格拒绝 F0 其它 op / len!=4、F14/F16/F24 与 F31 0x0C..0x0E。
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL
.section .cave_c4, "ax"

.globl v2_bg_packet_allowlist
v2_bg_packet_allowlist:
    li   t3, 4
    bltu a5, t3, .Ldeny
    lbu  t3, 0(a4)
    bnez t3, .Ldeny
    lbu  t3, 1(a4)
    addi t3, t3, -0x1D
    bnez t3, .Ldeny

    lbu  t3, 2(a4)
    lbu  t4, 3(a4)
    beqz t3, .Lto_f0                   /* F0 CORE (0x00) -> 转发至 C6 尾部校验 */
    addi t3, t3, -0x0A                 /* F5 (0x0A) -> 转发至 C3 尾部的 F5 校验 */
    beqz t3, .Lto_f5
    addi t3, t3, -0x24                 /* F23 (0x2E) -> 转发至 C19 尾部校验 (op 1/2/3) */
    beqz t3, .Lto_f23
    addi t3, t3, -0x0E                 /* F30 (0x3C) */
    beqz t3, .Lf30
    addi t3, t3, -0x02                 /* F31 (0x3E) */
    bnez t3, .Ldeny

.Lf31:
    li   t3, 13
    bgeu a5, t3, .Ldeny
    addi t4, t4, -0x0F                 /* op 0x0F (ACOUSTIC_CAL) 与 op 0x10 (EQ_SAVE_FLASH) 放行 */
    sltiu t3, t4, 2
    bnez t3, .Lxori_ret
    addi t4, t4, 0x0E                  /* 还原为 op - 1：0x01..0x0B 放行，0x0C/0x0D/0x0E 严格拒绝 */
    sltiu t3, t4, 11
.Lxori_ret:
    xori t3, t3, 1
    jr   t1

.Lto_f0:
    j    v2_bg_allowlist_f0

.Lto_f5:
    j    v2_bg_allowlist_f5

.Lto_f23:
    j    v2_bg_allowlist_f23

.globl v2_bg_deny
v2_bg_deny:
.Ldeny:
    li   t3, 1
    jr   t1

.Lf30:
    li   t3, 2
.globl v2_bg_f_pair
v2_bg_f_pair:
.Lf_pair:
    addi t4, t4, -1
    beqz t4, .Llen4
    addi t4, t4, -1
    bnez t4, .Ldeny
    li   t4, 5
    bne  a5, t4, .Ldeny
    lbu  t4, 4(a4)
    sltu t3, t4, t3
    c.j  .Lxori_ret
.globl v2_bg_len4
v2_bg_len4:
.Llen4:
    addi t3, a5, -4
    snez t3, t3
    jr   t1

.section .cave_c6_helpers, "ax"
/* 1.2.5 反汇编实证（0x100278D0）：F0 仅 op 0x01(特性表)/0x04(型号)/0x05(版本) 100% 纯只读（落 C6 释放 C4 余量） */
.globl v2_bg_allowlist_f0
v2_bg_allowlist_f0:
    addi t4, t4, -1
    beqz t4, 1f
    addi t4, t4, -3
    sltiu t3, t4, 2
    bnez t3, 1f
    j    v2_bg_deny
1:
    j    v2_bg_len4

.section .cave_c19_full, "ax"
/* F23 非 BT 背景态白名单：放行严格 4 B op 0x01/0x03 与 5 B op 0x02 (arg<5)（落 C19 保持 C4/C6/C19 均 >= 8 B 余量） */
.globl v2_bg_allowlist_f23
v2_bg_allowlist_f23:
    addi t4, t4, -3
    beqz t4, 1f
    addi t4, t4, 3
    li   t3, 5
    j    v2_bg_f_pair
1:
    j    v2_bg_len4
#endif
