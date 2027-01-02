/* 全三档（v2-lite / v2-full / v2-debug）共享 PEQ Biquad 安全护栏与 Page 8 0x800 回滚清洗（E-20/H-1/H-2）
 * - 挂钩原厂 0x10026918 -> v2_peq_biquad_safe（C18 尾部共享区，v2-lite 严守 R2/C16/C17 全零隔离）：
 *   拦截 type_internal > 4 (含 Off=0xFF)、freq == 0、freq >= Fs/2 (或负/Inf/NaN)、q <= 0 及
 *   |gain_db| > 24.0 dB（拦截 ±32768 等极端值产生 a2=-1.0 临界振荡与饱和），直写 Q5.27 单位传递函数。
 * - 挂钩原厂 0x100269A2 (stock_peq_cm_save 内 stock_cm_write 调用点) -> v2_peq_write_800_safe：
 *   全三档统一在 64 B 栈副本上将段 0..7 中的 type>4 / freq==0 / freq>=24000 / q==0 / |gain|>24 dB
 *   清洗为原厂 1.2.5 安全直通 Peaking (1000 Hz, Q=1.0, 0 dB)，保留 RAM 0x24FF0 供 96 kHz 实播。
 */
#include "v2_common.inc"

/* MED-06: 钳位冷启/应用 PEQ 正 PRE_GAIN (>0 -> 0 dB) */
.section .hook_0267c6, "ax"
    jal  ra, v2_peq_pregain_clamp

/* HIGH-01 Defect C (0 B 洞位): 96 kHz 分支频率加载 lh -> lhu，解锁 32,768..47,999 Hz */
.section .hook_0268b8, "ax"
    lhu  a0, 0x2ea(s0)

.section .hook_026918, "ax"
    jal  ra, v2_peq_biquad_safe

/* HIGH-01 Defects B+C: 48 kHz 改无符号 lhu 并补齐 192 kHz (0x0C) / 176.4 kHz (0x0D) 精确 Fs 计算 */
.section .hook_026980, "ax"
    j    v2_peq_fs_ext
    c.nop

.section .hook_0269a2, "ax"
    jal  ra, v2_peq_write_800_safe

.section .cave_c24_peq, "ax"

/* 钳位正 PRE_GAIN (MED-06)：0x100267C6 挂钩，保留 s6 与其它寄存器 */
.globl v2_peq_pregain_clamp
v2_peq_pregain_clamp:
    lh   a0, 0x2ec(s6)
    blez a0, 1f
    c.li a0, 0
1:
    ret

/* 扩展 PEQ Fs 计算 (HIGH-01 Defects B+C)：
 * 入口 a5 = SYS_SR_CUR (!= 0x0A)：
 *   - 0x00 (48 kHz)：lhu a0, 0x2ea(s0) -> 跳回原厂 0x10026986 (freq / 48000.0)
 *   - 0x0C (192 kHz)：freq / (96000.0 * 2) = 0x17E78 hi + 0x00100000
 *   - 0x0D (176.4 kHz)：freq / (44100.0 * 4) = 0x17E88 hi + 0x00200000
 *   - 其它未知码：跳回 0x100268D2 走单位直通
 */
.globl v2_peq_fs_ext
v2_peq_fs_ext:
    c.bnez a5, 1f
    lhu  a0, 0x2ea(s0)
    j    stock_peq_fs48_resume
1:
    addi a4, a5, -0x0C
    sltiu a3, a4, 2
    c.beqz a3, .Lpeq_fs_skip
    lhu  a0, 0x2ea(s0)
    jal  ra, stock_peq_floatsidf
    lui  a4, SYS_HI
    lbu  a4, SAMPLE_RATE_LO(a4)
    c.addi a4, -0x0C
    c.lui a5, 0x18
    c.bnez a4, 2f
    lw   a2, -0x188(a5)                /* 96000.0 lo @ 0x17E78 */
    lw   a3, -0x184(a5)                /* 96000.0 hi @ 0x17E7C */
    lui  a4, 0x100                     /* exponent +1 -> 192000.0 */
    c.j  3f
2:
    lw   a2, -0x178(a5)                /* 44100.0 lo @ 0x17E88 */
    lw   a3, -0x174(a5)                /* 44100.0 hi @ 0x17E8C */
    lui  a4, 0x200                     /* exponent +2 -> 176400.0 */
3:
    c.add a3, a4
    j    stock_peq_fnorm_div
.Lpeq_fs_skip:
    j    stock_peq_fnorm_skip

.section .cave_c24_peq, "ax"

/* 调用点 (a1,a2)=double(freq/Fs), (a3,a4)=double(q), (a5,a6)=double(gain_db), a7=type_internal；
 * t0 在 0x10026178 入口被覆写，t1 在返回后 0x1002691C 立即被覆写，均可安全用作临时寄存器。
 */
