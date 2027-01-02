/* MOONDROP MM3A 统一固件 v2/v2.1/v2-debug 共享常量与 RAM/NVRAM 偏移定义 */

/* R0 末尾保留 1 B 易失防爆音与 BLE USB 保活状态字节（0x0002BBDF，.fot 内保持全零，冷启自动清零） */
.equ V2_POP_FLAGS_OFF,        -0x421   /* 0x0002BBDF: bit0=DEFER_UNMUTE, bit1=ACM_MUTED, bit2=ENTER_DEFER, bit3=BLE_USB_KA_TMP */
.equ POP_DEFER_UNMUTE,        0x01
.equ POP_ACM_MUTED,           0x02
.equ POP_ENTER_DEFER,         0x04
.equ POP_BLE_USB_KA_TMP,      0x08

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

/* 易失控制块与扩展镜像（0x0002BBF0..0x0002BBFF，开机由 0x1003115E 自动清零） */
.equ V2_VOL_COMMIT_REQ_OFF,   -0x410   /* 0x0002BBF0: u8 v2_flash_commit_req */
.equ V2_VOL_EXT_FLAGS_OFF,    -0x40F   /* 0x0002BBF1: bits[1:0]=持久镜像(0xD0), bits[3:2]=会话易失运行态, bit4=V2_RUN_BT_PAIR2(一次性二拖一配对发现锁存) */
.equ V2_VOL_VER_OFF,          -0x40E   /* 0x0002BBF2: u8 v2_patch_major_minor (0x20) */
.equ V2_VOL_PROFILE_OFF,      -0x40D   /* 0x0002BBF3: u8 v2_profile_id (1/2/3) */
.equ V2_VOL_DEBUG_ARMED_OFF,  -0x40C   /* 0x0002BBF4: u8 v2_debug_armed (0=休眠) */
.equ V2_VOL_MONO_EN_OFF,      -0x40B   /* 0x0002BBF5: u8 v2_mono_downmix_en (强制临时) */
.equ V2_VOL_L_TRIM_OFF,       -0x40A   /* 0x0002BBF6: u16 LE left_trim_steps (0..480) */
.equ V2_VOL_R_TRIM_OFF,       -0x408   /* 0x0002BBF8: u16 LE right_trim_steps (0..480) */
.equ V2_VOL_DBG_HEAD_OFF,     -0x406   /* 0x0002BBFA: u8 v2_debug_log_head */
.equ V2_VOL_DBG_RING_OFF,     -0x405   /* 0x0002BBFB..0x0002BBFF: 5 B 环形诊断日志 */

/* R2 18 段 PEQ 扩展 RAM 镜像（0x00017FB4..0x00017FFF，与 Page 8 0x840..0x88B 1:1 对应） */
.equ V2_PEQ_EXT_RAM_HI,       0x18
.equ V2_PEQ_EXT_RAM_OFF,      -0x4C    /* 0x00017FB4: v2_peq_ext_t 起始 */
.equ V2_PEQ_EXT_BANDS_OFF,    -0x48    /* 0x00017FB8: bands_ext[0..9] (70 B) */
.equ V2_PEQ_BASE_NVRAM_KEY,   0x800    /* Page 8 0x800..0x83B: 原厂 8 段 PEQ (60 B) */
.equ V2_PEQ_EXT_NVRAM_KEY,    0x840    /* Page 8 0x840..0x88B: 扩展 10 段 PEQ (76 B) */
.equ V2_EQ_ACTIVE_NVRAM_KEY,  0xF3     /* Page 0 0xF3: EQ_ACTIVE (1 B) */
.equ V2_PEQ_EXT_SIZE,         76
.equ V2_PEQ_EXT_MAGIC_U16,    0x4550   /* "PE" */
.equ V2_PEQ_EXT_SCHEMA_VER,   1
.equ V2_PEQ_MAX_BANDS,        18
.equ V2_PEQ_ROLLBACK_MAX_FREQ, 23999   /* 48 kHz Nyquist 上界：Page 8 0x800 仅落盘 freq < 24000 Hz */
.equ V2_PEQ_MAX_GAIN_60,      1440     /* 内部 1/60 dB 增益绝对值上限：±24.00 dB */
.equ V2_PEQ_MAX_GAIN_Q88,     6144     /* USB HID 0x09 Q8.8 (1/256 dB) 增益绝对值上限：±24.00 dB */
.equ V2_CAP_PEQ_18BAND,       0x01     /* HID 0x26 page=1 p[12] bit0 */
.equ V2_CAP_FINE_VOL_100,     0x02     /* HID 0x26 page=1 p[12] bit1 */
.equ V2_COMPACT_CAP_PEQ_18,   0x10     /* GAIA F31 op 0x07 p[15] bit4 */
.equ V2_COMPACT_CAP_FINE_VOL_100, 0x20 /* GAIA F31 op 0x07 p[15] bit5 */

