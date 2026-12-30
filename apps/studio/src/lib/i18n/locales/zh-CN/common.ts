export const common = {
  appName: 'MM3A Studio',
  brandTagline: '水月声学研究所 · 监听中枢',
  brandBadgeTooltip: '水月声学研究所 · 连续点击可查看听音便签',
  brandBadgeAriaLabel: 'MM3A Studio 徽章',
  mainWindowTitle: 'MM3A Studio — 水月雨有源监听中枢',
  popoverWindowTitle: 'MM3A 快捷控制',
  mascotWindowTitle: '星月·米娅 — 桌面声学伙伴',
  mainNavAriaLabel: '主功能导航',
  mobileNavAriaLabel: '移动端底部导航',
  nav: {
    console: {
      label: '主控台',
      mobileLabel: '主控',
      subtitle: '输入源 · 增益 · 实时电平',
    },
    eq_community: {
      label: '调音与官方社区',
      mobileLabel: '调音',
      subtitle: '8段 PEQ · MOONDROP Hub',
    },
    light_sleep: {
      label: '灯光与休眠',
      mobileLabel: '灯休',
      subtitle: '指示灯 · 休眠 · 实验功能',
    },
    firmware: {
      label: '固件与升级',
      mobileLabel: '固件',
      subtitle: '无线升级 · v2 / 回滚',
    },
    debug: {
      label: '硬件调试台',
      mobileLabel: '调试',
      subtitle: '设备诊断与通信日志',
    },
    automation: {
      label: '快捷键与联动',
      mobileLabel: '联动',
      subtitle: '热键 · 场景 · CLI 命令',
    },
    settings: {
      label: '设置',
      mobileLabel: '设置',
      subtitle: '主题 · 语言 · 托盘 · 权限',
    },
  },
  connection: {
    error: '通信异常',
    connected: '已连接',
    disconnected: '未连接',
    waitingForDevice: '等待设备连接',
    devPreview: '界面预览',
    nativeOs: (os: string) => {
      switch (os.toLowerCase()) {
        case 'macos':
        case 'darwin':
          return 'macOS 桌面端';
        case 'windows':
          return 'Windows 桌面端';
        case 'linux':
          return 'Linux 桌面端';
        case 'android':
          return 'Android';
        case 'ios':
          return 'iOS';
        default:
          return '桌面端';
      }
    },
    transports: {
      usb: 'USB 连接',
      ble: '蓝牙连接',
      usbAndBle: 'USB 与蓝牙',
      preview: '界面预览',
      offline: '未连接',
    },
  },
  locale: {
    switchButtonShort: '中文 / EN',
    traySwitchShort: 'EN',
    switchTooltip: (nextLabel: string) => `切换界面语言至 ${nextLabel}`,
    switchAriaLabel: '切换界面语言',
    names: {
      'zh-CN': '简体中文',
      'en-US': 'English',
    },
  },
  pureMonitor: {
    expandShort: '展开助教',
    enableShort: '纯净模式',
    expandTooltip: '展开声学助教',
    enableTooltip: '切换纯净监听模式',
  },
  theme: {
    switchTooltip: (label: string, subtitle: string) =>
      `当前主题：${label}（${subtitle}），点击切换`,
    compactSwitchTooltip: (label: string) => `切换主题（当前：${label}）`,
    items: {
      'starlight-monitor': {
        label: '星月监听',
        shortLabel: '星月',
        subtitle: '轻二次元 × 精密声学暗色',
      },
      'sakura-sky': {
        label: '樱羽晴空',
        shortLabel: '樱晴',
        subtitle: '明快二次元亮色工作室',
      },
      'vdsf-overdrive': {
        label: 'VDSF 星月超频',
        shortLabel: '超频',
        subtitle: 'Konami 秘籍解锁隐藏主题',
      },
    },
  },
  glassSurface: {
    title: '界面玻璃材质',
    subtitle: '为顶栏、浮层与快捷面板提供层次通透的光学质感，自动适配当前主题与系统无障碍设置',
    modeLabel: '材质模式',
    intensityLabel: '光感强度',
    previewLabel: '实时光学预览',
    previewSampleTitle: '水月声学 · 悬浮玻璃层',
    previewSampleMeta: '自动遵循系统减弱透明度与减少动态效果设置',
    modes: {
      off: {
        label: '关闭',
        desc: '纯净实色界面，无模糊与透射效果',
      },
      frosted: {
        label: '经典磨砂',
        desc: '柔和克制的半透明磨砂玻璃层次',
      },
      liquid: {
        label: '液态玻璃',
        desc: '多层镜面高光边与清透悬浮光学层次',
      },
    },
    intensities: {
      subtle: { label: '柔和' },
      balanced: { label: '均衡' },
      vivid: { label: '通透' },
    },
    engines: {
      macosNative: 'macOS 原生液态玻璃',
      macosFallback: 'macOS 原生半透明质感',
      webOptical: '跨平台光学引擎',
      off: '已关闭玻璃质感',
    },
  },
  firmwareTracks: {
    Stock125: {
      label: '原厂 1.2.5 · 标准模式',
      shortLabel: '原厂 1.2.5',
      summary: '保护内置存储，仅开放安全调音与基础控制',
    },
    V2Lite: {
      label: '自制固件 v2-lite · 基础增强',
      shortLabel: 'v2-lite',
      summary: '支持系统音量联动、快捷输入切换与声道互换',
    },
    V2Full: {
      label: '自制固件 v2-full · 完整功能',
      shortLabel: 'v2-full',
      summary: '解锁自定义灯效、动态休眠、音色快照与无线控制',
    },
    V2Debug: {
      label: '自制固件 v2-debug · 开发者诊断',
      shortLabel: 'v2-debug',
      summary: '在 v2-full 基础上开放硬件诊断与只读状态监测',
    },
  },
  firmwareBadge: {
    compactPreviewTooltip:
      '界面预览模式：点击轮换固件模式（原厂 1.2.5 / v2-lite / v2-full / v2-debug）',
    previewGroupAriaLabel: '预览模式固件切换',
    offlineLabel: '设备未连接',
    offlineShort: '未连接',
    offlineSummary: 'MOONDROP MM3A · 请通过 USB-C 或蓝牙连接',
    hardwareSummary: (deviceName: string, version: string, transportLabel: string) =>
      `${deviceName} · 固件 ${version} · ${transportLabel}`,
  },
  inputs: {
    Bluetooth: {
      label: '蓝牙',
      ledName: '蓝灯',
      description: 'Sony LDAC / AAC / 60ms 游戏低延迟',
    },
    Usb: {
      label: 'USB DAC',
      ledName: '白灯',
      description: 'UAC 1.0 24-bit / 96 kHz 无损直通',
    },
    Aux: {
      label: 'AUX 模拟',
      ledName: '绿灯',
      description: 'TRS / RCA 线路输入直连',
    },
    Optical: {
      label: '光纤',
      ledName: '红灯',
      description: 'TOSLINK 24-bit 数字光纤',
    },
    Coax: {
      label: '同轴',
      ledName: '黄灯',
      description: 'S/PDIF 同轴数字输入',
    },
  },
  eqPresets: {
    Monitor: {
      label: '监听平直',
      trayLabel: '监听',
      subtitle: '水月雨 VDSF 近场参考',
    },
    Music: {
      label: '音乐聆听',
      trayLabel: '音乐',
      subtitle: '饱满中低频与柔和延展',
    },
    Cinema: {
      label: '影音动态',
      trayLabel: '影音',
      subtitle: '低频延伸与高频空气感',
    },
    Game: {
      label: '游戏定位',
      trayLabel: '游戏',
      subtitle: '抑制桌面驻波，强化声场细节',
    },
    HiddenFlat4: {
      label: '隐藏平直 4',
      trayLabel: '平直 4',
      subtitle: '原厂平直占位槽位',
    },
    HiddenFlat5: {
      label: '隐藏平直 5',
      trayLabel: '平直 5',
      subtitle: '原厂平直占位槽位',
    },
    CustomPeq: {
      label: '自定义 PEQ',
      trayLabel: 'PEQ',
      subtitle: '8 段双二阶参数均衡',
    },
  },
  requiresTrack: {
    v2Lite: '需 v2-lite',
    v2Full: '需 v2-full',
    v2Debug: '需 v2-debug',
  },
  actions: {
    closeErrorAriaLabel: '关闭错误提示',
    closeDialogAriaLabel: '关闭弹窗',
    dismissNoticeAriaLabel: '关闭操作提示',
    dismissToastAriaLabel: '关闭提示',
    dismissGreetingAriaLabel: '收起限定问候',
    dismissQuoteAriaLabel: '关闭听音便签',
    closeTrayAriaLabel: '关闭托盘快捷面板',
    retryConnect: '重试连接',
  },
  states: {
    on: 'ON',
    off: 'OFF',
    locked: 'LOCKED',
    mute: 'MUTE',
  },
  volumeSteps: {
    groupAriaLabel: '主音量步进与静音控制',
    stepDown2AriaLabel: '音量降低 2 档',
    stepDown1AriaLabel: '音量降低 1 档',
    stepUp1AriaLabel: '音量提高 1 档',
    stepUp2AriaLabel: '音量提高 2 档',
    muteToggleAriaLabel: '切换静音状态',
  },
  persistence: {
    temporaryLabel: '临时生效',
    persistentLabel: '持久保存',
    temporaryOnlyBadge: '仅临时',
    persistentOnlyBadge: '开机保持',
    dualModeGroupAriaLabel: '选择保存方式：临时生效或持久保存',
    temporaryTooltip: '仅本次开机生效，断电重启后恢复默认',
    persistentTooltip: '写入设备配置，下次开机保持生效',
    temporaryOnlyTooltip: '该功能仅支持本次生效，关机或断电后自动重置',
    persistentOnlyTooltip: '该设置为设备开机配置，修改后自动持久保存',
  },
  tray: {
    inputSwitchTitle: '输入源切换',
    flashGuardShort: '原厂 1.2.5 固件下请使用音箱旋钮调节音量，或升级至 v2 固件解锁软件控制。',
    v2LiteUacHint: '当前为 v2-lite 固件，请使用系统音量或旋钮调节；升级至 v2-full 解锁应用内滑块。',
    offlineHint: '设备未连接，请接通电源并通过 USB-C 或蓝牙连接音箱。',
    linuxUsbDeniedHint: '已检测到 USB 连接的 MM3A，需要授予设备访问权限后才能建立控制连接。',
    authorizeUsbButton: '前往授权 USB',
    pinTooltip: '固定置顶（已开启，点击取消置顶）',
    unpinTooltip: '置顶快捷浮窗（点击固定置顶）',
    dragHintAriaLabel: '拖动快捷浮窗标题栏移动位置',
    mutedLabel: '已静音',
    masterVolumeLabel: '主音量',
    volumeSliderAriaLabel: '托盘主音量滑块',
    lrSwap: '左右互换',
    autoSleep: '自动休眠',
    minutesShort: (minutes: number) => `${minutes}m`,
    indicatorLed: '指示灯',
    ledBlackout: '熄屏',
    btGame60ms: '60ms 游戏',
    eqPresetTitle: 'EQ 预设模式',
    openMainConsole: '展开主控台',
  },
  notices: {
    snapshotRefreshed: '已刷新设备状态',
    inputSwitched: (label: string) => `已切换输入源：${label}`,
    volumeStepped: (deltaText: string, volume: number) =>
      `音量已调节（${deltaText}），当前 ${volume} 档`,
    muted: '已静音输出',
    unmuted: '已恢复输出',
    lrReversed: '已开启左右声道互换',
    lrRestored: '已恢复标准左右声道',
    monoEnabled: '已切换单声道监听校验',
    monoDisabled: '已恢复立体声监听',
    btGameEnabled: '蓝牙 60ms 游戏模式已开启',
    btGameDisabled: '蓝牙 60ms 游戏模式已关闭',
    offTimerEnabled: (minutes: number) => `已设定 ${minutes} 分钟后自动关机（本次有效）`,
    offTimerDisabled: '已取消定时关机',
    eqPresetApplied: '已应用均衡预设',
    communityPresetApplied: (title: string) => `已加载社区调音：${title}`,
    communityPresetFailed: '应用社区预设失败，请查看顶部错误提示',
    communitySignedIn: (region: string) => `已登录水月雨社区（${region}）`,
    communitySignedOut: '已退出水月雨社区账号',
    communityRegistered: (username: string) => `水月雨账号 ${username} 已注册成功，请直接登录`,
    communityWebOpened: '已在浏览器中打开水月雨官方社区网页',
    communityPresetPublished: (title: string) => `已发布调音至社区：${title}`,
    autoeqApplied: (curve: string) => `已应用 AutoEQ 8 段校准（${curve}）`,
    roomSweepCompleted: (points: number) => `已完成房间麦克风扫频采集（${points} 频点）`,
    apoImported: (count: number) => `已解析 ${count} 段 Equalizer APO / REW 曲线`,
    apoExported: '已导出标准 Equalizer APO 文本',
    btPairingEntered: '已进入蓝牙配对模式',
    btPdlCleared: '已清空蓝牙历史配对列表',
    btPairClearedAndPoweredOff: '已清除蓝牙配对记录并关闭音箱电源',
    multipointLabsEnabled: '蓝牙一拖二已开启（已自动关闭 LDAC 以保持双链路稳定）',
    multipointLabsDisabled: '蓝牙一拖二已关闭',
    i2cRegisterRead: (bus: string, reg: string) => `已读取功放总线 ${bus} 寄存器 ${reg}`,
    i2cRegisterWritten: (bus: string, reg: string) => `已写入功放总线 ${bus} 寄存器 ${reg}`,
    debugRamSnapshotCaptured: '已获取只读诊断快照',
    bootDefaultInputChanged: (label: string) => `开机默认输入源已设为：${label}`,
    followLastSource: '跟随上次关机前',
    automationSaved: '已保存自动化与快捷键配置',
    hotkeyTriggered: (label: string) => `已执行快捷键动作：${label}`,
    sceneRuleTriggered: (appName: string) => `已自动切换至「${appName}」场景`,
    firmwarePreviewSwitched: (label: string) => `预览模式已切换至：${label}`,
    themeChanged: (label: string) => `已切换视觉主题：${label}`,
    glassModeChanged: (label: string) => `界面玻璃材质已切换为：${label}`,
    glassIntensityChanged: (label: string) => `玻璃光感强度已调整为：${label}`,
    localeChanged: (localeName: string) => `已切换界面语言：${localeName}`,
    pureMonitorEnabled: '已切换纯净监听模式',
    pureMonitorDisabled: '已展开声学助教',
    avatarUpdated: '已更新本地自定义助教立绘',
    avatarReset: '已恢复默认原创星月助教形象',
    customThemeSaved: (name: string) => `已保存并应用主题：${name}`,
    customThemeDeleted: (name: string) => `已删除自定义主题：${name}`,
    customThemeImported: (name: string) => `已导入自定义主题：${name}`,
    customThemeExported: (name: string) => `已复制主题 JSON：${name}`,
    linuxUsbAuthorized: '已完成 Linux USB 设备授权，正在连接音箱',
    linuxUsbAuthCancelled: '已取消系统授权',
    manualCommandCopied: '已复制终端安装命令',
    otaExitBlocked: (seconds: number) =>
      `固件升级进行中，请等待收尾（剩余约 ${seconds} 秒）完成后再退出`,
    otaExitBlockedGeneric: '固件升级进行中，请等待当前升级及收尾倒计时完成后再退出',
  },
} as const;