.globl v2_peq_biquad_safe
v2_peq_biquad_safe:
    c.li t0, 4
    bltu t0, a7, 1f                    /* type_internal > 4 (含 0xFF Off) */
    c.beqz a2, 1f                      /* freq == 0 -> f_norm == +0.0 */
    lui  t0, 0x3FE00                   /* IEEE-754 double +0.5 高 32 位 */
    bgeu a2, t0, 1f                    /* freq >= Fs/2 (24k@48k, 48k@96k) 或负/Inf/NaN */
    blez a4, 1f                        /* q <= 0 (含 q == 0) */
    slli t0, a6, 1                     /* 剥离符号位：|gain_db| 高 32 位左移 1 */
    lui  t1, 0x80700                   /* double(+24.0) 高 32 位 (0x40380000) << 1 */
    bltu t1, t0, 1f                    /* |gain_db| > 24.0 dB (含 ±32768/Inf/NaN) */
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

/* ===== 全三档共享字节拷贝辅助（C21 尾部，18 B）：a0=dst, a1=src, a2=count ===== */
.section .cave_c21_shared, "ax"
.globl v2_copy_bytes
v2_copy_bytes:
    lbu  a4, 0(a1)
    sb   a4, 0(a0)
    c.addi a0, 1
    c.addi a1, 1
    c.addi a2, -1
    c.bnez a2, v2_copy_bytes
    ret

/* ===== 全三档共享大端 7 B PEQ 段参数校验（C19 尾部，62 B）=====
 * 入参：t0 = band_ptr, a5 = freq 上限（23999 表示 <24000 Hz 48k 回滚安全，0x10000 表示任意非零频）；
 * 出参：a4 != 0 合法（1 <= freq <= a5, q != 0, -1440 <= gain_i16 <= +1440），a4 == 0 非法；
 * 零栈消耗，保持 a0..a3 / s0..s11 / t0 完好。
 */
.section .cave_c19_peq, "ax"
.globl v2_peq_chk_be7
v2_peq_chk_be7:
    lbu  a4, 0(t0)
    c.slli a4, 8
    lbu  t1, 1(t0)
    or   a4, a4, t1                    /* a4 = freq_be16 */
    addi a4, a4, -1                    /* 0 -> 0xFFFFFFFF; 1..limit -> 0..limit-1 */
    bgeu a4, a5, 1f
    lbu  a4, 2(t0)
    lbu  a5, 3(t0)
    c.or a4, a5                        /* q_be16 != 0 */
    c.beqz a4, 2f
    lb   a4, 5(t0)                     /* 符号扩展 gain_i16 高字节 (1/60 dB) */
    c.slli a4, 8
    lbu  a5, 6(t0)
    c.or a4, a5
    addi a4, a4, V2_PEQ_MAX_GAIN_60    /* [-1440, +1440] -> [0, 2880] */
    c.lui a5, 1
    addi a5, a5, -(4096 - (V2_PEQ_MAX_GAIN_60 * 2 + 1)) /* 2881 (0xB41) */
    sltu a4, a4, a5
    ret
1:
    c.li a4, 0
2:
    ret

/* 将原厂 1.2.5 安全直通段 Peaking (1000 Hz, Q=1.0, 0 dB) 写入 s0[0..6]（尾调 v2_copy_bytes） */
.globl v2_peq_fill_flat
v2_peq_fill_flat:
    c.mv a0, s0
    la   a1, .Lflat_band_1k_q1
    c.li a2, 7
    j    v2_copy_bytes
.Lflat_band_1k_q1:
    .byte 0x03, 0xE8, 0x10, 0x00, 0x00, 0x00, 0x00

/* ===== 全三档共享 Page 8 0x800 (60 B) 栈副本安全落盘清洗（落 C24 释放 C3 余量）===== */
.section .cave_c24_peq, "ax"
.globl v2_peq_write_800_safe
v2_peq_write_800_safe:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    addi sp, sp, -64
    c.mv a1, a0                        /* src = 0x24FF0 */
    c.mv a0, sp                        /* dst = sp */
    li   a2, 60
    jal  ra, v2_copy_bytes
    addi s0, sp, 4                     /* band 0 ptr */
    c.li a3, 8                         /* 8 bands */
.Lsan_loop:
    lbu  a4, 4(s0)                     /* type_internal */
    c.li a5, 5
    bgeu a4, a5, .Lsan_fix             /* type > 4 (含 0xFF Off) */
    c.mv t0, s0
    li   a5, V2_PEQ_ROLLBACK_MAX_FREQ  /* 23999 (拦截 freq==0 与 freq>=24000 Hz) */
    jal  ra, v2_peq_chk_be7
    c.bnez a4, .Lsan_next
.Lsan_fix:
    jal  ra, v2_peq_fill_flat
.Lsan_next:
    c.addi s0, 7
    c.addi a3, -1
    c.bnez a3, .Lsan_loop
    c.mv a0, sp
    c.li a1, 1
    c.slli a1, 11                      /* 0x800 */
    li   a2, 60
    jal  ra, stock_cm_write
    addi sp, sp, 64
    jalr zero, tp, 0xbe                /* pop ra, s0, ret */
