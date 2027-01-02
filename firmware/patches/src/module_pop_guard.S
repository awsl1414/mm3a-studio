/* MOONDROP MM3A 全通路零爆音软静音抑制、跨采样率热切保护、静音跳播与 BLE F23 USB RAM 保活
 * 洞位：
 *   - C18 (0x1001A6C4..0x1001A7FF, 316 B)：软静音斜坡幂等状态机、acm_i2s_reinit 时序翻转、
 *     物理键去冗余、func_run_pre 用户静音跨模保护与 hw_spk_unmute 同步解静音
 *   - C19 (0x1002F628..0x1002F6FF, 216 B)：4 路模式 Exit/Enter 稳态包装、PROMPT_MUTE 跳过
 *     mp3_res_play 播放循环、v2-full+ BLE F23 SET USB RAM 保活及 ACM Page-0/Page-4 切换助手
 *   - C20 (0x10023CBC..0x10023DF3, 312 B)：嵌套 POP_DEFER_UNMUTE 所有权原语、0x10027022 实时
 *     跨/同族采样率热切防爆音、MSG 0x793 (0x1001E1DC) 纵深防护、acm_i2s_reinit_if_dirty (0x1001D704)
 *     原子保护、USB 400 ms 枚举后解静音及 v2-full+ 平衡/单声道静音窗恢复
 * 安全红线：
 *   - 双片 ACM8625S (0x58/0x5C) 仅写 P00:00 与 P00:04 (0x0F/0x0E/0x03)，0 字节触碰分频/相位/DRC
 *   - 易失状态独立存放于 0x0002BBDF，0 污染 sys_cb.mute (0x4E575 bit1) 与 UAC_MUTE (0x6200C)
 *   - 全部延时经 stock_rt_thread_mdelay (0x00026FE0) 让出调度，绝不阻塞 BLE "bts" 线程
 */
#include "v2_common.inc"

/* ===== 4 处单字节初始化表末修正（P00:04: 0x03 Play -> 0x0E MUTE|Hi-Z）===== */
.section .hook_08fb35, "a"
    .byte 0x0E
.section .hook_0909a1, "a"
    .byte 0x0E
.section .hook_09180d, "a"
    .byte 0x0E
.section .hook_092679, "a"
    .byte 0x0E

/* ===== 底层 I2S / ACM8625S 核心时序修正钩子 ===== */
.section .hook_01d6da, "ax"
    j    v2_acm_i2s_reinit_safe

/* 替换 0x1001D6FC (原厂 stock_audio_i2s_reset 硬编码 dac_spr_set(0)=48kHz)：保留当前 SYS+0x52 时钟与 0x142FC */
.section .hook_01d6fc, "ax"
    j    v2_audio_i2s_reset_preserve_sr

.section .hook_01d704, "ax"
    j    v2_pop_reinit_if_dirty

.section .hook_01d73c, "ax"
    j    v2_i2s_exit_safe

.section .hook_01d9ec, "ax"
    jal  ra, v2_acm_soft_mute_delay

.section .hook_01da88, "ax"
    jal  ra, v2_acm_init_unmute_gate

.section .hook_01e1dc, "ax"
    jal  ra, v2_pop_msg793_safe

/* ===== 物理键去冗余 + 跨模式用户静音保护 + 4 路 Exit/Enter 精准外包 ===== */
.section .hook_01e326, "ax"
    jal  ra, v2_btn_mode_acm_guard

.section .hook_01e460, "ax"
    jal  ra, v2_pop_run_pre_hook

.section .hook_01e5fa, "ax"
    jal  ra, v2_pop_aux_enter

.section .hook_01e606, "ax"
    jal  ra, v2_pop_aux_exit

.section .hook_01ec50, "ax"
    jal  ra, v2_pop_bt_exit

.section .hook_01fa00, "ax"
    jal  ra, v2_pop_spdif_exit

.section .hook_01faa8, "ax"
    jal  ra, v2_pop_spdif_enter

