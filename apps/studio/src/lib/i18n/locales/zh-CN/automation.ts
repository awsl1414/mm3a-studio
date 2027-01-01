export const automation = {
  status: {
    nativeActiveBadge: '窗口快捷键就绪',
    waylandFallbackBadge: 'Wayland 兼容模式',
    mobileBadge: '移动端模式',
    waylandBannerTitle: 'Wayland 桌面会话',
    waylandBannerBody:
      '系统限制全局按键监听，可在桌面快捷键设置中绑定 mm3a-cli 命令；窗口聚焦时热键仍可用。',
    waylandFocusLimitedHint: '当前环境不支持读取前台窗口标题，可使用下方输入框手动测试场景。',
    activeBannerTitle: '窗口快捷键就绪',
    activeBannerBody: (hotkeyCount: number) =>
      `已启用 ${hotkeyCount} 组热键（主窗口或托盘浮窗聚焦时生效，全局绑定可用下方 CLI）`,
    lastTriggered: (appName: string) => `最近触发：${appName}`,
    noSceneTriggeredYet: '最近触发：暂无',
    powerRecoveryLabel: (settleMs: number, wakes: number) =>
      `唤醒恢复 ${settleMs} ms · 已恢复 ${wakes} 次`,
  },
  hotkeys: {
    title: '快捷按键',
    subtitle: '音量、静音、切源与熄屏热键',
    triggerNowButton: '测试执行',
    copyCliButton: '复制命令',
    copiedCliButton: '已复制',
    volumeStepDown: (delta: number) => `音量 -${delta}`,
    volumeStepUp: (delta: number) => `音量 +${delta}`,
    actions: {
      volumeStepDown2: '音量 -5',
      volumeStepDown1: '音量 -1',
      volumeStepUp1: '音量 +1',
      volumeStepUp2: '音量 +5',
      toggleMute: '静音切换',
      switchUsb: '切至 USB',
      switchBluetooth: '切至蓝牙',
      toggleLedBlackout: '面板熄屏',
      openTray: '呼出浮窗',
    },
  },
  scenes: {
    title: '应用自动场景',
    subtitle: '随前台软件自动切源与音效',
    ruleAriaLabel: (appName: string) => `场景规则 ${appName}`,
    activeRuleBadge: '已命中',
    backgroundHint:
      '需保持应用在后台驻留（可最小化至菜单栏或托盘），前台切换至 Safari、Music、IINA 等应用时会自动匹配规则。',
    testProcessPlaceholder: '输入进程名测试（如 Safari、Music、IINA、cs2）',
    testProcessButton: '测试',
  },
  cli: {
    title: 'CLI 命令行脚本',
    summary: 'mm3a-cli 跨平台控制片段',
    copiedButton: '已复制',
    copyButton: '复制命令',
    snippetComment: '# 通过 mm3a-cli 脚本控制（macOS / Windows / Linux）',
  },
} as const;
