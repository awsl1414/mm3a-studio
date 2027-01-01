export const errors = {
  byCode: {
    INVALID_ARGS: '输入参数超出有效范围，请检查后重试',
    DEVICE_NOT_FOUND: '未检测到已连接的 MOONDROP MM3A 音箱',
    IDENTITY_REJECTED: '设备身份校验未通过，已拒绝连接',
    FLASH_PROTECTION_BLOCKED: '当前原厂固件已开启内置存储保护，暂不支持此高频调节',
    UNSUPPORTED_CAPABILITY: '当前固件版本不支持该功能',
    PROTOCOL_ERROR: '设备通信响应异常，操作已取消',
    FOT_VALIDATION_FAILED: '固件文件校验未通过，请确认文件完整且适配 MM3A',
    OTA_PREFLIGHT_FAILED: '无线蓝牙升级前置检查未通过',
    OTA_IN_PROGRESS_BLOCKED: '音箱正在进行无线蓝牙升级，当前操作已暂停',
    TRANSPORT_IO: '设备连接通信异常或超时',
    DAEMON_UNAVAILABLE: '本地设备后台服务未运行或暂时不可用',
    INTERNAL_ERROR: '应用内部状态异常，请刷新后重试',
  },
  features: {
    input_source_switch: '切换输入源',
    master_volume: '应用内硬件主音量',
    lr_reverse: '左右声道互换',
    lr_reverse_temporary: '左右声道互换（临时生效）',
    auto_sleep: '动态自动休眠',
    led_rgb_dimming: '面板指示灯调光与自定义颜色',
    led_blackout: '夜间指示灯一键熄屏',
    lr_balance: '左右精细平衡',
    mono_downmix: '单声道监听缩混',
    boot_default_input: '开机默认输入源设置',
    bt_game_mode: '游戏低延迟（60–80ms）模式',
    bt_advanced_ctrl: '蓝牙配对与历史列表管理',
    bt_multipoint_labs: '蓝牙一拖二开关',
    vu_telemetry: '实时立体声电平与蓝牙状态监测',
    prompt_tone: '提示音静音控制',
    ldac: 'Sony LDAC 高码率开关',
    acm_i2c_debug: '功放总线寄存器调试',
    debug_ram_snapshot: '只读运行状态诊断快照',
  },
  byReason: {
    flash_wear_guard:
      '原厂 1.2.5 模式保护内置存储，暂不支持软件调音量，请用音箱旋钮或升级 v2 固件。',
    unsupported_capability: (featureLabel: string, currentTrack: string, requiredTrack: string) =>
      `当前固件（${currentTrack}）不支持「${featureLabel}」，升级至 ${requiredTrack} 可用。`,
    peq_band_index_out_of_range: (index: string, bandCount: string) =>
      `均衡频段编号超出范围：有效范围为 0..${bandCount}，当前为 ${index}。`,
    peq_freq_out_of_range: (freqHz: string, minHz: string, maxHz: string) =>
      `均衡中心频率超出范围：请在 ${minHz}–${maxHz} Hz 之间设置，当前为 ${freqHz} Hz。`,
    peq_q_out_of_range: (q: string, minQ: string, maxQ: string) =>
      `均衡品质因数 (Q) 超出范围：请在 ${minQ}–${maxQ} 之间设置，当前为 ${q}。`,
    peq_gain_out_of_range: (gainDb: string, minDb: string, maxDb: string) =>
      `单段增益超出范围：请在 ${minDb} 至 ${maxDb} dB 之间设置，当前为 ${gainDb} dB。`,
    pre_gain_out_of_range: (preGainDb: string, minDb: string, maxDb: string) =>
      `前置衰减余量必须在 [${minDb}, ${maxDb}] dB 之间（不支持正值增益以防削波），当前为 ${preGainDb} dB。`,
    master_volume_out_of_range: (volume: string, max: string) =>
      `主音量档位超出范围：有效范围为 0–${max}，当前为 ${volume}。`,
    auto_sleep_timeout_out_of_range: (timeoutSec: string, minSec: string, maxSec: string) =>
      `自动休眠时长需为 0（原厂默认）或 ${minSec}–${maxSec} 秒，当前为 ${timeoutSec} 秒。`,
    peq_band_count_invalid: (actualCount: string, expectedCount: string) =>
      `当前设备最多支持 ${expectedCount} 个均衡频段，当前提供了 ${actualCount} 个。`,
    peq_band_index_duplicate: (duplicateIndex: string) =>
      `均衡频段编号重复（Band #${duplicateIndex}），请确保各频段编号唯一。`,
    peq_bands_invalid: (detail: string) => `均衡参数校验未通过：${detail}`,
    forbidden_command: (cmd: string) => `安全策略已阻止受限指令 ${cmd}，该操作不在允许范围内。`,
    lr_balance_out_of_range: (balanceDb: string, minDb: string, maxDb: string) =>
      `左右精细平衡需在 [${minDb}, +${maxDb}] dB 之间，当前为 ${balanceDb} dB。`,
    hid_not_connected: 'USB 未连接，请检查数据线后重试。',
    ble_not_connected: '蓝牙未连接，请确认音箱蓝牙已开启并在范围内。',
    no_transport: '未检测到 USB 或蓝牙连接，请接通音箱后重试。',
    mislabeled_qualcomm_e10: (sizeFormatted: string) =>
      `已拒绝不匹配的固件文件（${sizeFormatted} 字节）：该文件并非 MOONDROP MM3A 专用固件，无法加载。`,
    invalid_size: (actualFormatted: string, expectedFormatted: string) =>
      `固件文件大小不符：当前为 ${actualFormatted} 字节，预期应为 ${expectedFormatted} 字节。`,
    invalid_magic: '固件文件格式无效，缺少合法的 MM3A 固件文件头标识。',
    invalid_product_id: (actualPid: string, expectedPid: string) =>
      `固件型号标识不匹配：当前文件为 ${actualPid}，预期为 ${expectedPid}。`,
    crc_mismatch: '固件完整性校验未通过，请重新下载文件并核对完整性后再试。',
    manifest_rejected: (version: string) =>
      `固件版本 ${version} 已被标记为不兼容或无效条目，已拒绝加载。`,
    identity_rejected: '连接的设备未通过 MOONDROP MM3A 身份核验，已拒绝访问。',
    stale_generation: (expected: string, current: string) =>
      `设备连接会话已过期（预期 ${expected}，当前 ${current}），请重新连接后重试。`,
    hid_command_collision: (expectedCmd: string, actualCmd: string) =>
      `检测到 USB 控制响应冲突（预期 ${expectedCmd}，收到 ${actualCmd}），请关闭其他占用音箱的应用或网页后重试。`,
    readback_mismatch: (field: string, expected: string, actual: string) =>
      `设备状态核对不一致（字段 ${field}：预期 ${expected}，实际 ${actual}），请刷新后重试。`,
    ble_timeout: (operation: string, timeoutMs: string) =>
      `等待蓝牙操作 ${operation} 响应超时（${timeoutMs} ms），请靠近设备后重试。`,
    ota_preflight_failed: '无线升级预检未通过，请确认蓝牙模式、已拔除 USB-C 且交流供电稳定。',
    ota_target_profile_mismatch: (selectedProfile: string, detectedProfile: string) =>
      `目标版本（${selectedProfile}）与固件文件（${detectedProfile}）不一致，已取消升级。`,
    usb_still_connected: '检测到 USB-C 仍连接，请先物理拔除 USB-C 仅保留蓝牙连接后再升级。',
    not_in_bluetooth_mode: '音箱未处于蓝牙模式，请切至蓝牙（蓝灯常亮）后再升级。',
    multipoint_ldac_mutex: '开启蓝牙一拖二前请先确认实验提示并允许自动关闭 Sony LDAC。',
    dangerous_confirm_required: '清除蓝牙配对并关机为高风险操作，请先完成二次确认。',
    acm_i2c_debug_guard: '功放调试安全策略已拦截越界地址或受保护的音频分频寄存器写入。',
    acm8625s_i2c_nack: '功放寄存器写入未收到硬件确认响应，操作未生效。请检查设备连接状态后重试。',
    ble_guard_non_bt_rejected:
      '音箱当前未处于蓝牙输入模式，此项蓝牙无线操作暂不可用。请先切换至蓝牙输入，或改用 USB-C 连接后再试。',
    lr_reverse_temporary_requires_usb:
      '纯蓝牙连接下左右声道互换仅支持持久保存，临时生效模式需连接 USB-C 数据线后使用。',
    hid_debug_requires_usb:
      '免拆诊断快照与寄存器调试仅支持通过 USB-C 连接读取，当前纯蓝牙连接不可用。',
    invalid_i2c_byte: (field: string, value: string) =>
      `寄存器参数 ${field} 无效（${value}），请输入 0x00–0xFF 范围内的十六进制值。`,
    baseline_version_mismatch:
      '所选基础固件与官方 MM3A 1.2.5 基线不匹配，无法执行离线构建，请重新选择正确的原厂固件。',
    fot_io_error: '读取或写入本地固件文件失败，请检查文件路径、权限或剩余磁盘空间。',
    fot_validation_failed: '固件文件完整性或校验和验证失败，已拒绝加载。',
    daemon_unavailable: '本地设备后台服务未运行或无法连接，请检查服务状态后点击重试连接。',
    daemon_rpc_protocol_error: '与本地后台服务通信时收到异常响应，请重启服务或刷新连接。',
    revision_conflict: '设备状态已发生变更，请刷新最新状态后重试当前操作。',
    autoeq_insufficient_points:
      'AutoEQ 至少需要 2 个有效的（频率 Hz, 声压 dB）测量点，请检查粘贴的 CSV / REW 数据。',
    autoeq_invalid_max_boost: 'AutoEQ 最大正向增益上限超出范围，请设置在 0.0–12.0 dB 之间。',
    apo_empty_document: '未在文本中识别到有效的 Equalizer APO / REW Filter 或 Preamp 行。',
    apo_parse_error: 'Equalizer APO / REW 文本解析失败，请核对频率、增益与 Q 值格式。',
    apo_unsupported_filter: (filterType: string) =>
      `Equalizer APO 文本包含 MM3A 不支持的滤波器类型：${filterType}。`,
    community_credentials_required: '请输入邮箱或用户名以及登录密码。',
    community_auth_required: '登录状态已过期或尚未登录，请重新登录水月雨官方社区账号。',
    community_invalid_credentials: '账号或密码不正确，请核对后重试。',
    community_username_exists: '该用户名已被占用，请更换其他用户名后重试。',
    community_email_exists: '该邮箱已注册，请直接返回密码登录或更换其他邮箱。',
    community_account_disabled: '当前水月雨社区账号已被停用，请联系官方客服处理。',
    community_code_expired: '验证码已过期，请重新获取邮箱验证码后再试。',
    community_code_invalid: '验证码不正确，请核对邮件中的验证码后重试。',
    community_account_not_found: '未找到该账号，请核对输入、服务区域或先注册新账号。',
    community_phone_not_bound: '当前账号尚未绑定手机号，请前往水月雨官方社区网页完成绑定。',
    community_phone_password_unsupported:
      '水月雨官方社区暂不支持手机号加密码登录，请改用绑定的邮箱或用户名登录，或前往官方网页使用手机验证码登录。',
    community_open_web_failed: '无法自动拉起系统默认浏览器，请手动访问水月雨官方社区网页。',
    community_code_login_unsupported:
      '桌面端暂不支持短信验证码登录，请使用密码登录或前往官方网页。',
    community_invalid_args: '提交给水月雨社区的参数不完整或超出允许长度。',
    community_network_error: '连接水月雨官方社区失败或超时，请检查网络连接或服务区域设置。',
    community_rate_limited: '水月雨官方社区请求过于频繁，请稍候再试。',
    community_rate_limited_retry: (seconds: string) =>
      `水月雨官方社区请求过于频繁，请在 ${seconds} 秒后重试。`,
    community_server_error: (status: string) =>
      `水月雨官方社区服务暂时不可用（HTTP ${status}），请稍后重试或切换服务区域。`,
    community_not_found:
      '未在水月雨官方社区找到所请求的调音内容或接口地址，请刷新列表或检查应用版本。',
    community_forbidden: '水月雨官方社区拒绝了当前访问权限，请确认账号状态或切换对应的服务区域。',
    community_http_status: (status: string) =>
      `水月雨官方社区返回异常状态（HTTP ${status}），请核对请求条件后重试。`,
    community_decode_error: '水月雨官方社区返回的数据格式无法识别，请稍后重试或检查应用版本。',
    community_api_error: (apiCode: string) =>
      `水月雨官方社区返回业务异常（错误码 ${apiCode}），请核对输入内容或稍后重试。`,
    community_preset_not_found: '指定的社区调音预设不存在或已被作者移除。',
    community_title_required: '发布社区调音预设前请填写标题。',
    preview_disabled_in_production: '正式版本不支持切换预览固件模式。',
    volume_step_delta_invalid: (delta: string, maxDelta: string) =>
      `音量步进幅度 ${delta} 超出有效范围（允许非零整数 -${maxDelta}..+${maxDelta}）。`,
    switch_persistence_temporary_only: '该控制项仅支持本次临时生效，无法持久保存到设备。',
    switch_persistence_persistent_only: '该控制项当前仅支持持久保存模式。',
    hotkey_shortcut_empty: '已启用的快捷键组合不能为空。',
    hotkey_shortcut_conflict: (shortcut: string) =>
      `快捷键组合 ${shortcut} 与其他已启用动作冲突，请修改后再保存。`,
    scene_rule_process_hint_empty: '已启用的自动场景规则请填写前台应用进程关键字。',
    transport_io: 'USB 或蓝牙连接发生通信异常，设备可能已断开，请检查连接后重试。',
    protocol_error: '设备返回了异常数据，当前操作已中止，请刷新连接后重试。',
    internal_error: '应用内部处理发生异常，请查看诊断日志并尝试刷新连接。',
    linux_pkexec_unavailable:
      '当前 Linux 环境未找到图形化系统授权组件，请在设置页复制备用终端命令完成授权。',
    linux_udev_install_failed: '安装 Linux USB 访问规则失败，请尝试复制备用终端命令手动执行。',
    invalid_custom_theme: '自定义主题配置包含无效名称或非法颜色值，请检查所有 #RRGGBB 色值后重试。',
    ota_in_progress_blocked:
      '音箱正在执行无线蓝牙固件升级，升级与保连完成前已暂停应用安装与重启操作，请稍后再试。',
    app_update_network_failed: '连接 GitHub Releases 失败或超时，请检查网络环境后重试。',
    app_update_rate_limited: 'GitHub Releases 访问频率暂时受限，请稍后再试或前往发布页查看。',
    app_update_decode_failed: '无法解析更新版本信息，请稍后重试或前往发布页查看。',
    app_update_url_rejected: '更新链接未通过官方域名安全校验，已拒绝访问。',
    app_update_signature_failed:
      '更新包数字签名校验未通过，已终止安装，请稍后重试或前往发布页核对。',
    app_update_unavailable: '当前暂未发现可自动安装的更新包，请先重新检查更新或前往发布页下载。',
    app_update_in_progress: '已有应用更新下载安装任务正在进行中，请等待当前任务完成。',
    app_update_not_ready: '尚未完成新版本安装，请先下载并安装更新包后再重启。',
    app_update_open_url_failed: '无法自动拉起系统浏览器，请手动访问官方发布页。',
    mobile_auto_install_unsupported: '移动端请通过安装包链接或官方发布页完成更新。',
    managed_by_package_manager: (manager: string, command?: string) =>
      command
        ? `当前应用由 ${manager} 管理，已禁止应用内覆盖安装，请在终端执行：${command}`
        : `当前应用由 ${manager} 管理，已禁止应用内覆盖安装，请通过对应包管理器完成升级。`,
  },
  fallbackWithDetail: (baseMessage: string, technicalDetail: string) =>
    `${baseMessage}（${technicalDetail}）`,
} as const;