.section .hook_01fac6, "ax"
    jal  ra, v2_pop_spdif_exit

/* 替换 0x1001FCB6..0x1001FCBD (auipc+jalr rt_thread_mdelay(400), 8 B)：枚举 400 ms 后才解静音 */
.section .hook_01fcb6, "ax"
    jal  ra, v2_pop_usb_enter
    c.nop
    c.nop

.section .hook_01fccc, "ax"
    jal  ra, v2_pop_usb_exit

.section .hook_0236d6, "ax"
    j    v2_mp3_prompt_guard

.section .hook_024742, "ax"
    jal  ra, v2_hw_unmute_sync_acm

.section .hook_02474a, "ax"
    j    v2_global_unmute_hook

.section .hook_027022, "ax"
    j    v2_pop_sr_set

/* ============================================================================
 * Cave C18 (0x1001A6C4..0x1001A7FF, 316 B)：防爆音核心状态机与底层钩子
 * ============================================================================ */
.section .cave_c18, "ax"

/* 公共让出调度毫秒延时尾调助手（RAM 0x00026FE0 = 0x27000 - 0x20） */
.globl v2_pop_mdelay
v2_pop_mdelay:
    lui  t0, 0x27
    jalr zero, t0, -0x20

/* 易失状态字节 0x0002BBDF 读/改写叶子助手（通过 t1 链接，不触碰 sp/a0..a2） */
.globl v2_pop_flags_get_t1
v2_pop_flags_get_t1:
    lui  t0, V2_RAM_HI
    lbu  a3, V2_POP_FLAGS_OFF(t0)
    jr   t1

/* *(u8*)0x0002BBDF = (*(u8*)0x0002BBDF & a5) | a4，返回新值至 a3 */
.globl v2_pop_flags_mod_t1
v2_pop_flags_mod_t1:
    lui  t0, V2_RAM_HI
    lbu  a3, V2_POP_FLAGS_OFF(t0)
    c.and a3, a5
    c.or  a3, a4
    sb   a3, V2_POP_FLAGS_OFF(t0)
    jr   t1

/* 双片 ACM8625S 幂等软静音斜坡：P00:04 = 0x0F (Play 软静音) -> mdelay(15) -> 0x0E (MUTE|Hi-Z) */
.globl v2_acm_soft_mute_delay
v2_acm_soft_mute_delay:
    jal  t1, v2_pop_flags_get_t1
    c.andi a3, POP_ACM_MUTED
    c.bnez a3, .Lc18_ret
    jalr t0, tp, 0x84                  /* push ra, s0 */
    li   s0, ACM_RIGHT_ADDR            /* 0x58 -> 0x5C（0x58/0x5C bit3==1, 0x60 bit3==0） */
.Lsm_chip_loop:
    c.mv a0, s0
    c.li a1, 0
    c.li a2, 0
    jal  ra, stock_acm_i2c_write_reg   /* P00:00 = 0 */
    c.mv a0, s0
    c.li a1, 4
    c.li a2, 0x0F                      /* P00:04 = 0x0F (MUTE_L | MUTE_R | Play) */
    jal  ra, stock_acm_i2c_write_reg
    c.addi s0, 4
    andi a4, s0, 8
    c.bnez a4, .Lsm_chip_loop
    c.li a0, 15
    c.jal v2_pop_mdelay
    jal  ra, stock_acm_mute            /* 双片写 P00:04 = 0x0E (MUTE_L | MUTE_R | Hi-Z) */
    c.li a4, POP_ACM_MUTED
    c.li a5, -1
    jal  t1, v2_pop_flags_mod_t1
    jalr zero, tp, 0xbe                /* pop ra, s0, ret */

/* acm_init_all 末尾解静音门控 (0x1001DA88)：
 * 全 6 路 stock_acm_init_all 调用点自动在静音窗内重放平衡/单声道 (v2-full+) 并归位双片 P00:00=0 (MED-05)，
 * 随后按 POP_DEFER_UNMUTE | POP_ENTER_DEFER 及用户静音位受控解静音。
 */
