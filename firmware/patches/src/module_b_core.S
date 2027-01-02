/* Module B 核心（洞位 C2：0x10019A14..0x10019BFF，492 B） */
#include "v2_common.inc"

.section .hook_01e1f0, "ax"
    j    v2_msg794_guard

.section .hook_024e34, "ax"
    jal  ra, v2_cfg_boot_load

/* O-1 (0 B 洞位，全三档共享)：消除 stock_led_update 末尾无条件 0x4E541=1 覆写，恢复 stock_led_rgb_commit 脏检测 */
.section .hook_0285bc, "ax"
    c.nop
    c.nop
    c.nop

#ifdef V2_ENABLE_FULL
.section .hook_024edc, "ax"
    jal  ra, v2_boot_src_override

.section .hook_0285b8, "ax"
    jal  ra, v2_led_filter_commit
#endif

.section .cave_c2, "ax"

/* 1. msg 0x794 Flash 磨损门控 */
.globl v2_msg794_guard
v2_msg794_guard:
    lui  a5, V2_RAM_HI
    lbu  a4, V2_VOL_COMMIT_REQ_OFF(a5)
    c.beqz a4, .Lram_only
    sb   zero, V2_VOL_COMMIT_REQ_OFF(a5)
#ifdef V2_ENABLE_FULL
    jal  ra, v2_peq_save_all_sync
#else
    jal  ra, stock_peq_cm_save
#endif
    lbu  a0, 0x8(s1)
    jal  ra, stock_eq_apply
    lbu  a0, 0x8(s1)
    jal  ra, stock_eq_cm_save
    j    stock_msg794_done
.Lram_only:
    lbu  a0, 0x8(s1)
    jal  ra, stock_eq_apply
    j    stock_msg794_done

/* 3. CRC-8/SMBUS (poly 0x07, init 0x00): a0=buf, a1=len -> a0=crc8 */
.globl v2_crc8
v2_crc8:
    c.li a2, 0
    c.li a5, 0x07
.Lcb:
    c.beqz a1, .Lcd
    lbu  a3, 0(a0)
    c.xor a2, a3
    c.addi a0, 1
    c.addi a1, -1
    c.li a4, 8
.Lcbit:
    andi a3, a2, 0x80
    c.slli a2, 1
    c.beqz a3, 1f
    c.xor a2, a5
1:
    c.addi a4, -1
    c.bnez a4, .Lcbit
    c.j  .Lcb
.Lcd:
    andi a0, a2, 0xFF
    ret

/* 4. 持久化 v2_cfg_ram (0x2BBE0..0x2BBEF) -> NVRAM Page 0 0xC0..0xCF */
.globl v2_cfg_save_sync
v2_cfg_save_sync:
    jalr t0, tp, 0x84
.globl v2_cfg_save_body
v2_cfg_save_body:
    lui  s0, V2_RAM_HI
    addi s0, s0, V2_CFG_MAGIC_OFF
    li   a4, V2_MAGIC_U16
    sh   a4, 0(s0)
    c.li a4, V2_SCHEMA_VER
    sb   a4, 2(s0)
    c.mv a0, s0
    c.li a1, 15
    c.jal v2_crc8
    sb   a0, 15(s0)
    c.mv a0, s0
    li   a1, V2_NVRAM_KEY
    c.li a2, V2_NVRAM_SIZE
    jal  ra, stock_cm_write
    jal  ra, stock_cm_sync
    jalr zero, tp, 0xbe

/* 5. 冷启 NVRAM 加载与恢复（钩子 0x024E34） */
.globl v2_cfg_boot_load
v2_cfg_boot_load:
    jalr t0, tp, 0x84
    jal  ra, stock_prompt_nvram_load

    lui  s0, V2_RAM_HI
    li   a4, V2_SNAPSHOT_MAGIC_P0
    sb   a4, V2_VOL_VER_OFF(s0)
    c.li a4, V2_PROFILE_ID
    sb   a4, V2_VOL_PROFILE_OFF(s0)

    addi s0, s0, V2_CFG_MAGIC_OFF
    c.mv a0, s0
    li   a1, V2_NVRAM_KEY
    c.li a2, V2_NVRAM_SIZE
    jal  ra, stock_cm_read

    lhu  a4, 0(s0)
    li   a5, V2_MAGIC_U16
    bne  a4, a5, .Lboot_def
    lbu  a4, 2(s0)
    c.addi a4, -V2_SCHEMA_VER
    c.bnez a4, .Lboot_def
    c.mv a0, s0
    c.li a1, 15
    c.jal v2_crc8
    lbu  a4, 15(s0)
