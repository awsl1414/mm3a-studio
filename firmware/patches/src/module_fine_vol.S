/* 全三档共享 0..100 精细主音量引擎（0.50 dB/步，洞位 C21：0x100244BC..0x100245F3，312 B）
 *
 * 覆盖全部 5 条输入通路与 4 类控制面：
 *   1. VOL_MAX (*(u8*)0x402B7) 冷启初始化为 100 (0x64)，保持 HFP 系数 0x4E4FB=6 与 xcfg 上下界安全；
 *   2. 零 LUT mulhu Q15 增益引擎 v2_vol_to_q15（0=-inf，1..100 锚定原厂上限 0x5A9D，0.50 dB/步），
 *      同时挂钩 RAM bsp_set_volume_do (0x00024658) 与 AVRCP bsp_change_volume (0x10020F8E)；
 *   3. 物理后置旋钮 bsp_volume_inc/dec 改为 +-2/格（1.0 dB/格，50 格满量程）；
 *   4. UAC1 FU2 范围扩展至 -50.00..0.00 dB (0xCE00..0x0000)，闭式换算消除 >50 越界读，并实时同步 GET_CUR；
 *   5. 回滚安全双 NVRAM：原厂键 0x04 严格保持 0..16（防止回滚 1.2.5 触发 cm_page_check 抹页或 100% 满音爆轰），
 *      精细值以 [vol, vol ^ 0xA5] 存入预留槽 Page 0 0xE0..0xE1；首次从原厂升级零 Flash 写入无损换算。
 */
#include "v2_common.inc"

/* ===== 1. RAM bsp_set_volume_do 挂钩（0x00024658，12 B）===== */
.section .hook_003a58, "ax"
.Lvol_do_call:
    auipc ra, %pcrel_hi(v2_vol_to_q15)
    jalr  ra, %pcrel_lo(.Lvol_do_call)(ra)
    .option push
    .option norvc
    j     stock_vol_do_resume
    .option pop

/* ===== 2. UAC1 SET_CUR 0x8000 静音映射 + 闭式换算与 GET_CUR 同步 ===== */
.section .hook_00ce4c, "ax"
    j     v2_uac_set_cur_min_chk

.section .hook_00ce60, "ax"
    c.lui a0, 3                        /* 0x3000 */
    addi  a0, a0, 0x240                /* 0x3240 = 12864 = 50.25 dB (四舍五入) */
    c.add a0, s0                       /* s0 ∈ [-12800, 0] -> [64, 12864] */
    c.srli a0, 7                       /* vol = (s0 + 0x3240) >> 7 ∈ 0..100 */
    addi  a4, a0, -V2_VOL_FINE_MAX     /* vol - 100 */
    c.slli a4, 7                       /* (vol - 100) << 7 */
    sh    a4, 0xa(a3)                  /* *(i16*)0x6200A = 量化后精确 GET_CUR */
    c.nop

/* ===== 3. USB UAC1 初始化闭式填充 GET_CUR 与手动静音位同步 (HIGH-02) ===== */
.section .hook_00d186, "ax"
    sb    a0, 0xd(s0)                  /* *(u8*)0x6200D = vol */
    addi  a5, a0, -V2_VOL_FINE_MAX     /* vol - 100 */
    c.slli a5, 7                       /* a5 = (vol - 100) << 7 -> 0x1000D19C 写 0x6200A */
    c.nop
    c.nop

.section .hook_00d194, "ax"
    jal   ra, v2_uac_init_sync_mute

/* ===== 4. UAC1 FU2 扬声器音量 MIN = -50.00 dB (0xCE00) 与 GET_RES = 0.50 dB (0x0080) ===== */
.section .hook_00d29c, "a"
    .hword 0xCE00

.section .hook_00d2a0, "a"
    .hword 0x0080

/* ===== 4b. USB 退出音量 NVRAM/UAC 同步 (MED-02) 与 BT 来电铃声 0..16->0..100 缩放 (CRIT-03a) ===== */
.section .hook_01fd0e, "ax"
    jal   ra, v2_usb_exit_vol_sync
    c.nop
    c.nop

.section .hook_020556, "ax"
    jal   ra, v2_ringtone_vol_scale

/* ===== 5. AVRCP bsp_change_volume 挂钩（0x10020F8E，4 B）===== */
.section .hook_020f8e, "ax"
    j     v2_bsp_change_vol_hook

/* ===== 6. 物理后置旋钮 +-2/格（递增自动解静音 MED-03）===== */
.section .hook_02107e, "ax"
    j     v2_rotary_vol_inc

.section .hook_021092, "ax"
    c.addi a0, -2
    bgez  a0, 1f
    c.li  a0, 0
1:

/* ===== 7. nvram_vol_save 回滚安全双键懒写挂钩（0x100247F8，4 B）===== */
.section .hook_0247f8, "ax"
    .option push
    .option norvc
    j     v2_nvram_vol_save
    .option pop

