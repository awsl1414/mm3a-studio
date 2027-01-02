/* 对称 18 段硬件 PEQ 模块（洞位 C16/C17 + R2 RAM 镜像，仅 v2-full / v2-debug 启用）
 * - 重定向 0x10026746 扩展 10 段源表（0x10093088 -> R2+4 0x00017FB8）
 * - 全三档 0x10026918 安全护栏 v2_peq_biquad_safe 已下沉至共享模块 module_peq_biquad_safe.S (C18)
 * - Page 8 0x840..0x88B (v2_peq_ext_t, 76 B, CRC-8/SMBUS) 冷启校验与单次 cm_sync 原子刷盘；
 *   落盘 0x800 前在栈副本上将段 0..7 中的 type>4 (含 0xFF Off) / freq==0 / q==0 防御性清洗为
 *   原厂 1.2.5 安全直通 Peaking (1000 Hz, Q=1.0, 0 dB)，避免回滚原厂 1.2.5 后触发 E-20 炸音
 * - USB HID 0x09 (0..=17)、BLE GAIA F5 0x0A05 (page=0/1)、F5 0x0A06 (0..=17 纯 RAM) 与 F31 op 0x10
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL

/* ===== 8 处 18 段专属精确补丁锚点（0x026918 由全三档共享模块 module_peq_biquad_safe.S 挂载）===== */
.section .hook_01fe26, "ax"
    j    v2_hid09_get_hook

.section .hook_01fee8, "ax"
    j    v2_hid09_set_hook

.section .hook_01ff5a, "ax"
    j    v2_hid09_trigger_hook

.section .hook_026794, "ax"
.option push
.option norvc
    lui  t3, V2_PEQ_EXT_RAM_HI
.option pop

.section .hook_0267ae, "ax"
    addi s11, t3, V2_PEQ_EXT_BANDS_OFF

.section .hook_027654, "ax"
    jal  ra, v2_peq_boot_load

.section .hook_027f88, "ax"
    j    v2_gaia_f5_0a05_hook

.section .hook_027fdc, "ax"
    j    v2_gaia_f5_0a06_hook

/* ===== 公共小助手落入既有 v2-full 洞位尾部余量（零影响 v2-lite）===== */
.section .cave_c6_helpers, "ax"

/* 公共助手：置 EQ_ACTIVE = 0x3F (Custom PEQ) */
.globl v2_set_eq_custom
v2_set_eq_custom:
    li   a4, 0x3F
    lui  a5, SYS_HI
    sb   a4, EQ_ACTIVE_LO(a5)
    ret

.section .cave_c16_helpers, "ax"

/* 计算 R2 75 B 的 CRC-8/SMBUS（入参 s0=0x17FB4，尾调 v2_crc8） */
.globl v2_peq_r2_crc
v2_peq_r2_crc:
    c.mv a0, s0
    li   a1, 75
    j    v2_crc8

.section .cave_c8_peq, "ax"

/* USB HID 0x09 SET 尾调：装入 s1=a1、a5=in[9] 后跳回原厂 0x1001FF06 (add s4, s2, s1) */
.globl v2_peq_hid09_tail
v2_peq_hid09_tail:
    c.mv s1, a1
    lbu  a5, 9(s0)
    j    stock_hid09_set_resume - 4

.section .cave_c8_peq, "ax"

/* USB HID 0x09 SET 非 Off 段入参校验（小端 in[8..13]：freq!=0, q!=0, -6144 <= gain_q88 <= +6144 (±24 dB)）：
 * 入参 s0 = 4B 对齐 HID in_buf；出参 a4 != 0 合法，a4 == 0 非法；保持 a0..a3/s0..s11 完好。
 */
.globl v2_hid09_chk_params
v2_hid09_chk_params:
    lhu  a4, 8(s0)
    c.beqz a4, 1f
    lhu  a4, 10(s0)
    c.beqz a4, 1f
    lh   a4, 12(s0)                    /* 有符号 Q8.8 gain (1/256 dB) */
    c.lui a5, 2                        /* 0x2000 */
    addi a5, a5, -0x800                /* 0x1800 = 6144 (+24.00 dB) */
    c.add a4, a5                       /* [-6144, +6144] -> [0, 12288] */
    c.slli a5, 1                       /* 0x3000 = 12288 */
    c.addi a5, 1                       /* 12289 */
    sltu a4, a4, a5
