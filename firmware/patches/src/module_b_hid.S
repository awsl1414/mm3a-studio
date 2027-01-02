/* Module B USB HID 0x4B 扩展分发与处理器（洞位 C1：0x1000BE2C..0x1000BFFF，468 B） */
#include "v2_common.inc"

.section .hook_00c094, "ax"
    j    v2_hid_low_dispatch

.section .hook_00c0cc, "a"
#ifdef V2_ENABLE_FULL
    .word v2_hid_26_status_snap
#else
    .word v2_hid_26_lite_p1
#endif

#ifdef V2_ENABLE_FULL
.section .hook_00c076, "ax"
    j    v2_hid_hi_dispatch

.section .hook_00c0c4, "a"
    .word v2_hid_24_master_vol

.section .hook_00c0c8, "a"
    .word v2_hid_25_led_ctrl

.section .hook_00c0d8, "a"
    .word v2_hid_29_boot_cfg

.section .hook_00c0dc, "a"
    .word v2_hid_2a_sleep_tmo

.section .hook_00c0ec, "a"
    .word v2_hid_2e_off_timer_fix
#endif

.section .cave_c1, "ax"

/* 公共 USB HID 传输长度守卫：校验 s2 >= 4 && s2 >= 4 + in[3]，违规直跳 stock_hid_return */
.globl v2_hid_chk_s2
v2_hid_chk_s2:
    c.li a4, 4
    bltu s2, a4, .Lhid_ret
    lbu  a4, 3(s0)
    c.addi a4, 4
    bltu s2, a4, .Lhid_ret
    ret

/* 低位分发（0x00C094：a5=cmd, s0=in_buf；M-5: 全三档均先做 v2_hid_chk_s2 校验） */
.globl v2_hid_low_dispatch
v2_hid_low_dispatch:
    c.jal v2_hid_chk_s2
    c.addi a5, -9
    c.beqz a5, .Lto_09
    c.addi a5, 8
    c.beqz a5, .Lchk_cm
    c.addi a5, -3
    c.bnez a5, .Lhid_ret
.Lchk_cm:
    lbu  a4, 1(s0)
    c.addi a4, -1
    c.bnez a4, .Lhid_ret
    c.li a3, 1
    lui  a5, V2_RAM_HI
    sb   a3, V2_VOL_COMMIT_REQ_OFF(a5)
    j    stock_hid_post_794
.Lto_09:
    j    stock_hid_09_handler
.Lhid_ret:
    j    stock_hid_return

#ifdef V2_ENABLE_FULL
.Lhid_snd:
    j    stock_hid_send

/* 公共 HID 回复头填充助手：从 2(s0) 取 cmd，入参 a1=len -> sp[0..3]={0x4B,0x80,cmd,len} */
.globl v2_hid_write_hdr
v2_hid_write_hdr:
    li   a4, 0x0000804B
    c.swsp a4, 0(sp)
    lbu  a0, 2(s0)
    sb   a0, 2(sp)
    sb   a1, 3(sp)
    ret

/* 公共 OP 解码助手：入参 a1=get_len（cmd 自动取自 2(s0)）
 *   - 若 OP==0x80 (GET)：写好回复头，设 a0=sp+4, a5=1 返回
 *   - 若 OP==0x01 (SET)：设 a0=s0+4, a1=in[3], a5=0 返回
 *   - 其他非法 OP：直接跳 stock_hid_return（不返回调用者）
 */
.globl v2_hid_op
v2_hid_op:
    c.mv a3, ra
    c.jal v2_hid_chk_s2
    lbu  a5, 1(s0)
    li   a4, 0x80
    beq  a5, a4, 1f
    c.addi a5, -1
    c.bnez a5, .Lhid_ret
    addi a0, s0, 4
    lbu  a1, 3(s0)
    c.li a5, 0
    jr   a3
1:
    c.jal v2_hid_write_hdr
    addi a0, sp, 4
    c.li a5, 1
    jr   a3

/* 高位分发（0x00C076：a5=cmd, a4=0x30；永久拦截 0x3A！） */
.globl v2_hid_hi_dispatch
v2_hid_hi_dispatch:
    bgeu a4, a5, .Lhi_fall
    addi a5, a5, -0x39
    c.beqz a5, .Lh39
    /* a5==1 对应 0x3A（永久禁止），减 2 变 -1 落入拒绝路径 */
    c.addi a5, -2
    c.beqz a5, .Lto_3b
    c.addi a5, -1
    c.beqz a5, .Lto_3c
    c.addi a5, -1
    c.beqz a5, .Lto_3d
#ifdef V2_ENABLE_DEBUG
    c.addi a5, -1
    c.beqz a5, .Lto_3e
#endif
    c.j  .Lhid_ret
.Lhi_fall:
    j    stock_hid_hi_fallthrough
.Lto_3b:
    j    v2_hid_3b_vu_telemetry
.Lto_3c:
    j    v2_hid_3c_bt_ctrl
.Lto_3d:
#ifdef V2_ENABLE_DEBUG
    j    v2_dbg_hid_3d_mux
#else
    j    v2_hid_3d_acoustic_cal
#endif
#ifdef V2_ENABLE_DEBUG
.Lto_3e:
    j    v2_hid_3e_debug_agent
#endif

/* 公共 [en(0|1), persist?(0|1, 默认1)] 解析助手：非法直接跳 .Lhid_ret；合法返 a0=en, a1=persist */
.globl v2_hid_parse_bool_persist
v2_hid_parse_bool_persist:
    c.beqz a1, .Lhid_ret
    lbu  a3, 0(a0)
    c.li a4, 2
    bgeu a3, a4, .Lhid_ret
    c.li a5, 1                         /* 默认 persist=1 */
    bltu a1, a4, 1f
    lbu  a5, 1(a0)
    bgeu a5, a4, .Lhid_ret
