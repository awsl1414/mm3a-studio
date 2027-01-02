/* mm3a-switch 背景 BLE 保活（洞位 M5：0x0242E0..0x0243A5，198 B）
 * 钩子：0x01DDDC (ka_tick), 0x01E4EA (ka_mode), 0x01EC58 (ka_exit)
 */
#include "v2_common.inc"

.section .hook_01dddc, "ax"
    jal  ra, ka_tick

.section .hook_01e4ea, "ax"
    j    ka_mode

.section .hook_01ec58, "ax"
    j    ka_exit

/* B1：将常驻 BLE ADV 广播间隔由原厂 60.0 ms (0x60) 放宽至 200.0 ms (0x140)，3.3x 降低单射频抢占 */
.section .hook_05b46a, "ax"
    addi a5, zero, 0x140

/* FW-1 (E-28)：BLE ADV_IND Flags 0x02 -> 0x06 (LE General Discoverable | BR/EDR Not Supported)，
 * 防止 Android 将 BLE MAC (last_byte ^ 0x55) 误判为 DUAL 并发起 Classic Page 超时 (PAGE_TIMEOUT 0x04)
 */
.section .hook_092dfa, "a"
    .byte 0x06

.section .cave_m5, "ax"

/* is_background：入参 a5=mode，仅改写 a4/t1，t1=1 表示背景保活模式 */
.globl is_background
is_background:
#ifdef V2_ENABLE_FULL
    j    v2_is_background_full
#else
    addi a4, a5, -7
    sltiu t1, a4, 3
    ret
#endif

/* ka_mode（钩子 0x01E4EA：s2=0x4E000，调用后直接从 0x4c0(s2) 重载 a5 省去栈帧） */
.globl ka_mode
ka_mode:
    lbu  a5, 0x4c0(s2)
    c.beqz a5, .Lkam_res
    addi a4, a5, -4
    c.beqz a4, .Lkam_res
    jal  ra, is_background
    lui  a4, 0x40
    lbu  a3, 0x03e(a4)
    beqz t1, .Lkam_cln
    c.bnez a3, .Lkam_res
    jal  ra, stock_shared_init
    j    .Lkam_rld
.Lkam_cln:
    c.beqz a3, .Lkam_res
    jal  ra, stock_shared_cleanup
.Lkam_rld:
    lbu  a5, 0x4c0(s2)
.Lkam_res:
    j    stock_mode_resume

/* ka_exit（钩子 0x01EC58：BT mode-4 退出） */
.globl ka_exit
ka_exit:
    jal  ra, stock_cleanup_ui
    lui  a4, SYS_HI
    lbu  a5, MODE_LO(a4)
    c.beqz a5, .Lkae_keep
    jal  ra, is_background
    beqz t1, .Lkae_down
.Lkae_keep:
    jal  ra, stock_audio_suspend
    sb   zero, 0x87(s0)
    lui  a4, 0x40
    lbu  a5, 0x03f(a4)
    c.andi a5, -4
    sb   a5, 0x03f(a4)
    j    stock_exit_done
.Lkae_down:
    j    stock_exit_rest

/* ka_tick（钩子 0x01DDDC：主循环背景广播守护与 M-4 USB 立即关停 BT/BLE，落 C22 为 M5 留出充裕余量） */
.section .cave_c22, "ax"
.globl ka_tick
ka_tick:
    jalr t0, tp, 0x8c
    lui  a4, SYS_HI
    lbu  a5, MODE_LO(a4)
    jal  ra, is_background
    beqz t1, .Lkat_chk_usb_off
    lui  a4, 0x40
    lbu  a5, 0x03e(a4)
    c.beqz a5, .Lkat_end
    c.lui a4, 0x18
    lbu  a5, -0x1ad(a4)
    c.beqz a5, .Lkat_end
    c.lui a4, 0x14
    lw   a4, 0x4d8(a4)
    c.beqz a4, .Lkat_end
    lbu  a5, 0xa9(a4)
    c.andi a5, -3                      /* & 0xFD */
    c.bnez a5, .Lkat_end
    lbu  a5, 0xab(a4)
    c.andi a5, 0x11
    c.bnez a5, .Lkat_end
    lui  t0, 0x2b
    jalr ra, 0x0d8(t0)
    c.bnez a0, .Lkat_end
    jal  ra, stock_advertise_guarded
.Lkat_end:
    jal  ra, stock_app_pump
    jalr zero, tp, 0xc2
.Lkat_chk_usb_off:
    /* M-4: 严格限定 MODE ∈ {6, 19} 且 0x4003E!=0，绝不误触 RF 测试 MODE 15 */
    addi a4, a5, -6
    c.beqz a4, 1f
    c.addi a4, -13
    c.bnez a4, .Lkat_end
1:
    lui  a4, 0x40
    lbu  a5, 0x03e(a4)
    c.beqz a5, .Lkat_end
    jal  ra, stock_shared_cleanup
    c.j  .Lkat_end
