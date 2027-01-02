/* v2-debug 按需 RAM 诊断代理、真 ACM8625S I2C 读写与 UAC1 EP0 实时追踪（洞位 C7 + C10 + C15）
 * - C7（0x1001B038..0x1001B1FF，456 B）：HID 0x3E（武装/自动环形日志/白名单只读 RAM 快照）+ v2_acm_i2c_read_reg
 * - C10（0x1001BC44..0x1001BDFF，444 B）：HID 0x3D sub 0x80/0x81 真 I2C 读写与固件硬护栏
 * - C15（0x1001C0B0..0x1001C1FF，336 B）：UAC1 EP0 GET(0x1000DA08)/SET(0x1000DCE4) 武装追踪入环日志 + P04/大端调试助手
 * 开机默认休眠（v2_debug_armed @ 0x2BBF4 == 0）；永久严禁 HID 0x3A / MSC 0xF0 (E-15)。
 */
#include "v2_common.inc"

#ifdef V2_ENABLE_DEBUG

/* UAC1 EP0 控制传输追踪钩子（仅 v2-debug 链接；v2-lite / v2-full 100% 零改动）
 * 经 1.2.5/XCOD.bin 反汇编实证：整个 EP0 分发函数 0x1000D5FA..0x1000DD3A 除入口 prologue 外
 * 零使用 t0..t6，因此以 jal t0 跳转并在 C15 内仅使用 t0..t5，100% 保护 ra/sp/s0..s11/a0..a5。
 */
.section .hook_00da08, "ax"
    jal  t0, v2_dbg_ep0_get_trace

.section .hook_00dce4, "ax"
    jal  t0, v2_dbg_ep0_set_trace

.section .cave_c7, "ax"

/* v2-debug HID 0x3D 前置分流：M-5 先执行 v2_hid_chk_s2 校验 s2 >= 4+in[3]，再分派 sub 0x80/0x81 至 C10 */
.globl v2_dbg_hid_3d_mux
v2_dbg_hid_3d_mux:
    jal  ra, v2_hid_chk_s2
    lbu  a4, 3(s0)
    c.beqz a4, .Ldbg_r
    lbu  a3, 4(s0)
    c.srli a3, 1
    addi a3, a3, -0x40
    c.bnez a3, 1f
    j    v2_dbg_acm_i2c_dispatch
1:
    j    v2_hid_3d_acoustic_cal

.globl v2_hid_3e_debug_agent
v2_hid_3e_debug_agent:
    jal  ra, v2_hid_chk_s2
    lbu  a4, 3(s0)
    c.beqz a4, .Ldbg_r
    lbu  a5, 1(s0)
    lbu  a3, 4(s0)
    lui  a2, V2_RAM_HI
    li   a1, 0x80

    c.beqz a3, .Ldbg_arm
    lbu  a0, V2_VOL_DEBUG_ARMED_OFF(a2)
    c.beqz a0, .Ldbg_r
    c.addi a3, -1
    c.beqz a3, .Ldbg_ring
    c.addi a3, -1
    c.beqz a3, .Ldbg_peek
.Ldbg_r:
    j    stock_hid_return

.Ldbg_arm:
    beq  a5, a1, .Larm_g
    c.addi a5, -1
    c.bnez a5, .Ldbg_r
    c.li a1, 2
    bltu a4, a1, .Ldbg_r
    lbu  a0, 5(s0)
    bgeu a0, a1, .Ldbg_r
    sb   a0, V2_VOL_DEBUG_ARMED_OFF(a2)
    ori  a0, a0, V2_DBG_EVT_DISARM     /* 0 -> 0xE0(DISARM), 1 -> 0xE1(ARM) */
    jal  ra, v2_dbg_ring_push
    c.j  .Ldbg_r
.Larm_g:
    c.li a1, 3
    jal  ra, v2_hid_write_hdr          /* v2_hid_write_hdr 仅改写 a0/a4，保留 a2=V2_RAM_HI */
    sb   zero, 4(sp)
    lbu  a4, V2_VOL_DEBUG_ARMED_OFF(a2)
    sb   a4, 5(sp)
    lbu  a4, V2_VOL_DBG_HEAD_OFF(a2)
    sb   a4, 6(sp)
    c.j  .Ldbg_s

