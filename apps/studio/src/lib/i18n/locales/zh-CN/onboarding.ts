export const onboarding = {
  welcome: {
    modalTitle: '欢迎使用 MM3A Studio',
    modalSubtitle: '约 30 秒了解连接方式、版本能力与日常操作技巧',
    stepsAriaLabel: '快速上手步骤',
    stepLabels: ['连接音箱', '版本说明', '实用技巧'] as const,
    step1: {
      usbTitle: 'USB-C 有线直连',
      usbDesc: '桌面端插线即可自动识别，支持高清桌面监听与实时电平显示。',
      usbLinuxNote: 'Linux 首次连接如提示缺少 USB 权限，可在主控台或设置页一键授权。',
      bleTitle: '蓝牙无线连接',
      bleDesc: '手机与电脑无线场景均可直连调音、切源与管理偏好设置。',
      bleKeepaliveNote:
        '日常 USB 模式下蓝牙默认待命；若开启「USB 保持蓝牙连接」，系统音频列表会出现两个同名设备，电脑放音请选择 USB 输出。',
      iosBleOnlyNote: 'iPhone 与 iPad 通过蓝牙直接连接，无需额外配件或线缆。',
      androidPendingNote:
        '当前 Android 版本的音箱无线与有线直连仍在完善中，离线时可先体验调音台、曲线预览与社区方案。',
      connectedStatus: (deviceName: string) => `已检测到 ${deviceName}，完成引导即可直接控制。`,
      connectingStatus: '正在搜索并连接 MM3A 音箱，请稍候。',
      offlineStatus: '暂未检测到音箱，也可先浏览调音台、社区方案与界面设置。',
    },
    step2: {
      intro: '无需刷机即可使用原厂 1.2.5，也可以按需通过无线蓝牙升级可选固件解锁更多控制。',
      colFeature: '能力对比',
      colStock: '原厂 1.2.5（开箱即用）',
      colCustom: '可选 v2 固件（无线解锁）',
      rows: {
        tuning: {
          feature: '日常使用与调音',
          stock: '即连即用，内置预设与 8 段调音',
          custom: '支持对称 18 段精细 PEQ 调音',
        },
        volume: {
          feature: '音量与系统按键',
          stock: '蓝牙支持系统音量，USB 需音箱旋钮',
          custom: '0–100 精细滑块与电脑音量键双向同步',
        },
        inputs: {
          feature: '输入源切换',
          stock: '使用音箱旋钮循环切换',
          custom: '软件内一键直切 5 路输入与开机默认源',
        },
        ledPower: {
          feature: '灯光与休眠',
          stock: '支持定时关机与基础指示灯',
          custom: '24 位 RGB 调光熄屏与自定义无信号休眠',
        },
      },
      reassurance:
        '升级完全可选；只要音箱可正常开机并连接蓝牙，随时可在「固件升级」页恢复至原厂 1.2.5。',
    },
    step3: {
      desktopCards: {
        tray: {
          title: '托盘快捷浮窗',
          desc: '点击系统托盘快速调音切源，默认不置顶且点击窗外自动收起；右上角图钉可随时置顶，顶栏空白处可拖动位置。',
        },
        companion: {
          title: '声学伙伴与纯净模式',
          desc: '侧栏与桌面悬浮伙伴随播放状态互动；偏好极简界面时可在设置中一键开启纯净监听模式。',
        },
        automation: {
          title: '快捷键与场景联动',
          desc: '配置全局快捷键，或按当前前台应用自动切换对应音效与低延迟模式。',
        },
        glossary: {
          title: '内置声学与功能词典',
          desc: '遇到 Q 值、直通或临时/持久等概念，点击侧栏底部「名词词典」即可随时检索。',
        },
      },
      mobileCards: {
        dock: {
          title: '悬浮液态底栏手势',
          desc: '按住底部导航栏左右轻滑即可顺手切页；系统返回手势会优先逐级关闭弹窗与抽屉。',
        },
        peq: {
          title: '移动调音台与社区试听',
          desc: '手机上同样支持图形化 PEQ 精调、原声直通对比与无损试听水月雨社区方案。',
        },
        firmware: {
          title: '蓝牙无线固件升级',
          desc: '在「设备 → 固件升级」自动获取、校验并通过无线蓝牙完成安全升级或回滚。',
        },
      },
    },
    actions: {
      skipForNow: '先不看（以后可在设置重看）',
      prev: '上一步',
      next: '下一步',
      startUsing: '开始使用',
      exploreOfflineEq: '先逛调音台与社区',
      continuePreview: '继续预览体验',
    },
  },
  guides: {
    dismissAriaLabel: '关闭此提示',
    consoleDisconnectedDesktop: {
      title: '尚未连接到 MM3A 音箱',
      body: '按以下步骤接入设备，连接后约 3 秒会自动上线，无需重启应用。',
      steps: [
        '确认音箱已接通交流电源并开机，插入 USB-C 数据线',
        '或将音箱切至蓝牙输入并在系统蓝牙中连接 MOONDROP MM3A',
        '离线时也可以先体验调音工作台、社区方案与主题设置',
      ] as const,
      retryAction: '重新检测',
      exploreEqAction: '先逛调音台',
      openWelcomeAction: '新手引导',
    },
    consoleStockOverview: {
      title: '当前运行原厂 1.2.5（开箱即用模式）',
      body: '蓝牙控制、内置音效与 8 段自定义调音已可直接操作。标有 v2 的进阶项（5 路直切、精细音量、灯光与休眠）可通过无线升级按需解锁。',
      firmwareAction: '了解固件升级',
    },
    consoleEverydayTips: {
      title: '主控台实用小贴士',
      body: '控件旁的「临时 / 持久」可选择仅本次生效或开机保持；下方「常用调音」支持固定最多 6 套方案一键切换。',
      glossaryAction: '查看名词词典',
    },
    eqWorkbenchTips: {
      title: '调音台与社区上手提示',
      desktopBody:
        '拖动频响曲线节点即可微调，按 B 或点击「直通」可即时对比原声；社区「试听」仅在当前运行区临时生效，满意后再写入音箱或固定到主控台。',
      mobileBody:
        '选中频段即可精调频率与增益，点击「直通」可即时对比原声；社区「试听」仅临时生效，满意后再写入音箱。',
      glossaryAction: '了解直通与试听',
    },
    lightSleepGrouping: {
      title: '设备偏好分组导览',
      body: '本页按指示灯、声音启动、电源休眠与蓝牙无线分区整理。「无信号休眠」按静音自动省电，「定时关机」按倒计时彻底关机；蓝牙组合特性提示会在开启对应开关时自动显示。',
    },
    firmwareCalmOverview: {
      title: '无线蓝牙升级只需三步',
      body: '① 自动获取并校验镜像 → ② 连接预检 → ③ 确认并无线传输。支持同版本按需重刷，设备蓝牙可达时随时可恢复至原厂 1.2.5。',
    },
    automationExample: {
      title: '场景联动示例',
      body: '例如设置「切到游戏自动启用游戏预设与低延迟，切回音乐播放器自动恢复监听平直」。在 v2 有线模式下，电脑媒体音量键会自动与音箱双向同步。',
    },
    mobileDockScrub: {
      textDefault: '按住底栏左右轻滑可快速切换页面',
      textAndroid: '按住底栏左右轻滑可切页 · 返回手势逐级关闭浮层',
    },
    trayFirstUse: {
      body: '默认不置顶（点击窗外自动收起）；右上角图钉可随时置顶，顶栏空白处可自由拖动位置。',
    },
  },
  hub: {
    sidebarGuideLabel: '新手引导',
    sidebarGuideTooltip: '打开新手引导与功能探索清单',
    mobileShortcutLabel: '新手引导',
    glossaryFooterOnboardingLink: '新手引导',
    settingsCardTitle: '新手引导与功能帮助',
    settingsCardSubtitle: '随时重看快速上手、按清单探索核心能力或恢复已隐藏的页面提示',
    progressBadge: (done: number, total: number) => `已探索 ${done} / ${total}`,
    reopenWelcomeButton: '重看欢迎引导',
    openChecklistButton: '功能探索清单',
    restoreGuidesButton: (count: number) => `恢复已隐藏的页面提示 (${count})`,
    allGuidesVisibleButton: '全部页面提示已显示',
    guidesRestoredNotice: '已恢复全部页面上手提示',
    checklistModalTitle: '功能探索清单',
    checklistModalSubtitle: '按自己节奏了解 MM3A Studio 的常用能力，完成相关操作会自动点亮',
    checklistOpenWelcomeLink: '重看 3 步欢迎引导',
    checklistOpenGlossaryLink: '打开声学与功能词典',
    checklistGoButton: '前往',
    checklistDoneBadge: '已完成',
    checklistToggleAria: (title: string) => `切换完成状态：${title}`,
    checklistItems: {
      connect_speaker: {
        title: '连接 MM3A 音箱',
        desc: '通过 USB-C 或蓝牙连接音箱，同步当前输入源、音量与固件能力。',
      },
      try_eq_or_community: {
        title: '体验一次 PEQ 调音或社区试听',
        desc: '在调音工作台试听精选预设或社区方案，体验无损原声直通对比。',
      },
      customize_device_prefs: {
        title: '调整指示灯、休眠或无线偏好',
        desc: '按使用习惯设定夜间熄屏、无信号自动休眠、提示音静音或蓝牙特性。',
      },
      learn_firmware_tracks: {
        title: '了解原厂 1.2.5 与可选 v2 固件',
        desc: '查看当前固件轨道及无线升级三步流程，按需决定是否解锁进阶能力。',
      },
      explore_desktop_extras: {
        title: '认识托盘浮窗、快捷键与声学伙伴',
        desc: '善用桌面托盘快捷浮窗、前台应用自动联动与可开关的桌面声学伙伴。',
      },
      personalize_appearance: {
        title: '定制外观模式、主题与玻璃材质',
        desc: '在设置中切换浅色/深色/跟随系统、创建自定义主题或调节液态玻璃强度。',
      },
    },
  },
} as const;
