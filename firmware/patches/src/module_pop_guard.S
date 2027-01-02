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

.section .hook_0236de, "ax"
    j    v2_mp3_mute_skip

.section .hook_024742, "ax"
    jal  ra, v2_hw_unmute_sync_acm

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
.Lc18_ret_ra:
    jalr zero, tp, 0xc2

/* ============================================================================
 * Cave C19 (0x1002F628..0x1002F6FF, 216 B)：4 路模式包装、静音跳播与共享 PEQ 校验
 * ============================================================================ */
.section .cave_c19, "ax"

/* 4 路模式退出软静音包装（USB 退出时同步清除易失 POP_BLE_USB_KA_TMP，防止单次 BLE 切 USB 永久锁死保活，M-1） */
.globl v2_pop_usb_exit
v2_pop_usb_exit:
    jalr t0, tp, 0x8c
    c.li a4, 0
    c.li a5, ~POP_BLE_USB_KA_TMP
    jal  t1, v2_pop_flags_mod_t1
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

/* mp3_res_play 钩子 (0x100236DE)：PROMPT_MUTE(0x4E54C)!=0 时跳过播放循环直达 0x1002377A 状态恢复 */
.globl v2_mp3_mute_skip
v2_mp3_mute_skip:
    lbu  a5, 0x60(s0)
    c.bnez a5, .Lmp3_skip_loop
    j    stock_mp3_play_resume
.Lmp3_skip_loop:
    j    stock_mp3_play_restore

/* i2s_exit thunk 钩子 (0x1001D73C)：硬杀 I2SCON0=0 前先完成软静音斜坡（全三档共享，落 C21 尾部） */
.section .cave_c21_shared, "ax"
.globl v2_i2s_exit_safe
v2_i2s_exit_safe:
    jalr t0, tp, 0x8c
    jal  ra, v2_acm_soft_mute_delay
    jal  ra, stock_i2s_exit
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

.section .cave_c20_full, "ax"
/* BLE F23 SET USB 自动置位独立易失 RAM POP_BLE_USB_KA_TMP (0x0002BBDF |= 0x08，绝不污染 0x2BBE3 持久镜像) */
.globl v2_f23_ble_usb_keepalive
v2_f23_ble_usb_keepalive:
    beqz s2, .Lf23_ka_done             /* 仅 BLE (s2 == 1) 置位；Classic SPP (s2 == 0) 不修改 */
    lbu  a3, 4(s0)                     /* 请求目标输入源：1 == USB */
    c.addi a3, -1
    c.bnez a3, .Lf23_ka_done
    lui  a3, V2_RAM_HI
    lbu  a4, V2_POP_FLAGS_OFF(a3)
    ori  a4, a4, POP_BLE_USB_KA_TMP
    sb   a4, V2_POP_FLAGS_OFF(a3)
.Lf23_ka_done:
    c.addi16sp sp, 16
    j    stock_gaia_done
#endif

/* ============================================================================
 * Cave C20 (0x10023CBC..0x10023DF3, 312 B)：嵌套所有权原语、跨采样率热切、
 * MSG 0x793 纵深保护、acm_i2s_reinit_if_dirty 与 USB 400 ms 枚举后解静音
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
    j    v2_acm_init_unmute_gate
.Lc20_ret:
    ret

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
    jal  ra, stock_acm_init_all        /* 静音窗内同步 SYS+0x53 并重载匹配 48k/96k 功放表 */
#ifdef V2_ENABLE_FULL
    c.jal v2_pop_reapply_amp_state
#endif
1:
    c.li a0, 25
    jal  ra, v2_pop_mdelay
    c.li a4, 0
    c.li a5, ~POP_ENTER_DEFER
    jal  t1, v2_pop_flags_mod_t1
    c.j  .Lpop_exit_s0