.globl v2_acm_init_unmute_gate
v2_acm_init_unmute_gate:
    jalr t0, tp, 0x8c                  /* push ra */
#ifdef V2_ENABLE_FULL
    jal  ra, v2_pop_reapply_amp_state
#endif
    jal  ra, v2_acm_restore_p0_both
    jal  ra, v2_acm_unmute_if_unlocked
    jalr zero, tp, 0xc2

/* 纯门控解静音（不重放平衡/单声道，供 v2_pop_defer_exit 与 v2_hw_unmute_sync_acm 调用） */
.globl v2_acm_unmute_if_unlocked
v2_acm_unmute_if_unlocked:
    jal  t1, v2_pop_flags_get_t1
    c.andi a3, (POP_DEFER_UNMUTE | POP_ENTER_DEFER)
    c.bnez a3, .Lc18_ret
    /* fallthrough -> v2_acm_unmute_guarded */

/* 受用户手动静音 (0x4E575 bit1) 保护的解静音：静音态保持 0x0E 与 POP_ACM_MUTED=1 */
.globl v2_acm_unmute_guarded
v2_acm_unmute_guarded:
    lui  a5, SYS_HI
    lbu  a4, SYS_FLAGS_LO(a5)
    c.andi a4, SYS_MUTE_BIT
    c.bnez a4, .Lc18_ret
    c.li a4, 0
    c.li a5, ~POP_ACM_MUTED
    jal  t1, v2_pop_flags_mod_t1
    j    stock_acm_unmute              /* 双片写 P00:04 = 0x03 (Play) */

.Lc18_ret:
    ret

/* stock_acm_i2s_reinit 钩子 (0x1001D6DA)：翻转顺序并支持嵌套 POP_DEFER_UNMUTE 所有权 */
.globl v2_acm_i2s_reinit_safe
v2_acm_i2s_reinit_safe:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    jal  t1, v2_pop_defer_enter_t1
    c.mv s0, a3                        /* s0 = 外层是否已持锁 POP_DEFER_UNMUTE */
    c.li a0, 16
    jal  ra, stock_acm_init_all
    c.jal .Lreinit_stock_i2s           /* 执行原厂 0x1001D6E2..0x1001D6FB + .hook_01d6fc 保留采样率复位 */
    j    v2_pop_mdelay15_exit_s0       /* 复用 C20：mdelay(15) + 最外层 v2_pop_defer_exit(s0) + pop ra,s0 */

.Lreinit_stock_i2s:
    jalr t0, tp, 0x8c
    j    stock_acm_i2s_reinit_tail

/* 替换 0x1001D6FC (tail-call 继承 .Lreinit_stock_i2s 的 tp+0x8c 栈帧)：
 * 按当前 SYS+0x52 (0x4E53E) 恢复 DAC/I2S 时钟，保留 48k/96k/192k/176.4k 及 44.1k/88.2k 0x4E592，不抹除 0x142FC */
.globl v2_audio_i2s_reset_preserve_sr
v2_audio_i2s_reset_preserve_sr:
    c.li a0, 1                         /* 2 B */
    jal  ra, stock_dac_clk_en          /* 4 B: 0x10028A30(1) */
    lui  a5, SYS_HI                    /* 4 B */
    lbu  a0, SAMPLE_RATE_LO(a5)        /* 4 B: a0 = *(u8*)0x4E53E (SYS+0x52) */
    jal  ra, stock_dac_spr_set         /* 4 B: 0x10027022(cur_sr) -> 恢复 0x118 & 0x504 */
    c.j  .Lc18_ret_ra                  /* 2 B: jalr zero, tp, 0xc2 (pop ra, ret) */

/* 物理模式键钩子 (0x1001E326)：常态 (0x4E55A!=0) 跳过 300 ms 冗余初始化，仅软静音 */
.globl v2_btn_mode_acm_guard
v2_btn_mode_acm_guard:
    lui  a5, SYS_HI
    lbu  a4, AWAKE_LO(a5)
    c.bnez a4, .Lbtn_skip_init
    j    stock_acm_init_all