1:
    ret

.section .cave_c8_peq, "ax"

/* 同步刷盘并按 tp+0xbe 恢复 (ra, s0) 返回（供 v2_peq_save_all_sync 尾调） */
.globl v2_peq_sync_ret
v2_peq_sync_ret:
    jal  ra, stock_cm_sync
    jalr zero, tp, 0xbe

.section .cave_c9_helpers, "ax"

/* USB HID 0x09 SET 触发条件（0x1001FF5A）：band==7 || band==17 || in[6]==1 投递 0x794 */
.globl v2_hid09_trigger_hook
v2_hid09_trigger_hook:
    beq  s3, s5, 1f
    c.li a4, 17
    beq  s3, a4, 1f
    lbu  a4, 6(s0)
    c.bnez a4, 1f
    j    stock_hid09_epilogue
1:
    j    stock_hid09_post_794

/* ===== 洞位 C16（0x1002FCD8..0x1002FDFF，296 B）：公共段址 + 段校验 + HID 0x09 SET + Page 8 NVRAM ===== */
.section .cave_c16, "ax"

/* 公共段址计算助手：a0=band(0..17) -> a0=结构体基址(0x24FF0 或 0x17FB4), a1=段偏移(idx*7) */
.globl v2_peq_band_base
v2_peq_band_base:
.Lband_base:
    c.li a4, 8
    c.mv a1, a0
    lui  a0, 0x25
    addi a0, a0, -0x10                 /* 0x24FF0 */
    bltu a1, a4, 1f
    c.addi a1, -8
    c.lui a0, V2_PEQ_EXT_RAM_HI
    addi a0, a0, V2_PEQ_EXT_RAM_OFF    /* 0x17FB4 */
1:
    c.li a4, 7
    mul  a1, a1, a4
    ret

/* 校验大端 7 B 段（type_internal ∈ {0..4, 0xFF}；非 Off 时要求 freq != 0 && q != 0 && |gain| <= 24 dB）：
 * 入参 t0 = band_ptr；出参 a4 != 0 表示合法，a4 == 0 表示非法；不改写 a0..a3/s0..s11。
 */
.globl v2_peq_chk_band
v2_peq_chk_band:
.Lchk_band:
    lb   a4, 4(t0)
    c.addi a4, 1                       /* 0xFF (Off) -> 0；0..4 -> 1..5；5..0xFE 无符号均 >= 6 */
    c.beqz a4, 2f
    c.li a5, 6
    bgeu a4, a5, 3f
    c.lui a5, 0x10                     /* 65536：允许 1..65535 Hz (96 kHz 实播)，但仍严拦 freq==0/q==0/|gain|>24 dB */
    j    v2_peq_chk_be7
3:
    c.li a4, -1                        /* 落入 2f 加 1 得 0 (非法) */
2:
    c.addi a4, 1                       /* Off (0 -> 1 合法) / 非法 (-1 -> 0) */
    ret

/* USB HID 0x09 SET（0x1001FEE8）：严格校验 band<18、in[3]==11、in[6]<=1、filter<=5 及非 Off 时 freq/q!=0 & |gain|<=24 dB */
.globl v2_hid09_set_hook
v2_hid09_set_hook:
    c.li a4, V2_PEQ_MAX_BANDS
    bgeu s3, a4, .Lhid09_rej
    lbu  a4, 3(s0)
    c.addi a4, -11
    c.bnez a4, .Lhid09_rej
    lbu  a4, 6(s0)
    c.srli a4, 1
    c.bnez a4, .Lhid09_rej
    lbu  a4, 0xE(s0)
    c.li a5, 6
    bgeu a4, a5, .Lhid09_rej
    c.beqz a4, 1f                      /* filter_hid == 0 (Off) 允许 freq/q/gain 为 0 */
    jal  ra, v2_hid09_chk_params
    c.beqz a4, .Lhid09_rej
1:
    jal  ra, v2_set_eq_custom
    c.li s5, 7
    c.mv a0, s3
    c.jal .Lband_base
    c.mv s2, a0
    j    v2_peq_hid09_tail
.Lhid09_rej:
    j    stock_hid09_epilogue

