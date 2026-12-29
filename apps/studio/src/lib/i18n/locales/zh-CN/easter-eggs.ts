export const easterEggs = {
  secretQuotes: [
    '实验室冷知识 #01：MM3A 固件里 PRE_GAIN 的内部步进其实是 1/60 dB，并不是表面以为的 0.1 dB。',
    '实验室冷知识 #02：官方目录里标着 MM3A 1.2.2 的其实是高通 littlewhite，已由 0xC6A3A868 门禁稳稳拦截！',
    '实验室冷知识 #03：双 ACM8625S 在 2.5 kHz 做了 4 阶二分频，绝不单独反相高音/低音，保护单元第一名。',
    '实验室冷知识 #04：13 字节原地恢复 UAC1 Feature Unit ID=2，macOS 系统音量键也能零磨损丝滑控制啦。',
    '实验室冷知识 #05：提示音里藏着 160 B 静音模板 en_aux_mode.mp3，连蓝牙重连都不再打扰深夜听歌。',
    '实验室冷知识 #06：试试在非输入焦点下按下 ↑↑↓↓←→←→BA，看看「VDSF 星月超频」模式会不会醒来？',
  ] as const,
  moods: {
    calm: {
      badge: 'VDSF // 待命',
      expression: '✦ ‿ ✦',
      line: '声学通道在线，今天想听哪种调音曲线？',
    },
    monitoring: {
      badge: 'PHASE // 监听中',
      expression: '◉ ▽ ◉',
      line: '双箱相位与信号流已锁定，细节尽在掌握。',
    },
    tuning: {
      badge: 'PEQ // 调音台',
      expression: '✧ ᴗ ✧',
      line: '8 段 PEQ 随时微调，写段前会自动防爆音压低余量。',
    },
    guarding_flash: {
      badge: 'GUARD // 护盘中',
      expression: '•̀ ᴗ •́',
      line: '原厂 1.2.5 模式已开启 Flash 磨损防护，绝不乱写 SPI NOR！',
    },
    ota_escort: {
      badge: 'OTA // 护航警戒',
      expression: '◈ _ ◈',
      line: '单 Bank 刷写切记稳供电、拔 USB-C，收到 90 8B FF 保连 ≥ 5 秒。',
    },
    night_owl: {
      badge: 'NIGHT // 深夜伴听',
      expression: '☾ ᴗ ☾',
      line: '夜深了，可一键熄屏指示灯或切小音量等响度保护耳朵。',
    },
    secret_overdrive: {
      badge: 'OVERDRIVE // 秘籍激活',
      expression: '★ ▽ ★',
      line: 'Konami 秘籍认证通过！VDSF 星月超频频谱已为你点亮。',
    },
  },
  greetings: {
    'april-fools': {
      badge: '4/1 彩蛋',
      message: '愚人节特别播报：今天绝不会把你的 MM3A 识别成 UAC 2.0 或 LHDC。',
    },
    '520-day': {
      badge: '520 限定',
      message: '愿你喜欢的每首人声，都能在桌面近场恰到好处地贴耳绽放。',
    },
    '1024-day': {
      badge: '1024 程序员节',
      message: '向每一位与字节、寄存器和 Biquad 滤波器较真的工程师致敬。',
    },
    christmas: {
      badge: '冬日限定',
      message: '圣诞快乐！把 WS2812B 指示灯调成暖光，配一张冬日爵士专辑吧。',
    },
    'late-night': {
      badge: '深夜伴听',
      message: '凌晨听歌辛苦啦，建议开启低音量模式并适当休息双耳。',
    },
  },
  assistantSlot: {
    uploadTooltip: '导入本地自定义立绘/头像（仅保存在本地）',
    resetAvatarTooltip: '恢复默认原创星月助教形象',
    expandTooltip: '展开声学助教',
    collapseTooltip: '切换纯净监听模式（收起助教）',
    customAvatarAlt: '自定义声学助教头像',
    defaultIconAriaLabel: '星月声学助教默认图标',
    pureMonitorCollapsedHint: '纯净监听模式已开启，点击右侧图标可随时唤回。',
  },
  avatarErrors: {
    invalid_file_type: '请选择合法的本地图像文件（PNG / WebP / JPEG / SVG）',
    file_too_large: '立绘/头像文件请控制在 1.5 MB 以内',
    invalid_data_url: '仅支持合法的本地 PNG / WebP / JPEG / SVG 图像（data:image/ 格式）',
    read_failed: '读取本地图像文件失败，请检查文件权限或重新选择',
    storage_quota_exceeded: '本地存储配额不足，请压缩头像/立绘体积后重试',
    storage_write_failed: '写入本地偏好失败，头像未能持久化',
  },
} as const;
