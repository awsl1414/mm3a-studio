export const firmware = {
  currentVersionLabel: '当前设备运行版本',
  versionLine: (version: string, btChip: string, rightAddr: string, leftAddr: string) =>
    `版本 ${version} · ${btChip} · Dual ACM8625S (${rightAddr} R / ${leftAddr} L)`,
  bleOnlyWarningBanner: '仅限 BLE FF15 无线刷机 · 严禁 USB 有线刷机 · 90 8B FF 后强保连 ≥ 5 秒',
  profiles: {
    'v2-full': {
      title: '自制固件 v2-full（推荐）',
      badge: '全功能解锁',
      summary:
        '完整解锁 UAC1 FU2 零磨损音量、动态自动休眠、24-bit WS2812B 调光、原子快照与 BLE GAIA F31。',
    },
    'v2-lite': {
      title: '自制固件 v2-lite',
      badge: '轻量核心修复',
      summary:
        '最小补丁集：修复 UAC1 FU2 音量与 HID 0x23 Flash 磨损、解锁 HID 0x2D/0x30 与 OTA 防蓝灯死机。',
    },
    'v2-debug': {
      title: '自制固件 v2-debug',
      badge: '免拆诊断增强',
      summary:
        '在 v2-full 基础上解锁双 ACM8625S 受控 I2C 读写与只读 RAM/NVRAM 快照（仍永久禁用有线刷机 0x3A）。',
    },
    'stock-1.2.5': {
      title: '官方原厂 1.2.5（安全回滚）',
      badge: '官方基线',
      summary:
        '加载本地经 SHA-256 校验的官方 MM3A-1.2.5.fot 经 BLE FF15 刷回（自动拦截高通误标 1.2.2 镜像）。',
    },
  },
  builder: {
    title: '离线 .fot 补丁构建与官方 1.2.5 回滚工作台',
    subtitle: '以本地原厂 857,088 B 基线镜像为输入，离线生成通过 6 重静态门禁校验的目标 .fot',
    baselinePathLabel: '原厂 MM3A-1.2.5.fot 本地路径',
    baselinePathPlaceholder: '例如：/path/to/MM3A-1.2.5.fot（严禁选择高通误标 1.2.2）',
    silentPackTitle: '注入静音提示音包（XRES 零位移重定向）',
    silentPackDesc: '在不改变 .fot 体积与代码区偏移的前提下，将开关机与切源语音重定向至静音条目',
    buildButton: (profile: string) => `离线构建 ${profile} .fot`,
    buildingButton: '正在构建并校验...',
    inspectPathButton: '校验此路径 .fot',
    rollbackStockButton: '一键切换回滚至原厂 1.2.5',
    verifiedMeta: (profile: string, size: string, pid: string, bootTag: string) =>
      `Profile=${profile} · ${size} B · BootTag=${bootTag} · PID=${pid} · CRC-16 OK`,
  },
  preflight: {
    runButton: '运行 BLE FF15 刷前预检',
    runningButton: '正在核验...',
    passedBadge: '刷前预检全部通过',
    blockedBadge: '存在阻断项',
  },
  progress: {
    title: 'BLE FF15 分片刷写进度与防蓝灯保连守卫',
    blocksLabel: (sent: number, total: number, percent: number) =>
      `分片进度：${sent} / ${total} 块（${percent}%）`,
    holdTitle: (sec: number) => `已收到终块确认 90 8B FF — 强制保连倒计时：${sec} 秒`,
    holdWarning:
      '严禁断开蓝牙、关闭应用或拔插电源！主机正在执行不可取消的 >= 5 秒保连守卫，等待芯片完成校验与自重启（防蓝灯死机）。',
    completedBanner: 'BLE FF15 刷写与 >= 5 秒保连守卫均已完成，等待音箱重新上线。',
  },
  step1: {
    title: '第一步：加载并校验本地 .fot 镜像',
    chooseFileButton: '选择本地 .fot 文件',
    passedBadge: '四重门禁预检通过',
    rejectedBadge: '已 Fail-Closed 拦截',
    emptyPrompt: (
      expectedSizeFormatted: string,
      blocksFormatted: string,
      qualcommSizeFormatted: string,
    ) =>
      `尚未选择镜像。强制校验精确字节数 ${expectedSizeFormatted} B（${blocksFormatted} × 512 B）、FOT\\0 魔数与 ROM Product ID 0xC6A3A868，自动拦截 ${qualcommSizeFormatted} B 高通误标 1.2.2 固件。`,
  },
  step2: {
    title: '第二步：BLE FF15 安全刷机 5 项逐一确认（默认全未勾选）',
    checkedProgress: (checked: number, total: number) => `已确认 ${checked} / ${total}`,
    safetySteps: [
      '已将音箱切换至稳定蓝牙模式（蓝灯常亮），并关闭占用 BLE 或浏览器 WebHID 的其他页面与程序',
      '已物理拔除音箱背部的 USB-C 数据线（永久禁用有线刷机，仅通过 BLE FF15 无线通道刷写）',
      '确认音箱已接入稳定交流电源（MM3A 无内置电池且 XCOD 为单 Bank 原地覆写，中途断电必变砖）',
      '已加载本地 .fot 镜像并通过四重门禁校验（857,088 B / FOT\\0 / 0xC6A3A868 / 拦截误标 1.2.2）',
      '理解收到终块确认 90 8B FF 后主机必须保持 BLE 连接 ≥ 5 秒，绝不主动断开连接（防蓝灯死机）',
    ] as const,
    singleBankNotice:
      '单 Bank XCOD 刷写无有线救砖口；桌面端固定全新会话 Token (0xFFFFFFFF)，禁止跨端续传（E-13）。',
    startFlashButton: (target: string) => `开始安全 BLE FF15 刷机（${target}）`,
  },
  precheckErrors: {
    mislabeled_qualcomm_e10: (actualSizeFormatted: string) =>
      `已拦截高通误标固件（${actualSizeFormatted} B，勘误 E-10）：该镜像为 MOONDROP littlewhite，严禁刷入 MM3A`,
    invalid_size: (expectedSizeFormatted: string, actualSizeFormatted: string) =>
      `文件大小不符：期望精确 ${expectedSizeFormatted} 字节（1,674 × 512 B），实际为 ${actualSizeFormatted} 字节`,
    invalid_magic: '文件头魔数校验失败：缺少 Bluetrum FOT\\0 标识',
    invalid_product_id: (actualProductId: string) =>
      `ROM Product ID 不匹配：期望 0xC6A3A868，实际 ${actualProductId}`,
  },
  statusNotices: {
    fotValid: (fileName: string, sizeFormatted: string) =>
      `已通过基础容器门禁（${fileName} · ${sizeFormatted} B · 0xC6A3A868），请逐项确认下方 5 步安全前提`,
    fileReadFailed: '读取本地 .fot 文件失败，请检查文件权限后重试',
    patchBuilt: (fileName: string, profile: string, silentSuffix: string) =>
      `已离线生成并通过 6 重校验：${fileName}（${profile}${silentSuffix}），请继续运行预检并确认 5 项安全前提`,
    silentPackSuffix: ' + XRES 静音包',
    rollbackSelected:
      '已切换至「官方原厂 1.2.5 安全回滚」路径，请加载原厂 857,088 B 镜像并逐项确认 5 项清单',
    preflightReady:
      'BLE FF15 刷前预检全部通过（GAIA F0 CORE / 蓝牙模式 / 拔除 USB-C / 稳定交流电 / .fot 门禁）',
    preflightBlocked: (reason: string) => `BLE FF15 刷前预检未通过，已阻断刷写：${reason}`,
    postCommitHoldActive: (sec: number) =>
      `收到 90 8B FF 终块确认，正在执行不可中断的 >= 5 秒保连守卫（剩余 ${sec} 秒）`,
    otaCompleted: (target: string) => `BLE FF15 刷写完成（目标 ${target}）且保连倒计时已安全结束`,
    previewSwitched: (target: string) =>
      `预览模拟：已按 BLE FF15 流程校验并切换至 ${target}（真实硬件刷写需经 mm3a-core BLE 通道）`,
    readyForBleFlash:
      'BLE FF15 安全刷机预检已全部通过，请在连接真实 MM3A BLE 外设后启动 1,674 块分片传输并遵守 90 8B FF 后保连 ≥ 5 秒守则。',
  },
} as const;