/* 装载 R2 基址与 Page 8 0x840 参数：s0=a0=0x17FB4, a1=0x840, a2=76 */
.Lr2_cm_args:
    c.lui s0, V2_PEQ_EXT_RAM_HI
    addi s0, s0, V2_PEQ_EXT_RAM_OFF
    c.mv a0, s0
    c.lui a1, 1
    addi a1, a1, -0x7C0                /* 0x840 */
    li   a2, V2_PEQ_EXT_SIZE
    ret

/* 写入 R2 合法头（0x00014550）、reserved=0 并重算 CRC-8（入参 s0=0x17FB4） */
.Lr2_seal:
    jalr t0, tp, 0x8c                  /* push ra */
    li   a4, (V2_PEQ_EXT_SCHEMA_VER << 16) | V2_PEQ_EXT_MAGIC_U16
    c.sw a4, 0(s0)
    sb   zero, 74(s0)
    jal  ra, v2_peq_r2_crc
    sb   a0, 75(s0)
    jalr zero, tp, 0xc2

/* 冷启加载 Page 8 0x800 + 0x840..0x88B（钩子 0x10027654）；坏块/空闪存回退 0x10093088 且 0 写盘 */
.globl v2_peq_boot_load
v2_peq_boot_load:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    jal  ra, stock_peq_cm_load

    c.jal .Lr2_cm_args
    jal  ra, stock_cm_read

    lw   a4, 0(s0)
    li   a5, (V2_PEQ_EXT_SCHEMA_VER << 16) | V2_PEQ_EXT_MAGIC_U16
    bne  a4, a5, .Lpeq_def
    lbu  a4, 74(s0)
    c.bnez a4, .Lpeq_def

    addi a0, s0, 4
    c.li a1, 10
.Lchk_b:
    c.mv t0, a0
    c.jal .Lchk_band                   /* 校验 type ∈ {0..4, 0xFF} 且非 Off 时 freq!=0 && q!=0 */
    c.beqz a4, .Lpeq_def
    c.addi a0, 7
    c.addi a1, -1
    c.bnez a1, .Lchk_b

    jal  ra, v2_peq_r2_crc
    lbu  a4, 75(s0)
    beq  a0, a4, .Lpeq_done

.Lpeq_def:
    addi a0, s0, 4
    la   a1, stock_peq_flat_10bands
    li   a2, 70
    jal  ra, v2_copy_bytes
    c.jal .Lr2_seal
.Lpeq_done:
    jalr zero, tp, 0xbe

/* Page 8 原子提交（归一化 0x24FF0[0..1]={0x00,0x07}，经栈副本清洗 0..7 后写 0x800 60 B + 0x840 76 B + 单次 cm_sync） */
.globl v2_peq_save_all_sync
v2_peq_save_all_sync:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.jal .Lr2_cm_args
    c.jal .Lr2_seal

    c.li a0, 0
    c.jal .Lband_base                  /* a0 = 0x24FF0 */
    li   a4, 0x0700                    /* 防御性归一化头字节 0x24FF0[0]=0x00, 0x24FF0[1]=0x07 */
    sh   a4, 0(a0)
    jal  ra, v2_peq_write_800_safe

    c.jal .Lr2_cm_args
    jal  ra, stock_cm_write

    j    v2_peq_sync_ret

/* ===== 洞位 C17（0x10030098..0x100301F3，348 B）：BLE GAIA F5 0x0A05/0x0A06 + Biquad 安全护栏 ===== */
.section .cave_c17, "ax"

/* BLE GAIA F5 0x0A05（0x10027F88）：page=0 回原厂 60 B；page=1 独立 96 B 栈帧回 74 B；>=2 返 0x85 0x05 */
.globl v2_gaia_f5_0a05_hook
v2_gaia_f5_0a05_hook:
    addi a4, s1, -4
    c.beqz a4, .Lf5_p0
    c.addi a4, -1
    c.bnez a4, .Lf5_err_param
    lbu  a4, 4(s0)
    c.beqz a4, .Lf5_p0
    c.addi a4, -1
    c.bnez a4, .Lf5_err_param

    /* 原厂 0x10027E60 栈帧仅 80 B，82 B 下行帧需独立 96 B 对齐临时帧避免越界覆盖调用者栈 */
    addi sp, sp, -0x60
    li   a4, 0x4A0004FF                /* sp[0..3] = {0xFF, 0x04, 0x00, 74} */
    c.swsp a4, 0(sp)
    c.lwsp a4, 0x64(sp)
    c.swsp a4, 4(sp)
    li   a4, 0x1108                    /* sp[8]=0x08 (start), sp[9]=0x11 (end=17) */
    sh   a4, 8(sp)
    lui  a5, 0x25
    lhu  a4, -0x0E(a5)
    sh   a4, 10(sp)
    addi a0, sp, 12
    c.lui a1, V2_PEQ_EXT_RAM_HI
    addi a1, a1, V2_PEQ_EXT_BANDS_OFF  /* 0x17FB8 */
    li   a2, 70
    jal  ra, v2_copy_bytes
    c.mv a0, sp
    li   a1, 82
    jal  ra, stock_gaia_send
    addi sp, sp, 0x60
    c.j  .Lf5_ret0

