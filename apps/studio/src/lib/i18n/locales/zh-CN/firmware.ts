export const firmware = {
  currentVersionLabel: '当前设备固件',
  versionLine: (version: string) => `MOONDROP MM3A · 固件版本 ${version}`,
  bleOnlyWarningBanner:
    '无线蓝牙固件升级 · 升级期间请断开 USB-C 数据线，完成后保持蓝牙连接至少 5 秒',
  flow: {
    step1Short: '1. 选择或构建镜像',
    step2Short: '2. 校验与升级预检',
    step3Short: '3. 5 项安全确认并升级',
  },
  profiles: {
    'v2-full': {
      title: '自制固件 v2-full（推荐）',
      badge: '完整功能',
      summary: '解锁系统音量联动、硬件主音量、动态自动休眠、面板指示灯调光与完整无线控制。',
    },
    'v2-lite': {
      title: '自制固件 v2-lite',
      badge: '基础增强',
      summary: '轻量增强方案：解锁系统音量联动、快捷输入源切换、左右声道互换与升级保护机制。',
    },
    'v2-debug': {
      title: '自制固件 v2-debug',
      badge: '开发者诊断',
      summary: '在 v2-full 基础上开放功放总线受控读写与只读运行状态诊断，供硬件调试使用。',
    },
    'stock-1.2.5': {
      title: '官方原厂 1.2.5（安全回滚）',
      badge: '官方基线',
      summary: '加载经校验的本地官方 MM3A-1.2.5.fot 镜像，通过无线蓝牙安全恢复至出厂固件。',
    },
  },
  builder: {
    title: '离线固件构建与官方 1.2.5 回滚',
    subtitle: '以本地已校验的官方 1.2.5 基线固件为输入，离线生成并通过完整性校验的目标 .fot 文件',
    baselinePathLabel: '官方 MM3A-1.2.5.fot 本地路径',
    baselinePathPlaceholder: '例如：/path/to/MM3A-1.2.5.fot',
    browseButton: '浏览选择...',
    pickBaselineTitle: '选择官方基线 MM3A-1.2.5.fot',
    pickImageTitle: '选择本地 .fot 固件镜像',
    silentPackTitle: '注入静音提示音包',
    silentPackDesc: '在不改变固件结构与体积的前提下，将开关机与切源语音提示替换为静音',
    buildButton: (profile: string) => `离线构建 ${profile} 固件`,
    buildingButton: '正在构建并校验...',
    inspectPathButton: '校验此固件文件',
    rollbackStockButton: '切换至官方 1.2.5 回滚',
    verifiedMeta: (profile: string, size: string, _pid: string, _bootTag: string) =>
      `目标版本 ${profile} · ${size} 字节 · 完整性校验通过`,
  },
  preflight: {
    runButton: '运行升级前置检查',
    runningButton: '正在检查...',
    passedBadge: '前置检查通过',
    blockedBadge: '存在未就绪项',
    checks: {
      ble_link: {
        passed: '无线蓝牙升级通道已就绪',
        failed: '尚未建立蓝牙升级连接',
      },
      usb_unplugged: {
        passed: '已确认 USB-C 数据线处于断开状态',
        failed: '检测到 USB-C 数据线仍处于连接状态，请先拔除后再升级',
      },
      gaia_core: {
        passed: '已通过蓝牙核验 MOONDROP MM3A 设备身份',
        failed: '尚未通过蓝牙完成设备身份核验',
      },
      ac_power: {
        passed: '交流电源检查项已就绪（请在下方清单手动确认）',
        failed: '请先连接蓝牙并确认音箱接入稳定交流电源',
      },
      fot_gate: {
        passed: '本地 .fot 固件文件完整性校验通过',
        failed: '固件文件尚未加载或完整性校验未通过',
      },
    },
    blockingReasons: {
      fot_not_verified: '固件文件未加载或未通过完整性校验',
      daemon_unavailable: '本地设备后台服务未连接，无法核验当前连接状态',
      ble_not_connected: '尚未连接 MM3A 蓝牙升级通道',
      usb_still_connected: '检测到 USB-C 数据线仍连接，请先物理拔除 USB-C',
      gaia_core_unverified: '尚未完成蓝牙设备身份核验',
      not_in_bluetooth_mode: '音箱当前未处于蓝牙输入模式',
      unknown: '存在未满足的安全前提，请逐项核对上方检查结果',
    },
  },
  progress: {
    title: '无线固件传输进度与重启等待',
    blocksLabel: (sent: number, total: number, percent: number) =>
      `传输进度：${sent} / ${total} 块（${percent}%）`,
    handshakingBanner: '正在建立蓝牙升级会话并核验设备版本...',
    streamingBanner: (sent: number, total: number, percent: number) =>
      `正在无线传输固件数据：${sent} / ${total} 块（${percent}%），请保持供电与蓝牙稳定...`,
    holdTitle: (sec: number) => `数据传输完成 — 请保持蓝牙连接等待设备重启：剩余 ${sec} 秒`,
    holdWarning:
      '传输完成后请勿断开蓝牙、关闭应用或切断电源。请等待倒计时结束，让音箱完成内部校验并自动重启。',
    completedBanner: '固件升级与重启等待已完成，请稍候等待音箱重新上线。',
    previewSimulatedBanner: '当前为界面预览模拟，仅演示升级流程，未向真实硬件写入数据。',
    failedBanner: (detail: string) => `固件升级中断或失败：${detail}`,
  },
  step1: {
    title: '第一步：加载并校验本地 .fot 固件文件',
    chooseFileButton: '选择本地 .fot 文件',
    passedBadge: '固件校验通过',
    rejectedBadge: '固件校验未通过',
    emptyPrompt: (expectedSizeFormatted: string, blocksFormatted: string) =>
      `尚未选择固件文件。请选择适用于 MOONDROP MM3A 的本地 .fot 镜像（标准大小 ${expectedSizeFormatted} 字节，共 ${blocksFormatted} 个数据块），系统将自动核验型号匹配与文件完整性。`,
  },
  step2: {
    title: '第二步：逐项确认 5 项无线升级前提',
    checkedProgress: (checked: number, total: number) => `已确认 ${checked} / ${total}`,
    remainingStepsHint: (remaining: number) => `还差 ${remaining} 项安全确认`,
    safetySteps: [
      '已将音箱切换至蓝牙模式（面板蓝灯常亮），并关闭其他正在连接音箱的应用或网页',
      '已物理拔除音箱背部的 USB-C 数据线（固件升级仅支持无线蓝牙方式进行）',
      '已确认音箱接入稳定交流电源，升级过程中不会断电（音箱无内置电池，中途断电可能导致设备无法正常启动）',
      '已加载本地 .fot 固件文件并通过完整的型号与完整性校验',
      '已了解传输完成后请勿主动断开蓝牙、关闭应用或断电，保持蓝牙连接至少 5 秒等待音箱完成校验并自动重启',
    ] as const,
    singleBankNotice:
      '固件升级将原地覆写设备存储区且不支持有线恢复；每次升级均以全新会话进行，请勿在中途切换控制设备或切断电源。',
    startFlashButton: (target: string) => `开始无线蓝牙升级（${target}）`,
  },
  precheckErrors: {
    mislabeled_qualcomm_e10: (actualSizeFormatted: string) =>
      `已拒绝不匹配的固件文件（${actualSizeFormatted} 字节）：该文件并非 MOONDROP MM3A 专用固件，无法刷入`,
    invalid_size: (expectedSizeFormatted: string, actualSizeFormatted: string) =>
      `文件大小不符：预期 ${expectedSizeFormatted} 字节，当前文件为 ${actualSizeFormatted} 字节`,
    invalid_magic: '固件文件格式无效：未检测到合法的 MM3A 固件文件头',
    invalid_product_id: (actualProductId: string) =>
      `固件型号标识不匹配（当前文件标识：${actualProductId}），已拒绝加载`,
  },
  statusNotices: {
    fotValid: (fileName: string, sizeFormatted: string) =>
      `固件校验通过（${fileName} · ${sizeFormatted} 字节），请逐项确认下方 5 项升级前提`,
    fileReadFailed: '读取本地 .fot 文件失败，请检查文件权限后重试',
    patchBuilt: (fileName: string, profile: string, silentSuffix: string) =>
      `已离线构建并通过校验：${fileName}（${profile}${silentSuffix}），请继续运行前置检查并确认 5 项升级前提`,
    silentPackSuffix: ' + 静音提示音',
    rollbackSelected:
      '已切换至官方原厂 1.2.5 回滚方案，请加载官方 1.2.5 固件文件并逐项确认 5 项升级前提',
    preflightReady: '无线蓝牙升级前置检查全部通过，可以开始传输',
    preflightBlocked: (reason: string) => `升级前置检查未通过：${reason}`,
    otaHandshaking: (target: string) => `正在建立蓝牙升级会话（目标 ${target}）...`,
    otaStreaming: (target: string) => `正在无线传输固件数据（目标 ${target}），请勿断电或退出应用`,
    postCommitHoldActive: (sec: number) =>
      `数据传输已完成，请保持蓝牙连接等待音箱重启（剩余 ${sec} 秒）`,
    otaCompleted: (target: string) => `固件升级已完成（目标 ${target}），等待音箱重新上线`,
    otaFailed: (detail: string) => `固件升级失败：${detail}`,
    previewSimulated: (target: string) =>
      `预览模拟完成（目标 ${target}）；连接真实音箱后即可执行无线蓝牙升级`,
    previewSwitched: (target: string) => `预览模拟：已完成升级流程演示并切换预览状态至 ${target}`,
    readyForBleFlash:
      '升级前置检查已全部通过，请在连接真实 MM3A 蓝牙后开始无线传输，并在传输完成后保持蓝牙连接至少 5 秒。',
  },
} as const;