.Ldbg_ring:
    beq  a5, a1, .Lrng_g
    c.addi a5, -1
    c.bnez a5, .Ldbg_r
    c.li a1, 2
    bltu a4, a1, .Ldbg_r
    lbu  a0, 5(s0)
    jal  ra, v2_dbg_ring_push
    c.j  .Ldbg_r
.Lrng_g:
    c.li a1, 7
    jal  ra, v2_hid_write_hdr          /* v2_hid_write_hdr 保留 a2=V2_RAM_HI */
    c.li a4, 1
    sb   a4, 4(sp)
    lbu  a4, V2_VOL_DBG_HEAD_OFF(a2)
    sb   a4, 5(sp)
    addi a0, sp, 6
    addi a1, a2, V2_VOL_DBG_RING_OFF
    c.li a2, 5
    jal  ra, v2_copy_bytes
.Ldbg_s:
    j    stock_hid_send

.Ldbg_peek:
    bne  a5, a1, .Ldbg_r
    c.li a1, 6
    bltu a4, a1, .Ldbg_r
    /* 按字节拼装 32-bit LE 地址（避免非对齐 lw） */
    lbu  a0, 8(s0)
    c.slli a0, 8
    lbu  a1, 7(s0)
    c.or a0, a1
    c.slli a0, 8
    lbu  a1, 6(s0)
    c.or a0, a1
    c.slli a0, 8
    lbu  a1, 5(s0)
    c.or a0, a1
    lbu  a1, 9(s0)
    c.beqz a1, .Ldbg_r
    c.li a4, 17
    bgeu a1, a4, .Ldbg_r
    add  a2, a0, a1
    bltu a2, a0, .Ldbg_r

    /* 遍历 4 个安全只读 RAM 白名单窗口 */
    la   a5, .Lpeek_win_tbl
    c.li a3, 4
3:
    c.lw a4, 0(a5)                     /* win_start */
    bltu a0, a4, 4f
    c.lw a4, 4(a5)                     /* win_end */
    bgeu a4, a2, .Lpeek_ok
4:
    c.addi a5, 8
    c.addi a3, -1
    c.bnez a3, 3b
    c.j  .Ldbg_r

.Lpeek_ok:
    c.mv a2, a0
    c.mv a3, a1
    c.addi a1, 2
    jal  ra, v2_hid_write_hdr
    c.li a4, 2
    sb   a4, 4(sp)
    sb   a3, 5(sp)
    addi a0, sp, 6
    c.mv a1, a2
    c.mv a2, a3
    jal  ra, v2_copy_bytes
    li   a0, V2_DBG_EVT_PEEK
    jal  ra, v2_dbg_ring_push
    c.j  .Ldbg_s

.balign 4
.Lpeek_win_tbl:
    .word 0x0002BBE0, 0x0002BC00       /* R1 v2 RAM 镜像 */
    .word 0x0004E4C0, 0x0004E5C0       /* MODE / SYS / SOURCE */
    .word 0x00014240, 0x00014500       /* VU / ATT / OTA 标志 */
    .word 0x00041700, 0x00041800       /* BT 延迟与 A2DP 遥测 */

/* v2_acm_i2c_read_reg(a0=chip_8bit, a1=reg) -> a0=byte(0..255) 或 -1(NACK)
 * 置于 C7 尾部以保持 C10 充裕余量。
 */
.globl v2_acm_i2c_read_reg
v2_acm_i2c_read_reg:
    jalr t0, tp, 0x7a                  /* push ra, s0, s1 */
    c.mv s0, a0                        /* chip (0x58 / 0x5C) */
    c.mv s1, a1                        /* reg */
    jal  ra, stock_i2c_start
    c.mv a0, s0
    jal  ra, stock_i2c_write_byte
    jal  ra, stock_i2c_wait_ack
    c.beqz a0, .Li2c_nack
    c.mv a0, s1
    jal  ra, stock_i2c_write_byte
    jal  ra, stock_i2c_wait_ack
    c.beqz a0, .Li2c_nack
    jal  ra, stock_i2c_start           /* Repeated START */
    ori  a0, s0, 1                     /* chip | 1 (0x59 / 0x5D) */
    jal  ra, stock_i2c_write_byte
    jal  ra, stock_i2c_wait_ack
    c.beqz a0, .Li2c_nack
    jal  ra, stock_i2c_read_byte
    c.mv s0, a0                        /* 暂存读回字节 */
    jal  ra, stock_i2c_send_nack
    jal  ra, stock_i2c_stop
    c.mv a0, s0
    jalr zero, tp, 0xba
