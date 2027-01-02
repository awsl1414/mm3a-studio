/* mm3a-switch GAIA Feature 23 (0x2E) 与 SPP 校验（洞位 M4：0x01EE80..0x01EFEB，364 B）
 * 钩子：
 *   - 0x0281B0 -> audio_feature（v2-full+ 非 0x2E 转发至 C6 v2_gaia_f31_mux）
 *   - 0x028290 -> spp_guard（校验 Classic RFCOMM 帧头 FF <3|4> 00 <len>）
 */
#include "v2_common.inc"

.section .hook_0281b0, "ax"
    j    audio_feature

.section .hook_028290, "ax"
    jal  ra, spp_guard

.section .cave_m4, "ax"
.globl audio_feature
audio_feature:
    /* s0=pdu, s1=len, s2=transport (0=SPP, 1=BLE, 2=ASCII拒绝), a5=pdu[2] */
    andi a5, a5, 0xFE
    li   a4, 0x2E
    beq  a5, a4, .Lf23_enter
#ifdef V2_ENABLE_FULL
    j    v2_gaia_f31_mux
#else
    j    stock_gaia_dispatch_resume
#endif

.Lf23_enter:
    /* 拒绝 transport==2、len<4 或 vendor != 0x001D；C-1: Classic SPP (s2==0) 传入 payload_len，归一化为 4+payload_len */
    li   a4, 2
    bgeu s2, a4, .Lf23_done
    bnez s2, 1f
    c.addi s1, 4
1:
    li   a4, 4
    bltu s1, a4, .Lf23_done
    lbu  a4, 0(s0)
    bnez a4, .Lf23_done
    lbu  a4, 1(s0)
    li   a3, 0x1D
    bne  a4, a3, .Lf23_done
    /* 拒绝通知位（bit 7 置位） */
    lb   a5, 3(s0)
    bltz a5, .Lf23_done

    addi sp, sp, -16
    li   a4, 0x000004FF
    sw   a4, 0(sp)                     /* sp[0..3] = FF 04 00 00 */
    li   a4, 0x002F1D00
    slli a3, a5, 24
    or   a4, a4, a3
    sw   a4, 4(sp)                     /* sp[4..7] = 00 1D 2F op */

    /* F23 op 0x03 (GET_BUILD_INFO) 为纯静态只读元数据，不依赖 SOURCE/MODE 切换稳态 */
    addi a4, a5, -3
    c.bnez a4, .Lf23_chk_src
    j    v2_f23_get_build_info

.Lf23_chk_src:
    /* 检查 SOURCE 与 MODE 一致性（USB source=1 允许 mode=6 或 19） */
    lui  t2, SYS_HI
    lbu  a2, SOURCE_LO(t2)
    lbu  t3, MODE_LO(t2)
    li   a4, 5
    bgeu a2, a4, .Lf23_err_state
    li   a4, 1
    bne  a2, a4, .Lf23_chk_mode
    li   a4, 6
    beq  t3, a4, .Lf23_consistent
.Lf23_chk_mode:
    la   a4, source_to_mode
    add  a4, a4, a2
    lbu  a4, 0(a4)
    bne  t3, a4, .Lf23_err_inprog

.Lf23_consistent:
    li   a4, 1
    beq  a5, a4, .Lf23_get
    li   a4, 2
    beq  a5, a4, .Lf23_set
    li   a3, 1                         /* COMMAND_NOT_SUPPORTED */
    j    .Lf23_err

.Lf23_get:
    li   a4, 4
    bne  s1, a4, .Lf23_err_param
    mv   a3, a2
    j    .Lf23_send_1b

.Lf23_set:
    li   a4, 5
    bne  s1, a4, .Lf23_err_param
    lbu  a3, 4(s0)
    li   a4, 5
    bgeu a3, a4, .Lf23_err_param
    /* 幂等护栏：目标输入源与当前 SOURCE 一致时保持原 MODE（对齐 HID 0x2D，避免 USB MODE 6 被回写 MODE 19 重启控制器） */
    mv   a4, t3
    beq  a3, a2, .Lf23_set_ack
    la   a4, source_to_mode
    add  a4, a4, a3
    lbu  a4, 0(a4)                     /* target_mode */
