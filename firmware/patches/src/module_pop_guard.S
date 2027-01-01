/* MOONDROP MM3A 切模式防杂音软静音抑制、静音跳过播放空等与 BLE F23 USB RAM 保活
 * 洞位：
 *   - C18 (0x1001A6C4..0x1001A7FF, 316 B)：软静音斜坡状态机、acm_i2s_reinit 时序翻转、
 *     物理键去冗余、func_run_pre 用户静音跨模保护与 hw_spk_unmute 同步解静音
 *   - C19 (0x1002F628..0x1002F6FF, 216 B)：4 路模式 Exit/Enter 稳态包装、PROMPT_MUTE 跳过
 *     mp3_res_play 播放循环及 v2-full+ BLE F23 SET USB 易失 RAM 自动保活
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

.section .hook_01d73c, "ax"
    j    v2_i2s_exit_safe

.section .hook_01d9ec, "ax"
    jal  ra, v2_acm_soft_mute_delay

.section .hook_01da88, "ax"
    jal  ra, v2_acm_init_unmute_gate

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

.section .hook_01faa8, "ax"
    jal  ra, v2_pop_spdif_enter

.section .hook_01fac6, "ax"
    jal  ra, v2_pop_spdif_exit

.section .hook_01fca8, "ax"
    jal  ra, v2_pop_usb_enter

.section .hook_01fccc, "ax"
    jal  ra, v2_pop_usb_exit

.section .hook_0236de, "ax"
    j    v2_mp3_mute_skip

.section .hook_024742, "ax"
    jal  ra, v2_hw_unmute_sync_acm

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

/* acm_init_all 末尾解静音门控：若处于 reinit 或 AUX/SPDIF/USB 模式进入窗则暂缓解静音 */
.globl v2_acm_init_unmute_gate
v2_acm_init_unmute_gate:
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

/* i2s_exit thunk 钩子 (0x1001D73C)：硬杀 I2SCON0=0 前先完成软静音斜坡 */
.globl v2_i2s_exit_safe
v2_i2s_exit_safe:
    jalr t0, tp, 0x8c
    c.jal v2_acm_soft_mute_delay
    jal  ra, stock_i2s_exit
.Lc18_ret_ra:
    jalr zero, tp, 0xc2

/* stock_acm_i2s_reinit 钩子 (0x1001D6DA)：翻转顺序，I2S 重配与 15 ms 稳定后再解静音 */
.globl v2_acm_i2s_reinit_safe
v2_acm_i2s_reinit_safe:
    jalr t0, tp, 0x8c
    c.li a4, POP_DEFER_UNMUTE
    c.li a5, -1
    jal  t1, v2_pop_flags_mod_t1
    c.li a0, 16
    jal  ra, stock_acm_init_all
    c.jal .Lreinit_stock_i2s           /* 执行原厂 0x1001D6E2..0x1001D700 (含 I2S 重配与复位) */
    c.li a0, 15
    c.jal v2_pop_mdelay
    c.li a4, 0
    c.li a5, ~POP_DEFER_UNMUTE
    jal  t1, v2_pop_flags_mod_t1
    c.jal v2_acm_init_unmute_gate
    c.j  .Lc18_ret_ra

.Lreinit_stock_i2s:
    jalr t0, tp, 0x8c
    j    stock_acm_i2s_reinit_tail

/* 物理模式键钩子 (0x1001E326)：常态 (0x4E55A!=0) 跳过 300 ms 冗余初始化，仅软静音 */
.globl v2_btn_mode_acm_guard
v2_btn_mode_acm_guard:
    lui  a5, SYS_HI
    lbu  a4, AWAKE_LO(a5)
    c.bnez a4, .Lbtn_skip_init
    j    stock_acm_init_all
.Lbtn_skip_init:
    c.j  v2_acm_soft_mute_delay

/* func_run_pre 钩子 (0x1001E460)：不清除 0x4E575 bit1，维护模式切入延时门控并在进 MODE 6 时预静音 */
.globl v2_pop_run_pre_hook
v2_pop_run_pre_hook:
    lui  a5, SYS_HI
    lbu  a2, MODE_LO(a5)
    addi a4, a2, -6
    sltiu a4, a4, 4                    /* 1 iff sta ∈ {6(USB), 7(AUX), 8(COAX), 9(OPT)} */
    c.slli a4, 2                       /* bit2 = POP_ENTER_DEFER */
    c.li a5, ~POP_ENTER_DEFER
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
    c.jal v2_acm_init_unmute_gate
    c.j  .Lc18_ret_ra

/* ============================================================================
 * Cave C19 (0x1002F628..0x1002F6FF, 216 B)：4 路模式包装、静音跳播与 BLE USB 保活
 * ============================================================================ */
.section .cave_c19, "ax"

/* 4 路模式退出软静音包装 */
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
    c.j  .Lpop_settle_unmute

.globl v2_pop_usb_enter
v2_pop_usb_enter:
    jalr t0, tp, 0x8c
    jal  ra, stock_audio_i2s_reset
    c.li a0, 25
.Lpop_settle_unmute:
    jal  ra, v2_pop_mdelay
    c.li a4, 0
    c.li a5, ~POP_ENTER_DEFER
    jal  t1, v2_pop_flags_mod_t1
    jal  ra, v2_acm_unmute_guarded
.Lc19_ret_ra:
    jalr zero, tp, 0xc2

/* mp3_res_play 钩子 (0x100236DE)：PROMPT_MUTE(0x4E54C)!=0 时跳过播放循环直达 0x1002377A 状态恢复 */
.globl v2_mp3_mute_skip
v2_mp3_mute_skip:
    lbu  a5, 0x60(s0)
    c.bnez a5, .Lmp3_skip_loop
    j    stock_mp3_play_resume
.Lmp3_skip_loop:
    j    stock_mp3_play_restore

#ifdef V2_ENABLE_FULL
/* BLE F23 SET USB 自动置位易失 RAM V2_FLAG_USB_KEEPALIVE (0x0002BBE3 |= 0x20，0 Flash 写) */
.globl v2_f23_ble_usb_keepalive
v2_f23_ble_usb_keepalive:
    beqz s2, .Lf23_ka_done             /* 仅 BLE (s2 == 1) 置位；Classic SPP (s2 == 0) 不修改 */
    lbu  a3, 4(s0)                     /* 请求目标输入源：1 == USB */
    c.addi a3, -1
    c.bnez a3, .Lf23_ka_done
    lui  a3, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a3)
    ori  a4, a4, V2_FLAG_USB_KEEPALIVE
    sb   a4, V2_CFG_FLAGS_OFF(a3)
.Lf23_ka_done:
    c.addi16sp sp, 16
    j    stock_gaia_done
#endif
