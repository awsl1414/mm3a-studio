/* 固件 v2.1 扩展：
 * - .cave_c1_vu（C1 尾部）：v2_fill_vu_core（62 B）
 * - .cave_c3_acm（C3 尾部）：v2_acm_be32（32 B）
 * - .cave_c6_helpers（C6 尾部）：HID 0x3B VU/BT 遥测（调用 C9 共享 v2_fill_vu_14b）
 * - .cave_c8（484 B）：v2_acm_p4、v2_acm_apply_bal_chip、v2_apply_mono_downmix（防爆音 mute/unmute）、
 *   HID 0x3C BT 控制（含 persist）与 HID 0x3D 声学/调试路由
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_FULL

/* B2：一拖二 (0x17E54 == 2) 与游戏低延迟同时开启时，自动叠加 +40 ms 安全缓冲 (60->100 SBC / 80->120 AAC)
 * 经 1.2.5 反汇编实证：0x10054E56 与 0x10054FA6 两处入口均已装载 a4 = 0x18000，且 t0/t1 完全空闲。
 */
.section .hook_054e56, "ax"
    jal  t0, v2_bt_low_lat_floor

.section .hook_054fa6, "ax"
    jal  t0, v2_bt_low_lat_floor

/* FW-3 (E-28)：0x1005B1A0 拦截原厂 Classic 扫描策略，支持 V2_RUN_BT_PAIR2 一次性 2nd-Device 配对发现 */
.section .hook_05b1a0, "ax"
    jal  ra, v2_bt_scan_policy_hook

/* FW-2 (E-28)：解封 stock_bt_set_scan (0x1005CCAA) 的 0x142A1==0 空操作门禁（c.beqz a5, 0x22 -> c.nop） */
.section .hook_05ccb0, "ax"
    c.nop

.section .cave_c6_vu, "ax"

/* 填充 8 B VU 核心 [L:u16, R:u16, avg:u16, sr:u8, clip:u8] 至 a0 */
.globl v2_fill_vu_core
v2_fill_vu_core:
    c.lui a5, 0x14
    lhu  a1, 0x366(a5)
    lhu  a2, 0x36a(a5)
    lhu  a3, 0x368(a5)
    sh   a1, 0(a0)
    sh   a2, 2(a0)
    sh   a3, 4(a0)
    lui  a5, SYS_HI
    lbu  a4, SAMPLE_RATE_LO(a5)
    sb   a4, 6(a0)
    li   a5, 0xFDFF
    sltu a1, a5, a1
    sltu a2, a5, a2
    c.slli a2, 1
    c.or a1, a2
    sb   a1, 7(a0)
    ret

.section .cave_c6_vu, "ax"

/* HID 0x3B (VU_TELEMETRY, 只读, LEN=14，复用 v2_fill_vu_14b) */
.globl v2_hid_3b_vu_telemetry
v2_hid_3b_vu_telemetry:
    c.li a1, 14
    jal  ra, v2_hid_op
    c.beqz a5, 1f
    jal  ra, v2_fill_vu_14b
    j    stock_hid_send
1:
    j    stock_hid_return

.section .cave_c11_acm, "ax"

/* ACM8625S 4 B 大端写寄存器（s3=chip, a1=reg, a2=val；返回 a1=reg+4） */
.globl v2_acm_be32
v2_acm_be32:
    jalr t0, tp, 0x6e
    c.mv s0, a1
    c.mv s1, a2
    addi s2, a1, 4
1:
    c.mv a0, s3
    c.mv a1, s0
    srli a2, s1, 24
    jal  ra, stock_acm_i2c_write_reg
    c.slli s1, 8
    c.addi s0, 1
    bne  s0, s2, 1b
    c.mv a1, s0
    jalr zero, tp, 0xb6