.Li2c_nack:
    jal  ra, stock_i2c_stop
    c.li a0, -1
    jalr zero, tp, 0xba

/* ===== 洞位 C14 调试尾部（仅 v2-debug 链接）：公共 5 B 环形日志追加助手 ===== */
.section .cave_c14_dbg, "ax"

/* 公共 5 B 环形日志追加助手（纯叶子，不触碰被调用者保存寄存器）：a0 = event_code */
.globl v2_dbg_ring_push
v2_dbg_ring_push:
    lui  a2, V2_RAM_HI
    lbu  a1, V2_VOL_DBG_HEAD_OFF(a2)
    addi a3, a2, V2_VOL_DBG_RING_OFF
    c.add a3, a1
    sb   a0, 0(a3)
    c.addi a1, 1
    c.li a4, 5
    bltu a1, a4, 1f
    c.li a1, 0
1:
    sb   a1, V2_VOL_DBG_HEAD_OFF(a2)
    ret

/* ===== 洞位 C10（0x1001BC44..0x1001BDFF，444 B）：HID 0x3D sub 0x80/0x81 硬安全护栏 ===== */
.section .cave_c10, "ax"

/* HID 0x3D sub 0x80 (READ) / sub 0x81 (WRITE) 调试 I2C 入口
 * 入口约定：s0=HID in_buf, s2=USB transfer_len, sp=HID reply_buf（0x1000C048 已保存 s0..s3）
 */
.globl v2_dbg_acm_i2c_dispatch
v2_dbg_acm_i2c_dispatch:
    jal  ra, v2_hid_chk_s2
    lui  a4, V2_RAM_HI
    lbu  a4, V2_VOL_DEBUG_ARMED_OFF(a4)
    c.beqz a4, .Li2c_ret               /* 未武装：静默拒绝，零 I2C 与零日志 */

    lbu  a4, 3(s0)                     /* in_len */
    c.li a5, 5
    bltu a4, a5, .Li2c_blk
    lbu  s1, 5(s0)                     /* s1 = chip (仅允许 0x58 / 0x5C) */
    addi a5, s1, -ACM_RIGHT_ADDR
    andi a0, a5, -5
    c.bnez a0, .Li2c_blk
    lbu  s2, 6(s0)                     /* s2 = page */
    c.li a5, ACM_MAX_PAGE + 1
    bgeu s2, a5, .Li2c_blk
    lbu  s3, 7(s0)                     /* s3 = reg */
    lbu  a3, 8(s0)                     /* a3 = len */
    c.beqz a3, .Li2c_blk
    c.li a5, ACM_MAX_IO_LEN + 1
    bgeu a3, a5, .Li2c_blk
    add  a2, s3, a3                    /* a2 = reg + len (end_excl) */
    li   a5, 257
    bgeu a2, a5, .Li2c_blk

    lbu  a5, 4(s0)                     /* sub_op */
    lbu  a1, 1(s0)                     /* HID OP */
    li   a0, 0x80
    beq  a5, a0, .Li2c_rd_chk
    li   a0, 0x81
    bne  a5, a0, .Li2c_blk
    /* sub 0x81 WRITE：要求 OP == 0x01 且 in_len >= 5 + len */
    c.addi a1, -1
    c.bnez a1, .Li2c_blk
    addi a5, a3, 5
    bltu a4, a5, .Li2c_blk

    /* ===== 固件侧纵深安全护栏（任何违规推 0xDF 且产生 0 次 I2C 写）===== */
    /* 0) 永久封锁 reg == 0x00（页选择寄存器），杜绝单包切页绕过护栏 */
    beqz s3, .Li2c_blk

    /* 1) 禁止写 P05 (保护 DRC) 与 P06..P09 (主动分频 Biquad)：page ∈ [5..9] */
    addi a5, s2, -5
    c.li a4, 5
    bltu a5, a4, .Li2c_blk

    /* 2) P0A..P0E 后级保护 DRC/AGL 与分频滤波尾部区间拦截 */
    addi a4, s2, -0x0A
    bltz a4, .Lgrd_lo
    c.bnez a4, 2f
    li   a5, 0x78                      /* P0A:0x00..0x77 */
    bltu s3, a5, .Li2c_blk
    c.j  .Lgrd_ok
