/* MOONDROP MM3A 统一固件 v2/v2.1 共享常量与 RAM/NVRAM 偏移定义 */

/* R1 共享 RWX RAM 镜像（0x0002BBE0..0x0002BBFF，相对 0x0002C000 的负偏移） */
.equ V2_RAM_HI,               0x2C
.equ V2_CFG_MAGIC_OFF,        -0x420   /* 0x0002BBE0: u16 LE magic = 0x3256 ("V2") */
.equ V2_CFG_VER_OFF,          -0x41E   /* 0x0002BBE2: u8 schema_ver = 1 */
.equ V2_CFG_FLAGS_OFF,        -0x41D   /* 0x0002BBE3: u8 flags */
.equ V2_CFG_SLEEP_TMO_OFF,    -0x41C   /* 0x0002BBE4: u16 LE sleep_timeout_sec */
.equ V2_CFG_LED_BRI_OFF,      -0x41A   /* 0x0002BBE6: u8 led_brightness (0..255) */
.equ V2_CFG_RGB_R_OFF,        -0x419   /* 0x0002BBE7: u8 custom_rgb[0] R */
.equ V2_CFG_RGB_G_OFF,        -0x418   /* 0x0002BBE8: u8 custom_rgb[1] G */
.equ V2_CFG_RGB_B_OFF,        -0x417   /* 0x0002BBE9: u8 custom_rgb[2] B */
.equ V2_CFG_BOOT_SRC_OFF,     -0x416   /* 0x0002BBEA: u8 boot_default_source */
.equ V2_CFG_RESV0_OFF,        -0x415   /* 0x0002BBEB..0x0002BBEE: reserved[4] */
.equ V2_CFG_CRC8_OFF,         -0x411   /* 0x0002BBEF: u8 crc8 */

/* 易失控制块（0x0002BBF0..0x0002BBFF，开机由 0x1003115E 自动清零） */
.equ V2_VOL_COMMIT_REQ_OFF,   -0x410   /* 0x0002BBF0: u8 v2_flash_commit_req */
.equ V2_VOL_UAC_MUTED_OFF,    -0x40F   /* 0x0002BBF1: u8 v2_uac_muted */
.equ V2_VOL_VER_OFF,          -0x40E   /* 0x0002BBF2: u8 v2_patch_major_minor (0x20) */
.equ V2_VOL_PROFILE_OFF,      -0x40D   /* 0x0002BBF3: u8 v2_profile_id (1/2/3) */
.equ V2_VOL_DEBUG_ARMED_OFF,  -0x40C   /* 0x0002BBF4: u8 v2_debug_armed (0=休眠) */
.equ V2_VOL_MONO_EN_OFF,      -0x40B   /* 0x0002BBF5: u8 v2_mono_downmix_en */
.equ V2_VOL_L_TRIM_OFF,       -0x40A   /* 0x0002BBF6: u16 LE left_trim_steps (0..480) */
.equ V2_VOL_R_TRIM_OFF,       -0x408   /* 0x0002BBF8: u16 LE right_trim_steps (0..480) */
.equ V2_VOL_DBG_HEAD_OFF,     -0x406   /* 0x0002BBFA: u8 v2_debug_log_head */
.equ V2_VOL_DBG_RING_OFF,     -0x405   /* 0x0002BBFB..0x0002BBFF: 5 B 环形诊断日志 */

/* v2_cfg_t flags 位掩码（对齐 manifest.json nvramLayout.flagBits） */
.equ V2_FLAG_LR_REVERSE,      0x01
.equ V2_FLAG_AUTO_SLEEP,      0x02
.equ V2_FLAG_LED_CUSTOM_RGB,  0x04
.equ V2_FLAG_PROMPT_MUTE,     0x08
.equ V2_FLAG_BOOT_OVR,        0x10
.equ V2_FLAG_USB_KEEPALIVE,   0x20
.equ V2_FLAG_VALID_MASK,      0x3F

/* 协议与 NVRAM 常量 */
.equ V2_NVRAM_KEY,            0xC0
.equ V2_NVRAM_SIZE,           16
.equ V2_MAGIC_U16,            0x3256
.equ V2_SCHEMA_VER,           1
.equ V2_SNAPSHOT_MAGIC_P0,    0x20
.equ V2_SNAPSHOT_MAGIC_P1,    0x21
.equ V2_STOCK_SLEEP_TMO,      0x473    /* 1,139 s */
.equ V2_STOCK_OFF_DEFAULT,    9000     /* 9,000 s */

/* 系统与硬件 RAM 基址 */
.equ SYS_HI,                  0x4E
.equ MODE_LO,                 0x4C0    /* 0x4E4C0: MODE */
.equ SYS_LO,                  0x4EC    /* 0x4E4EC: SYSTEM */
.equ MASTER_VOL_LO,           0x4F1    /* 0x4E4F1: master volume (0..16) */
.equ EQ_ACTIVE_LO,            0x4F4    /* 0x4E4F4: EQ_ACTIVE */
.equ OFF_DEFAULT_LO,          0x50C    /* 0x4E50C: SYS+0x20 */
.equ OFF_TIMER_LO,            0x514    /* 0x4E514: SYS+0x28 */
.equ LDAC_EN_LO,              0x53B    /* 0x4E53B: SYS+0x4F */
.equ SAMPLE_RATE_LO,          0x53E    /* 0x4E53E: SYS+0x52 */
.equ LED_STATE_LO,            0x547    /* 0x4E547: SYS+0x5B */
.equ LED_BLANK_LO,            0x548    /* 0x4E548: SYS+0x5C */
.equ PROMPT_MUTE_LO,          0x54C    /* 0x4E54C: SYS+0x60 */
.equ LR_REV_LO,               0x551    /* 0x4E551: SYS+0x65 */
.equ SOURCE_LO,               0x557    /* 0x4E557: SOURCE */
.equ AWAKE_LO,                0x55A    /* 0x4E55A: SYS+0x6E */
.equ ANALOG_SILENCE_LO,       0x55E    /* 0x4E55E: SYS+0x72 */
.equ SPK_MUTE_LO,             0x56D    /* 0x4E56D: SYS+0x81 */

/* ACM8625S 8 位 I2C 地址（主右 0x58，副左 0x5C） */
.equ ACM_RIGHT_ADDR,          0x58
.equ ACM_LEFT_ADDR,           0x5C
.equ ACM_MAX_BALANCE_STEPS,   480      /* 480 * 0.05 dB = 24.00 dB 纯衰减上限 */
.equ ACM_STEP_MUL_K,          0xFE87D405 /* round(10^(-0.05/20) * 2^32) */
.equ ACM_MONO_POS_Q923,       0x005A8279 /* +0.7071 (-3 dB) Q9.23 */
.equ ACM_MONO_NEG_Q923,       0xFFA57D87 /* -0.7071 (-3 dB 180° 反相) Q9.23 */