#ifdef V2_ENABLE_FULL
    bne  a0, a4, .Lboot_def
    lbu  a4, 3(s0)
    andi a5, a4, ~V2_FLAG_VALID_MASK
    c.bnez a5, .Lboot_def
    andi a5, a4, V2_FLAG_LED_MODE_MASK
    addi a5, a5, -V2_FLAG_LED_MODE_MASK
    c.bnez a5, .Lboot_apply
#else
    beq  a0, a4, .Lboot_apply
#endif

.Lboot_def:
    li   a4, 0x00013256
    c.sw a4, 0(s0)
    li   a4, 0x0AFF0000
    c.sw a4, 4(s0)
    li   a4, 0x00FF0A0A
    c.sw a4, 8(s0)
    sw   zero, 12(s0)

.Lboot_apply:
    lbu  a4, 3(s0)
    andi a5, a4, V2_FLAG_LR_REVERSE
    sb   a5, 0x65(s1)
#ifdef V2_ENABLE_FULL
    andi a5, a4, V2_FLAG_AUTO_SLEEP
    c.bnez a5, 1f
    c.li a5, -1
    c.sw a5, 0x20(s1)
1:
    /* H-3: 以原厂键 0xEB (已由 stock_prompt_nvram_load 载入 0x60(s1)) 为 PROMPT_MUTE 唯一真相源，
     * 反向同步镜像至 0x2BBE3 bit3，彻底消除 0xEB 与 0xC0 bit3 或运算脑裂。
     */
    lbu  a5, 0x60(s1)
    c.andi a4, ~V2_FLAG_PROMPT_MUTE
    c.beqz a5, 2f
    ori  a4, a4, V2_FLAG_PROMPT_MUTE
2:
    sb   a4, 3(s0)
    jal  ra, v2_cfg_ext_boot_load
#endif
    j    v2_vol_boot_restore_and_ret

#ifdef V2_ENABLE_FULL
/* 7. WS2812B 亮度缩放、自定义 24-bit RGB (mode=1) 与音乐 VU 律动 (mode=2) 过滤（钩子 0x0285B8）
 * O-2 压缩：字节存储栈帧保存 B/G/R 原值；O-5：sltiu t1,t1,2 保留 LED_STATE==0(关) 与 LED_STATE==1(BT 配对呼吸)。
 */
.globl v2_led_filter_commit
v2_led_filter_commit:
    c.addi sp, -16
    c.swsp ra, 12(sp)
    c.lui a5, 0x14
    addi a5, a5, 0x344                 /* a5 = &B(0x14344), +4=G, +8=R, +0x24=VU_AVG(0x14368) */
    lbu  a3, 0(a5)
    c.swsp a3, 0(sp)
    lbu  a3, 4(a5)
    c.swsp a3, 4(sp)
    lbu  a3, 8(a5)
    c.swsp a3, 8(sp)
    c.mv a0, a5
    c.li a1, 4
    lui  t0, V2_RAM_HI
    lbu  a4, V2_CFG_LED_BRI_OFF(t0)
    c.beqz a4, .Lled_do                /* bri=0 强制输出 (0,0,0)，夜间全黑绝不被音乐打破 */
    c.addi a4, 1                       /* bri=1..255 -> 2..256；(x*256)>>8 == x */
    lbu  t1, 0x5c(s0)
    bnez t1, .Lled_do
    lbu  t1, 0x5b(s0)
    sltiu t1, t1, 2                    /* O-5: 保留 LED_STATE==0 (关闭) 与 LED_STATE==1 (BT 配对蓝呼吸) */
    bnez t1, .Lled_do
    lbu  t1, V2_CFG_FLAGS_OFF(t0)
    andi t2, t1, V2_FLAG_LED_MODE_MASK /* bit2(CUSTOM_RGB) | bit6(VU_RHYTHM) */
    beqz t2, .Lled_do
    addi a0, t0, V2_CFG_RGB_B_OFF      /* mode=1/2 均取用户 24-bit RGB（B->G->R） */
    c.li a1, -1
    andi t1, t1, V2_FLAG_LED_VU_RHYTHM
    beqz t1, .Lled_do
    jal  ra, v2_led_vu_scale
