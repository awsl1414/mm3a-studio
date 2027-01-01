import type { SiteLocale, VisitorPlatform } from './site-state.svelte';

export interface BiText {
  zh: string;
  en: string;
}

export function pickText(text: BiText, locale: SiteLocale): string {
  return locale === 'zh-CN' ? text.zh : text.en;
}

export const REPO_URL = 'https://github.com/awsl1414/mm3a-studio';
export const ISSUES_URL = 'https://github.com/awsl1414/mm3a-studio/issues';
export const HOMEBREW_TAP_URL = 'https://github.com/awsl1414/homebrew-tap';
export const HOMEBREW_CASK_SNIPPET = 'brew install --cask awsl1414/tap/mm3a-studio';
export const HOMEBREW_CLI_SNIPPET = 'brew install awsl1414/tap/mm3a-cli';
export const RELEASES_URL = 'https://github.com/awsl1414/mm3a-studio/releases/latest';
export const RELEASES_ALL_URL = 'https://github.com/awsl1414/mm3a-studio/releases';
export const RELEASES_API_URL = 'https://api.github.com/repos/awsl1414/mm3a-studio/releases/latest';
export const RELEASES_LIST_API_URL =
  'https://api.github.com/repos/awsl1414/mm3a-studio/releases?per_page=1';
export const DOCS_SPEC_URL =
  'https://github.com/awsl1414/mm3a-studio/blob/main/docs/HARDWARE_PROTOCOL_SPEC.md';
export const DOCS_FEATURE_URL =
  'https://github.com/awsl1414/mm3a-studio/blob/main/docs/FEATURE_TREE.md';

export interface NavLinkItem {
  href: string;
  label: BiText;
}

export const NAV_LINKS: readonly NavLinkItem[] = [
  { href: '#compare', label: { zh: '功能对比', en: 'Compare' } },
  { href: '#features', label: { zh: '核心特性', en: 'Features' } },
  { href: '#platforms', label: { zh: '多端体验', en: 'Platforms' } },
  { href: '#firmware', label: { zh: '固件进化', en: 'Firmware' } },
  { href: '#download', label: { zh: '立即下载', en: 'Download' } },
  { href: '#sponsor', label: { zh: '赞赏支持', en: 'Sponsor' } },
];

export interface MetricItem {
  id: string;
  value: BiText;
  label: BiText;
  detail: BiText;
}

export const HERO_METRICS: readonly MetricItem[] = [
  {
    id: 'perf',
    value: { zh: '0.54% CPU · 420 ms', en: '0.54% CPU · 420 ms' },
    label: { zh: '原生轻盈极速建链', en: 'Ultra-Light Native Core' },
    detail: {
      zh: '后台极低占用 · USB-C / BLE 自动仲裁',
      en: '0.54% idle CPU · 420 ms cold-start link',
    },
  },
  {
    id: 'peq',
    value: { zh: '18 段 PEQ · 0.05 dB', en: '18-Band · 0.05 dB' },
    label: { zh: '演播室级硅片声学精控', en: 'Studio-Grade Precision' },
    detail: {
      zh: '1.43 ms AutoEQ + 房间扫频安全护栏',
      en: '1.43 ms AutoEQ & room-sweep safety guard',
    },
  },
  {
    id: 'ota',
    value: { zh: '纯蓝牙 OTA · 7+1 仿真', en: 'BLE OTA · 7+1 Sim' },
    label: { zh: '离线防变砖无线升级', en: 'Safe Wireless Firmware' },
    detail: {
      zh: 'BLE FF15 安全写入 + 一键回滚原厂',
      en: 'BLE FF15 wireless update & clean rollback',
    },
  },
  {
    id: 'open',
    value: { zh: '5 端 + CLI · 零遥测', en: '5 + CLI · 0 Telemetry' },
    label: { zh: '开源透明与自升级溯源', en: 'Open Source & Verified' },
    detail: {
      zh: 'Homebrew 一键装 · SLSA 构建溯源',
      en: 'Homebrew Tap · GitHub SLSA provenance',
    },
  },
];

export type CompareColumnId = 'official' | 'studio-stock' | 'studio-lite' | 'studio-full';
export type CompareStatusLevel = 'none' | 'limited' | 'native' | 'unlock';

export interface CompareColumnMeta {
  id: CompareColumnId;
  title: BiText;
  subtitle: BiText;
  badge?: BiText;
  highlighted?: boolean;
}

export interface CompareCellSpec {
  level: CompareStatusLevel;
  summary: BiText;
}

export interface CompareDimensionRow {
  id:
    | 'platforms'
    | 'stability'
    | 'acoustics-clean'
    | 'peq-pro'
    | 'hardware-precision'
    | 'community-ai'
    | 'ota-supply'
    | 'desktop-privacy';
  title: BiText;
  tagline: BiText;
  cells: Record<CompareColumnId, CompareCellSpec>;
}

export const COMPARE_STATUS_LABELS: Record<CompareStatusLevel, BiText> = {
  none: { zh: '不支持', en: 'Unsupported' },
  limited: { zh: '受限', en: 'Limited' },
  native: { zh: '原生增强', en: 'Native Upgrade' },
  unlock: { zh: '固件独占解锁', en: 'v2 Exclusive' },
};

export const COMPARE_BENCHMARKS: readonly { value: string; label: BiText }[] = [
  { value: '0.54%', label: { zh: '后台极低 CPU 占用', en: 'Idle Background CPU' } },
  { value: '420 ms', label: { zh: '冷启动建链响应', en: 'Cold-Start Connect' } },
  { value: '1.43 ms', label: { zh: '18 段 AutoEQ 求解', en: 'AutoEQ Solver Time' } },
  { value: '< 0.00003 dB', label: { zh: '双功放平衡量化误差', en: 'Balance Quant Error' } },
];

export const COMPARE_COLUMNS: readonly CompareColumnMeta[] = [
  {
    id: 'official',
    title: { zh: '原厂 App + 原厂固件', en: 'Official App + Stock FW' },
    subtitle: { zh: '基础移动端控制基准', en: 'Mobile-only baseline' },
  },
  {
    id: 'studio-stock',
    title: { zh: 'MM3A Studio + 原厂固件', en: 'MM3A Studio + Stock FW' },
    subtitle: { zh: '零改动开箱即用', en: 'Zero-flash out of box' },
    badge: { zh: '免刷机即享', en: 'Zero-Flash' },
  },
  {
    id: 'studio-lite',
    title: { zh: 'MM3A Studio + v2-lite', en: 'MM3A Studio + v2-lite' },
    subtitle: { zh: '轻量稳健核心补丁', en: 'Minimal rock-solid patch' },
    badge: { zh: '纯净无损 / 防爆音', en: 'Pure & Pop-Free' },
  },
  {
    id: 'studio-full',
    title: { zh: 'MM3A Studio + v2-full', en: 'MM3A Studio + v2-full' },
    subtitle: { zh: '全维度解锁完全体', en: 'Complete studio unlock' },
    badge: { zh: '旗舰全能', en: 'Flagship' },
    highlighted: true,
  },
];