/* 单箱 0.05 dB 衰减（a0=chip, a1=steps 0..480；同步写 Ch1 0x7C 与 Ch2 0x80，严禁正增益，末尾归位 P00:00=0） */
.section .cave_c14_bal, "ax"
.globl v2_acm_apply_bal_chip
v2_acm_apply_bal_chip:
    jalr t0, tp, 0x60                  /* push ra, s0..s3 */
    c.mv s3, a0
    lui  s0, 0x800
    li   a5, ACM_STEP_MUL_K
1:
    c.beqz a1, 2f
    mulhu s0, s0, a5
    c.addi a1, -1
    c.j  1b
2:
    jal  ra, v2_acm_p4
    li   a1, 0x7C
    c.mv a2, s0
    jal  ra, v2_acm_be32               /* 返回时 a1 == 0x80 */
    c.mv a2, s0
    jal  ra, v2_acm_be32
    jal  ra, v2_acm_p0                 /* 强制恢复 P00:00 = 0（Page-0 卫生不变量） */
    jalr zero, tp, 0xb2

.section .cave_c8, "ax"

/* 一键单声道 -3 dB 下混（a0=en 0/1 -> a0=0/1；强制仅临时，绝不写 Flash）
 * 开启：嵌套持锁 POP_DEFER_UNMUTE -> 幂等软静音 (0x0F->15ms->0x0E) -> 写双箱 P04:0x20..0x2F
 *       (Ch2 180° 反相) 并归位 P00:00=0 -> 最外层受控解静音；
 * 关闭：调用 v2_acm_reload_safe 恢复原厂立体声并自动重应用当前平衡衰减（零触碰 I2S/时钟）。
 */
.globl v2_apply_mono_downmix
v2_apply_mono_downmix:
    c.li a4, 2
    bgeu a0, a4, .Lmono_err
    jalr t0, tp, 0x7a                  /* push ra, s0, s1 */
    lui  a4, V2_RAM_HI
    sb   a0, V2_VOL_MONO_EN_OFF(a4)
    c.bnez a0, .Lmono_on
    jal  ra, v2_acm_reload_safe
    c.j  .Lmono_ok
.Lmono_on:
    jal  t1, v2_pop_defer_enter_t1
    c.mv s0, a3                        /* s0 = 外层是否已持锁 POP_DEFER_UNMUTE */
    jal  ra, v2_acm_soft_mute_delay
    jal  ra, v2_acm_write_mono_raw     /* 裸写双箱 P04:0x20..0x2F 并归位 P00:00=0 */
    c.mv a0, s0
    jal  ra, v2_pop_defer_exit         /* 仅最外层清 POP_DEFER_UNMUTE 并受控解静音 */
.Lmono_ok:
    c.li a0, 0
    jalr zero, tp, 0xba
.Lmono_err:
    c.li a0, 1
    ret

/* 公共入参校验：先查 USB 传输长度 s2 >= 4 + in[3]；返回 a3 = sub_op - 1，a5=1(GET)/0(SET) */
.L3x_chk:
    c.mv a2, ra
    jal  ra, v2_hid_chk_s2
    lbu  a4, 3(s0)
    c.beqz a4, .Lv21_r
    lbu  a3, 4(s0)
    lbu  a5, 1(s0)
    li   a1, 0x80
    beq  a5, a1, 1f
    c.addi a5, -1
    c.bnez a5, .Lv21_r
    c.li a1, 2
    bltu a4, a1, .Lv21_r
    lbu  a1, 5(s0)
    c.addi a3, -1
    jr   a2
1:
    jal  ra, v2_hid_write_hdr
    sb   a3, 4(sp)
    c.addi a3, -1
    c.li a5, 1
    jr   a2

.L3x_snd:
    sb   a1, 3(sp)
    j    stock_hid_send
.Lv21_r:
    j    stock_hid_return