/* 单调构建修订号（由 build_patch.py 从 manifest.json v2FirmwareRelease.buildRevision 注入）与 F23 op 0x03 能力位 */
#ifndef V2_BUILD_REV
#error "V2_BUILD_REV must be injected by build_patch.py from firmware/baselines/manifest.json"
#endif
.equ V2_COMPAT_PEQ_18BAND,    0x01
.equ V2_COMPAT_FINE_VOL_100,  0x02
.equ V2_COMPAT_DEBUG_AGENT,   0x04
#ifdef V2_ENABLE_DEBUG
.equ V2_BUILD_COMPAT_FLAGS,   (V2_COMPAT_PEQ_18BAND | V2_COMPAT_FINE_VOL_100 | V2_COMPAT_DEBUG_AGENT)
#elif defined(V2_ENABLE_FULL)
.equ V2_BUILD_COMPAT_FLAGS,   (V2_COMPAT_PEQ_18BAND | V2_COMPAT_FINE_VOL_100)
#else
.equ V2_BUILD_COMPAT_FLAGS,   (V2_COMPAT_FINE_VOL_100)
#endif
.equ V2_BUILD_INFO_WORD,      (((V2_BUILD_COMPAT_FLAGS) << 24) | (((V2_BUILD_REV) & 0xFFFF) << 8) | ((V2_PROFILE_ID) & 0xFF))

/* 0..100 精细主音量常量（0.50 dB/步，回滚安全双 NVRAM） */
.equ V2_VOL_FINE_MAX,         100
.equ V2_VOL_FINE_NVRAM_KEY,   0xE0     /* Page 0 0xE0..0xE1: [vol_100, vol_100 ^ 0xA5] */
.equ V2_VOL_FINE_XOR_MASK,    0xA5
.equ V2_VOL_HALF_DB_MUL_K,    0xF1ADF93D /* round(10^(-0.50/20) * 2^32) */

/* v2_cfg_t flags 位掩码（对齐 manifest.json nvramLayout.flagBits） */
.equ V2_FLAG_LR_REVERSE,      0x01
.equ V2_FLAG_AUTO_SLEEP,      0x02
.equ V2_FLAG_LED_CUSTOM_RGB,  0x04
.equ V2_FLAG_PROMPT_MUTE,     0x08
.equ V2_FLAG_BOOT_OVR,        0x10
.equ V2_FLAG_USB_KEEPALIVE,   0x20
.equ V2_FLAG_LED_VU_RHYTHM,   0x40
.equ V2_FLAG_LED_MODE_MASK,   0x44     /* bit2(CUSTOM_RGB) | bit6(VU_RHYTHM) 严格互斥 */
.equ V2_FLAG_VALID_MASK,      0x7F

/* v2_cfg_ext flags 位掩码（对齐 manifest.json nvramLayoutExt.flagBits）
 * 0x0002BBF1 拆分：bits[1:0] 为持久化镜像（落盘 0xD0 前严格 & 0x03），bits[3:2] 为上电会话运行态，
 * bit4 (V2_RUN_BT_PAIR2) 为一次性 2nd-Device 配对发现锁存（满槽/禁扫/关一拖二/清 PDL 自动清零，绝不落盘）。
 */
.equ V2_EXT_FLAG_MULTIPOINT,  0x01
.equ V2_EXT_FLAG_BT_GAME,     0x02
.equ V2_EXT_FLAG_VALID_MASK,  0x03
.equ V2_RUN_MULTIPOINT,       0x04
.equ V2_RUN_BT_GAME,          0x08
.equ V2_RUN_BT_PAIR2,         0x10

/* 协议与 NVRAM 常量 */
.equ V2_VOL_NVRAM_KEY,        0x04     /* 原厂 Page 0 0x04: master volume */
.equ V2_NVRAM_KEY,            0xC0     /* Page 0 0xC0..0xCF: v2_cfg_t (16 B) */
.equ V2_NVRAM_EXT_KEY,        0xD0     /* Page 0 0xD0..0xDF: v2_cfg_ext (16 B) */
.equ V2_PROMPT_NVRAM_KEY,     0xEB     /* 原厂 Page 0 0xEB: PROMPT_MUTE (1 B, SSOT) */
.equ V2_LDAC_NVRAM_KEY,       0xF7     /* 原厂 Page 0 0xF7: LDAC enable */
.equ V2_NVRAM_SIZE,           16
.equ V2_MAGIC_U16,            0x3256   /* "V2" */
.equ V2_EXT_MAGIC_U16,        0x4532   /* "2E" */
.equ V2_SCHEMA_VER,           1
.equ V2_EXT_SCHEMA_VER,       1
.equ V2_SNAPSHOT_MAGIC_P0,    0x20
.equ V2_SNAPSHOT_MAGIC_P1,    0x21
.equ V2_STOCK_SLEEP_TMO,      0x473    /* 1,139 s */
.equ V2_STOCK_OFF_DEFAULT,    9000     /* 9,000 s */

