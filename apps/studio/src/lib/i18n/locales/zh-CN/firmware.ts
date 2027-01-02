export const firmware = {
  currentVersionLabel: '当前固件',
  versionLine: (version: string) => `版本 ${version}`,
  bleOnlyWarningBanner: '仅无线蓝牙升级 · 需拔除 USB-C 并保连 ≥5 秒',
  flow: {
    step1Short: '准备固件',
    step2Short: '连接预检',
    step3Short: '安全确认与升级',
    nextToPreflight: '下一步：连接预检',
    nextToConfirm: '下一步：安全确认',
    preflightRequiredHint: '通过连接预检后可继续',
    editStep: '修改',
    sourceAutoTab: '自动获取',
    sourceImportTab: '导入本地 .fot',
    sourceBuildTab: '本地基线离线构建',
    summaryNotReady: '尚未准备固件',
    summaryPreflightPending: '待运行连接预检',
    rollbackBuildHint:
      '已选择官方 1.2.5 回滚，可切至「自动获取」下载官方固件，或在下方选择本地官方 .fot 校验。',
    profileMismatchTitle: '所选目标轨道与固件文件不一致',
    profileMismatchBody: (selected: string, detected: string) =>
      `当前选择的目标轨道为 ${selected}，但已校验固件为 ${detected}，请在刷写前对齐目标版本。`,
    alignTargetButton: (detected: string) => `切至 ${detected}`,
  },
  profiles: {
    'v2-full': {
      title: 'v2-full',
      badge: '推荐',
      summary: '解锁软件音量、灯效、休眠与完整无线',
    },
    'v2-lite': {
      title: 'v2-lite',
      badge: '基础',
      summary: '系统音量联动、五路切源与声道互换',
    },
    'v2-debug': {
      title: 'v2-debug',
      badge: '高级诊断',
      summary: '在 v2-full 上开放功放总线与诊断快照',
    },
    'stock-1.2.5': {
      title: '原厂 1.2.5',
      badge: '回滚',
      summary: '自动获取官方 1.2.5 固件安全恢复出厂状态（也支持本地导入）',
    },
  },
  autoFetch: {
    descriptionPatch: (profile: string) =>
      `自动从水月雨官方源下载 1.2.5 基础固件、校验完整性，并在本机合成为 ${profile}。`,
    descriptionStock:
      '自动从水月雨官方源下载 1.2.5 原厂固件并完成完整性校验，适合安全恢复出厂状态。',
    cachedHint: (version: string) => `已检测到本机缓存的官方 ${version} 基础固件，可直接离线合成。`,
    actionUpdateAndNext: (profile: string, tag: string) =>
      `一键准备 ${profile}（${tag}）并进入预检`,
    actionUpdateMobile: (profile: string, tag: string) => `一键准备最新 ${profile}（${tag}）`,
    actionRegenerateAndNext: (profile: string) => `重新生成 ${profile} 并进入预检`,
    actionRegenerateMobile: (profile: string) => `重新生成 ${profile}`,
    actionBuildFreshAndNext: (profile: string) => `准备 ${profile} 并进入预检`,
    actionBuildCachedAndNext: (profile: string) => `使用缓存生成 ${profile} 并进入预检`,
    actionBuildFresh: (profile: string) => `下载并生成 ${profile}`,
    actionBuildCached: (profile: string) => `使用缓存生成 ${profile}`,
    actionDownloadStockAndNext: '获取原厂 1.2.5 并进入预检',
    actionDownloadStock: '自动获取原厂 1.2.5',
    actionDownloadLatestStock: (version: string) => `下载官方最新原厂 ${version}`,
    actionRedownload: '重新下载',
    actionRebuild: '重新生成',
    actionReloadStock: '重新获取',
    actionCheckUpdates: '检查官方更新',
    silentPackStaleHint: '提示音选项已变更，点击下方按钮重新生成后生效。',
    stockVersionLabel: (version: string) => `原厂 ${version}`,
    actionPreparing: '正在获取并校验固件…',
    readyTitle: '固件已就绪',
    readyFromCache: '来自本机缓存',
    readyFromDownload: '已从官方源下载并校验',
    sourceLabels: {
      auto_download: '官方源下载',
      auto_cache: '本地缓存基线',
      local_import: '本地导入',
      local_build: '离线构建',
    },
    readyMeta: (fileName: string, sizeFormatted: string) =>
      `${fileName} · ${sizeFormatted} B 完整性校验通过`,
    errorTitle: '自动获取固件失败',
    switchToImportButton: '切到导入本地 .fot',
    newerOfficialTitle: (version: string) => `检测到水月雨已发布官方新版固件 ${version}`,
    newerOfficialBody: '当前自定义固件 v2 基于 1.2.5 构建，可检查应用更新获取后续适配。',
    newerDeviceStockTitle: (version: string) => `当前音箱运行较新的原厂固件（${version}）`,
    newerDeviceStockBody: '已自动以原厂安全兼容模式运行；建议检查应用更新以获取完整适配。',
    fillCachedBaselineButton: '填入已缓存基线',
  },
  upgradeHint: {
    updateAvailableBadge: '可升级',
    legacyV2Title: (target: string) => `可升级至新版 ${target}`,
    legacyV2Body: (current: string, target: string) =>
      `检测到音箱正在运行旧版 ${current} 固件（16 档音量）。重新生成并覆盖刷入新版 ${target}，即可解锁 0–100 精细音量（0.5 dB/格）与最新防爆音修复。`,
    sameTrackV2Title: '同轨道重刷提示',
    sameTrackV2Body: (target: string) =>
      `音箱当前已运行 ${target} 固件。如需获取新发布的补丁修复，或变更高级合成选项（例如静音提示音包），可直接重新生成镜像并覆盖升级；若只是日常使用则无需重复刷写。`,
    sameTrackStockTitle: '同版本提示',
    sameTrackStockBody:
      '音箱当前已是原厂 1.2.5 固件。通常无需重复刷写；仅在排查固件完整性时才需覆盖重刷。',
  },
  bundledStatus: {
    bundledBadge: (tag: string) => `本机内置固件：${tag}`,
    upToDateBadge: '已是最新',
    unverifiedBadge: '版本待核验',
    earlyBuildLabel: '早期版本',
    buildRevShort: (rev: number) => `r${rev}`,
    versionDiffPill: (installedRevLabel: string, bundledTag: string) =>
      `${installedRevLabel} → ${bundledTag}`,
    comparisonLine: (
      currentTrack: string,
      installedRevLabel: string,
      latestTrack: string,
      bundledTag: string,
    ) =>
      `当前音箱：${currentTrack}（${installedRevLabel}） → 最新内置：${latestTrack}（${bundledTag}）`,
    upToDateLine: (currentTrack: string, bundledTag: string) =>
      `当前音箱：${currentTrack}（${bundledTag}）`,
    updateAvailableTitle: (tag: string) => `发现新版固件（${tag}）`,
    unverifiedTitle: (tag: string) => `本机已内置新版固件（${tag}）`,
    unverifiedHint:
      '当前处于有线输入蓝牙控制态，切至蓝牙模式或恢复 USB 连接可自动比对音箱版本；也可查看本次更新直接覆盖升级。',
    whatsNewTitle: (tag: string) => `本版内置固件更新要点（${tag}）`,
    switchAndPrepareButton: (track: string, tag: string) => `切换到 ${track}（${tag}）并准备`,
    sameTrackUpToDateInlineNote: (target: string) =>
      `音箱已是最新 ${target}，如需调整静音提示音包等高级选项仍可重新生成覆盖刷写。`,
    sameTrackStockInlineNote: '音箱当前已是原厂 1.2.5，通常无需重复刷写。',
    highlights: [
      '修复蓝牙一拖二第二台设备（尤其 Android 手机）配对搜索不到或提示无法通信的问题，并修复「进入配对」在不中断第一台设备的情况下开放双机搜索',
      '优化临时声道互换、高采样率切换与 18 段参数均衡稳定性',
      '提升蓝牙连接与电量状态准确度，完善提示音静音与旋钮解除静音行为',
      '零闪存磨损 0–100 精细音量调节与功放防误静音、软静音防爆音保护',
    ] as const,
  },
  builder: {
    title: '离线构建',
    subtitle: '基于官方 1.2.5 本地基线离线构建目标固件',
    baselinePathLabel: '官方 MM3A-1.2.5.fot 路径',
    baselinePathPlaceholder: '/path/to/MM3A-1.2.5.fot',
    browseButton: '浏览…',
    pickBaselineTitle: '选择官方基线 MM3A-1.2.5.fot',
    pickImageTitle: '选择本地 .fot 固件文件',
    advancedBuildOptionsTitle: '高级合成选项',
    advancedBuildOptionsHint:
      '日常静音推荐在「设备偏好 → 静音提示音」随时切换；仅在需要恢复出厂仍彻底无声时勾选',
    silentPackTitle: '静音提示音包（永久写死）',
    silentPackDesc: '将镜像内 7 项提示音（开关机、切源、蓝牙配对/连断、最大音量）永久替换为静音',
    buildButton: (profile: string) => `离线合成 ${profile}`,
    buildAndNextButton: (profile: string) => `离线合成 ${profile} 并进入预检`,
    rebuildButton: '重新合成',
    buildingButton: '合成校验中…',
    inspectPathButton: '校验文件',
    rollbackStockButton: '官方 1.2.5 回滚',
    verifiedMeta: (profile: string, size: string, _pid: string, _bootTag: string) =>
      `已校验 · ${profile} · ${size} B`,
  },
  preflight: {
    runButton: '运行预检',
    rerunButton: '重新预检',
    runningButton: '检查中…',
    passedBadge: '预检通过',
    blockedBadge: '存在未就绪项',
    blueLedTipTitle: '刚刷完固件但蓝灯常亮连不上？',
    blueLedTipBody:
      '首次从原厂 1.2.5 升级完成后，音箱会停留在蓝灯常亮待机态并断开蓝牙（短按无效）。请长按音箱旋钮 2–3 秒重新开机即可直接进入新版固件，无需重刷。',
    blockingHintLabel: (reason: string) => `待处理：${reason}`,
    checks: {
      ble_link: {
        passed: '蓝牙升级通道已就绪',
        failed: '尚未建立蓝牙升级连接',
        notInBluetoothMode: '蓝牙已连接，但音箱未处于蓝牙模式，请先切至蓝牙模式',
      },
      usb_unplugged: {
        passed: 'USB-C 数据线已断开',
        failed: '检测到 USB-C 仍连接，请先拔除',
      },
      gaia_core: {
        passed: '已完成蓝牙设备身份核验',
        failed: '尚未完成蓝牙身份核验',
      },
      ac_power: {
        passed: '交流供电项就绪（下方手动确认）',
        failed: '请先连接蓝牙并确认稳定交流供电',
      },
      fot_gate: {
        passed: '目标固件校验通过',
        failed: '固件尚未就绪或校验未通过',
      },
    },
    blockingReasons: {
      fot_not_verified: '固件尚未就绪或校验未通过',
      daemon_unavailable: '本地后台服务未连接',
      ble_not_connected: '尚未连接蓝牙升级通道',
      usb_still_connected: '请先物理拔除 USB-C 数据线',
      gaia_core_unverified: '尚未完成蓝牙身份核验',
      not_in_bluetooth_mode: '音箱未处于蓝牙模式',
      unknown: '存在未满足的安全前提，请核对上方检查项',
    },
  },
  progress: {
    title: '无线升级进度',
    blocksLabel: (sent: number, total: number, percent: number) =>
      `${sent} / ${total} 块（${percent}%）`,
    handshakingBanner: '正在建立蓝牙升级会话并核验版本…',
    streamingBanner: (sent: number, total: number, percent: number) =>
      `无线传输中：${sent} / ${total} 块（${percent}%），请保持供电与蓝牙稳定…`,
    holdTitle: (sec: number) => `传输完成 · 请保持连接等待重启：剩余 ${sec} 秒`,
    holdWarning: '请勿断开蓝牙、关闭应用或断电，等待倒计时结束让音箱完成校验并自动重启。',
    completedTitle: '升级已完成',
    completedBanner: '升级完成，等待音箱自动重启上线。',
    completedFromStock125Title: '升级已完成 · 请长按音箱旋钮 2–3 秒开机',
    completedFromStock125Banner:
      '首次从原厂 1.2.5 升级完成后，音箱会断开蓝牙并停留在蓝灯常亮待机状态（短按无效）。请长按音箱旋钮 2–3 秒重新开机进入新版固件，无需拔插电源或重刷。',
    completedFromV2Title: '升级已完成 · 音箱约 6 秒后自动重启',
    completedFromV2Banner: '音箱将在约 6 秒内自动重启并重新连接，全程无需按键操作。',
    completedFromV2Fallback: '若超过 15 秒仍蓝灯常亮未重连，长按音箱旋钮 2–3 秒开机即可。',
    waitingRebootIndicator: '等待音箱重启并重连…',
    reconnectingIndicator: '音箱正在重启，等待重新连接…',
    completedReconnectedTitle: '升级完成 · 音箱已重启并重新连接',
    completedReconnectedBanner: (liveStatus: string) =>
      `当前在线：${liveStatus}。新固件已正常启动，可返回主控台继续使用。`,
    footerWaitingHint: '音箱重启期间请稍候，完成后可返回主控台或准备其他固件',
    footerReconnectedHint: '音箱已重新上线，可返回主控台继续使用或准备其他固件',
    footerFailedHint: '升级已中断，请确认蓝牙稳定后返回连接预检重试',
    returnToConsoleButton: '返回主控台',
    restartWizardButton: '重新准备 / 升级其他固件',
    retryPreflightButton: '返回连接预检重试',
    previewSimulatedBanner: '界面预览模拟完成，未写入真实硬件。',
    failedBanner: (detail: string) => `升级中断：${detail}`,
  },
  step1: {
    title: '准备固件镜像',
    chooseFileButton: '选择 .fot 文件',
    rechooseFileButton: '重新选择',
    passedBadge: '已校验',
    rejectedBadge: '校验未通过',
    emptyPrompt: (expectedSizeFormatted: string, blocksFormatted: string) =>
      `选择 MM3A 专用 .fot 固件文件（${expectedSizeFormatted} B · ${blocksFormatted} 块），系统自动核验完整性`,
  },
  riskNotice: {
    step1Title: '刷写风险提示（可选升级）',
    step1Summary:
      '自定义 v2 为社区开源非官方固件，与水月雨官方无关；不刷机亦可正常使用原厂 1.2.5。固件刷写存在固有硬件风险，断电、蓝牙中断、中途关闭应用或硬件个体差异可能导致无法开机并可能影响官方保修，请自行承担风险。',
    title: '刷写风险与免责提示',
    bodyCustom:
      '自定义 v2 固件为社区开源非官方修改版，与水月雨（MOONDROP）官方无关；不刷机亦可直接使用原厂 1.2.5。固件刷写存在固有硬件风险：途中突然断电、蓝牙断开、关闭或切后台应用以及硬件个体差异，均可能导致设备无法正常启动并可能影响厂商官方保修。请确认知悉上述风险并自行承担责任。',
    bodyStock:
      '回滚官方原厂 1.2.5 仍需覆写设备存储，存在固有硬件风险：途中突然断电、蓝牙断开、关闭或切后台应用以及硬件个体差异，均可能导致设备无法正常启动。请确认知悉上述风险并自行承担责任。',
    precautions:
      '安全前提：全程保持稳定交流供电、先拔除 USB-C 数据线、保持音箱靠近设备且蓝牙稳定连接，完成前请勿关闭应用或休眠设备。设备可正常开机且蓝牙可达时，随时可刷回官方原厂 1.2.5。',
  },
  step2: {
    title: '安全确认与无线升级',
    checkedProgress: (checked: number, total: number) => `已确认 ${checked} / ${total}`,
    remainingStepsHint: (remaining: number) => `还差 ${remaining} 项确认`,
    safetySteps: [
      '音箱已切至蓝牙模式（蓝灯常亮），且未连接其他控制端',
      '已物理拔除音箱背部 USB-C 数据线（仅支持无线蓝牙升级）',
      '已接入稳定交流电源，升级全程确保不断电',
      '已准备好目标固件并通过完整性校验',
      '传输完成后保持供电与蓝牙连接至少 5 秒，等待音箱自动重启',
    ] as const,
    safetyStepFirmwareBySource: {
      auto_download: '已从官方源下载并准备好目标固件，且通过完整性校验',
      auto_cache: '已使用本地缓存官方基线生成目标固件，并通过完整性校验',
      local_import: '已导入本地 .fot 固件并通过完整性校验',
      local_build: '已完成本地离线构建目标固件并通过完整性校验',
    },
    safetyStepStockFirmwareBySource: {
      auto_download: (version: string) => `已从官方源下载官方 ${version} 固件并通过完整性校验`,
      auto_cache: (version: string) => `已加载本地缓存官方 ${version} 固件并通过完整性校验`,
    },
    singleBankNotice: '升级将原地覆写设备存储且不支持有线恢复，中途请勿断电或切源',
    postFlashRecoveryTitle: '刷完若蓝灯常亮或自动关机怎么办',
    postFlashRecoveryBody:
      '从原厂 1.2.5 无线升级完成后，音箱偶尔会出现蓝灯常亮未自动重启或自动关机。若进度满 100% 后超过 10 秒仍未自动重连，长按音箱旋钮 2–3 秒重新开机（或断电 5 秒后重通电）即可直接进入新固件，切勿恐慌或反复重刷。升级至 v2 系列固件后已内置重启保护，后续升级不再出现此现象。',
    rollbackPeqCleanNote:
      '目标为原厂 1.2.5 或 v2-lite 时，升级前会自动将自定义 PEQ 切回监听平直并清洗兼容段，确保回滚原厂无爆音。',
    startFlashButton: (target: string) => `开始无线升级（${target}）`,
  },
  precheckErrors: {
    mislabeled_qualcomm_e10: (actualSizeFormatted: string) =>
      `文件不匹配（${actualSizeFormatted} B）：非 MM3A 专用固件`,
    invalid_size: (expectedSizeFormatted: string, actualSizeFormatted: string) =>
      `文件大小不符：预期 ${expectedSizeFormatted} B，实际 ${actualSizeFormatted} B`,
    invalid_magic: '固件格式无效：缺少合法文件头',
    invalid_product_id: (actualProductId: string) => `固件型号不匹配（${actualProductId}），已拒绝`,
  },
  statusNotices: {
    fotValid: (fileName: string, sizeFormatted: string) =>
      `已校验 ${fileName}（${sizeFormatted} B）`,
    fileReadFailed: '读取 .fot 文件失败，请检查权限后重试',
    patchBuilt: (fileName: string, profile: string, silentSuffix: string) =>
      `已构建 ${fileName}（${profile}${silentSuffix}）`,
    officialPreparedFromDownload: (
      fileName: string,
      profile: string,
      baselineVersion: string,
      silentSuffix: string,
    ) => `已从官方源下载 ${baselineVersion} 并就绪：${fileName}（${profile}${silentSuffix}）`,
    officialPreparedFromCache: (
      fileName: string,
      profile: string,
      baselineVersion: string,
      silentSuffix: string,
    ) => `已使用本地缓存 ${baselineVersion} 就绪：${fileName}（${profile}${silentSuffix}）`,
    silentPackSuffix: ' + 静音',
    rollbackSelected: '已切换至官方 1.2.5 回滚，可自动获取官方固件或导入本地文件',
    preflightReady: '预检全部通过，可继续安全确认',
    preflightBlocked: (reason: string) => `预检未通过：${reason}`,
    otaHandshaking: (target: string) => `正在连接蓝牙升级（${target}）…`,
    otaStreaming: (target: string) => `正在传输固件（${target}），请勿断电`,
    postCommitHoldActive: (sec: number) => `传输完成，保持蓝牙连接等待重启（剩余 ${sec} 秒）`,
    otaCompleted: (target: string) => `升级完成（${target}），等待设备上线`,
    otaCompletedFromStock125: (target: string) =>
      `升级完成（${target}），请长按音箱旋钮 2–3 秒开机进入新版固件`,
    otaCompletedFromV2: (target: string) =>
      `升级完成（${target}），音箱将在约 6 秒内自动重启并重连`,
    otaFailed: (detail: string) => `升级失败：${detail}`,
    previewSimulated: (target: string) => `预览模拟完成（${target}）`,
    previewSwitched: (target: string) => `预览模式已切换至 ${target}`,
    readyForBleFlash: '预检已通过，连接真实 MM3A 蓝牙后即可开始升级，完成后保持连接至少 5 秒。',
  },
} as const;