/* HID 0x3D (ACOUSTIC_CAL R/W；v2-debug 的 sub 0x80/0x81 经 C7 v2_dbg_hid_3d_mux 前置路由) */
.globl v2_hid_3d_acoustic_cal
v2_hid_3d_acoustic_cal:
    c.jal .L3x_chk
    c.bnez a5, .L3d_g
    c.beqz a3, .L3d_bal
    c.addi a3, -1
    c.bnez a3, .Lv21_r
    c.mv a0, a1
    c.jal v2_apply_mono_downmix
    c.j  .Lv21_r

.L3d_bal:
    /* [0x01, l_lo, l_hi, r_lo, r_hi, persist?(默认0)] */
    c.li a2, 5
    bltu a4, a2, .Lv21_r
    lbu  a2, 6(s0)
    c.slli a2, 8
    c.or a1, a2                        /* left_steps */
    lbu  a3, 7(s0)
    lbu  a5, 8(s0)
    c.slli a5, 8
    c.or a3, a5                        /* right_steps */
    c.li a2, 0                         /* 默认 persist=0 */
    c.li a5, 6
    bltu a4, a5, 1f
    lbu  a2, 9(s0)
1:
    c.mv a0, a1
    c.mv a1, a3
    jal  ra, v2_apply_lr_balance
    c.j  .Lv21_r

.L3d_g:
    c.beqz a3, 1f
    c.addi a3, -1
    c.bnez a3, .Lv21_r
    lui  a4, V2_RAM_HI
    lbu  a2, V2_VOL_MONO_EN_OFF(a4)
    sb   a2, 5(sp)
    c.li a1, 2
    c.j  .L3x_snd
1:
    addi a0, sp, 5
    lui  a1, V2_RAM_HI
    addi a1, a1, V2_VOL_L_TRIM_OFF
    c.li a2, 4
    jal  ra, v2_copy_bytes
    c.li a1, 5
    c.j  .L3x_snd

/* HID 0x3C (BT_CTRL, R/W) */
.globl v2_hid_3c_bt_ctrl
v2_hid_3c_bt_ctrl:
    c.jal .L3x_chk
    c.bnez a5, .L3c_g
    c.beqz a3, .L3c_gm
    c.addi a3, -1
    c.beqz a3, .L3c_pr
    c.addi a3, -1
    c.beqz a3, .L3c_pd
    c.addi a3, -1
    c.bnez a3, .Lv21_r
    /* sub_op=4: 一拖二 Labs [0x04, en, force_disable_ldac, persist?(默认1)] */
    c.li a3, 3
    bltu a4, a3, .Lv21_r
    c.li a2, 1                         /* 默认 persist=1 */
    c.li a3, 4
    bltu a4, a3, 1f
    lbu  a2, 7(s0)
1:
    c.mv a0, a1
    lbu  a1, 6(s0)
    jal  ra, v2_apply_bt_multipoint
    c.bnez a0, .Lv21_r
    jal  ra, v2_bt_disconnect_acl_safe /* F-01: 非 TWS MM3A 真实 ACL 断连 0x1005E3E6(0xFF) */
    c.j  .Lv21_r
.L3c_pr:
    c.addi a1, -1
    c.bnez a1, .Lv21_r
    jal  ra, v2_bt_enter_pairing_safe  /* FW-4 (E-28): 真配对入口（取代误调 HFP 0x1005CF2A 的 bt_send_msg(0x0C)） */
    c.j  .Lv21_r
.L3c_pd:
    c.addi a1, -1
    c.bnez a1, .Lv21_r
    jal  ra, v2_bt_clear_pdl_safe      /* F-06: 先断连活跃非 TWS ACL，再清 NVRAM Page 1 PDL */
    c.j  .Lv21_r
.L3c_gm:
    /* sub_op=1: 游戏低延迟 [0x01, en, persist?(默认0)] */
    c.li a3, 0                         /* 默认 persist=0 */
    c.li a2, 3
    bltu a4, a2, 2f
    lbu  a3, 6(s0)
2:
    c.mv a0, a1
    c.mv a1, a3
    jal  ra, v2_apply_bt_game_mode
    c.j  .Lv21_r