2:
    c.addi a4, -2                      /* 0=P0C */
    c.bnez a4, 3f
    li   a5, 0xD4                      /* P0C:0xD4..0xFF */
    bltu a5, a2, .Li2c_blk
    c.j  .Lgrd_ok
3:
    c.addi a4, -1                      /* 0=P0D (整页拦截) */
    c.beqz a4, .Li2c_blk
    c.addi a4, -1                      /* 0=P0E */
    c.bnez a4, .Lgrd_ok
    li   a5, 0x28                      /* P0E:0x00..0x27 */
    bltu s3, a5, .Li2c_blk
    c.j  .Lgrd_ok

.Lgrd_lo:
    /* 3) 禁止写 P01:0x02 (功放锁存/OTP) */
    c.li a5, 1
    bne  s2, a5, .Lgrd_p0
    c.li a5, 2
    bltu a5, s3, .Lgrd_ok              /* reg > 2 安全 */
    bltu a5, a2, .Li2c_blk             /* reg <= 2 && end > 2 -> 命中 0x02 */
    c.j  .Lgrd_ok

.Lgrd_p0:
    bnez s2, .Lgrd_p4
    /* 4) 禁止写 P00:0xFC..0xFE (解锁密钥)：reg < 0xFF && end > 0xFC */
    li   a5, 0xFF
    bgeu s3, a5, 4f
    li   a5, 0xFC
    bltu a5, a2, .Li2c_blk
4:
    /* 5) 禁止写 P00:0x0F 或 0x10 超过 0xCF 音量天花板（逐字节预检） */
    c.mv a4, s3
    addi a5, s0, 9
    c.mv a1, a3
5:
    addi a0, a4, -0x0F
    sltiu a0, a0, 2
    c.beqz a0, 7f
    lbu  a0, 0(a5)
    li   t0, ACM_VOL_CEILING_VAL
    bltu t0, a0, .Li2c_blk
7:
    c.addi a4, 1
    c.addi a5, 1
    c.addi a1, -1
    c.bnez a1, 5b
    c.j  .Lgrd_ok

.Lgrd_p4:
    /* 6) P04 纵深护栏：先拦截 0x8C..0xFF 前级 DRC/AGL，再转入 0x20..0x2F / 0x7C..0x83 原子校验 */
    c.li a5, 4
    bne  s2, a5, .Lgrd_ok
    li   a5, 0x8C
    bltu a5, a2, .Li2c_blk
    j    v2_dbg_p4_guard

.globl v2_dbg_i2c_grd_ok
v2_dbg_i2c_grd_ok:
.Lgrd_ok:
    /* 护栏全部通过：切换页并逐字节写入（Pillar 5.1 复用 .Ldbg_set_page 回收 C10 余量） */
    c.mv a2, s2
    c.jal .Ldbg_set_page
    c.beqz a0, .Li2c_nack_evt
    lbu  s2, 8(s0)                     /* s2 = remaining len */
    addi s0, s0, 9                     /* s0 = data cursor */
.Lwr_lp:
    c.mv a0, s1
    c.mv a1, s3
    lbu  a2, 0(s0)
    jal  ra, stock_acm_i2c_write_reg
    c.beqz a0, .Li2c_nack_evt
    c.addi s3, 1
    c.addi s0, 1
    c.addi s2, -1
    bnez s2, .Lwr_lp
    c.jal .Ldbg_p0                     /* L-1: 恢复 P00:00 = 0 (Page-0 卫生不变量) */
    li   a0, V2_DBG_EVT_I2C_WRITE
    c.j  .Li2c_log_ret

.Li2c_rd_chk:
    /* sub 0x80 READ：要求 OP == 0x80 */
    bne  a1, a0, .Li2c_blk
    c.mv a2, s2
    c.jal .Ldbg_set_page
    c.beqz a0, .Li2c_nack_evt
    lbu  a1, 8(s0)
    c.addi a1, 1
    jal  ra, v2_hid_write_hdr
    li   a4, 0x80
    sb   a4, 4(sp)
    lbu  s2, 8(s0)                     /* s2 = remaining len */
    addi s0, sp, 5                     /* s0 = reply payload cursor */
