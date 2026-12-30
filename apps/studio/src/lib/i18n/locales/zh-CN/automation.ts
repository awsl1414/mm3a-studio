export const automation = {
  status: {
    nativeActiveBadge: '桌面监听运行中',
    waylandFallbackBadge: 'Wayland 兼容模式',
    mobileBadge: '移动端模式',
    waylandBannerTitle: '当前处于 Wayland 桌面会话',
    waylandBannerBody:
      '系统权限限制应用直接监听全局按键，可在系统快捷键设置中绑定下方 mm3a-cli 命令；应用获得焦点时快捷键仍可直接响应。',
    waylandFocusLimitedHint:
      '当前桌面环境未向普通应用开放前台窗口标题读取，可点击右侧按钮手动触发或测试场景规则。',
    activeBannerTitle: '自动化调度已就绪',
    activeBannerBody: (hotkeyCount: number) =>
      `已启用 ${hotkeyCount} 组快捷动作，并支持按前台应用自动切换输入源与音效预设。`,
    lastTriggered: (appName: string) => `最近触发：${appName}`,
    noSceneTriggeredYet: '尚未触发自动场景',
    powerRecoveryLabel: (settleMs: number, wakes: number) =>
      `休眠唤醒恢复已开启（唤醒后 ${settleMs} ms 重连，已恢复 ${wakes} 次）`,
  },
  hotkeys: {
    title: '全局快捷键绑定',
    subtitle: '支持音量步进、静音翻转、输入源切换与面板熄屏',
    triggerNowButton: '立即执行',
    copyCliButton: '复制命令',
    copiedCliButton: '已复制',
    actions: {
      volumeStepDown2: '音量降低 2 档 (-2)',
      volumeStepDown1: '音量降低 1 档 (-1)',
      volumeStepUp1: '音量提高 1 档 (+1)',
      volumeStepUp2: '音量提高 2 档 (+2)',
      toggleMute: '静音 / 取消静音',
      switchUsb: '切换至 USB 输入',
      switchBluetooth: '切换至蓝牙输入',
      toggleLedBlackout: '切换面板指示灯熄屏',
      openTray: '呼出系统托盘快捷面板',
    },
  },
  scenes: {
    title: '前台应用自动场景联动',
    subtitle: '根据当前使用的软件自动切换对应输入源、音效预设与低延迟模式',
    ruleAriaLabel: (appName: string) => `场景规则 ${appName}`,
    activeRuleBadge: '当前命中',
    testProcessPlaceholder: '输入进程名测试触发（如 cs2、reaper、mpv）',
    testProcessButton: '模拟匹配',
  },
  cli: {
    title: 'mm3a-cli 自动化脚本片段',
    copiedButton: '已复制',
    copyButton: '复制命令',
    snippetComment: '# 通过 mm3a-cli 快速脚本联动（支持 macOS / Windows / Linux）',
  },
  trayAndStartup: {
    title: '系统托盘与开机自启',
    minimizeTitle: '关闭主窗口时驻留系统托盘',
    minimizeDesc: '关闭主窗口后自动隐藏至托盘，保持快捷键与设备连接可用',
    minimizeAriaLabel: '关闭主窗口时驻留系统托盘',
    launchAtLoginTitle: '随系统登录静默启动',
    launchAtLoginDesc: '在 macOS、Windows 与 Linux 上登录系统后后台自动连接 MM3A',
    launchAtLoginAriaLabel: '开机静默启动',
    autoReconnectTitle: '系统唤醒后自动重连设备',
    autoReconnectDesc: '电脑休眠唤醒后等待 1 秒自动重新校准连接并恢复控制',
    autoReconnectAriaLabel: '系统唤醒后自动重连设备',
  },
} as const;