export const COMPARE_DIMENSIONS: readonly CompareDimensionRow[] = [
  {
    id: 'platforms',
    title: { zh: '全平台与形态', en: 'Platforms & Form Factors' },
    tagline: { zh: '从手机单一遥控到全端工作台', en: 'From mobile-only to every desk & phone' },
    cells: {
      official: {
        level: 'limited',
        summary: {
          zh: '仅手机 App，无桌面端与命令行',
          en: 'Mobile app only; no desktop or CLI',
        },
      },
      'studio-stock': {
        level: 'native',
        summary: {
          zh: 'macOS / Win / Linux 桌面三窗 + iOS 液态玻璃 + Android BLE/OTG + mm3a-cli / 守护进程',
          en: 'macOS / Win / Linux 3-window desktop + iOS Liquid Glass + Android BLE/OTG + mm3a-cli / daemon',
        },
      },
      'studio-lite': {
        level: 'native',
        summary: {
          zh: '全 5 端原生 + CLI / 守护进程，解锁系统原生音量键直控',
          en: 'All 5 native apps + CLI / daemon with native OS volume keys',
        },
      },
      'studio-full': {
        level: 'unlock',
        summary: {
          zh: '全 5 端 + CLI / 守护进程，按真实固件能力自动解锁全套专业控制台',
          en: 'All 5 apps + CLI / daemon with full capability-adaptive pro controls',
        },
      },
    },
  },
  {
    id: 'stability',
    title: { zh: '连接与切换稳定性', en: 'Connection & Switching' },
    tagline: { zh: '桌面高频使用不断联、秒级响应', en: 'Rock-solid dual link & instant wake' },
    cells: {
      official: {
        level: 'limited',
        summary: {
          zh: '单蓝牙控制易断联，实体旋钮盲切，桌面快切 USB 偶发掉线',
          en: 'Single BLE link; rear knob cycling; rapid USB switch drops',
        },
      },
      'studio-stock': {
        level: 'native',
        summary: {
          zh: 'USB-C + BLE 双轨自动仲裁 · 0.54% 后台 CPU · 420 ms 冷启建链',
          en: 'USB-C + BLE auto arbitration · 0.54% idle CPU · 420 ms cold-start link',
        },
      },
      'studio-lite': {
        level: 'unlock',
        summary: {
          zh: 'C13 硬件防抖根治快切 USB 断联 + 5 路输入源一键直切',
          en: 'C13 hardware debounce fixes USB drops + direct 5-input switching',
        },
      },
      'studio-full': {
        level: 'unlock',
        summary: {
          zh: 'C13 防抖 + 5 路直切 + 开机默认输入源 + 蓝牙后台保活',
          en: 'C13 debounce + 5-input direct + power-on default + BLE keepalive',
        },
      },
    },
  },
  {
    id: 'acoustics-clean',
    title: { zh: '听感与杂音根治', en: 'Acoustic Polish & Anti-Pop' },
    tagline: { zh: '消除切源爆音与调音瞬态冲击', en: 'Silent transitions with zero pop shocks' },
    cells: {
      official: {
        level: 'limited',
        summary: {
          zh: '切换输入源或写入 EQ 时偶发爆音与电流杂音',
          en: 'Occasional audible pops on source switch or EQ writes',
        },
      },
      'studio-stock': {
        level: 'native',
        summary: {
          zh: '蓝牙写入 PEQ 前自动 PRE_GAIN 预压增益，显著抑制写段爆音',
          en: 'Automatic PRE_GAIN headroom ducking before Bluetooth EQ writes',
        },
      },
      'studio-lite': {
        level: 'unlock',
        summary: {
          zh: '固件级软静音斜坡（Soft-Mute Ramp）消除切源爆音 + PRE_GAIN 预压',
          en: 'Firmware Soft-Mute Ramp eliminates switch pops + PRE_GAIN ducking',
        },
      },
      'studio-full': {
        level: 'unlock',
        summary: {
          zh: '全通路软静音斜坡 + 跨模静音保护 + PRE_GAIN 零冲击丝滑切换',
          en: 'Full-path Soft-Mute Ramp + cross-mode mute guard + PRE_GAIN protection',
        },
      },
    },
  },
  {
    id: 'peq-pro',
    title: { zh: 'PEQ 与专业声学', en: 'PEQ & Pro Acoustics' },
    tagline: {
      zh: '频响可视、AutoEQ 求解与存储寿命守护',
      en: 'Visual FR, AutoEQ & flash-free tuning',
    },
    cells: {
      official: {
        level: 'limited',
        summary: {
          zh: '8–9 段受限滑块，无实时频响曲线、无导入导出与房间校准',
          en: '8–9 limited sliders; no live FR graph, file import, or room sweep',
        },
      },
      'studio-stock': {
        level: 'native',
        summary: {
          zh: '60fps 实时频响图 + 削波预警 + APO/REW .txt 导入导出 + 1.43 ms AutoEQ + 房间扫频护栏',
          en: '60fps live FR + clip alert + APO/REW .txt I/O + 1.43 ms AutoEQ + room-sweep guard',
        },
      },
      'studio-lite': {
        level: 'native',
        summary: {
          zh: '8 段 RAM 零磨损实时试听 + APO/REW + 1.43 ms AutoEQ + 房间扫频护栏',
          en: '8-band RAM-only preview + APO/REW + 1.43 ms AutoEQ + room-sweep guard',
        },
      },
      'studio-full': {
        level: 'unlock',
        summary: {
          zh: '18 段硬件 PEQ + RAM 零磨损试听（不烧 Flash）+ 2.5 kHz 分频防烧高音保护',
          en: '18-band hardware PEQ + RAM-only audition (zero flash wear) + 2.5 kHz tweeter guard',
        },
      },
    },
  },
  {
    id: 'hardware-precision',
    title: { zh: '原厂缺失硬件精控', en: 'Hardware Precision Controls' },
    tagline: {
      zh: '释放双功放硅片与指示灯的全部潜力',
      en: 'Unlocking dual-amp silicon & LED precision',
    },
    cells: {
      official: {
        level: 'none',
        summary: {
          zh: '无左右声道平衡、无单声道监听、仅指示灯基础开关',
          en: 'No L/R balance, no mono monitoring, basic LED on/off only',
        },
      },
      'studio-stock': {
        level: 'limited',
        summary: {
          zh: '蓝牙声道互换 + 永久静音提示音 + LDAC 开关 + 定时关机（自动拦截磨损写盘）',
          en: 'BT L/R swap + persistent prompt mute + LDAC + sleep timer (flash-wear guard)',
        },
      },
      'studio-lite': {
        level: 'native',
        summary: {
          zh: '纯内存系统音量键 + 有线/蓝牙声道互换 + 关闭无信号自动待机',
          en: 'RAM-only OS volume keys + USB/BT channel swap + disable idle auto-sleep',
        },
      },
      'studio-full': {
        level: 'unlock',
        summary: {
          zh: '0.05 dB 硅片级左右平衡（< 0.00003 dB）+ -3 dB 单声道监听 + 持久互换 + 指示灯调光/熄灯 + 绝对/相对步进音量 + 一键清配对表（v2-debug 另含寄存器/EP0 日志）',
          en: '0.05 dB silicon L/R balance (< 0.00003 dB) + -3 dB mono sum + persistent swap + LED dim/off + abs/rel step volume + pairing clear (v2-debug adds register/EP0 logs)',
        },
      },
    },
  },
  {
    id: 'community-ai',
    title: { zh: '官方社区与只读 AI', en: 'Community Hub & Read-Only AI' },
    tagline: {
      zh: '安心试听社区曲线，克制只读的声学顾问',
      en: 'Lossless audition sandbox & safe AI advisor',
    },
    cells: {
      official: {
        level: 'limited',
        summary: {
          zh: '社区试听易直接覆盖原配置，无 AI 声学顾问',
          en: 'Auditioning overwrites current EQ; no AI acoustic advisor',
        },
      },
      'studio-stock': {
        level: 'native',
        summary: {
          zh: '社区沙盒试听退出 100% 无损还原 + 多协议只读 AI（云端/局域网模型，物理级只读防火墙）',
          en: 'Sandbox audition restores 100% losslessly + cloud/LAN read-only AI firewall',
        },
      },
      'studio-lite': {
        level: 'native',
        summary: {
          zh: '社区沙盒 100% 无损还原 + 云端 / 局域网多协议只读 AI 声学顾问',
          en: '100% lossless audition sandbox + cloud & LAN read-only AI advisor',
        },
      },
      'studio-full': {
        level: 'unlock',
        summary: {
          zh: '18 段社区曲线完整直通试听（退出无损还原）+ 云端/局域网只读 AI 声学顾问',
          en: 'Full 18-band Hub curve sandbox audition + cloud/LAN read-only AI advisor',
        },
      },
    },
  },
  {
    id: 'ota-supply',
    title: { zh: '安全 OTA 与自升级', en: 'Safe OTA & Supply Chain' },
    tagline: {
      zh: '每版固件经过仿真验证，安装包全程可溯源',
      en: 'Simulation-gated firmware & verifiable releases',
    },
    cells: {
      official: {
        level: 'limited',
        summary: {
          zh: '封闭黑盒固件，仅官方单向升级且不可回滚',
          en: 'Closed black-box firmware; one-way updates with no rollback',
        },
      },
      'studio-stock': {
        level: 'native',
        summary: {
          zh: '内置 GitHub 自升级 + SLSA 溯源 + SHA-256 校验 + Homebrew 一键安装',
          en: 'Built-in GitHub updater + SLSA provenance + SHA-256 + Homebrew Tap',
        },
      },
      'studio-lite': {
        level: 'unlock',
        summary: {
          zh: '开源补丁 + Unicorn 7+1 离线防变砖仿真 + BLE FF15 纯无线 OTA（自动拦截 AUX/USB 风险）+ 回滚',
          en: 'Open patches + Unicorn 7+1 brick-prevention sim + BLE FF15 OTA (AUX/USB guard) + rollback',
        },
      },
      'studio-full': {
        level: 'unlock',
        summary: {
          zh: 'Unicorn 7+1 离线仿真 + BLE FF15 安全无线 OTA + 免按键热重启 + 一键回滚原厂',
          en: 'Unicorn 7+1 sim + BLE FF15 wireless OTA + auto reboot + 1-click official rollback',
        },
      },
    },
  },
  {
    id: 'desktop-privacy',
    title: { zh: '桌面材质与隐私', en: 'Desktop Craft & Privacy' },
    tagline: {
      zh: '系统级液态玻璃美学与零遥测本地隐私',
      en: 'Native Liquid Glass craft & zero telemetry',
    },
    cells: {
      official: {
        level: 'none',
        summary: {
          zh: '无桌面体验，依赖云端账号体系',
          en: 'No desktop experience; cloud account centric',
        },
      },
      'studio-stock': {
        level: 'native',
        summary: {
          zh: 'macOS 原生液态玻璃三档可调 + 全局快捷键 + 伴听桌宠 + Keychain 密钥隔离 + 100% 开源零遥测',
          en: 'macOS 3-level Liquid Glass + global hotkeys + companion mascot + Keychain isolation + 0 telemetry',
        },
      },
      'studio-lite': {
        level: 'native',
        summary: {
          zh: '原生液态玻璃三档可调 + 纯净监听模式 + Keychain 隔离 + 100% 开源零遥测',
          en: '3-level Liquid Glass + Pure Monitor Mode + Keychain isolation + 0 telemetry',
        },
      },
      'studio-full': {
        level: 'native',
        summary: {
          zh: '原生液态玻璃三档可调 + 实时音频电平灯效联动 + 伴听桌宠 + Keychain 隔离 + 100% 开源零遥测',
          en: '3-level Liquid Glass + live VU LED sync + companion mascot + Keychain isolation + 0 telemetry',
        },
      },
    },
  },
];