.Lrd_lp:
    c.mv a0, s1
    c.mv a1, s3
    jal  ra, v2_acm_i2c_read_reg
    bltz a0, .Li2c_nack_evt
    sb   a0, 0(s0)
    c.addi s3, 1
    c.addi s0, 1
    c.addi s2, -1
    bnez s2, .Lrd_lp
    c.jal .Ldbg_p0                     /* L-1: 恢复 P00:00 = 0 (Page-0 卫生不变量) */
    li   a0, V2_DBG_EVT_I2C_READ
    jal  ra, v2_dbg_ring_push
    j    stock_hid_send

.Li2c_nack_evt:
    c.jal .Ldbg_p0                     /* L-1: NACK 路径同样尝试恢复 P00:00 = 0 */
    li   a0, V2_DBG_EVT_I2C_NACK
    c.j  .Li2c_log_ret
.globl v2_dbg_i2c_blk
v2_dbg_i2c_blk:
.Li2c_blk:
    li   a0, V2_DBG_EVT_I2C_BLOCK
.Li2c_log_ret:
    jal  ra, v2_dbg_ring_push
.Li2c_ret:
    j    stock_hid_return

.Ldbg_p0:
    c.li a2, 0
.Ldbg_set_page:
    c.mv a0, s1
    c.li a1, 0
    j    stock_acm_i2c_write_reg

/* ===== 洞位 C15 调试尾部（仅 v2-debug 链接）：P04 区间分派（0x20..0x2F / 0x7C..0x83） ===== */
.section .cave_c15_dbg, "ax"

.globl v2_dbg_p4_guard
v2_dbg_p4_guard:
    /* 分派 0x20..0x2F (mixer, 16 B) 或 0x7C..0x83 (balance, 8 B) */
    li   a4, 0x20
    c.li a1, 16
    li   a5, 0x30
    bltu s3, a5, .Lp4_to_chk
    li   a4, 0x7C
    c.li a1, 8
    li   a5, 0x84
    bgeu s3, a5, .Lp4_ok_j
.Lp4_to_chk:
    bgeu a4, a2, .Lp4_ok_j             /* end_excl <= start：无重叠安全 */
    j    v2_dbg_p4_pair_chk
.Lp4_ok_j:
    j    v2_dbg_i2c_grd_ok

/* ===== 洞位 C15（0x1001C0B0..0x1001C1FF，336 B，仅 v2-debug 链接）：UAC1 EP0 追踪与调试助手 ===== */
.section .cave_c15, "ax"

/* 钩子 0x1000DA08 (UAC1 Class-Interface EP0 GET)：未武装直接执行原厂 lbu a0, 0x23(s0) 返回 */
.globl v2_dbg_ep0_get_trace
v2_dbg_ep0_get_trace:
    lui  t1, V2_RAM_HI
    lbu  t2, V2_VOL_DEBUG_ARMED_OFF(t1)
    beqz t2, 1f
    jal  t4, v2_dbg_ep0_record
1:
    lbu  a0, 0x23(s0)
    jr   t0

/* 钩子 0x1000DCE4 (UAC1 Class-Interface EP0 SET_CUR)：未武装直接执行原厂 lhu a5, 0x26(s0) 返回 */
.globl v2_dbg_ep0_set_trace
v2_dbg_ep0_set_trace:
    lui  t1, V2_RAM_HI
    lbu  t2, V2_VOL_DEBUG_ARMED_OFF(t1)
    beqz t2, 1f
    jal  t4, v2_dbg_ep0_record
1:
    lhu  a5, 0x26(s0)
    jr   t0

/* 按 bRequest (0x23(s0)) 与 cs (0x25(s0)) 确定性编码事件并推入 5 B 环日志（仅改写 t2, t3, t5） */
v2_dbg_ep0_record:
    lbu  t2, 0x23(s0)
    lbu  t3, 0x25(s0)
    li   t5, V2_DBG_EVT_EP0_OTHER
    addi t2, t2, -0x01
    bnez t2, .Lep0_chk_get
    /* bRequest == 0x01 (SET_CUR) */
    addi t2, t3, -1
    bnez t2, 1f
    li   t5, V2_DBG_EVT_EP0_SET_MUTE
    j    .Lep0_push