.Lbtn_skip_init:
    c.j  v2_acm_soft_mute_delay

/* func_run_pre 钩子 (0x1001E460)：不清除 0x4E575 bit1，维护模式切入延时门控、非 USB 模式清除 POP_BLE_USB_KA_TMP (H-1) 并在进 MODE 6 时预静音 */
.globl v2_pop_run_pre_hook
v2_pop_run_pre_hook:
    lui  a5, SYS_HI
    lbu  a2, MODE_LO(a5)
    addi a4, a2, -6
    sltiu a4, a4, 4                    /* 1 iff sta ∈ {6(USB), 7(AUX), 8(COAX), 9(OPT)} */
    c.slli a4, 2                       /* bit2 = POP_ENTER_DEFER */
    c.li a5, ~(POP_ENTER_DEFER | POP_BLE_USB_KA_TMP)
    addi a3, a2, -6
    c.beqz a3, 1f
    c.addi a3, -13
    c.bnez a3, 2f
1:
    c.li a5, ~POP_ENTER_DEFER          /* 仅 MODE ∈ {6, 19} 保留 POP_BLE_USB_KA_TMP，退出 MODE 19/提前退出 MODE 6 均自动清除 */
2:
    jal  t1, v2_pop_flags_mod_t1
    c.addi a2, -6
    c.bnez a2, .Lc18_ret
    c.j  v2_acm_soft_mute_delay        /* 覆盖 MODE 19 -> 6 跳过 mp3_res_play 路径的 UAC 启动前静音 */

/* hw_spk_unmute 钩子 (0x10024742)：解除手动静音时若 ACM8625S 仍静音则同步恢复出声 */
.globl v2_hw_unmute_sync_acm
v2_hw_unmute_sync_acm:
    jalr t0, tp, 0x8c
    jal  ra, stock_dac_dvol
    jal  t1, v2_pop_flags_get_t1
    c.andi a3, POP_ACM_MUTED
    c.beqz a3, .Lc18_ret_ra
    c.jal v2_acm_unmute_if_unlocked
.Lc18_ret_ra:
    jalr zero, tp, 0xc2

/* ============================================================================
 * Cave C19 (0x1002F628..0x1002F6FF, 216 B)：4 路模式退出/切入软静音包装与共享 PEQ 校验
 * ============================================================================ */
.section .cave_c19, "ax"

/* 4 路模式退出软静音包装（POP_BLE_USB_KA_TMP 统一由 v2_pop_run_pre_hook 在非 USB 模式清除，修 H-1） */
.globl v2_pop_usb_exit
v2_pop_usb_exit:
    jalr t0, tp, 0x8c
    jal  ra, v2_acm_soft_mute_delay
    jal  ra, stock_usb_uac_stop
    c.j  .Lc19_ret_ra

.globl v2_pop_aux_exit
v2_pop_aux_exit:
    jalr t0, tp, 0x8c
    jal  ra, v2_acm_soft_mute_delay
    jal  ra, stock_aux_get_ch          /* 必须保留返回值 a0 供 0x1001E610 使用 */
    c.j  .Lc19_ret_ra

.globl v2_pop_spdif_exit
v2_pop_spdif_exit:
    jalr t0, tp, 0x8c
    jal  ra, v2_acm_soft_mute_delay
    jal  ra, stock_spdif_exit_hw
    c.j  .Lc19_ret_ra

.globl v2_pop_bt_exit
v2_pop_bt_exit:
    jalr t0, tp, 0x8c
    jal  ra, v2_acm_soft_mute_delay
    c.li a0, 0
    jal  ra, stock_dac_dvol
    c.j  .Lc19_ret_ra

/* 3 路模式切入硬件稳态延时与受控解静音包装 */
.globl v2_pop_aux_enter
v2_pop_aux_enter:
    jalr t0, tp, 0x8c
    jal  ra, stock_aux_adc_enable      /* 透传 a0/a1/a2 开启模拟 ADC */
    li   a0, 40
    c.j  .Lpop_settle_unmute