export const SPONSOR_QR_SRC = './sponsor/wechat-reward.jpg';

export const SPONSOR_TRUST_PILLS: readonly BiText[] = [
  { zh: '100% 开源免费 · MIT', en: '100% Open Source · MIT' },
  { zh: '零广告 · 零遥测埋点', en: 'Zero Ads · Zero Telemetry' },
  { zh: '固件补丁公开可复现', en: 'Reproducible Firmware Patches' },
];

export interface HardwareInputPreview {
  id: 'bt' | 'usb' | 'aux' | 'opt' | 'coax';
  name: BiText;
  ledName: BiText;
  ledColor: string;
  ledRingLight?: boolean;
  rate: string;
  codec: BiText;
  channel: BiText;
}

export const HARDWARE_INPUTS: readonly HardwareInputPreview[] = [
  {
    id: 'bt',
    name: { zh: '蓝牙', en: 'Bluetooth' },
    ledName: { zh: '蓝灯', en: 'Blue LED' },
    ledColor: '#3b82f6',
    rate: '24-bit / 96 kHz',
    codec: {
      zh: 'Sony LDAC · 可选 60/80 ms 游戏模式',
      en: 'Sony LDAC · Optional 60/80 ms Game Mode',
    },
    channel: { zh: '无线蓝牙 + 有线同步控制', en: 'Synced Bluetooth & USB control' },
  },
  {
    id: 'usb',
    name: { zh: 'USB DAC', en: 'USB DAC' },
    ledName: { zh: '白灯', en: 'White LED' },
    ledColor: '#f8fafc',
    ledRingLight: true,
    rate: '24-bit / 96 kHz',
    codec: {
      zh: '无损数字直通 · 支持系统音量键',
      en: 'Lossless USB PCM · Native OS Volume Keys',
    },
    channel: {
      zh: '即插即用免驱 · 实时采样率回读',
      en: 'Plug-and-play · Live sample-rate readback',
    },
  },
  {
    id: 'aux',
    name: { zh: 'AUX 模拟', en: 'AUX Analog' },
    ledName: { zh: '绿灯', en: 'Green LED' },
    ledColor: '#22c55e',
    rate: '48 kHz ADC',
    codec: { zh: '左右声道互换自动相位校正', en: 'Auto-compensated L/R channel swap' },
    channel: { zh: '主动 2.5 kHz 双分频安全保护', en: 'Active 2.5 kHz crossover protection' },
  },
  {
    id: 'opt',
    name: { zh: '光纤', en: 'Optical' },
    ledName: { zh: '红灯', en: 'Red LED' },
    ledColor: '#ef4444',
    rate: '24-bit / 96 kHz',
    codec: { zh: '光纤电气隔离数字输入', en: 'Galvanically isolated optical digital input' },
    channel: { zh: '全 5 路输入支持独立开机默认源', en: 'Supports power-on default input' },
  },
  {
    id: 'coax',
    name: { zh: '同轴', en: 'Coaxial' },
    ledName: { zh: '黄灯', en: 'Amber LED' },
    ledColor: '#eab308',
    rate: '24-bit / 96 kHz',
    codec: { zh: '同轴低抖动数字直入', en: 'Low-jitter coaxial digital input' },
    channel: { zh: '单点直切，告别物理旋钮循环盲切', en: 'Direct switch without knob cycling' },
  },
];

