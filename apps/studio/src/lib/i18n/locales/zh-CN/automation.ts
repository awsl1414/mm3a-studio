export const automation = {
  hotkeys: {
    title: '全局快捷键绑定',
    subtitle: '后台最小化至系统托盘时仍可零延迟触发',
    actions: {
      toggleMute: '快速静音 / 取消静音',
      switchUsb: '切换至 USB DAC',
      switchBluetooth: '切换至蓝牙输入',
      toggleLedBlackout: '夜间指示灯一键熄屏',
      openTray: '呼出系统托盘快捷面板',
    },
  },
  scenes: {
    title: '前台应用自动场景联动',
    subtitle: '检测到宿主软件或游戏切换焦点时自动套用预设',
    ruleAriaLabel: (appName: string) => `场景规则 ${appName}`,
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
    minimizeDesc: '拦截窗口关闭事件并隐藏至托盘，保持全局热键与连接存活',
    minimizeAriaLabel: '关闭主窗口时驻留系统托盘',
    launchAtLoginTitle: '随系统登录静默启动',
    launchAtLoginDesc: '桌面端（macOS / Windows / Linux）后台自动连接 MM3A',
    launchAtLoginAriaLabel: '开机静默启动',
  },
} as const;
