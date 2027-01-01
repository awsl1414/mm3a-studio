/* 全三档（v2-lite / v2-full / v2-debug）共享 PEQ Biquad 零除与越界安全护栏（E-20）
 * - 挂钩原厂 0x10026918 -> v2_peq_biquad_safe（置于 C18 尾部共享区，v2-lite 严守 R2/C16/C17 全零隔离）
 * - 拦截原厂 1.2.5 stock_peq_calc_biquad (0x10026178) 对 type_internal > 4 (含 Off=0xFF)、
 *   freq == 0、freq >= Fs/2 (或负/Inf/NaN) 及 q <= 0 的 0.0/0.0 = NaN -> [0x7FFFFFFF; 5] 炸音漏洞，
 *   强制返回精确 Q5.27 单位传递函数 [0x08000000, 0, 0, 0, 0]。
 */
#include "v2_common.inc"

.section .hook_026918, "ax"
    jal  ra, v2_peq_biquad_safe

.section .cave_c18_peq, "ax"

/* 调用点 (a1,a2)=double(freq/Fs), (a3,a4)=double(q), a7=type_internal；
 * t0 在 0x10026178 入口立即被 jalr t0, tp, -0x60 覆写，可安全用作临时寄存器。
 */
.globl v2_peq_biquad_safe
v2_peq_biquad_safe:
    c.li t0, 4
    bltu t0, a7, 1f                    /* type_internal > 4 (含 0xFF Off) */
    c.beqz a2, 1f                      /* freq == 0 -> f_norm == +0.0 */
    lui  t0, 0x3FE00                   /* IEEE-754 double +0.5 高 32 位 */
    bgeu a2, t0, 1f                    /* freq >= Fs/2 (24k@48k, 48k@96k) 或负/Inf/NaN */
    blez a4, 1f                        /* q <= 0 (含 q == 0) */
    j    stock_peq_calc_biquad
1:
    lui  a1, 0x8000                    /* 0x08000000 = 1.0 (Q5.27) */
    c.sw a1, 0(a0)
    c.li a1, 0
    c.sw a1, 4(a0)
    c.sw a1, 8(a0)
    c.sw a1, 12(a0)
    c.sw a1, 16(a0)
    ret