export interface FlagshipMascotMeta {
  id: 'mia' | 'haru' | 'luna';
  name: BiText;
  shortName: BiText;
  role: BiText;
  idleQuote: BiText;
  happyQuote: BiText;
  idleSrc: string;
  happySrc: string;
}

export const FLAGSHIP_MASCOTS: readonly FlagshipMascotMeta[] = [
  {
    id: 'mia',
    name: { zh: '星月·米娅', en: 'Starlight Mia' },
    shortName: { zh: '米娅', en: 'Mia' },
    role: { zh: '冷静温柔的声学研究员', en: 'Calm acoustic researcher' },
    idleQuote: {
      zh: '点击预览联动神态 · 支持纯净模式隐藏',
      en: 'Click to preview expression · Pure Monitor toggle',
    },
    happyQuote: {
      zh: '“24-bit / 96 kHz 已锁定，祝听音愉快。”',
      en: '"24-bit / 96 kHz locked. Enjoy the session."',
    },
    idleSrc: './media/mia-portrait-idle.webp',
    happySrc: './media/mia-portrait-happy.webp',
  },
  {
    id: 'haru',
    name: { zh: '樱羽·小晴', en: 'Sakura Haru' },
    shortName: { zh: '小晴', en: 'Haru' },
    role: { zh: '元气治愈的近场搭档', en: 'Cheerful near-field partner' },
    idleQuote: {
      zh: '点击预览联动神态 · 随音乐律动陪伴',
      en: 'Click to preview expression · Audio-reactive poses',
    },
    happyQuote: {
      zh: '“今天的人声曲线很通透，切首歌试试吧。”',
      en: '"Vocals sound crisp today—ready for the next track?"',
    },
    idleSrc: './media/haru-portrait-idle.webp',
    happySrc: './media/haru-portrait-happy.webp',
  },
  {
    id: 'luna',
    name: { zh: '夜航·露娜', en: 'Night-Flight Luna' },
    shortName: { zh: '露娜', en: 'Luna' },
    role: { zh: '深夜电音陪伴助手', en: 'Late-night studio companion' },
    idleQuote: {
      zh: '点击预览联动神态 · 夜间听音低打扰',
      en: 'Click to preview expression · Night-friendly glow',
    },
    happyQuote: {
      zh: '“面板指示灯已调暗，低频氛围刚好合适。”',
      en: '"Front LED dimmed. Low-end warmth is right on cue."',
    },
    idleSrc: './media/luna-portrait-idle.webp',
    happySrc: './media/luna-portrait-happy.webp',
  },
];

export type PlatformTabId = 'macos' | 'windows' | 'linux' | 'android' | 'ios' | 'cli';

export interface PlatformShowcaseTab {
  id: PlatformTabId;
  label: BiText;
  title: BiText;
  subtitle: BiText;
  highlights: readonly BiText[];
  specs: readonly string[];
  kind: 'macos' | 'windows' | 'linux' | 'android' | 'ios' | 'cli';
}

export const PLATFORM_TABS: readonly PlatformShowcaseTab[] = [
  {
    id: 'macos',
    label: { zh: 'macOS', en: 'macOS' },
    title: { zh: '三窗口桌面形态与原生液态玻璃', en: 'Three-Window Desktop & Native Liquid Glass' },
    subtitle: {
      zh: '主控台、托盘快捷浮窗与透明桌面伙伴独立协作；在 macOS 26/27 上原生呈现系统液态玻璃材质，休眠唤醒后自动稳定重连。',
      en: 'Main Studio, Tray Quick Popover, and a transparent Desktop Companion work in concert with native macOS 26/27 Liquid Glass and wake-from-sleep reconnect.',
    },
    highlights: [
      {
        zh: '主控台一屏集成五路色标切源、主输出音量与快捷声效',
        en: 'Clean Studio layout: color-coded 5-input switch, master output, and sound modes at a glance',
      },
      {
        zh: 'v2 固件原生支持键盘 F10/F11/F12 调节音箱音量，无需授予辅助功能权限',
        en: 'v2 firmware restores native macOS volume keys with zero accessibility prompts',
      },
      {
        zh: '可选透明桌面伙伴（米娅 / 小晴 / 露娜）随音频律动，随时一键切入纯净监听模式',
        en: 'Optional transparent desktop companions (Mia, Haru & Luna), or one-click Pure Monitor Mode',
      },
    ],
    specs: ['Apple Silicon arm64', 'macOS 14–27', 'USB + Bluetooth'],
    kind: 'macos',
  },
  {
    id: 'windows',
    label: { zh: 'Windows', en: 'Windows' },
    title: {
      zh: '精准多声卡设备绑定与静默托盘工作流',
      en: 'Accurate Multi-DAC Binding & Silent Tray Flow',
    },
    subtitle: {
      zh: '针对多声卡桌面环境精准识别 MM3A USB DAC 音频端点，搭配无打扰托盘快捷浮窗、开机自启与原生系统音量键联动。',
      en: 'Accurately binds to the MM3A USB DAC audio endpoint on multi-DAC desks, paired with a silent tray popover, auto-start, and native OS volume key sync.',
    },
    highlights: [
      {
        zh: 'x64 原生安装包（.msi / .exe），支持系统开机静默驻留托盘随时呼出',
        en: 'Native x64 installer (.msi / .exe) with silent tray residency and auto-start',
      },
      {
        zh: '精准识别 MM3A 音频端点，多声卡与监听耳机并存时互不干扰',
        en: 'Accurate MM3A audio endpoint matching prevents cross-talk on multi-DAC rigs',
      },
      {
        zh: '支持全局媒体热键、实时采样率回读与 USB / 蓝牙无缝协作',
        en: 'Global media hotkeys, live sample-rate readback, and seamless USB / Bluetooth control',
      },
    ],
    specs: ['Windows 10/11 x64', 'WASAPI / HID', 'MSI & EXE'],
    kind: 'windows',
  },
  {
    id: 'linux',
    label: { zh: 'Linux', en: 'Linux' },
    title: {
      zh: 'PipeWire / ALSA 原生适配与免 Root 即插即用',
      en: 'Native PipeWire / ALSA & Rootless USB Plug-and-Play',
    },
    subtitle: {
      zh: '完整支持现代 Linux 桌面音频栈与蓝牙低功耗连接；DEB / RPM 安装包自动写入免 Root USB 权限规则，Wayland 环境无缝配合 CLI 热键。',
      en: 'Full support for modern PipeWire/ALSA audio stacks and BLE; DEB/RPM packages configure rootless udev USB rules automatically with Wayland hotkey bindings.',
    },
    highlights: [
      {
        zh: '提供 AppImage / .deb / .rpm 三种主流发行形态，覆盖 Ubuntu、Fedora 与 Arch',
        en: 'Available in AppImage, .deb, and .rpm across Ubuntu, Fedora, and Arch Linux',
      },
      {
        zh: '安装包自动写入免 Root USB 规则，便携版支持应用内一键完成授权',
        en: 'Automatic rootless udev USB rules in packages, plus one-command setup for portable builds',
      },
      {
        zh: 'Wayland 环境支持经 XDG Portal 或调用 mm3a-cli 绑定桌面级全局快捷键',
        en: 'Wayland desktop shortcuts via XDG Portal or direct mm3a-cli bindings',
      },
    ],
    specs: ['DEB / RPM / AppImage', 'PipeWire / ALSA', 'Rootless udev'],
    kind: 'linux',
  },
  {
    id: 'android',
    label: { zh: 'Android', en: 'Android' },
    title: {
      zh: '蓝牙无线与 USB-C 双通道移动工作台',
      en: 'Bluetooth Wireless + USB-C Wired Mobile Studio',
    },
    subtitle: {
      zh: '适配 Android 10–17 全面屏与现代内存页规范；日常走蓝牙便捷控制，插上 USB-C 转接线即切有线直连，兼顾高频电平与精调。',
      en: 'Built for Android 10–17 Edge-to-Edge displays and 16 KB page alignment, pairing effortless Bluetooth control with direct USB-C OTG telemetry.',
    },
    highlights: [
      {
        zh: '蓝牙无线与 USB-C OTG 有线自动识别切换，全程免 Root',
        en: 'Automatic Bluetooth and USB-C OTG transport detection with zero root required',
      },
      {
        zh: '与桌面端共享完整 Rust 核心协议栈与水月雨社区云端调音收藏',
        en: 'Shares the exact Rust protocol core and MOONDROP Hub cloud preset library',
      },
      {
        zh: 'ARM64 原生打包并符合 Google Play 16 KB 内存页对齐要求',
        en: 'Native ARM64 APK compliant with Android 16 KB page alignment',
      },
    ],
    specs: ['ARM64 APK', 'Android 10–17', 'Bluetooth + USB-C OTG'],
    kind: 'android',
  },
  {
    id: 'ios',
    label: { zh: 'iOS', en: 'iOS' },
    title: {
      zh: '纯蓝牙无线直连，原生 iOS 液态玻璃',
      en: 'Pure Bluetooth Wireless, Native iOS Liquid Glass',
    },
    subtitle: {
      zh: '通过标准蓝牙低功耗与 MM3A 稳定无线直连，无需额外转接配件；采用原生液态玻璃底部导航栏，随时调校 18 段均衡与面板灯效。',
      en: 'Connects directly over standard Bluetooth Low Energy with no extra adapters, paired with native iOS 26/27 Liquid Glass tab navigation.',
    },
    highlights: [
      {
        zh: '四标签原生底栏：主控、调音与社区、设备偏好、外观与系统',
        en: 'Four native tabs: Console, PEQ & Community, Device Preferences, and Appearance',
      },
      {
        zh: '触控友好的频段曲线调音台，支持双指缩放与社区调音一键试听',
        en: 'Touch-refined parametric EQ workbench with instant MOONDROP Hub preset auditioning',
      },
      {
        zh: '内置纯蓝牙无线升级与原厂回滚向导，手机端独立完成更新',
        en: 'Built-in Bluetooth wireless OTA wizard and official rollback right from your phone',
      },
    ],
    specs: ['iPhone & iPad', 'iOS 17–27', 'Bluetooth Wireless'],
    kind: 'ios',
  },
  {
    id: 'cli',
    label: { zh: 'CLI', en: 'CLI' },
    title: {
      zh: '稳定 JSON 契约，为脚本与效率工具而生',
      en: 'Stable JSON Contract for Automation & Workflows',
    },
    subtitle: {
      zh: '独立 Rust 命令行工具 mm3a-cli 与本地守护服务 mm3a-daemon，提供版本化 --json 输出，无缝对接 Raycast、Alfred、Stream Deck 与 Shell 自动化。',
      en: 'Standalone Rust CLI (mm3a-cli) and single-owner daemon (mm3a-daemon) with versioned --json output for Raycast, Alfred, Stream Deck, and shell scripts.',
    },
    highlights: [
      {
        zh: '严格遵循版本化 JSON 输出规范，错误经稳定错误码与详情字段透传',
        en: 'Strictly conforms to versioned JSON schema 1.0.0 with structured error codes',
      },
      {
        zh: '经本地守护服务复用单设备连接，杜绝多脚本并发访问冲突',
        en: 'Multiplexes device access via local daemon to prevent multi-process contention',
      },
      {
        zh: '内置固件离线校验与安全构建子命令，适配脚本与自动化流程',
        en: 'Includes offline firmware verification and deterministic build subcommands',
      },
    ],
    specs: ['--json Schema 1.0.0', 'mm3a-daemon RPC', 'Raycast / Stream Deck'],
    kind: 'cli',
  },
];

