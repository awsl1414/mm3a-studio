/* 扩展 NVRAM (v2_cfg_ext @ Page 0 0xD0..0xDF)、冷启恢复、reinit 后平衡重应用与统一音量控制
 * 驻留洞位 C11（0x1004194C..0x10041AFF，436 B，仅 v2-full / v2-debug 启用）。
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL

.section .hook_021f02, "ax"
    jal  ra, v2_bt_cfg_multipoint_hook

.section .hook_021f52, "ax"
    jal  ra, v2_bt_cfg_post_init

.section .cave_c11, "ax"

/* Pillar 5.1: 共享 0xD0 NVRAM 读写参数与魔数头装载助手（回收 C11 余量） */
.Lext_cm_args:
    c.mv a0, sp
    li   a1, V2_NVRAM_EXT_KEY
    c.li a2, V2_NVRAM_SIZE
    li   a3, (V2_EXT_SCHEMA_VER << 16) | V2_EXT_MAGIC_U16
    ret

/* 1. 冷启加载 v2_cfg_ext (0xD0..0xDF)：损坏或空闪存仅初始化 RAM（0 次 Flash 写入） */
.globl v2_cfg_ext_boot_load
v2_cfg_ext_boot_load:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.addi sp, -16
    lui  s0, V2_RAM_HI
    c.jal .Lext_cm_args
    jal  ra, stock_cm_read

    c.lwsp a4, 0(sp)
    c.mv a5, a4
    c.slli a5, 8
    c.srli a5, 8
    li   a3, (V2_EXT_SCHEMA_VER << 16) | V2_EXT_MAGIC_U16
    bne  a5, a3, .Lext_def
    c.srli a4, 26                      /* ext_flags bits[7:2] 必须全零 */
    c.bnez a4, .Lext_def
    li   a5, ACM_MAX_BALANCE_STEPS
    lhu  a4, 4(sp)
    bltu a5, a4, .Lext_def
    lhu  a4, 6(sp)
    bltu a5, a4, .Lext_def
    c.mv a0, sp
    c.li a1, 15
    jal  ra, v2_crc8
    lbu  a4, 15(sp)
    bne  a0, a4, .Lext_def

    lbu  a4, 3(sp)
    slli a5, a4, 2                     /* 冷启同步初始化会话运行态 bits[3:2] = bits[1:0] */
    c.or a5, a4
    sb   a5, V2_VOL_EXT_FLAGS_OFF(s0)
    lhu  a5, 4(sp)
    sh   a5, V2_VOL_L_TRIM_OFF(s0)
    lhu  a5, 6(sp)
    sh   a5, V2_VOL_R_TRIM_OFF(s0)
    c.andi a4, V2_EXT_FLAG_MULTIPOINT
    c.beqz a4, .Lext_done
    /* 在 0x10021ED6 读取 LDAC 能力前先清零 SYS+0x4F，并同步设置 0x17E54=2 */
    c.li a5, 2
    c.lui a3, 0x18
    sb   a5, -0x1ac(a3)
    lui  a3, SYS_HI
    sb   zero, LDAC_EN_LO(a3)
    c.j  .Lext_done

.Lext_def:
    sb   zero, V2_VOL_EXT_FLAGS_OFF(s0)
    sh   zero, V2_VOL_L_TRIM_OFF(s0)
    sh   zero, V2_VOL_R_TRIM_OFF(s0)
.Lext_done:
    c.addi16sp sp, 16
    jalr zero, tp, 0xbe

/* 2. 序列化并刷盘 v2_cfg_ext (0xD0..0xDF) + CRC-8/SMBUS */
.globl v2_cfg_ext_save_sync
v2_cfg_ext_save_sync:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.addi sp, -16
    lui  s0, V2_RAM_HI
    c.jal .Lext_cm_args
    c.swsp a3, 0(sp)
    lbu  a4, V2_VOL_EXT_FLAGS_OFF(s0)
    c.andi a4, V2_EXT_FLAG_VALID_MASK  /* 严格剥离易失运行态 bits[3:2]，绝不泄漏至 NVRAM 0xD0 */
    sb   a4, 3(sp)
    lhu  a4, V2_VOL_L_TRIM_OFF(s0)
    sh   a4, 4(sp)
    lhu  a4, V2_VOL_R_TRIM_OFF(s0)
    sh   a4, 6(sp)
    c.swsp zero, 8(sp)
    c.swsp zero, 12(sp)
    c.mv a0, sp
    c.li a1, 15
    jal  ra, v2_crc8
    sb   a0, 15(sp)
    c.jal .Lext_cm_args
    jal  ra, stock_cm_write
    jal  ra, stock_cm_sync
    c.addi16sp sp, 16
    jalr zero, tp, 0xbe