.globl v2_pop_spdif_enter
v2_pop_spdif_enter:
    jalr t0, tp, 0x8c
    jal  ra, stock_spdif_rx_enable
    c.li a0, 30
.Lpop_settle_unmute:
    jal  ra, v2_pop_mdelay
    c.li a4, 0
    c.li a5, ~POP_ENTER_DEFER
    jal  t1, v2_pop_flags_mod_t1
    jal  ra, v2_acm_unmute_guarded
.Lc19_ret_ra:
    jalr zero, tp, 0xc2

/* i2s_exit thunk 钩子 (0x1001D73C)：硬杀 I2SCON0=0 前先完成软静音斜坡（全三档共享，落 C24 释放 C21 余量） */
.section .cave_c24, "ax"
.globl v2_i2s_exit_safe
v2_i2s_exit_safe:
    jalr t0, tp, 0x8c
    jal  ra, v2_acm_soft_mute_delay
    jal  ra, stock_i2s_exit
    jalr zero, tp, 0xc2

/* ============================================================================
 * Cave C22 (0x10019500..0x100195FF, 256 B，全三档共享)：
 * PROMPT_MUTE 前置守卫+提示音 0..16->0..100 缩放与解静音、全局 0x1002474A 解静音同步、ACM P00:00 卫生恢复
 * ============================================================================ */
.section .cave_c22, "ax"

/* mp3_res_play 前置钩子 (0x100236D6，早于 0x4E550 检查)：
 * 1) PROMPT_MUTE (0x4E54C) != 0 -> 立即跳 0x1002377A 跳过播放循环，绝不被 0x4E550==0 绕过清零 (HIGH-05)
 * 2) PROMPT_MUTE == 0 -> 取 0..16 提示音音量并缩放到 0..100 (CRIT-03a)，并解除 ACM 静音确保提示音可听 (CRIT-03b)
 */
.globl v2_mp3_prompt_guard
v2_mp3_prompt_guard:
    lbu  a5, 0x60(s0)                  /* *(u8*)0x4E54C (PROMPT_MUTE) */
    c.bnez a5, .Lmp3_skip_loop
    lbu  a5, 0x64(s0)                  /* *(u8*)0x4E550 (prompt init flag) */
    c.beqz a5, 1f
    lbu  a0, 0x62(s0)                  /* *(u8*)0x4E54E (0..16) */
    c.j  2f
1:
    c.li a5, 0x10
    sh   a5, 0x62(s0)
    lui  a5, 0x40
    lbu  a0, 0x2ba(a5)                 /* xcfg warning_volume (0..16) */
2:
    jal  ra, v2_vol_scale16_to_100
    c.addi sp, -16
    c.swsp a0, 0(sp)
    jal  ra, v2_acm_unmute_guarded     /* CRIT-03b: 非手动静音态下恢复 ACM Play 播放提示音 */
    c.lwsp a0, 0(sp)
    c.addi16sp sp, 16
    j    stock_mp3_play_vol_set        /* 0x100236EA -> FUN_ram_00024648(scaled_vol) */
.Lmp3_skip_loop:
    j    stock_mp3_play_restore

/* 全局 FUN_ram_1002474a 钩子 (0x1002474A，HIGH-04)：BT/SPDIF 解静音路径统一走 stock_uac_mute(0) 同步 0x6200C/0x4E56D/ACM */
.globl v2_global_unmute_hook
v2_global_unmute_hook:
    lui  a5, SYS_HI
    lbu  a4, SYS_FLAGS_LO(a5)
    c.andi a4, SYS_MUTE_BIT
    c.beqz a4, 1f
    c.li a0, 0
    lui  a5, 0x62
    sb   a0, 0x00c(a5)
    j    stock_uac_mute
1:
    ret