export const CLI_SNIPPET: BiText = {
  zh: `# 查询实时硬件状态与固件能力
$ mm3a-cli status --json
{
  "schema_version": "1.0.0",
  "device": {
    "model": "MD-SP-007",
    "firmware": "v2-full",
    "transport": "usb"
  },
  "audio": {
    "input": "usb",
    "sample_rate_hz": 96000,
    "volume_step": 10,
    "volume_db": -16.9
  },
  "capabilities": {
    "peq_bands": 18,
    "os_volume_keys": true,
    "ram_only_volume": true
  }
}

# 一键直切 USB DAC 并切换监听平直声效
$ mm3a-cli input set usb && mm3a-cli eq preset monitor`,
  en: `# Query live hardware status and firmware capabilities
$ mm3a-cli status --json
{
  "schema_version": "1.0.0",
  "device": {
    "model": "MD-SP-007",
    "firmware": "v2-full",
    "transport": "usb"
  },
  "audio": {
    "input": "usb",
    "sample_rate_hz": 96000,
    "volume_step": 10,
    "volume_db": -16.9
  },
  "capabilities": {
    "peq_bands": 18,
    "os_volume_keys": true,
    "ram_only_volume": true
  }
}

# Switch straight to USB DAC and apply Monitor Flat
$ mm3a-cli input set usb && mm3a-cli eq preset monitor`,
};

export type FirmwareTrackId = 'stock-125' | 'v2-lite' | 'v2-full' | 'v2-debug';

export interface FirmwareRow {
  feature: BiText;
  status: Record<FirmwareTrackId, { level: 'yes' | 'partial' | 'no' | 'labs'; label: BiText }>;
}

export interface FirmwareTrackMeta {
  id: FirmwareTrackId;
  name: BiText;
  badge?: BiText;
  tagline: BiText;
  description: BiText;
  flashPolicy: BiText;
}