/* ===== 8. VOL_MAX (*(u8*)0x402B7) 冷启初始化为 100（0x10024C14，8 B）===== */
.section .hook_024c14, "ax"
    addi  a4, zero, V2_VOL_FINE_MAX
    c.nop
    c.nop

/* ===== 洞位 C21（0x100244BC..0x100245F3，312 B，全三档共享）===== */
.section .cave_c21, "ax"

/* 1. 零 LUT mulhu Q15 增益引擎：a0 = vol (0..100) -> a0 = Q15（叶函数，仅改 a0..a5） */
.globl v2_vol_to_q15
v2_vol_to_q15:
    c.beqz a0, .Lq15_ret               /* vol == 0 -> 0x0000 (-inf dB) */
    addi a1, zero, V2_VOL_FINE_MAX
    sub  a1, a1, a0                    /* 迭代次数 = 100 - vol */
    lui  a5, SYS_HI
    lbu  a5, VOL_OFFSET_LO(a5)         /* *(u8*)0x4E4FA (实机 boot_page[0x12B] = 1) */
    c.addi a5, 2                       /* base_idx = 2 + vol_offset (实机=3) */
    addi a4, zero, 60
    bgeu a4, a5, 1f
    c.mv a5, a4
1:
    lui  a4, %hi(stock_vol_q15_table)
    addi a4, a4, %lo(stock_vol_q15_table)
    c.slli a5, 1
    c.add a5, a4
    lhu  a0, 0(a5)                     /* base_q15 (实机=0x5A9D = -3.00 dBFS) */
    c.slli a0, 16                      /* 16.16 定点初值 */
    blez a1, 3f                        /* vol >= 100 直接取顶，杜绝负计数死循环 */
    li   a2, V2_VOL_HALF_DB_MUL_K      /* round(10^(-0.50/20) * 2^32) */
2:
    mulhu a0, a0, a2
    c.addi a1, -1
    c.bnez a1, 2b
3:
    c.lui a5, 8                        /* +0x8000 四舍五入 */
    c.add a0, a5
    c.srli a0, 16
.Lq15_ret:
    ret

/* 2. 同步 UAC1 GET_CUR 缓存（保留 a0 = vol 与 a3 不变，仅改 a4/a5） */
.globl v2_vol_sync_uac_a0
v2_vol_sync_uac_a0:
    lui  a5, 0x62
    sb   a0, 0x00d(a5)
    addi a4, a0, -V2_VOL_FINE_MAX
    c.slli a4, 7
    sh   a4, 0x00a(a5)
    ret

/* 3. AVRCP bsp_change_volume 尾段（0x10020F8E 跳入，同步 UAC1 并写入统一 soft_vol） */
.globl v2_bsp_change_vol_hook
v2_bsp_change_vol_hook:
    c.jal v2_vol_sync_uac_a0
    c.jal v2_vol_to_q15
    c.mv s0, a0
    li   a5, 0x7C80
    j    stock_change_vol_resume

/* 4. 回滚安全双键懒写：同步 UAC1 GET_CUR + 写 key 0x04 (0..16) + 写 key 0xE0 ([vol, vol^0xA5]) */
.globl v2_nvram_vol_save
v2_nvram_vol_save:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.addi sp, -16
    lui  a5, SYS_HI
    lbu  s0, MASTER_VOL_LO(a5)
    addi a3, zero, V2_VOL_FINE_MAX     /* a3 = 100（跨 v2_vol_sync_uac_a0 保留） */
    bgeu a3, s0, 1f
    c.mv s0, a3                        /* 安全上界钳位，确保 key 0x04 永不 > 16 */
1:
    c.mv a0, s0
    c.jal v2_vol_sync_uac_a0
    slli a4, s0, 4
    addi a4, a4, 50
    divu a4, a4, a3                    /* stock_v16 = (vol * 16 + 50) / 100 ∈ 0..16 */
    sb   a4, 0(sp)
    c.mv a0, sp
    c.li a1, V2_VOL_NVRAM_KEY          /* 0x04 */
    c.li a2, 1
    jal  ra, stock_cm_write
    sb   s0, 0(sp)
    xori a4, s0, V2_VOL_FINE_XOR_MASK
    sb   a4, 1(sp)
    c.mv a0, sp
    li   a1, V2_VOL_FINE_NVRAM_KEY     /* 0xE0 */
    c.li a2, 2
    jal  ra, stock_cm_write
    c.j  .Lc21_epilogue

/* 5. 冷启精细主音量恢复（从 v2_cfg_boot_load 尾跳进入，已由 tp+0x84 压栈 ra/s0，零 Flash 写入） */
.globl v2_vol_boot_restore_and_ret
v2_vol_boot_restore_and_ret:
    c.addi sp, -16
    c.mv a0, sp
    li   a1, V2_VOL_FINE_NVRAM_KEY
    c.li a2, 2
    jal  ra, stock_cm_read
    lui  a3, SYS_HI
    lbu  a0, 0(sp)
    lbu  a4, 1(sp)
    addi a5, zero, V2_VOL_FINE_MAX
    bltu a5, a0, .Lbr_from_stock
    xori a2, a0, V2_VOL_FINE_XOR_MASK
    beq  a2, a4, .Lbr_store