/* 3. BT 配置初始化钩子（0x10021F02）：按会话运行态 bit2 覆盖 0x17E54=2 并清 A2DP LDAC 能力位 0x17E4E bit6 */
.globl v2_bt_cfg_multipoint_hook
v2_bt_cfg_multipoint_hook:
    lui  t0, V2_RAM_HI
    lbu  t0, V2_VOL_EXT_FLAGS_OFF(t0)
    andi t0, t0, V2_RUN_MULTIPOINT
    beqz t0, 1f
    c.li a5, 2
    lui  t1, SYS_HI
    sb   zero, LDAC_EN_LO(t1)
    lhu  t1, -0x1b2(a4)
    andi t1, t1, -0x41
    sh   t1, -0x1b2(a4)
1:
    sb   a5, -0x1ac(a4)
    ret

/* 4. BT 栈启动后钩子（0x10021F52）：在 0x1005E386 返回后按会话运行态 bit3 恢复游戏低延迟模式 */
.globl v2_bt_cfg_post_init
v2_bt_cfg_post_init:
    jalr t0, tp, 0x8c                  /* push ra */
    jal  ra, stock_bt_stack_init
    lui  a4, V2_RAM_HI
    lbu  a4, V2_VOL_EXT_FLAGS_OFF(a4)
    c.andi a4, V2_RUN_BT_GAME
    c.beqz a4, 1f
    addi a0, zero, 0x2B                /* BT_CTL_LOW_LATENCY_EN */
    jal  ra, stock_bt_send_msg
1:
    jalr zero, tp, 0xc2

/* 5. 平衡重应用助手（OPT-01: 已由 v2_acm_init_unmute_gate 统一托管，覆盖全部 6 路 stock_acm_init_all） */
.globl v2_acm_reapply_balance
v2_acm_reapply_balance:
    lui  a5, V2_RAM_HI
    lhu  a1, V2_VOL_L_TRIM_OFF(a5)
    lhu  a2, V2_VOL_R_TRIM_OFF(a5)
    or   a3, a1, a2
    c.beqz a3, .Lbal_noop
.globl v2_acm_apply_bal_both
v2_acm_apply_bal_both:
    jalr t0, tp, 0x84
    c.mv s0, a2
    li   a0, ACM_LEFT_ADDR
    jal  ra, v2_acm_apply_bal_chip
    li   a0, ACM_RIGHT_ADDR
    c.mv a1, s0
    jal  ra, v2_acm_apply_bal_chip
    jalr zero, tp, 0xbe
.Lbal_noop:
    ret

.section .cave_c12_vol, "ax"

/* 6. 原子静音写助手（对齐原厂 SET_CUR Mute 0x1000CE28：同步 0x6200C 后尾调 stock_uac_mute，由 0x100246E0/0x10024716 原子维护 0x4E575 bit1 与 0x4E56D） */
.globl v2_apply_mute
v2_apply_mute:
    lui  a5, 0x62
    sb   a0, 0x00c(a5)
    j    stock_uac_mute

/* 7. 统一音量/原子相对步进/原子静音翻转处理器（HID 0x24 与 GAIA F31 op 0x04 共用）
 * 入参：a0=payload_ptr, a1=len；返回：a0=0 成功 / a0=1 拒绝（零副作用）
 */
.globl v2_apply_vol
v2_apply_vol:
    jalr t0, tp, 0x6e                  /* push ra, s0, s1, s2 */
    c.mv s0, a0
    c.mv s1, a1
    c.beqz s1, .Lv_err
    lbu  s2, 0(s0)
    li   a4, V2_VOL_MODE_REL
    beq  s2, a4, .Lv_rel
    li   a4, V2_VOL_MODE_MUTE_ONLY
    beq  s2, a4, .Lv_mute_only

    /* 绝对模式：0..VOL_MAX (0..100)，先校验全部可选字节再变更状态 */
    lui  a4, 0x40
    lbu  a4, 0x2b7(a4)
    bltu a4, s2, .Lv_err
    c.li a4, 2
    bltu s1, a4, .Lv_abs_run
    lbu  a3, 1(s0)
    li   a4, V2_VOL_MUTE_KEEP
    beq  a3, a4, 1f
    c.li a4, 3
    bgeu a3, a4, .Lv_err
1:
    c.li a4, 3
    bltu s1, a4, .Lv_abs_run
    lbu  a3, 2(s0)
    c.li a4, 2
    bgeu a3, a4, .Lv_err