export const FIRMWARE_TRACKS: readonly FirmwareTrackMeta[] = [
  {
    id: 'stock-125',
    name: { zh: '原厂 1.2.5', en: 'Official 1.2.5' },
    tagline: {
      zh: '零刷机开箱即用，默认保护内置存储寿命',
      en: 'Zero-flash out of the box with memory protection',
    },
    description: {
      zh: '无需刷机，连接即可使用原厂 8 段参数均衡、蓝牙左右声道互换、永久静音提示音、Sony LDAC 高清编码与远程关机，同时自动拦截会磨损内置存储的高频音量写入。',
      en: 'Works immediately without flashing: 8-band PEQ, Bluetooth L/R channel swap, persistent prompt mute, Sony LDAC, and remote power-off—while blocking flash-wearing volume drags.',
    },
    flashPolicy: {
      zh: '自动拦截高频写盘式音量拖动，保护不可更换的音箱内置存储芯片',
      en: 'Blocks repetitive flash-wearing volume writes to protect onboard memory longevity',
    },
  },
  {
    id: 'v2-lite',
    name: { zh: 'v2-lite', en: 'v2-lite' },
    tagline: {
      zh: '轻量核心增强：系统音量键 + 五路直切',
      en: 'Essential upgrade: OS volume keys & 5-input switch',
    },
    description: {
      zh: '精简稳健的核心增强版：恢复电脑系统原生音量键控制（纯内存实时调节）、开放五路软静音防杂音直切、关闭无信号自动待机，并内置防异常重启的无线升级保护。',
      en: 'Minimal, high-confidence upgrade: restores native OS volume keys with RAM-resident control, adds pop-suppressed 5-input switching, disables idle auto-sleep, and guards OTA reboots.',
    },
    flashPolicy: {
      zh: '系统音量键与软件音量全程在内存中实时生效，不写入内置存储',
      en: 'OS volume keys and software volume stay RAM-resident without flash writes',
    },
  },
  {
    id: 'v2-full',
    name: { zh: 'v2-full', en: 'v2-full' },
    badge: { zh: '推荐', en: 'Recommended' },
    tagline: {
      zh: '完全体声学工作台：18 段均衡 + 全维度控制',
      en: 'Complete studio unlock: 18-band PEQ & full control',
    },
    description: {
      zh: '原生解锁对称 18 段参数均衡、0.05 dB 左右平衡、全输入硬件主音量、软静音防杂音切源与跨模静音保护、全彩指示灯调光、自定义休眠、60/80 ms 游戏模式与蓝牙后台保活。',
      en: 'Unlocks symmetric 18-band PEQ, 0.05 dB L/R balance, master volume, pop-suppressed switching with mute guard, RGB LED dimming, custom sleep timeout, 60/80 ms game mode, and BLE keepalive.',
    },
    flashPolicy: {
      zh: '调音编辑期 100% 暂存内存，仅在您手动点击「保存」时写入一次存储',
      en: '100% RAM-resident during EQ editing; writes to onboard memory only on explicit Save',
    },
  },
  {
    id: 'v2-debug',
    name: { zh: 'v2-debug', en: 'v2-debug' },
    tagline: {
      zh: '受控硬件诊断：双功放观测与运行日志',
      en: 'Controlled diagnostics, dual-amp status & live logs',
    },
    description: {
      zh: '在 v2-full 基础上为声学开发者开放受控诊断面板：免拆机读取固件运行日志与实时硬件遥测，并在 2.5 kHz 分频安全护栏下执行双功放芯片只读与受控校验。',
      en: 'Extends v2-full for acoustic developers with non-invasive firmware logs, live telemetry snapshots, and crossover-guarded dual-amplifier diagnostics.',
    },
    flashPolicy: {
      zh: '完整保留 v2-full 全部防存储磨损与分频护栏，需使用本地原厂基线安全构建',
      en: 'Preserves all v2-full memory and crossover guards; built locally from your verified baseline',
    },
  },
];

export const FIRMWARE_MATRIX: readonly FirmwareRow[] = [
  {
    feature: {
      zh: '5 路输入源直接切换 + 开机默认源',
      en: 'Direct 5-input switch & power-on default',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '仅旋钮循环', en: 'Knob cycle only' } },
      'v2-lite': { level: 'partial', label: { zh: '5 路直切', en: '5-input direct' } },
      'v2-full': { level: 'yes', label: { zh: '直切 + 开机默认源', en: 'Direct + default boot' } },
      'v2-debug': { level: 'yes', label: { zh: '直切 + 开机默认源', en: 'Direct + default boot' } },
    },
  },
  {
    feature: {
      zh: '系统音量键 + 全输入硬件主音量',
      en: 'Native OS volume keys & all-input master volume',
    },
    status: {
      'stock-125': {
        level: 'no',
        label: { zh: '防存储磨损保护', en: 'Flash-wear guard' },
      },
      'v2-lite': { level: 'yes', label: { zh: '纯内存系统音量键', en: 'RAM-resident OS keys' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '系统音量键 + 全输入音量', en: 'OS keys + all inputs' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '系统音量键 + 全输入音量', en: 'OS keys + all inputs' },
      },
    },
  },
  {
    feature: { zh: '自定义参数均衡 (PEQ) 与防磨损编辑', en: 'Custom PEQ & RAM-only editing' },
    status: {
      'stock-125': { level: 'partial', label: { zh: '8 段（含防爆音）', en: '8-band (anti-pop)' } },
      'v2-lite': { level: 'yes', label: { zh: '8 段内存试听', en: '8-band RAM edit' } },
      'v2-full': { level: 'yes', label: { zh: '原生对称 18 段', en: 'Native 18-band' } },
      'v2-debug': { level: 'yes', label: { zh: '原生对称 18 段', en: 'Native 18-band' } },
    },
  },
  {
    feature: {
      zh: '分频安全左右声道互换 & 0.05 dB 平衡',
      en: 'Crossover-safe L/R swap & 0.05 dB balance',
    },
    status: {
      'stock-125': { level: 'partial', label: { zh: '蓝牙临时互换', en: 'BT temporary swap' } },
      'v2-lite': { level: 'partial', label: { zh: '有线 + 蓝牙互换', en: 'USB + BT swap' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '持久互换 + 0.05 dB 平衡', en: 'Persistent + 0.05 dB' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '持久互换 + 0.05 dB 平衡', en: 'Persistent + 0.05 dB' },
      },
    },
  },
  {
    feature: {
      zh: '动态自动休眠与自定义无信号超时',
      en: 'Dynamic auto-sleep & custom idle timeout',
    },
    status: {
      'stock-125': {
        level: 'partial',
        label: { zh: '仅定时关机', en: 'Shutdown timer only' },
      },
      'v2-lite': { level: 'partial', label: { zh: '静态关闭待机', en: 'Static no-idle' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '实时开关 + 自定义时长', en: 'Dynamic + custom timer' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '实时开关 + 自定义时长', en: 'Dynamic + custom timer' },
      },
    },
  },
  {
    feature: {
      zh: '面板指示灯调光与夜间熄屏',
      en: 'Front RGB LED dimming & night blackout',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '仅基础开关', en: 'On/off toggle only' } },
      'v2-lite': { level: 'no', label: { zh: '仅基础开关', en: 'On/off toggle only' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '无级调光 / RGB / 律动', en: 'Dimming / RGB / VU sync' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '无级调光 / RGB / 律动', en: 'Dimming / RGB / VU sync' },
      },
    },
  },
  {
    feature: {
      zh: '60/80 ms 蓝牙低延迟 & 实时电平',
      en: '60/80 ms BT low latency & live VU',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '280 ms 常规延迟', en: '280 ms standard' } },
      'v2-lite': { level: 'no', label: { zh: '280 ms 常规延迟', en: '280 ms standard' } },
      'v2-full': { level: 'yes', label: { zh: '60/80 ms + 实时电平', en: '60/80 ms + live VU' } },
      'v2-debug': { level: 'yes', label: { zh: '60/80 ms + 实时电平', en: '60/80 ms + live VU' } },
    },
  },
  {
    feature: {
      zh: '免拆机双功放诊断与运行日志',
      en: 'Non-invasive dual-amp diagnostics & logs',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '不支持', en: 'Unavailable' } },
      'v2-lite': { level: 'no', label: { zh: '不支持', en: 'Unavailable' } },
      'v2-full': { level: 'no', label: { zh: '仅基础遥测', en: 'Telemetry only' } },
      'v2-debug': {
        level: 'labs',
        label: { zh: '受控诊断 + 运行日志', en: 'Guarded diagnostics + logs' },
      },
    },
  },
];

export interface OtaSafetyStep {
  step: string;
  title: BiText;
  detail: BiText;
}