1:
    addi t2, t3, -2
    bnez t2, .Lep0_push
    li   t5, V2_DBG_EVT_EP0_SET_VOL
    j    .Lep0_push

.Lep0_chk_get:
    addi t2, t2, -0x80
    bnez t2, .Lep0_chk_rng
    /* bRequest == 0x81 (GET_CUR)：仅 cs ∈ {1, 2} 记 0xC3，其余记 0xCE */
    addi t3, t3, -1
    li   t2, 2
    bgeu t3, t2, .Lep0_push
    li   t5, V2_DBG_EVT_EP0_GET_CUR
    j    .Lep0_push

.Lep0_chk_rng:
    /* bRequest ∈ {0x82, 0x83, 0x84} (GET_MIN/MAX/RES) 记 0xC4 */
    addi t2, t2, -1
    li   t3, 3
    bgeu t2, t3, .Lep0_push
    li   t5, V2_DBG_EVT_EP0_GET_RANGE

.Lep0_push:
    lbu  t2, V2_VOL_DBG_HEAD_OFF(t1)
    addi t3, t1, V2_VOL_DBG_RING_OFF
    add  t3, t3, t2
    sb   t5, 0(t3)
    addi t2, t2, 1
    li   t3, 5
    bltu t2, t3, 2f
    li   t2, 0
2:
    sb   t2, V2_VOL_DBG_HEAD_OFF(t1)
    jr   t4

/* ===== 洞位 C15 调试尾部（仅 v2-debug 链接）：P04 混音器/平衡 Q9.23 校验与大端 32-bit 读助手 ===== */
.section .cave_c15_dbg, "ax"

/* 入口：a4=目标起点(0x20/0x7C), a1=整块长度(16/8), s3=reg, a3=len（已确认与区间重叠） */
.globl v2_dbg_p4_pair_chk
v2_dbg_p4_pair_chk:
    bne  s3, a4, .Lp4_blk              /* reg != start：局部/跨界写拦截 */
    bne  a3, a1, .Lp4_blk              /* len != exact_len：局部写拦截 */
    /* a5 = partner_off (8=mixer / 4=bal), a1 = pairs (2=mixer / 1=bal) */
    srli a5, a1, 1
    c.srli a1, 3
    lui  t1, 0x800                     /* 0x00800000 (+0.00 dB, bal 上限) */
    c.li a4, 1
    beq  a1, a4, 1f
    li   t1, ACM_MIXER_MAX_Q923        /* 0x00B4CE08 (+3.00 dB, mixer 上限) */
1:
    addi a4, s0, 9                     /* data[0] 指针 */
2:
    c.mv a0, a4
    jal  ra, v2_dbg_be32               /* a0 = ch1 (仅改写 a0, a2, a3, t0) */
    bltu t1, a0, .Lp4_blk              /* 无符号判定：同步拒绝 <0 与 >max */
    c.mv t3, a0                        /* 暂存 ch1 于 t3 */
    add  a0, a4, a5                    /* ch2 指针 (+8 或 +4) */
    jal  ra, v2_dbg_be32               /* a0 = ch2 */
    c.addi a5, -4
    c.beqz a5, 3f                      /* a5==4 (bal)：校验 ch2 == ch1 */
    neg  t3, t3                        /* a5==8 (mixer)：校验 ch2 == -ch1 */
3:
    c.addi a5, 4
    bne  t3, a0, .Lp4_blk
    c.addi a4, 4
    c.addi a1, -1
    c.bnez a1, 2b
    j    v2_dbg_i2c_grd_ok
.Lp4_blk:
    j    v2_dbg_i2c_blk

/* 读取 4 B 大端无符号数：a0=ptr -> a0=u32_be（纯叶子，仅改写 a0, a2, a3, t0） */
.globl v2_dbg_be32
v2_dbg_be32:
    c.li a3, 4
    c.li a2, 0
4:
    c.slli a2, 8
    lbu  t0, 0(a0)
    or   a2, a2, t0
    c.addi a0, 1
    c.addi a3, -1
    c.bnez a3, 4b
    c.mv a0, a2
    ret

#endif