.L3c_g:
    c.beqz a3, 1f
    c.addi a3, -3
    c.bnez a3, .Lv21_r
    c.lui a5, 0x18
    lbu  a4, -0x1ac(a5)
    c.addi a4, -1
    snez a4, a4
    sb   a4, 5(sp)
    lui  a5, SYS_HI
    lbu  a4, LDAC_EN_LO(a5)
    sb   a4, 6(sp)
    c.li a1, 3
    c.j  .L3x_snd
1:
    jal  ra, v2_bt_game_get_live       /* H-2: BT 栈停止时读回 V2_RUN_BT_GAME，避免读回过时位 */
    sb   a0, 5(sp)
    jal  ra, stock_bt_latency_get
    sh   a0, 6(sp)
    c.li a1, 4
    c.j  .L3x_snd

/* B2 共享叶子助手（22 B）：a4=0x18000，仅改写 a4/t1，通过 jr t0 返回
 * 单连 (0x17E54==1) 保持 60/80 ms 原契约；一拖二 (0x17E54==2) 自动 +40 ms -> 100/120 ms。
 */
.globl v2_bt_low_lat_floor
v2_bt_low_lat_floor:
    lbu  t1, -0x1ac(a4)                /* t1 = *(u8*)0x17E54 (max_acl_link) */
    lhu  a4, -0x13c(a4)                /* a4 = *(u16*)0x17EC4 (60 ms) */
    addi t1, t1, -2
    bnez t1, 1f
    addi a4, a4, 40
1:
    jr   t0

/* ===== C23 专属：裸 P04 单声道写 + 非 TWS 真实 ACL 断连/PDL 清除/离线游戏模式读回 ===== */
.section .cave_c23_acm, "ax"

/* 裸写双箱 P04:0x20..0x2F (-3 dB 180° 反相单声道) 并归位 P00:00=0（零软静音/零嵌套锁，供 v2_pop_reapply_amp_state 复用） */
.globl v2_acm_write_mono_raw
v2_acm_write_mono_raw:
    jalr t0, tp, 0x60                  /* push ra, s0..s3 */
    li   s3, ACM_RIGHT_ADDR
    li   s0, ACM_MONO_POS_Q923
.Lmb_c:
    jal  ra, v2_acm_p4
    li   s1, 0x20
.Lmb_r:
    c.mv a1, s1
    c.mv a2, s0
    andi a4, s1, 8
    c.beqz a4, 1f
    neg  a2, s0
1:
    jal  ra, v2_acm_be32
    c.mv s1, a1
    c.andi a1, 0x10
    c.beqz a1, .Lmb_r
    jal  ra, v2_acm_p0
    c.addi s3, 4
    andi a4, s3, 8
    c.bnez a4, .Lmb_c
    jalr zero, tp, 0xb2

.section .cave_c23_bt, "ax"

/* GAIA F31 ACK 后派发：s0!=0 走真配对 (op 0x0C)，s0==0 落入 Classic ACL 断连 (op 0x0E SET) */
.globl v2_bt_post_gaia_s0
v2_bt_post_gaia_s0:
    c.bnez s0, v2_bt_enter_pairing_safe

/* F-01: 非 TWS MM3A (0x142A2==0) 真实 Classic ACL 断连助手（替代 TWS 专属空操作 0x1005E66C） */
.globl v2_bt_disconnect_acl_safe
v2_bt_disconnect_acl_safe:
    lui  a5, 0x40
    lbu  a5, 0x03e(a5)
    c.beqz a5, .Lbt_ret
    jalr t0, tp, 0x8c                  /* push ra */
    jal  ra, stock_bt_conn_state       /* 0x1005D9BE (bt_is_connected: status > 5) */
    c.beqz a0, .Lbt_pop_ret
    li   a0, 0xFF
    jal  ra, stock_bt_disconnect_acl   /* 0x1005E3E6(0xFF) -> 真发 0x010400FF 断开全部 Classic ACL */
    c.j  .Lbt_pop_ret