export const OTA_SAFETY_STEPS: readonly OtaSafetyStep[] = [
  {
    step: '01',
    title: { zh: '基线镜像核验与离线仿真门禁', en: 'Baseline Check & 7/7 Offline Simulation' },
    detail: {
      zh: '自动核验本地原厂固件体积、签名头与音箱型号标识（自动拦截误选固件），每版补丁发布前均通过 7 项离线指令级仿真回归测试。',
      en: 'Automatically verifies local baseline size, header integrity, and speaker model ID to reject wrong files, backed by 7/7 offline instruction-level simulation checks.',
    },
  },
  {
    step: '02',
    title: { zh: '纯蓝牙无线通道，升级前拔除 USB-C', en: 'Pure Bluetooth Wireless — Unplug USB-C' },
    detail: {
      zh: '由于音箱升级程序仅常驻蓝牙路径，升级前必须切至稳定蓝牙连接、保持交流供电并物理拔除 USB-C 数据线，由向导发起全新安全无线会话写入。',
      en: 'Because the speaker upgrade routine runs exclusively over Bluetooth, switch to a stable Bluetooth link, ensure steady AC power, and unplug USB-C before starting.',
    },
  },
  {
    step: '03',
    title: { zh: '提交后自动保连 ≥ 5 秒并支持回滚', en: '≥ 5 s Post-Commit Hold & Clean Rollback' },
    detail: {
      zh: '收到固件提交确认后，向导强制保持蓝牙连接至少 5 秒以确保平稳重启；随时可使用本地原厂 1.2.5 基线包一键无损回滚。',
      en: 'After commit confirmation, the wizard holds Bluetooth open for at least 5 seconds for a clean reboot, and supports lossless rollback to official 1.2.5 anytime.',
    },
  },
];

export interface DownloadCardSpec {
  id: 'macos' | 'windows' | 'linux' | 'android' | 'ios' | 'cli';
  assetSlot: 'macos' | 'windows' | 'linux' | 'android' | 'ios' | 'cli';
  matchPlatforms: readonly VisitorPlatform[];
  name: BiText;
  format: BiText;
  requirements: BiText;
  transport: BiText;
  actionLabel: BiText;
  brewCommand?: string;
  secondaryHref?: string;
  secondaryLabel?: BiText;
  secondaryNote: BiText;
}

export const DOWNLOAD_CARDS: readonly DownloadCardSpec[] = [
  {
    id: 'macos',
    assetSlot: 'macos',
    matchPlatforms: ['macos'],
    name: { zh: 'macOS', en: 'macOS' },
    format: { zh: 'Apple Silicon (arm64) DMG', en: 'Apple Silicon (arm64) DMG' },
    requirements: {
      zh: 'macOS 14+ · macOS 26/27 原生液态玻璃',
      en: 'macOS 14+ · Native Liquid Glass on 26/27',
    },
    transport: {
      zh: 'USB 有线直连 · 系统音量键 · 蓝牙',
      en: 'USB Wired · OS Volume Keys · Bluetooth',
    },
    actionLabel: { zh: '下载 macOS DMG', en: 'Download macOS DMG' },
    brewCommand: HOMEBREW_CASK_SNIPPET,
    secondaryNote: {
      zh: '三窗口形态（主控台 + 托盘浮窗 + 透明桌宠）',
      en: '3 windows: Studio, Tray Popover & Mascot',
    },
  },
  {
    id: 'windows',
    assetSlot: 'windows',
    matchPlatforms: ['windows'],
    name: { zh: 'Windows', en: 'Windows' },
    format: { zh: 'x64 安装包 (.msi / .exe)', en: 'x64 Installer (.msi / .exe)' },
    requirements: { zh: 'Windows 10 / 11 (x64)', en: 'Windows 10 / 11 (x64)' },
    transport: {
      zh: '精准多声卡识别 · USB 有线 · 蓝牙',
      en: 'Multi-DAC Binding · USB Wired · Bluetooth',
    },
    actionLabel: { zh: '下载 Windows 安装包', en: 'Download Windows Installer' },
    secondaryNote: {
      zh: '支持静默托盘驻留、开机自启与全局热键',
      en: 'Silent tray residency, auto-start & hotkeys',
    },
  },
  {
    id: 'linux',
    assetSlot: 'linux',
    matchPlatforms: ['linux'],
    name: { zh: 'Linux', en: 'Linux' },
    format: { zh: 'AppImage / DEB / RPM', en: 'AppImage / DEB / RPM' },
    requirements: { zh: 'Ubuntu / Fedora / Arch (x64)', en: 'Ubuntu / Fedora / Arch (x64)' },
    transport: { zh: 'PipeWire / ALSA · 免 Root USB 权限', en: 'PipeWire / ALSA · Rootless USB' },
    actionLabel: { zh: '下载 Linux 安装包', en: 'Download Linux Package' },
    secondaryNote: {
      zh: 'DEB/RPM 自动配置免 Root USB 设备权限',
      en: 'Packages auto-configure rootless USB rules',
    },
  },
  {
    id: 'android',
    assetSlot: 'android',
    matchPlatforms: ['android'],
    name: { zh: 'Android', en: 'Android' },
    format: { zh: 'ARM64 通用 APK (16 KB 对齐)', en: 'ARM64 APK (16 KB Page Aligned)' },
    requirements: {
      zh: 'Android 10–17 · Edge-to-Edge 全面屏',
      en: 'Android 10–17 · Edge-to-Edge UI',
    },
    transport: { zh: '蓝牙无线 + USB-C OTG 双通道', en: 'Bluetooth Wireless + USB-C OTG' },
    actionLabel: { zh: '下载 Android APK', en: 'Download Android APK' },
    secondaryNote: {
      zh: '免 Root 支持蓝牙调音、社区与 USB-C 直连',
      en: 'Rootless Bluetooth control, Hub & USB-C OTG',
    },
  },
  {
    id: 'ios',
    assetSlot: 'ios',
    matchPlatforms: ['ios'],
    name: { zh: 'iOS', en: 'iOS' },
    format: {
      zh: 'GitHub Releases / Xcode / TestFlight',
      en: 'GitHub Releases / Xcode / TestFlight',
    },
    requirements: {
      zh: 'iOS 17–27 · 原生液态玻璃底栏',
      en: 'iOS 17–27 · Native Liquid Glass Tab Bar',
    },
    transport: {
      zh: '纯蓝牙无线直连（免转接配件）',
      en: 'Pure Bluetooth Wireless (No Adapters)',
    },
    actionLabel: { zh: '获取 iOS 发行包', en: 'Get iOS Release' },
    secondaryHref: `${REPO_URL}/blob/main/packaging/README.md`,
    secondaryLabel: { zh: '安装指南', en: 'Setup Guide' },
    secondaryNote: {
      zh: '完整支持 18 段均衡、水月雨社区与无线升级',
      en: 'Full 18-band PEQ, Hub sync & wireless OTA',
    },
  },
  {
    id: 'cli',
    assetSlot: 'cli',
    matchPlatforms: [],
    name: { zh: 'CLI & Daemon', en: 'CLI & Daemon' },
    format: {
      zh: 'mm3a-cli (--json 1.0.0) & mm3a-daemon',
      en: 'mm3a-cli (--json 1.0.0) & mm3a-daemon',
    },
    requirements: {
      zh: 'macOS / Windows / Linux 预编译或 Cargo',
      en: 'macOS / Windows / Linux binaries or Cargo',
    },
    transport: {
      zh: '单连接本地守护服务 · 脚本与热键集成',
      en: 'Single-owner local daemon · Scriptable',
    },
    actionLabel: { zh: '下载 CLI 发行包', en: 'Download CLI Binaries' },
    brewCommand: HOMEBREW_CLI_SNIPPET,
    secondaryNote: {
      zh: '适配 Raycast、Alfred、Stream Deck 与 Wayland',
      en: 'Built for Raycast, Alfred, Stream Deck & Wayland',
    },
  },
];