/* 双片 ACM8625S Page-0 卫生恢复 (MED-05)：保证 stock_acm_init_all 任何退出路径均归位 P00:00=0（落 C24 保持 C22/C24 均 >= 14 B 余量） */
.section .cave_c24, "ax"
.globl v2_acm_restore_p0_both
v2_acm_restore_p0_both:
    jalr t0, tp, 0x8c
    li   a0, ACM_RIGHT_ADDR
    c.li a1, 0
    c.li a2, 0
    jal  ra, stock_acm_i2c_write_reg
    li   a0, ACM_LEFT_ADDR
    c.li a1, 0
    c.li a2, 0
    jal  ra, stock_acm_i2c_write_reg
    jalr zero, tp, 0xc2

#ifdef V2_ENABLE_FULL
.section .cave_c11_acm, "ax"
/* ACM8625S Page 00 / Page 04 切换助手（s3=chip，确保每次 P04 写完必归位 P00:00=0） */
.globl v2_acm_p0
v2_acm_p0:
    c.li a2, 0
    c.j  .Lacm_set_page
.globl v2_acm_p4
v2_acm_p4:
    c.li a2, 4
.Lacm_set_page:
    c.mv a0, s3
    c.li a1, 0
    j    stock_acm_i2c_write_reg

.section .cave_c12_led, "ax"
/* BLE F23 SET USB 自动置位独立易失 RAM POP_BLE_USB_KA_TMP (0x0002BBDF |= 0x08，落 C12 令 C6/C12 均 >= 12 B 余量) */
.globl v2_f23_ble_usb_keepalive
v2_f23_ble_usb_keepalive:
    beqz s2, .Lf23_ka_done             /* 仅 BLE (s2 == 1) 置位；Classic SPP (s2 == 0) 不修改 */
    lbu  a3, 4(s0)                     /* 请求目标输入源：1 == USB */
    c.addi a3, -1
    c.bnez a3, .Lf23_ka_done
    c.li a4, POP_BLE_USB_KA_TMP
    c.li a5, -1
    jal  t1, v2_pop_flags_mod_t1
.Lf23_ka_done:
    c.addi16sp sp, 16
    j    stock_gaia_done
#endif

/* ============================================================================
 * Cave C20 (0x10023CBC..0x10023DF3, 312 B)：嵌套所有权原语、跨线程零 I2C 采样率热切、
 * MSG 0x793 纵深保护（含 48k<->96k/192k PEQ 系数重算）、acm_i2s_reinit_if_dirty 与 USB 枚举解静音
 * ============================================================================ */
.section .cave_c20, "ax"

/* 嵌套 POP_DEFER_UNMUTE 获取（经 t1 链接，保留 a0..a2）：返回 a3 = 旧 bit0 (0=本帧为最外层) */
.globl v2_pop_defer_enter_t1
v2_pop_defer_enter_t1:
    lui  t0, V2_RAM_HI
    lbu  a4, V2_POP_FLAGS_OFF(t0)
    andi a3, a4, POP_DEFER_UNMUTE
    ori  a4, a4, POP_DEFER_UNMUTE
    sb   a4, V2_POP_FLAGS_OFF(t0)
    jr   t1

/* 嵌套 POP_DEFER_UNMUTE 释放（a0=prev_defer）：仅最外层清 bit0 并受控解静音 */
.globl v2_pop_defer_exit
v2_pop_defer_exit:
    c.bnez a0, .Lc20_ret
    c.li a4, 0
    c.li a5, ~POP_DEFER_UNMUTE
    jal  t1, v2_pop_flags_mod_t1
    j    v2_acm_unmute_if_unlocked
.Lc20_ret:
    ret

/* 采样率变化后若 EQ_ACTIVE==0x3F 则重算全段 HiFi4 Biquad 系数（HIGH-01 Defect A） */
.Lpeq_reapply_if_custom:
    lui  a5, SYS_HI
    lbu  a0, EQ_ACTIVE_LO(a5)
    addi a4, a0, -0x3F
    c.bnez a4, .Lc20_ret
    j    stock_eq_apply