/* FW-4 (E-28): 真进入配对助手（H-2 栈停保护、置位 V2_RUN_BT_PAIR2、空闲槽位不断设备 1、满槽先断 Classic ACL 保活 BLE、再设 scan=3） */
.globl v2_bt_enter_pairing_safe
v2_bt_enter_pairing_safe:
    lui  a5, 0x40
    lbu  a5, 0x03e(a5)
    c.beqz a5, .Lbt_ret
    jalr t0, tp, 0x8c                  /* push ra */
    lui  a5, V2_RAM_HI
    lbu  a4, V2_VOL_EXT_FLAGS_OFF(a5)
    ori  a4, a4, V2_RUN_BT_PAIR2
    sb   a4, V2_VOL_EXT_FLAGS_OFF(a5)
    jal  ra, stock_bt_acl_count        /* 0x100561C2 */
    c.lui a5, 0x18
    lbu  a5, -0x1ac(a5)                /* *(u8*)0x17E54 (max_acl_links: 1 或 2) */
    bltu a0, a5, .Lbt_scan3_ret        /* 有空闲槽位 (0/1, 0/2, 1/2)：保留设备 1 不中断 */
    c.jal v2_bt_disconnect_acl_safe    /* 槽位已满 (1/1 或 2/2)：断开 Classic ACL，保持 BLE */
    c.j  .Lbt_scan3_ret

/* F-06: 非 TWS 清除 PDL 助手（先断活跃 Classic ACL，清除 V2_RUN_BT_PAIR2 防陈旧锁存，再清 NVRAM Page 1，BT 活跃时恢复 scan=3） */
.globl v2_bt_clear_pdl_safe
v2_bt_clear_pdl_safe:
    jalr t0, tp, 0x8c
    c.jal v2_bt_disconnect_acl_safe
    lui  a4, V2_RAM_HI
    lbu  a5, V2_VOL_EXT_FLAGS_OFF(a4)
    c.andi a5, ~V2_RUN_BT_PAIR2
    sb   a5, V2_VOL_EXT_FLAGS_OFF(a4)
    jal  ra, stock_bt_clear_pdl_nvram
    lui  a5, 0x40
    lbu  a5, 0x03e(a5)
    c.beqz a5, .Lbt_pop_ret
.Lbt_scan3_ret:
    c.li a0, 3
    jal  ra, stock_bt_set_scan
.Lbt_pop_ret:
    jalr zero, tp, 0xc2
.Lbt_ret:
    ret

/* FW-3 (E-28): 0x1005B1A0 Classic 扫描策略拦截（一次性 2nd-Device 配对可发现锁存） */
.globl v2_bt_scan_policy_hook
v2_bt_scan_policy_hook:
    lui  a4, V2_RAM_HI
    lbu  a5, V2_VOL_EXT_FLAGS_OFF(a4)
    c.bnez a0, 1f
    c.andi a5, ~V2_RUN_BT_PAIR2
    sb   a5, V2_VOL_EXT_FLAGS_OFF(a4)
    c.j  2f
1:
    c.andi a5, V2_RUN_BT_PAIR2
    c.beqz a5, 2f
    c.li a4, 2
    bne  a0, a4, 2f
    c.li a0, 3
2:
    j    stock_hci_set_scan_enable

/* H-2: BT 栈运行时读真 stock_bt_game_get，BT 栈关闭 (0x4003E==0) 时读会话运行态 V2_RUN_BT_GAME */
.globl v2_bt_game_get_live
v2_bt_game_get_live:
    lui  a5, 0x40
    lbu  a5, 0x03e(a5)
    c.bnez a5, 1f
    lui  a5, V2_RAM_HI
    lbu  a0, V2_VOL_EXT_FLAGS_OFF(a5)
    c.srli a0, 3
    c.andi a0, 1
    ret
1:
    j    stock_bt_game_get
#endif