export const HERO_PRIMARY_CTA: Record<VisitorPlatform, BiText> = {
  macos: { zh: '下载 macOS 版', en: 'Download for macOS' },
  windows: { zh: '下载 Windows 版', en: 'Download for Windows' },
  linux: { zh: '下载 Linux 版', en: 'Download for Linux' },
  android: { zh: '下载 Android APK', en: 'Download Android APK' },
  ios: { zh: '获取 iOS 安装指南', en: 'Get iOS Setup Guide' },
};

export const CLI_INSTALL_SNIPPET: BiText = {
  zh: `# 从源码安装独立 CLI 与本地守护进程（需 Rust 1.85+）
cargo install --git https://github.com/awsl1414/mm3a-studio mm3a-cli mm3a-daemon

# Linux 非安装包环境一键配置 USB 设备权限
make install-udev`,
  en: `# Install standalone CLI and local daemon from source (Rust 1.85+)
cargo install --git https://github.com/awsl1414/mm3a-studio mm3a-cli mm3a-daemon

# Configure rootless USB device permissions on portable Linux setups
make install-udev`,
};

export const SHA256_VERIFY_SNIPPET = `shasum -a 256 MM3A-Studio-*.dmg`;
export const SHA256_VERIFY_WIN_SNIPPET = `Get-FileHash MM3A-Studio-*.msi -Algorithm SHA256`;

export interface FaqItem {
  id: string;
  question: BiText;
  answer: BiText;
}

export const FAQ_ITEMS: readonly FaqItem[] = [
  {
    id: 'flash-guard',
    question: {
      zh: '为什么原厂 1.2.5 固件禁用软件连续拖动音量？',
      en: 'Why is continuous software volume dragging blocked on official 1.2.5 firmware?',
    },
    answer: {
      zh: 'MM3A 的内置存储芯片不可更换，而原厂 1.2.5 的软件调音接口每次写入都会直接擦写存储扇区，高频拖动音量滑块会快速消耗存储寿命。MM3A Studio 在原厂轨道下主动启用防存储磨损保护；升级至 v2-lite 或 v2-full 后，即可解锁纯内存实时调节的系统原生音量键与全输入软件主音量。',
      en: 'MM3A uses non-replaceable onboard flash memory, and on official 1.2.5 every software volume write commits straight to flash. MM3A Studio enables flash-wear protection automatically on stock firmware; upgrading to v2-lite or v2-full unlocks RAM-resident OS volume keys and cross-input master volume.',
    },
  },
  {
    id: 'ble-ota-usb',
    question: {
      zh: '为什么无线固件升级前必须拔掉 USB-C 数据线？',
      en: 'Why must I unplug the USB-C cable before running wireless firmware updates?',
    },
    answer: {
      zh: '音箱芯片在固件写入期间仅在内存中保留蓝牙升级通道，不包含 USB 有线通信代码。如果在擦写期间插着 USB-C 线并触发数据通信，可能导致升级中断。因此软件严格禁止有线刷机，并要求在稳定蓝牙连接与交流供电下完成纯蓝牙无线升级，提交确认后自动保持连接至少 5 秒（首次从原厂 1.2.5 升级完成后会停在蓝灯待机，长按旋钮 2–3 秒即可开机；后续 v2 版本间升级均自动免按键重启）。',
      en: 'During firmware writes, the speaker keeps only the Bluetooth upgrade routine locked in memory—not the USB stack. USB activity during erase or write can interrupt the update. Wired flashing is therefore strictly disabled; updates run exclusively over Bluetooth with USB-C unplugged and a ≥ 5 second post-commit hold (first upgrade from official 1.2.5 ends in solid-blue standby—hold the knob for 2–3 seconds to power on; subsequent v2 upgrades reboot automatically).',
    },
  },
  {
    id: 'no-binary',
    question: {
      zh: '为什么软件和仓库里不直接附带官方固件？',
      en: 'Why are official firmware binaries not bundled in the repository or installers?',
    },
    answer: {
      zh: '为尊重上游版权与固件完整边界，MM3A Studio 绝不分发任何官方专有固件文件。自定义固件 v2 通过声明式补丁引擎在您的本机离线生成：只需导入您本地的官方 1.2.5 原厂镜像，软件会在核验文件完整性与硬件型号后自动本地合成。',
      en: 'To respect upstream copyright, MM3A Studio never redistributes proprietary firmware files. Custom v2 images are built offline on your machine from your own official 1.2.5 baseline after strict file-integrity and model verification.',
    },
  },
  {
    id: 'privacy',
    question: {
      zh: '我的调音预设、校准曲线或 AI 对话会上传吗？',
      en: 'Are my EQ presets, room measurements, or AI chats uploaded anywhere?',
    },
    answer: {
      zh: '软件本身零内置遥测、零统计埋点，偏好设置与调音预设全部保存在离线本地存储中。仅当您主动登录水月雨社区账号同步调音，或主动配置自定义云端/局域网 AI 接口发起听感咨询时，才会向您指定的端点发起请求；AI 助手严格保持只读，不会自动改写硬件参数。',
      en: 'MM3A Studio includes zero telemetry or analytics; preferences and presets stay in offline local storage. Network requests occur only when you explicitly sign into MOONDROP Hub or send a query to your own configured cloud or LAN AI provider. The AI assistant is strictly read-only.',
    },
  },
  {
    id: 'hardware-scope',
    question: {
      zh: '支持哪些音箱型号？不刷机能用哪些功能？',
      en: 'Which speaker models are supported, and what works without flashing?',
    },
    answer: {
      zh: '本工具专攻水月雨 MOONDROP MM3A（型号 MD-SP-007）。即使完全不刷机停留在原厂 1.2.5，您依然可以开箱使用 8 段自定义参数均衡与防爆音保护、AutoEQ 与房间校准、蓝牙左右声道互换、永久提示音静音、Sony LDAC 开关、社区沙盒无损试听与多协议只读 AI 助手。',
      en: 'Built specifically for MOONDROP MM3A (MD-SP-007). Without flashing (on stock 1.2.5), you still get 8-band PEQ with anti-pop ducking, AutoEQ & room calibration, Bluetooth L/R swap, persistent prompt mute, Sony LDAC toggle, lossless Hub sandbox auditioning, and the read-only AI advisor.',
    },
  },
  {
    id: 'disclaimer',
    question: {
      zh: '这是水月雨官方软件吗？如何反馈使用问题？',
      en: 'Is this an official MOONDROP product, and how do I report issues?',
    },
    answer: {
      zh: '不是。MM3A Studio 是由社区独立发起与维护的开源项目，与水月雨（MOONDROP）无任何商业或官方隶属关系。所有协议研究文档、离线仿真测试套件与完整源代码均公开托管在 GitHub，欢迎在 Issues 提交真机日志或参与贡献。',
      en: 'No. MM3A Studio is an independent open-source community project with no affiliation with MOONDROP. All protocol documentation, offline simulation suites, and source code are hosted openly on GitHub Issues & PRs.',
    },
  },
];