1:
    c.mv a0, a3
    c.mv a1, a5
    ret

/* HID 0x39 (AUTO_SLEEP, Hub Gu() LEN=1；SET 支持 [en] 或 [en, persist]) */
.Lh39:
    c.li a1, 1
    c.jal v2_hid_op
    /* v2_read_sleep_3b 写 [auto_sleep, tmo_lo, tmo_hi]，LEN=1 仅发首字节 */
    c.bnez a5, .Lrd_slp_snd
    c.jal v2_hid_parse_bool_persist
    jal  ra, v2_set_auto_sleep
    c.j  .Lhid_ret

/* HID 0x24 / 0x25 / 0x29 / 0x2A 极简分派 */
.globl v2_hid_24_master_vol
v2_hid_24_master_vol:
    c.li a1, 3
    c.jal v2_hid_op
    c.beqz a5, 1f
    jal  ra, v2_read_vol_3b
    c.j  .Lhid_snd
1:
    jal  ra, v2_apply_vol
    c.j  .Lhid_ret

.globl v2_hid_25_led_ctrl
v2_hid_25_led_ctrl:
    c.li a1, 5
    c.jal v2_hid_op
    c.beqz a5, 1f
    jal  ra, v2_read_led_5b
    c.j  .Lhid_snd
1:
    jal  ra, v2_apply_led
    c.j  .Lhid_ret

.globl v2_hid_29_boot_cfg
v2_hid_29_boot_cfg:
    c.li a1, 3
    c.jal v2_hid_op
    c.beqz a5, 1f
    jal  ra, v2_read_boot_3b
    c.j  .Lhid_snd
1:
    jal  ra, v2_apply_boot
    c.j  .Lhid_ret

.globl v2_hid_2a_sleep_tmo
v2_hid_2a_sleep_tmo:
    c.li a1, 3
    c.jal v2_hid_op
    c.beqz a5, 1f
.Lrd_slp_snd:
    jal  ra, v2_read_sleep_3b
    c.j  .Lhid_snd
1:
    jal  ra, v2_apply_sleep_tmo_buf
    c.j  .Lhid_ret

/* HID 0x26 (STATUS_SNAPSHOT page=0 / page=1；严格拒绝 page >= 2) */
.globl v2_hid_26_status_snap
v2_hid_26_status_snap:
    c.li a1, 24
    c.jal v2_hid_op
    c.beqz a5, .Lhid_ret
    lbu  a4, 3(s0)
    c.beqz a4, 1f
    lbu  a4, 4(s0)
    c.beqz a4, 1f
    c.addi a4, -1
    c.bnez a4, .Lhid_ret
    li   a4, (1 << 8) | V2_SNAPSHOT_MAGIC_P1
    sh   a4, 0(a0)
    c.addi a0, 2
    jal  ra, v2_fill_vu_core
    jal  ra, stock_bt_conn_state
    sb   a0, 14(sp)
    jal  ra, v2_hid26_p1_caps
    c.j  .Lhid_snd
1:
    c.li a1, 0
    jal  ra, v2_fill_status_snapshot
    c.j  .Lhid_snd

/* HID 0x2E (OFF_TIMER) GET 读回修复（E-08） */
.globl v2_hid_2e_off_timer_fix
v2_hid_2e_off_timer_fix:
    c.jal v2_hid_chk_s2
    lbu  a5, 1(s0)
    li   a4, 0x80
    beq  a5, a4, 1f
    j    stock_hid_2e_write
1:
    c.li a1, 2
    c.jal v2_hid_write_hdr
    sh   zero, 4(sp)
    lui  a5, SYS_HI
    lw   a5, OFF_TIMER_LO(a5)
    c.beqz a5, .Lhid_snd
    addi a4, a5, 1
    c.beqz a4, .Lhid_snd
    c.li a4, 1
    sb   a4, 4(sp)
    addi a5, a5, 59                    /* M-2: 向上取整 (s + 59) / 60，避免 1..59 s 误报 enabled=1, min=0 */
    li   a4, 60
    divu a5, a5, a4
    sb   a5, 5(sp)
    c.j  .Lhid_snd
#else
/* v2-lite 专属 HID 0x26 page=1 只读能力与构建修订号上报：
 * 严格拒收 page=0 / len!=1 / page>=2 / SET，保证旧版 Studio 不会将 v2-lite 误识别为 v2-full。
 */
.globl v2_hid_26_lite_p1
v2_hid_26_lite_p1:
    c.jal v2_hid_chk_s2
    lbu  a5, 1(s0)
    li   a4, 0x80
    bne  a5, a4, .Lhid_ret
    lbu  a4, 3(s0)
    c.addi a4, -1
    c.bnez a4, .Lhid_ret
    lbu  a4, 4(s0)
    c.addi a4, -1
    c.bnez a4, .Lhid_ret
    li   a4, 0x1826804B                /* sp[0..3] = {0x4B, 0x80, 0x26, 24} */
    c.swsp a4, 0(sp)
    li   a4, (1 << 8) | V2_SNAPSHOT_MAGIC_P1
    sh   a4, 4(sp)                     /* p[0]=0x21, p[1]=0x01 */
    li   a4, (V2_VOL_FINE_MAX << 8) | V2_CAP_FINE_VOL_100
    sh   a4, 16(sp)                    /* p[12]=0x02 (FINE_VOL_100), p[13]=100 */
    li   a4, V2_BUILD_REV
    sh   a4, 18(sp)                    /* p[14..15]=V2_BUILD_REV (u16 LE) */
    c.li a4, V2_PROFILE_ID
    sb   a4, 20(sp)                    /* p[16]=1 (v2-lite) */
    j    stock_hid_send
#endif