.Lled_do:
    c.li a2, 3
1:
    lbu  a3, 0(a0)
    mul  a3, a3, a4
    c.srli a3, 8
    sb   a3, 0(a5)
    c.add a0, a1
    c.addi a5, 4
    c.addi a2, -1
    c.bnez a2, 1b
    jal  ra, stock_led_rgb_commit
    c.lui a5, 0x14
    addi a5, a5, 0x344
    c.lwsp a3, 0(sp)
    sb   a3, 0(a5)
    c.lwsp a3, 4(sp)
    sb   a3, 4(a5)
    c.lwsp a3, 8(sp)
    sb   a3, 8(a5)
    c.lwsp ra, 12(sp)
    c.addi16sp sp, 16
    ret

.section .cave_c12_led, "ax"
/* 6. 开机默认输入源覆盖（钩子 0x024EDC） */
.globl v2_boot_src_override
v2_boot_src_override:
    lui  a4, V2_RAM_HI
    lbu  a5, V2_CFG_FLAGS_OFF(a4)
    c.andi a5, V2_FLAG_BOOT_OVR
    c.beqz a5, .Lbsrc_stk
    lbu  a5, V2_CFG_BOOT_SRC_OFF(a4)
    c.li a4, 5
    bgeu a5, a4, .Lbsrc_stk
    sb   a5, 0x6b(s1)
    ret
.Lbsrc_stk:
    lbu  a5, 0x6b(s1)
    ret

/* 7b. WS2812B 音乐 VU 律动纯整数缩放因子（a5=&0x14344, a4=bri+1 -> a4=eff_scale） */
.globl v2_led_vu_scale
v2_led_vu_scale:
    lhu  t1, 0x24(a5)                  /* *(u16*)0x14368 (HiFi4 实时综合 VU) */
    srli t1, t1, 8                     /* vu8 = vu16 >> 8 (0..255) */
    li   t2, 240
    mul  t1, t1, t2
    srli t1, t1, 8
    addi t1, t1, 17                    /* mod + 1 = 16 + ((vu8 * 240) >> 8) + 1 (17..256) */
    mul  a4, a4, t1
    c.srli a4, 8                       /* eff_scale = ((bri + 1) * (mod + 1)) >> 8 */
    ret

.section .cave_c11, "ax"
/* 4b. 持久化 boot 配置前先同步原厂键 0xEB (入参 a0 = 0x4E54C, PROMPT_MUTE SSOT，修 H-3)，复用同一次 cm_sync */
.globl v2_cfg_save_boot_sync
v2_cfg_save_boot_sync:
    jalr t0, tp, 0x84
    li   a1, V2_PROMPT_NVRAM_KEY
    c.li a2, 1
    jal  ra, stock_cm_write
    j    v2_cfg_save_body

.section .cave_c23_helpers, "ax"
/* 2. BT 断连 180 s 超时动态判定（移入 C23 释放 M4 24 B 余量） */
.globl v2_bt_disc_timeout
v2_bt_disc_timeout:
    lui  a4, V2_RAM_HI
    lbu  a4, V2_CFG_FLAGS_OFF(a4)
    c.andi a4, V2_FLAG_AUTO_SLEEP
    c.beqz a4, 1f
    addi a4, zero, 180
    ret
1:
    c.li a4, -1
    ret
#endif