/* USB 400 ms 枚举后解静音钩子 (0x1001FCB6, a0=400)：枚举窗全程静音，解静音前强制对齐 SYS+0x52 == SYS+0x53 */
.globl v2_pop_usb_enter
v2_pop_usb_enter:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    jal  ra, v2_pop_mdelay             /* 执行原厂 rt_thread_mdelay(400)，期间保持 0x0E 静音 */
    jal  t1, v2_pop_defer_enter_t1
    c.mv s0, a3                        /* s0 = prev_defer */
    lui  a5, SYS_HI
    lbu  a4, SAMPLE_RATE_LO(a5)        /* SYS+0x52 */
    lbu  a3, SAMPLE_RATE_PREV_LO(a5)   /* SYS+0x53 */
    beq  a4, a3, 1f
    c.li a0, 16
    jal  ra, stock_acm_init_all        /* 静音窗内同步 SYS+0x53、重载功放表并自动重放平衡/单声道 */
    c.jal .Lpeq_reapply_if_custom
1:
    c.li a0, 25
    jal  ra, v2_pop_mdelay
    c.li a4, 0
    c.li a5, ~POP_ENTER_DEFER
    jal  t1, v2_pop_flags_mod_t1
    c.j  .Lpop_exit_s0

/* 实时采样率切换钩子 (0x10027022，CRIT-01 + CRIT-02 修复)：
 * - 绝不在 usb/music/bts 线程执行位操作 I2C 或改写 0x2BBDF（消除跨线程 I2C 竞态与 300 ms 阻塞）
 * - 绝不在模式退出 (POP_ACM_MUTED==1) 期间误解静音 ACM8625S（消除 AUX/SPDIF/USB 退出爆音泄漏）
 * - 播放态 (POP_ACM_MUTED==0) 发生采样率变化时同步 SYS+0x53 并立即 rom_msg_enqueue(0x793)，由 main 线程 <1 ms 单线程安全重载功放+重算 PEQ
 */
.globl v2_pop_sr_set
v2_pop_sr_set:
    jalr t0, tp, 0x6e                  /* push ra, s0, s1, s2 */
    c.mv s0, a0                        /* s0 = 请求采样率码 */
    lui  a5, SYS_HI
    lbu  s1, SAMPLE_RATE_LO(a5)        /* s1 = 切前 SYS+0x52 */
    lbu  s2, 0x58e(a5)                 /* s2 = 切前数字 DAC 增益 0x4E58E */
    c.li a0, 0
    jal  ra, stock_dac_dvol            /* 纯 RAM 数字 DAC 静音（零 I2C、零阻塞） */
    c.mv a0, s0
    c.jal .Lsr_call_stock              /* 执行原厂 0x10027026..0x100270E8（含 ROM 0xE034C & 写 SYS+0x52） */
    c.mv a0, s2
    jal  ra, stock_dac_dvol            /* 恢复数字 DAC 增益 */
    jal  t1, v2_pop_flags_get_t1
    c.andi a3, POP_ACM_MUTED
    c.bnez a3, .Lsr_ret                /* 模式退出/静音态/外层 reinit 内：保持静音、零 I2C、零误投递 0x793 */
    lui  a5, SYS_HI
    lbu  a4, SAMPLE_RATE_LO(a5)        /* 新 SYS+0x52 */
    sb   a4, SAMPLE_RATE_PREV_LO(a5)   /* 同步 SYS+0x53 避免 1 s 定时器重复触发 */
    beq  a4, s1, .Lsr_ret              /* 同速率 (含 44.1k<->48k->0x00, 88.2k<->96k->0x0A)：直接返回 */
    addi a0, zero, 0x793
    jalr ra, tp, -0x74c                /* rom_msg_enqueue(0x793) @ 0x000840B4（RTOS 线程安全） */
.Lsr_ret:
    jalr zero, tp, 0xb6                /* pop ra, s0, s1, s2, ret */