/* 实时采样率切换钩子 (0x10027022)：ROM dac_spr_set 前软静音，跨族重载功放，同族仅同步 SYS+0x53 + 15 ms PLL 稳态 */
.globl v2_pop_sr_set
v2_pop_sr_set:
    jalr t0, tp, 0x6e                  /* push ra, s0, s1, s2 */
    c.mv s0, a0                        /* s0 = 请求采样率码 */
    jal  t1, v2_pop_defer_enter_t1
    c.mv s1, a3                        /* s1 = prev_defer */
    lui  a5, SYS_HI
    lbu  a4, SAMPLE_RATE_PREV_LO(a5)   /* 切前 SYS+0x53 */
    c.addi a4, -0x0A
    seqz s2, a4                        /* s2 = (old_sys53 == 0x0A ? 1 : 0)，对齐 stock_acm_init_all 族界 */
    jal  ra, v2_acm_soft_mute_delay    /* 幂等软静音（已静音 0 ms 跳过） */
    c.mv a0, s0
    c.jal .Lsr_call_stock              /* 执行原厂 0x10027026..0x100270E8（含 ROM 0xE034C & 写 SYS+0x52） */
    lui  a5, SYS_HI
    lbu  a4, SAMPLE_RATE_LO(a5)        /* 新 SYS+0x52 */
    sb   a4, SAMPLE_RATE_PREV_LO(a5)   /* 同族/跨族均同步 SYS+0x53 = SYS+0x52，杜绝 1 s 后误触 MSG 0x793 */
    c.addi a4, -0x0A
    seqz a4, a4                        /* new_fam: 1 仅当 SYS+0x52 == 0x0A (96k 族) */
    beq  a4, s2, .Lsr_settle           /* 同族 (44.1k<->48k / 88.2k<->96k)：跳过 300 ms 全复位 */
    /* 跨族 (48k <-> 96k)：静音窗内即时重载功放表并恢复平衡/单声道，零延迟 MSG 0x793 */
    c.li a0, 16
    jal  ra, stock_acm_init_all
#ifdef V2_ENABLE_FULL
    c.jal v2_pop_reapply_amp_state
#endif
.Lsr_settle:
    c.bnez s1, .Lsr_done               /* 若嵌套在外层 reinit 内，由外层统一等 15 ms 并解静音 */
    c.li a0, 15
    jal  ra, v2_pop_mdelay
.Lsr_done:
    c.mv a0, s1
    c.jal v2_pop_defer_exit
    jalr zero, tp, 0xb6                /* pop ra, s0..s2, ret */

.Lsr_call_stock:
    jalr t0, tp, 0x84                  /* push ra, s0（精确匹配原厂 0x10027022 序言） */
    j    stock_dac_spr_set_body        /* 0x10027026..0x100270E8（末尾 pop ra, s0 返回） */

/* 仅重载双片 ACM8625S 并恢复平衡/单声道（零触碰 I2S DMA/时钟/SYS+0x52）：
 * 供 MSG 0x793 (0x1001E1DC)、L/R 互换 (HID 0x30 / GAIA F30) 与单声道关闭 (HID 0x3D/F31) 共用，
 * 对齐原厂 1.2.5 0x1001E1DA 语义，杜绝 stock_i2s_cfg_init 覆盖 0x118=0x09 (48k) 与 0x504=0x181。 */
.globl v2_acm_reload_safe
.globl v2_pop_msg793_safe
v2_acm_reload_safe:
v2_pop_msg793_safe:
    jalr t0, tp, 0x84                  /* push ra, s0 */
    jal  t1, v2_pop_defer_enter_t1
    c.mv s0, a3                        /* s0 = prev_defer */
    jal  ra, v2_acm_soft_mute_delay
    c.li a0, 16
    jal  ra, stock_acm_init_all
.Lpop_post_reinit_tail:
#ifdef V2_ENABLE_FULL
    c.jal v2_pop_reapply_amp_state
#endif
.globl v2_pop_mdelay15_exit_s0
.Lpop_mdelay15_exit_s0:
v2_pop_mdelay15_exit_s0:
    c.li a0, 15
    jal  ra, v2_pop_mdelay
.Lpop_exit_s0:
    c.mv a0, s0
    c.jal v2_pop_defer_exit
    jalr zero, tp, 0xbe                /* pop ra, s0, ret */

/* acm_i2s_reinit_if_dirty 钩子 (0x1001D704)：脏标志置位时持锁 POP_DEFER_UNMUTE 贯穿 I2S 重配与 15 ms 稳态 */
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
    c.jal .Ldirty_stock_tail           /* 执行原厂 0x1001D71E..0x1001D738 (含 0xde07b7b3 + i2s_cfg_init) */
    c.j  .Lpop_post_reinit_tail

.Ldirty_stock_tail:
    jalr t0, tp, 0x8c
    j    stock_acm_dirty_tail          /* 0x1001D71E */

#ifdef V2_ENABLE_FULL
.section .cave_c14, "ax"
/* 静音窗内无爆音恢复 L/R 平衡与单声道下混（仅在 POP_DEFER_UNMUTE==1 下调用，归位 P00:00=0） */
.globl v2_pop_reapply_amp_state
v2_pop_reapply_amp_state:
    jalr t0, tp, 0x8c                  /* push ra */
    jal  ra, v2_acm_reapply_balance
    lui  a5, V2_RAM_HI
    lbu  a0, V2_VOL_MONO_EN_OFF(a5)
    c.beqz a0, 1f
    c.li a0, 1
    jal  ra, v2_apply_mono_downmix
1:
    jalr zero, tp, 0xc2                /* pop ra, ret */
#endif