/* HID 0x24 / GAIA F31 op 0x04 音量模式哨兵 */
.equ V2_VOL_MODE_REL,         0xFE
.equ V2_VOL_MODE_MUTE_ONLY,   0xFF
.equ V2_VOL_MUTE_KEEP,        0xFF

/* 系统与硬件 RAM 基址 */
.equ SYS_HI,                  0x4E
.equ MODE_LO,                 0x4C0    /* 0x4E4C0: MODE */
.equ SYS_LO,                  0x4EC    /* 0x4E4EC: SYSTEM */
.equ MASTER_VOL_LO,           0x4F1    /* 0x4E4F1: master volume (0..100) */
.equ EQ_ACTIVE_LO,            0x4F4    /* 0x4E4F4: EQ_ACTIVE */
.equ VOL_OFFSET_LO,           0x4FA    /* 0x4E4FA: SYS+0x0E (xcfg vol_offset_0, 实机=1) */
.equ OFF_DEFAULT_LO,          0x50C    /* 0x4E50C: SYS+0x20 */
.equ OFF_TIMER_LO,            0x514    /* 0x4E514: SYS+0x28 */
.equ LDAC_EN_LO,              0x53B    /* 0x4E53B: SYS+0x4F */
.equ SAMPLE_RATE_LO,          0x53E    /* 0x4E53E: SYS+0x52（当前采样率） */
.equ SAMPLE_RATE_PREV_LO,     0x53F    /* 0x4E53F: SYS+0x53（上次同步采样率，func_process 1 s 比对源） */
.equ LED_STATE_LO,            0x547    /* 0x4E547: SYS+0x5B */
.equ LED_BLANK_LO,            0x548    /* 0x4E548: SYS+0x5C */
.equ PROMPT_MUTE_LO,          0x54C    /* 0x4E54C: SYS+0x60 */
.equ LR_REV_LO,               0x551    /* 0x4E551: SYS+0x65 */
.equ SOURCE_LO,               0x557    /* 0x4E557: SOURCE */
.equ AWAKE_LO,                0x55A    /* 0x4E55A: SYS+0x6E */
.equ ANALOG_SILENCE_LO,       0x55E    /* 0x4E55E: SYS+0x72 */
.equ ACM_DIRTY_LO,            0x569    /* 0x4E569: SYS+0x7D（acm_i2s_reinit_if_dirty 脏标志） */
.equ SYS_FLAGS_LO,            0x575    /* 0x4E575: SYS+0x89（bit1=0x02 为原厂 sys_cb.mute，getter 0x100041BA/RAM 0x24DBA；勿读 0x4E56D SYS+0x81） */
.equ SYS_MUTE_BIT,            2        /* 0x4E575 bit1（0x02） */

/* ACM8625S 8 位 I2C 地址（主右 0x58，副左 0x5C） */
.equ ACM_RIGHT_ADDR,          0x58
.equ ACM_LEFT_ADDR,           0x5C
.equ ACM_MAX_PAGE,            0x0F
.equ ACM_MAX_IO_LEN,          16
.equ ACM_VOL_CEILING_VAL,     0xCF     /* P00:0x0F/0x10 写护栏上限 */
.equ ACM_MIXER_MAX_Q923,      0x00B4CE08 /* P04:0x20..0x2F 混音器 +3.00 dB 安全上限 */
.equ ACM_BAL_MAX_Q923,        0x00800000 /* P04:0x7C..0x83 通道平衡 0.00 dB 安全上限 */
.equ ACM_MAX_BALANCE_STEPS,   480      /* 480 * 0.05 dB = 24.00 dB 纯衰减上限 */
.equ ACM_STEP_MUL_K,          0xFE87D405 /* round(10^(-0.05/20) * 2^32) */
.equ ACM_MONO_POS_Q923,       0x005A8279 /* +0.7071 (-3 dB) Q9.23 */
.equ ACM_MONO_NEG_Q923,       0xFFA57D87 /* -0.7071 (-3 dB 180° 反相) Q9.23 */

/* v2-debug 0x3E 自动环形日志事件码 */
.equ V2_DBG_EVT_EP0_SET_MUTE, 0xC1
.equ V2_DBG_EVT_EP0_SET_VOL,  0xC2
.equ V2_DBG_EVT_EP0_GET_CUR,  0xC3
.equ V2_DBG_EVT_EP0_GET_RANGE,0xC4
.equ V2_DBG_EVT_EP0_OTHER,    0xCE
.equ V2_DBG_EVT_DISARM,       0xE0
.equ V2_DBG_EVT_ARM,          0xE1
.equ V2_DBG_EVT_PEEK,         0xE2
.equ V2_DBG_EVT_I2C_READ,     0xD0
.equ V2_DBG_EVT_I2C_WRITE,    0xD1
.equ V2_DBG_EVT_I2C_NACK,     0xDE
.equ V2_DBG_EVT_I2C_BLOCK,    0xDF