.Lsr_call_stock:
    jalr t0, tp, 0x84                  /* push ra, s0（精确匹配原厂 0x10027022 序言） */
    j    stock_dac_spr_set_body        /* 0x10027026..0x100270E8（末尾 pop ra, s0 返回） */

/* MSG 0x793 入口 (0x1001E1DC)：单线程安全重载双片 ACM8625S + 重算 18 段 PEQ 系数 (HIGH-01) */
.globl v2_pop_msg793_safe
v2_pop_msg793_safe:
    jalr t0, tp, 0x8c
    lui  a5, SYS_HI
    lbu  a4, SAMPLE_RATE_LO(a5)
    sb   a4, SAMPLE_RATE_PREV_LO(a5)   /* 同步 SYS+0x53，确保直接触发 0x793 时不再滞后 */
    c.jal v2_acm_reload_safe
    c.jal .Lpeq_reapply_if_custom
    jalr zero, tp, 0xc2

/* 仅重载双片 ACM8625S（平衡/单声道由 v2_acm_init_unmute_gate 自动重放，零触碰 I2S/时钟/SYS+0x52） */
.globl v2_acm_reload_safe
v2_acm_reload_safe:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    jal  t1, v2_pop_defer_enter_t1
    c.mv s0, a3                        /* s0 = prev_defer */
    jal  ra, v2_acm_soft_mute_delay
    c.li a0, 16
    jal  ra, stock_acm_init_all
.globl v2_pop_mdelay15_exit_s0
v2_pop_mdelay15_exit_s0:
    c.li a0, 15
    jal  ra, v2_pop_mdelay
.Lpop_exit_s0:
    c.mv a0, s0
    c.jal v2_pop_defer_exit
    jalr zero, tp, 0xbe                /* pop ra, s0, ret */

/* acm_i2s_reinit_if_dirty 钩子 (0x1001D704)：脏标志置位时持锁 POP_DEFER_UNMUTE 贯穿 I2S 重配、保留 96k/192k 时钟 (HIGH-06) 与 15 ms 稳态 */
.globl v2_pop_reinit_if_dirty
v2_pop_reinit_if_dirty:
    lui  a5, SYS_HI
    lbu  a4, ACM_DIRTY_LO(a5)          /* *(u8*)0x4E569 */
    c.beqz a4, .Lc20_ret
    jalr t0, tp, 0x84                  /* push ra, s0 */
    sb   zero, ACM_DIRTY_LO(a5)
    jal  t1, v2_pop_defer_enter_t1
    c.mv s0, a3                        /* s0 = prev_defer */
    c.li a0, 16
    jal  ra, stock_acm_init_all
    c.jal .Ldirty_stock_tail           /* 执行原厂 0x1001D71E..0x1001D738 (含 i2s_cfg_init) */
    c.jal .Ldirty_preserve_sr          /* HIGH-06: 按 SYS+0x52 恢复 96k/192k I2S 时钟 */
    c.j  v2_pop_mdelay15_exit_s0

.Ldirty_stock_tail:
    jalr t0, tp, 0x8c
    j    stock_acm_dirty_tail          /* 0x1001D71E */

.Ldirty_preserve_sr:
    jalr t0, tp, 0x8c
    j    v2_audio_i2s_reset_preserve_sr

#ifdef V2_ENABLE_FULL
.section .cave_c22_full, "ax"
/* 静音窗内无爆音恢复 L/R 平衡与单声道下混（由 v2_acm_init_unmute_gate 自动调用，裸写 P04 零嵌套软静音/延时；移入 C22 释放 C23 余量） */
.globl v2_pop_reapply_amp_state
v2_pop_reapply_amp_state:
    jalr t0, tp, 0x8c                  /* push ra */
    jal  ra, v2_acm_reapply_balance
    lui  a5, V2_RAM_HI
    lbu  a0, V2_VOL_MONO_EN_OFF(a5)
    c.beqz a0, 1f
    jal  ra, v2_acm_write_mono_raw
1:
    jalr zero, tp, 0xc2                /* pop ra, ret */
#endif