.Lv_abs_run:
    c.mv a0, s2
    jal  ra, v2_set_vol_ram_only       /* F-03: persist=0 真零磨损（不调 cm_write，不置 0x4E575 bit3） */
    c.li a4, 2
    bltu s1, a4, .Lv_ok
    lbu  a0, 1(s0)
    li   a4, V2_VOL_MUTE_KEEP
    beq  a0, a4, 2f
    c.jal .Lv_mute_arg
2:
    c.li a4, 3
    bltu s1, a4, .Lv_ok
    lbu  a4, 2(s0)
    c.beqz a4, .Lv_ok
    jal  ra, v2_nvram_vol_save
    jal  ra, stock_cm_sync
    lui  a5, SYS_HI
    lbu  a4, SYS_FLAGS_LO(a5)
    c.andi a4, -9                      /* 清除 0x4E575 bit3，避免 6 s 后二次重复 cm_sync */
    sb   a4, SYS_FLAGS_LO(a5)
    c.j  .Lv_ok

.Lv_rel:
    /* 相对步进模式：0xFE, delta:i8 (-VOL_MAX..+VOL_MAX), unmute_on_up?(默认1)，先全量校验再生效（零副作用） */
    c.li a4, 2
    bltu s1, a4, .Lv_err
    lb   s2, 1(s0)
    lui  t0, 0x40
    lbu  t0, 0x2b7(t0)
    add  a4, s2, t0
    slli a5, t0, 1
    bltu a5, a4, .Lv_err
    c.li a5, 3
    bltu s1, a5, 22f
    lbu  a4, 2(s0)
    c.srli a4, 1
    c.bnez a4, .Lv_err
22:
    lui  a5, SYS_HI
    lbu  a0, MASTER_VOL_LO(a5)
    c.add a0, s2
    bgez a0, 3f
    c.li a0, 0
3:
    bge  t0, a0, 4f
    c.mv a0, t0
4:
    jal  ra, v2_set_vol_ram_only       /* F-03: 相对步进纯 RAM 生效，零 cm_write / 零 0x4E575 bit3 */
    bge  zero, s2, .Lv_ok
    c.li a4, 3
    bltu s1, a4, 5f
    lbu  a4, 2(s0)
    c.beqz a4, .Lv_ok
5:
    lui  a5, SYS_HI
    lbu  a4, SYS_FLAGS_LO(a5)
    c.andi a4, SYS_MUTE_BIT
    c.beqz a4, .Lv_ok
    c.li a0, 0
    c.jal v2_apply_mute
    c.j  .Lv_ok

.Lv_mute_only:
    /* 仅静音模式：0xFF, mute ∈ {0, 1, 2(翻转)} */
    c.li a4, 2
    bltu s1, a4, .Lv_err
    lbu  a0, 1(s0)
    c.li a4, 3
    bgeu a0, a4, .Lv_err
    c.jal .Lv_mute_arg
.Lv_ok:
    c.li a0, 0
    jalr zero, tp, 0xb6
.Lv_err:
    c.li a0, 1
    jalr zero, tp, 0xb6

/* 内部助手：a0 ∈ {0, 1, 2(原子翻转)} -> 调用 v2_apply_mute */
.Lv_mute_arg:
    c.li a4, 2
    bne  a0, a4, v2_apply_mute
    lui  a5, SYS_HI
    lbu  a4, SYS_FLAGS_LO(a5)
    c.andi a4, SYS_MUTE_BIT
    seqz a0, a4
    c.j  v2_apply_mute

/* F-03: 真零 Flash 磨损纯 RAM 音量写入（更新 0x4E4F1 + Q15 增益 + UAC 缓存，零 cm_write / 零 0x4E575 bit3；移入 M5 释放 C23 余量） */
.section .cave_m5_full, "ax"
.globl v2_set_vol_ram_only
v2_set_vol_ram_only:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    c.mv s0, a0
    lui  t0, 0x24
    jalr ra, 0x7F0(t0)                 /* FUN_ram_000247f0() 忙检 */
    c.bnez a0, 1f
    c.mv a0, s0
    lui  t0, 0x24
    jalr ra, 0x648(t0)                 /* FUN_ram_00024648(vol) -> v2_vol_to_q15 */
1:
    lui  a5, SYS_HI
    sb   s0, MASTER_VOL_LO(a5)
    c.mv a0, s0
    jal  ra, v2_vol_sync_uac_a0
    jalr zero, tp, 0xbe

#endif