.Lf23_set_ack:
    sb   a4, 9(sp)                     /* 暂存 target_mode */
    sb   t3, 10(sp)                    /* 暂存原 MODE 快照 */
    sb   zero, 3(sp)                   /* 空载荷响应 */
    mv   a0, sp
    li   a1, 8
    jal  ra, stock_gaia_send
    /* BLE(s2=1) 成功返回 a0!=0；SPP(s2=0) 成功返回 a0==0 */
    beqz s2, .Lf23_chk_spp
    beqz a0, .Lf23_epilogue
    j    .Lf23_commit
.Lf23_chk_spp:
    bnez a0, .Lf23_epilogue
.Lf23_commit:
    lui  t2, SYS_HI
    lbu  a4, MODE_LO(t2)
    lbu  a3, 10(sp)
    bne  a4, a3, .Lf23_epilogue        /* 已被实体按键修改则放弃覆盖 */
    lbu  a4, 9(sp)
    sb   a4, MODE_LO(t2)
#ifdef V2_ENABLE_FULL
    j    v2_f23_ble_usb_keepalive      /* 纯 BLE 切 USB 置位独立易失 RAM POP_BLE_USB_KA_TMP (0x2BBDF bit3，0 Flash 写) */
#else
    j    .Lf23_epilogue
#endif

.globl v2_f23_err_param
v2_f23_err_param:
.Lf23_err_param:
    li   a3, 5
    j    .Lf23_err
.Lf23_err_state:
    li   a3, 6
    j    .Lf23_err
.Lf23_err_inprog:
    li   a3, 7
.Lf23_err:
    ori  a5, a5, 0x80
    sb   a5, 7(sp)
.Lf23_send_1b:
    li   a4, 1
    sb   a4, 3(sp)
    sb   a3, 8(sp)
    mv   a0, sp
    li   a1, 9
    jal  ra, stock_gaia_send

.Lf23_epilogue:
    addi sp, sp, 16
.Lf23_done:
    j    stock_gaia_done

/* spp_guard（钩子 0x028290：s0=外层帧头, s1=剩余长度, a0=s0+4, a1=len, a2=0） */
.globl spp_guard
spp_guard:
    li   a4, 8
    bltu s1, a4, .Lspp_drop
    addi a4, a1, 8
    bltu s1, a4, .Lspp_drop
    lbu  a4, 0(s0)
    li   a3, 0xFF
    bne  a4, a3, .Lspp_drop
    lbu  a4, 1(s0)
    addi a4, a4, -3
    li   a3, 2
    bgeu a4, a3, .Lspp_drop            /* 仅允许 version 3 或 4 */
    lbu  a4, 2(s0)
    bnez a4, .Lspp_drop                /* 仅允许 flags == 0 */
    j    stock_gaia_dispatch
.Lspp_drop:
    ret

/* F23 op 0x03 (GET_BUILD_INFO) 全三档共享只读构建信息，落 M5 保持 M4 >= 12 B 余量 */
.section .cave_m5_f23, "ax"
.globl v2_f23_get_build_info
v2_f23_get_build_info:
    c.li a4, 4
    bne  s1, a4, .Lf23_bi_err
    sb   a4, 3(sp)                     /* sp[3] = 4 B payload len */
    li   a4, V2_BUILD_INFO_WORD        /* [profile_id, rev_lo, rev_hi, compat_flags] */
    c.swsp a4, 8(sp)
    c.mv a0, sp
    c.li a1, 12                        /* 4 B RFCOMM hdr + 4 B GAIA hdr + 4 B payload */
    jal  ra, stock_gaia_send
    c.addi16sp sp, 16
    j    stock_gaia_done
.Lf23_bi_err:
    j    v2_f23_err_param