.Lf5_p0:
    addi a5, zero, 0x3C
    j    stock_gaia_f5_0a05_page0

.Lf5_err_param:
    c.li a4, 1
    sb   a4, 3(sp)
    lbu  a4, 7(sp)
    ori  a4, a4, 0x80
    sb   a4, 7(sp)
    c.li a4, 5
    sb   a4, 8(sp)
    c.li a1, 9
    j    stock_gaia_f5_send

/* BLE GAIA F5 0x0A06（0x10027FDC）：先检 s1 >= 15 防短帧越界读，再严格校验 0..=17 + 纯 RAM 写入（0 Flash 写） */
.globl v2_gaia_f5_0a06_hook
v2_gaia_f5_0a06_hook:
    c.li a4, 15
    bltu s1, a4, .Lf5_err_param
    lbu  a2, 4(s0)                     /* start */
    lbu  a3, 5(s0)                     /* end */
    c.li a4, V2_PEQ_MAX_BANDS
    bgeu a3, a4, .Lf5_err_param
    bltu a3, a2, .Lf5_err_param

    c.mv a5, a3
    c.sub a5, a2
    c.addi a5, 1                       /* count = end - start + 1 */
    c.li a4, 7
    mul  a4, a5, a4
    c.addi a4, 8                       /* base_len = 8 + count * 7 >= 15 */
    sub  a4, s1, a4
    c.beqz a4, 1f                      /* a4 == 0 -> apply_now = 0 */
    c.addi a4, -1
    c.bnez a4, .Lf5_err_param
    add  a4, s0, s1
    lbu  a4, -1(a4)
    c.li a0, 2
    bgeu a4, a0, .Lf5_err_param
1:
    sb   a3, 12(sp)                    /* save end */
    sb   a4, 13(sp)                    /* save apply_now */

    /* 拒绝正 PRE_GAIN (i16 BE > 0) */
    lb   a4, 6(s0)
    lbu  a3, 7(s0)
    c.slli a4, 8
    c.or a4, a3
    blt  zero, a4, .Lf5_err_param

    /* 预校验所有段 type_internal ∈ {0..4, 0xFF} 且非 Off 时 freq != 0 && q != 0，非法则零副作用拒收 */
    addi a1, s0, 8
    c.mv a3, a5
2:
    c.mv t0, a1
    jal  ra, v2_peq_chk_band
    c.beqz a4, .Lf5_err_param
    c.addi a1, 7
    c.addi a3, -1
    c.bnez a3, 2b

    /* 写入 PRE_GAIN、EQ_ACTIVE=0x3F 与各段至 RAM（0 Flash 写） */
    c.mv s2, a2                        /* s2 = band cursor */
    lui  a0, 0x25
    addi a0, a0, -0x0E                 /* 0x24FF2 */
    addi a1, s0, 6
    c.li a2, 2
    jal  ra, v2_copy_bytes
    jal  ra, v2_set_eq_custom

    addi s1, s0, 8                     /* s1 = src ptr */
3:
    c.mv a0, s2
    jal  ra, v2_peq_band_base
    c.add a0, a1
    c.addi a0, 4
    c.mv a1, s1
    c.li a2, 7
    jal  ra, v2_copy_bytes
    c.addi s1, 7
    c.addi s2, 1
    lbu  a4, 12(sp)
    bgeu a4, s2, 3b

    c.addi a4, -7
    c.beqz a4, 4f
    c.addi a4, -10
    c.beqz a4, 4f
    lbu  a4, 13(sp)
    c.beqz a4, .Lf5_ret0
4:
    li   a0, 0x3F
    jal  ra, stock_eq_apply
.Lf5_ret0:
    j    stock_gaia_f5_ret0

#endif