.Lbr_from_stock:
    lbu  a0, MASTER_VOL_LO(a3)
    c.li a4, 16
    bgeu a4, a0, 1f
    c.mv a0, a4                        /* 异常 >16 钳位至 16 -> (16*100+8)>>4 == 100 */
1:
    mul  a0, a0, a5
    c.addi a0, 8
    c.srli a0, 4                       /* (v16 * 100 + 8) >> 4 ∈ 0..100 */
.Lbr_store:
    sb   a0, MASTER_VOL_LO(a3)
    c.jal v2_vol_sync_uac_a0
.Lc21_epilogue:
    c.addi16sp sp, 16
    jalr zero, tp, 0xbe

/* ===== C22 全三档共享音量/UAC1/旋钮修复助手 ===== */
.section .cave_c22_vol, "ax"

/* 0..16 -> 0..100 提示音/铃声音量换算：a0 = min(a0, 16); return (a0 * 100 + 8) >> 4 */
.globl v2_vol_scale16_to_100
v2_vol_scale16_to_100:
    c.li a4, 16
    bgeu a4, a0, 1f
    c.mv a0, a4
1:
    addi a5, zero, V2_VOL_FINE_MAX
    mul  a0, a0, a5
    c.addi a0, 8
    c.srli a0, 4
    ret

/* BT 来电铃声音量缩放 (0x10020556, a5=0x40000)：读 xcfg warning_volume (0x402BA) 并缩放到 0..100 */
.globl v2_ringtone_vol_scale
v2_ringtone_vol_scale:
    lbu  a0, 0x2ba(a5)
    c.j  v2_vol_scale16_to_100

/* ===== C24 全三档共享 UAC1/旋钮/USB 退出音量修复助手 ===== */
.section .cave_c24_vol, "ax"

/* UAC1 SET_CUR 下界校验 (0x1000CE4C)：将规范强制静音码 0x8000 (-32768) 映射至 MIN (-12800 -> vol=0) */
.globl v2_uac_set_cur_min_chk
v2_uac_set_cur_min_chk:
    bge  s0, a4, 1f
    lui  a3, 0xFFFF8                   /* -32768 = (i16)0x8000 */
    bne  s0, a3, 2f
    c.mv s0, a4
1:
    j    stock_uac_set_cur_max_chk
2:
    j    stock_uac_set_cur_reject

/* USB UAC1 初始化同步 (0x4E575 >> 1) & 1 -> 0x6200C (0x1000D194, 保留 s0 与 a5) */
.globl v2_uac_init_sync_mute
v2_uac_init_sync_mute:
    lui  a4, SYS_HI
    lbu  a4, SYS_FLAGS_LO(a4)
    c.srli a4, 1
    c.andi a4, 1
    sb   a4, 0xc(s0)
    ret

/* 物理后置旋钮递增 +2 (0x1002107E, MED-03)：钳位至 VOL_MAX，若处于手动静音态自动原子解静音 */
.globl v2_rotary_vol_inc
v2_rotary_vol_inc:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.addi a0, 2
    lui  a5, 0x40
    lbu  a5, 0x2b7(a5)
    bgeu a5, a0, 1f
    c.mv a0, a5
1:
    c.mv s0, a0
    jal  ra, v2_global_unmute_hook
    c.mv a0, s0
    jalr zero, tp, 0xbe

/* USB 退出恢复 0x400D6 -> 0x4E4F1 后同步音量引擎、UAC 缓存与 NVRAM 懒写 (0x1001FD0E, MED-02) */
.globl v2_usb_exit_vol_sync
v2_usb_exit_vol_sync:
    jalr t0, tp, 0x8c
    lui  t0, 0x24
    jalr ra, 0x648(t0)                 /* FUN_ram_00024648(a0) */
    jal  ra, v2_nvram_vol_save
    jalr zero, tp, 0xc2

#ifdef V2_ENABLE_FULL
.section .cave_c23_helpers, "ax"
/* 6. HID 0x26 page=1 能力位、动态 VOL_MAX 与单调构建修订号填充助手（移入 C23 释放 C5 余量） */
.globl v2_hid26_p1_caps
v2_hid26_p1_caps:
    c.li a4, V2_PEQ_MAX_BANDS
    sb   a4, 15(sp)
    c.li a4, V2_CAP_PEQ_18BAND | V2_CAP_FINE_VOL_100
    sb   a4, 16(sp)
    li   a4, V2_BUILD_REV
    sh   a4, 18(sp)                    /* p[14..15] = V2_BUILD_REV (u16 LE) */
    c.li a4, V2_PROFILE_ID
    sb   a4, 20(sp)                    /* p[16] = V2_PROFILE_ID (2=full, 3=debug) */
    addi a0, sp, 15
    j    v2_read_vol_max_at_a0_plus_2
#endif
