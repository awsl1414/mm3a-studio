export const errors = {
  byCode: {
    INVALID_ARGS: '参数超出协议允许范围',
    DEVICE_NOT_FOUND: '未检测到已连接的 MOONDROP MM3A 设备',
    IDENTITY_REJECTED: '设备身份 Fail-Closed 校验未通过，已拒绝连接',
    FLASH_PROTECTION_BLOCKED: 'ADR-002 SPI NOR Flash 寿命保护已拦截高频写入',
    UNSUPPORTED_CAPABILITY: '当前固件轨道不支持该功能',
    PROTOCOL_ERROR: '设备通信协议校验异常',
    FOT_VALIDATION_FAILED: '.fot 固件容器安全校验失败',
    OTA_PREFLIGHT_FAILED: 'BLE FF15 OTA 刷前安全预检未通过',
    TRANSPORT_IO: '设备传输层 I/O 异常或超时',
    DAEMON_UNAVAILABLE: '本地 mm3a-daemon 守护进程不可用',
    INTERNAL_ERROR: '应用内部状态或 IPC 调用异常',
  },
  features: {
    input_source_switch: '切换输入源',
    lr_reverse: '左右声道互换',
    auto_sleep: '动态自动休眠',
    led_rgb_dimming: '24-bit WS2812B 调光与自定义 RGB',
    lr_balance: '左右精细平衡',
    mono_downmix: '单声道监听缩混',
    boot_default_input: '开机默认输入源持久化',
    bt_advanced_ctrl: 'v2.1 蓝牙配对与 PDL 管理',
    bt_multipoint_labs: '蓝牙一拖二 Labs 开关',
    acm_i2c_debug: '双 ACM8625S 受控 I2C 调试',
    debug_ram_snapshot: '只读 RAM / NVRAM 诊断快照',
  },
  byReason: {
    flash_wear_guard:
      '原厂 1.2.5 下高频 HID 0x23 (PRE_GAIN) 写入会擦写不可更换的内部 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite / v2-full。',
    unsupported_capability: (featureLabel: string, currentTrack: string, requiredTrack: string) =>
      `当前固件轨道（${currentTrack}）不支持「${featureLabel}」，请升级至 ${requiredTrack}。`,
    peq_band_index_out_of_range: (index: string, bandCount: string) =>
      `PEQ 频段索引越界：期望 0..${bandCount}，实际为 ${index}。`,
    peq_freq_out_of_range: (freqHz: string, minHz: string, maxHz: string) =>
      `PEQ 中心频率越界：必须在 ${minHz}–${maxHz} Hz 之间，实际为 ${freqHz} Hz。`,
    peq_q_out_of_range: (q: string, minQ: string, maxQ: string) =>
      `PEQ 品质因数 (Q) 越界：必须在 ${minQ}–${maxQ} 之间，实际为 ${q}。`,
    peq_gain_out_of_range: (gainDb: string, minDb: string, maxDb: string) =>
      `PEQ 单段增益越界：必须在 ${minDb} 至 ${maxDb} dB 之间，实际为 ${gainDb} dB。`,
    pre_gain_out_of_range: (preGainDb: string, minDb: string, maxDb: string) =>
      `PRE_GAIN 必须严格钳位在 [${minDb}, ${maxDb}] dB 内（严禁正增益防削波，勘误 E-07），实际为 ${preGainDb} dB。`,
    master_volume_out_of_range: (volume: string, max: string) =>
      `主音量档位越界：必须在 0–${max} 之间，实际为 ${volume}。`,
    auto_sleep_timeout_out_of_range: (timeoutSec: string, minSec: string, maxSec: string) =>
      `自动休眠超时秒数必须为 0（原厂默认）或 ${minSec}–${maxSec} 秒，实际为 ${timeoutSec} 秒。`,
    peq_band_count_invalid: (actualCount: string, expectedCount: string) =>
      `原子批量 PEQ 写入必须恰好包含 ${expectedCount} 个频段，实际为 ${actualCount} 个。`,
    peq_band_index_duplicate: (duplicateIndex: string) =>
      `PEQ 频段索引重复：Band #${duplicateIndex}，请确保 0..7 唯一。`,
    peq_bands_invalid: (detail: string) => `PEQ 频段集合校验未通过：${detail}`,
    forbidden_command: (cmd: string) =>
      `安全护栏已永久封锁高危指令 ${cmd}（禁止有线刷机或未确认高危旁路）。`,
    lr_balance_out_of_range: (balanceDb: string, minDb: string, maxDb: string) =>
      `左右精细平衡必须在 [${minDb}, +${maxDb}] dB 之间，实际为 ${balanceDb} dB。`,
    hid_not_connected: '未连接 USB HID 0x4B 设备，请检查数据线连接后重试。',
    ble_not_connected: '未连接 BLE GATT 外设，请确认音箱蓝牙已开启并在范围内。',
    no_transport: '尚未建立任何可用设备通道（USB HID 或 BLE），请等待设备连接。',
    mislabeled_qualcomm_e10: (sizeFormatted: string) =>
      `已拦截误标的高通 APPUHDR5 固件（${sizeFormatted} B，勘误 E-10：非 Bluetrum MM3A 镜像）。`,
    invalid_size: (actualFormatted: string, expectedFormatted: string) =>
      `.fot 容器大小异常：实际 ${actualFormatted} B，必须精确等于 ${expectedFormatted} B。`,
    invalid_magic: '无效的 .fot 文件头魔数（缺少 Bluetrum FOT\\0 标识）。',
    invalid_product_id: (actualPid: string, expectedPid: string) =>
      `ROM Product ID 不匹配：实际 ${actualPid}，期望 MM3A ${expectedPid}。`,
    crc_mismatch: '固件容器或帧 CRC 校验失败，请重新下载并校验文件完整性。',
    manifest_rejected: (version: string) =>
      `固件条目（版本 ${version}）命中安全基线黑名单，已拒绝加载。`,
    identity_rejected: '设备 VID/PID 或 BLE 服务特征未通过 Fail-Closed 身份核验，已拒绝访问。',
    stale_generation: (expected: string, current: string) =>
      `设备会话代际已过期（期望 ${expected}，当前 ${current}），请重新连接设备。`,
    hid_command_collision: (expectedCmd: string, actualCmd: string) =>
      `检测到 USB HID 0x4B 响应串包冲突（期望 ${expectedCmd}，实际 ${actualCmd}）；请关闭浏览器 WebHID 或其他控制程序后重试。`,
    readback_mismatch: (field: string, expected: string, actual: string) =>
      `写后回读对账失败（字段 ${field}：期望 ${expected}，实际 ${actual}）。`,
    ble_timeout: (operation: string, timeoutMs: string) =>
      `等待 BLE ${operation} 响应超时（${timeoutMs} ms）。`,
    ota_preflight_failed:
      'BLE FF15 OTA 刷前安全预检未通过，请逐项确认蓝牙模式、拔除 USB-C 与稳定交流供电。',
    multipoint_ldac_mutex:
      '开启蓝牙一拖二 Labs 时必须勾选风险确认并允许自动关闭 Sony LDAC，防止双 A2DP 内存缓冲溢出。',
    dangerous_confirm_required:
      '高危指令 HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），必须经二次确认后方可执行。',
    autoeq_insufficient_points:
      'AutoEQ 至少需要 2 个合法的（频率 Hz, 声压 dB）测量点，请检查粘贴的 CSV / REW 数据。',
    apo_empty_document: '未在文本中识别到合法的 Equalizer APO / REW Filter 或 Preamp 行。',
    community_credentials_required: '请输入水月雨社区账号以及密码或验证码。',
    community_auth_required: '请先登录水月雨官方社区账号后再执行发布操作。',
  },
  fallbackWithDetail: (baseMessage: string, technicalDetail: string) =>
    `${baseMessage}（${technicalDetail}）`,
} as const;
