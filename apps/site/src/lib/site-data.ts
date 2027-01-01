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
export const HOMEBREW_CASK_SNIPPET =
  'brew tap awsl1414/tap\nbrew trust awsl1414/tap\nbrew install --cask mm3a-studio';
export const HOMEBREW_CLI_SNIPPET =
  'brew tap awsl1414/tap\nbrew trust awsl1414/tap\nbrew install mm3a-cli';
export const RELEASES_URL = 'https://github.com/awsl1414/mm3a-studio/releases/latest';
export const RELEASES_ALL_URL = 'https://github.com/awsl1414/mm3a-studio/releases';
export const RELEASES_API_URL = 'https://api.github.com/repos/awsl1414/mm3a-studio/releases/latest';
export const RELEASES_LIST_API_URL =
  'https://api.github.com/repos/awsl1414/mm3a-studio/releases?per_page=1';
export const MOONDROP_HUB_URL = 'https://hub.moondroplab.tech';
export const DOCS_SPEC_URL =
  'https://github.com/awsl1414/mm3a-studio/blob/main/docs/HARDWARE_PROTOCOL_SPEC.md';
export const DOCS_FEATURE_URL =
  'https://github.com/awsl1414/mm3a-studio/blob/main/docs/FEATURE_TREE.md';

export interface NavLinkItem {
  href: string;
  label: BiText;
}

export const NAV_LINKS: readonly NavLinkItem[] = [
  { href: '#compare', label: { zh: '升级对比', en: 'Compare' } },
  { href: '#platforms', label: { zh: '多端界面', en: 'Platforms' } },
  { href: '#capabilities', label: { zh: '核心体验', en: 'Features' } },
  { href: '#firmware', label: { zh: '固件选择', en: 'Firmware' } },
  { href: '#download', label: { zh: '免费下载', en: 'Download' } },
  { href: '#faq', label: { zh: '常见问答', en: 'FAQ' } },
];

export interface MetricItem {
  id: string;
  value: BiText;
  label: BiText;
  detail: BiText;
}

export const HERO_METRICS: readonly MetricItem[] = [
  {
    id: 'platforms',
    value: { zh: '全 5 端 + CLI', en: '5 Platforms + CLI' },
    label: { zh: '电脑手机都能顺手控', en: 'Every Desk & Pocket' },
    detail: {
      zh: 'macOS / Win / Linux / iOS / Android',
      en: 'Native apps plus scriptable CLI',
    },
  },
  {
    id: 'peq',
    value: { zh: '18 段 PEQ · 0.05 dB', en: '18-Band · 0.05 dB' },
    label: { zh: '演播室级精细调音', en: 'Studio-Grade Tuning' },
    detail: {
      zh: '一键 AutoEQ、房间校准与高音保护',
      en: 'AutoEQ, room calibration & tweeter guard',
    },
  },
  {
    id: 'ota',
    value: { zh: '纯蓝牙无线升级', en: 'Wireless Bluetooth Update' },
    label: { zh: '离线验证，随时恢复原厂', en: 'Verified Safe & Reversible' },
    detail: {
      zh: '一键自动获取基线，离线模拟验证',
      en: '1-click fetch, offline verified',
    },
  },
  {
    id: 'open',
    value: { zh: '开源免费 · 零遥测', en: 'Free · Zero Telemetry' },
    label: { zh: '原生轻巧，常驻安静省电', en: 'Native & Whisper-Light' },
    detail: {
      zh: '无广告无追踪 · 调音与偏好全存本地',
      en: 'No ads or tracking · Local-first storage',
    },
  },
];

export type CompareColumnId = 'official' | 'studio-stock' | 'studio-lite' | 'studio-full';

export interface CompareColumnMeta {
  id: CompareColumnId;
  title: BiText;
  subtitle: BiText;
  badge?: BiText;
  highlighted?: boolean;
}

export interface CompareQuickCell {
  text: BiText;
  muted?: boolean;
  checked?: boolean;
}

export interface CompareSummaryRow {
  id: 'platforms' | 'peq' | 'stability' | 'hardware' | 'community' | 'safety';
  title: BiText;
  cells: Record<CompareColumnId, CompareQuickCell>;
}

export const COMPARE_COLUMNS: readonly CompareColumnMeta[] = [
  {
    id: 'official',
    title: { zh: '原厂 App / 网页版', en: 'Official App / Web' },
    subtitle: { zh: '手机 App + 浏览器网页版', en: 'Mobile app + Web browser' },
  },
  {
    id: 'studio-stock',
    title: { zh: '免刷机直接使用', en: 'Zero-Flash Studio' },
    subtitle: { zh: '不改固件，装好即用', en: 'Works right away' },
  },
  {
    id: 'studio-lite',
    title: { zh: '轻量防爆音版 (v2-lite)', en: 'Lightweight (v2-lite)' },
    subtitle: { zh: '修好爆音、断联与 USB 音量', en: 'Pop-free & USB OS keys' },
  },
  {
    id: 'studio-full',
    title: { zh: '全能旗舰版 (v2-full)', en: 'Full Edition (v2-full)' },
    subtitle: { zh: '解锁全部专业调音与精控', en: 'Complete studio unlock' },
    badge: { zh: '推荐', en: 'Recommended' },
    highlighted: true,
  },
];

export const COMPARE_SUMMARY_ROWS: readonly CompareSummaryRow[] = [
  {
    id: 'platforms',
    title: { zh: '支持设备', en: 'Platforms' },
    cells: {
      official: { text: { zh: '手机 App + 网页版', en: 'Mobile App + Web' }, muted: true },
      'studio-stock': {
        text: { zh: '桌面/手机/命令行全 5 端原生', en: 'Native 5 platforms + CLI' },
      },
      'studio-lite': {
        text: { zh: '桌面/手机/命令行全 5 端原生', en: 'Native 5 platforms + CLI' },
      },
      'studio-full': {
        text: {
          zh: '全 5 端原生 · 托盘/快捷键/双模协同',
          en: 'All 5 native · Tray · Dual-link',
        },
        checked: true,
      },
    },
  },
  {
    id: 'peq',
    title: { zh: '专业调音', en: 'Acoustic EQ' },
    cells: {
      official: { text: { zh: '8 段基础滑块', en: '8-band basic sliders' }, muted: true },
      'studio-stock': { text: { zh: '实时频响曲线 · 一键 AutoEQ', en: 'Live curve · AutoEQ' } },
      'studio-lite': {
        text: { zh: '8 段内存即时试听', en: '8-band instant RAM preview' },
      },
      'studio-full': {
        text: { zh: '18 段专业 PEQ · 高音安全保护', en: '18-band PEQ · Tweeter guard' },
        checked: true,
      },
    },
  },
  {
    id: 'stability',
    title: { zh: '防爆音与稳定', en: 'Anti-Pop & Link' },
    cells: {
      official: { text: { zh: '快切易断联 · 偶发爆音', en: 'Drops · audible pops' }, muted: true },
      'studio-stock': {
        text: { zh: '有线蓝牙协同 · 调音防削波预压', en: 'Dual-link · anti-clipping' },
      },
      'studio-lite': {
        text: { zh: '调音与切源防爆音 · 快切防断联', en: 'EQ & switch anti-pop · anti-drop' },
      },
      'studio-full': {
        text: { zh: '全通路防爆音 · 5 路一键直切', en: 'Full zero-pop · 5-input direct' },
        checked: true,
      },
    },
  },
  {
    id: 'hardware',
    title: { zh: '音量、声道与灯光', en: 'Volume, Balance & LED' },
    cells: {
      official: {
        text: { zh: '蓝牙可调音 · USB 音量锁旋钮', en: 'BT vol · USB knob only' },
        muted: true,
      },
      'studio-stock': {
        text: { zh: '提示音静音 · 蓝牙临时声道互换', en: 'Prompt mute · BT temp L/R swap' },
      },
      'studio-lite': {
        text: { zh: 'USB 键盘音量 · 双模互换持久记忆', en: 'USB OS keys · persistent swap' },
      },
      'studio-full': {
        text: {
          zh: '0.05 dB 精细平衡 · 单声道 · 面板调光',
          en: '0.05 dB balance · mono · LED dim',
        },
        checked: true,
      },
    },
  },
  {
    id: 'community',
    title: { zh: '社区与 AI 顾问', en: 'Hub & AI' },
    cells: {
      official: {
        text: { zh: '试听覆盖原调音 · 无 AI', en: 'Overwrites EQ · no AI' },
        muted: true,
      },
      'studio-stock': {
        text: { zh: '社区无损试听 · 只读 AI 声学顾问', en: 'Lossless audition · AI advisor' },
      },
      'studio-lite': {
        text: { zh: '社区无损试听 · 只读 AI 声学顾问', en: 'Lossless audition · AI advisor' },
      },
      'studio-full': {
        text: {
          zh: '18 段社区曲线直通 · 只读 AI 声学顾问',
          en: '18-band Hub presets · Read-only AI',
        },
        checked: true,
      },
    },
  },
  {
    id: 'safety',
    title: { zh: '安全与更新', en: 'Safety & Updates' },
    cells: {
      official: {
        text: { zh: '封闭更新 · 无法退回原版', en: 'Closed update · no rollback' },
        muted: true,
      },
      'studio-stock': {
        text: { zh: '自动感知新版 · 开源可查', en: 'Auto compat check · open source' },
      },
      'studio-lite': {
        text: { zh: '一键获取合成 · 自动清洗回滚原厂', en: '1-click build · clean rollback' },
      },
      'studio-full': {
        text: {
          zh: '一键安全回滚 1.2.5（防爆音清洗）',
          en: '1-click clean stock 1.2.5 rollback',
        },
        checked: true,
      },
    },
  },
];

export const SPONSOR_QR_SRC = './sponsor/wechat-reward.jpg';

export const SPONSOR_TRUST_PILLS: readonly BiText[] = [
  { zh: '100% 开源免费 · MIT 协议', en: '100% Open Source · MIT' },
  { zh: '零广告 · 零数据追踪', en: 'Zero Ads · Zero Tracking' },
  { zh: '固件补丁透明可查', en: 'Transparent Open Firmware' },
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
      zh: '支持 Sony LDAC 高清音频 · 可选游戏低延迟模式',
      en: 'Sony LDAC HD audio · Optional low-latency game mode',
    },
    channel: { zh: '无线蓝牙与有线控制无缝协同', en: 'Seamless wireless & wired control' },
  },
  {
    id: 'usb',
    name: { zh: 'USB 有线', en: 'USB DAC' },
    ledName: { zh: '白灯', en: 'White LED' },
    ledColor: '#f8fafc',
    ledRingLight: true,
    rate: '24-bit / 96 kHz',
    codec: {
      zh: '无损数字直通 · 支持电脑键盘系统音量键',
      en: 'Lossless USB audio · Native OS volume keys',
    },
    channel: {
      zh: '插线即用免装驱动 · 实时显示采样率',
      en: 'Plug-and-play · Live sample-rate display',
    },
  },
  {
    id: 'aux',
    name: { zh: 'AUX 模拟', en: 'AUX Analog' },
    ledName: { zh: '绿灯', en: 'Green LED' },
    ledColor: '#22c55e',
    rate: '48 kHz',
    codec: { zh: '左右声道互换自动对齐相位', en: 'Phase-accurate L/R channel swap' },
    channel: { zh: '内置高音单元分频安全保护', en: 'Built-in tweeter crossover protection' },
  },
  {
    id: 'opt',
    name: { zh: '光纤', en: 'Optical' },
    ledName: { zh: '红灯', en: 'Red LED' },
    ledColor: '#ef4444',
    rate: '24-bit / 96 kHz',
    codec: {
      zh: '光纤隔离数字输入，适配主机与电视',
      en: 'Isolated optical digital input for consoles & TV',
    },
    channel: { zh: '可设为音箱开机默认输入源', en: 'Can be set as power-on default input' },
  },
  {
    id: 'coax',
    name: { zh: '同轴', en: 'Coaxial' },
    ledName: { zh: '黄灯', en: 'Amber LED' },
    ledColor: '#eab308',
    rate: '24-bit / 96 kHz',
    codec: {
      zh: '同轴数字直入，适配解码器与播放器',
      en: 'Coaxial digital input for DACs & players',
    },
    channel: {
      zh: '桌面一键直切，不用再去摸背面旋钮',
      en: 'Direct click—no more reaching behind to cycle',
    },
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
      zh: '点我切换互动神态 · 随时可一键隐藏',
      en: 'Click for reaction · Hide anytime in Pure Mode',
    },
    happyQuote: {
      zh: '“24-bit / 96 kHz 已就绪，祝听音愉快。”',
      en: '"24-bit / 96 kHz ready. Enjoy the session."',
    },
    idleSrc: './media/mia-portrait-idle.webp',
    happySrc: './media/mia-portrait-happy.webp',
  },
  {
    id: 'haru',
    name: { zh: '樱羽·小晴', en: 'Sakura Haru' },
    shortName: { zh: '小晴', en: 'Haru' },
    role: { zh: '元气治愈的桌面搭档', en: 'Cheerful desk partner' },
    idleQuote: {
      zh: '点我切换互动神态 · 随音乐律动陪伴',
      en: 'Click for reaction · Moves with your music',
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
    role: { zh: '深夜听音陪伴助手', en: 'Late-night listening companion' },
    idleQuote: {
      zh: '点我切换互动神态 · 夜间低打扰模式',
      en: 'Click for reaction · Gentle late-night glow',
    },
    happyQuote: {
      zh: '“面板指示灯已调暗，低频氛围刚刚好。”',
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
    title: {
      zh: '原生液态玻璃，桌面控制随手可得',
      en: 'Native Liquid Glass, Effortless Desk Control',
    },
    subtitle: {
      zh: '主控台、菜单栏快捷浮窗与透明桌面伙伴各司其职；在 macOS 26/27 上原生呈现系统液态玻璃材质，电脑休眠唤醒后自动重连不断线。',
      en: 'Main Studio, Menu Bar Quick Popover, and a transparent Desktop Companion work seamlessly with native macOS 26/27 Liquid Glass and instant wake reconnect.',
    },
    highlights: [
      {
        zh: '一屏搞定 5 路输入源色标直切、主音量与常用声效，告别盲按音箱背面旋钮',
        en: 'Color-coded 5-input switch, master volume, and sound presets at a glance',
      },
      {
        zh: '蓝牙模式下原厂即可调音；升级 v2 固件后，USB 有线模式下也能直接用 Mac 键盘音量键调节音箱音量，无需授予辅助功能权限',
        en: 'Bluetooth works with OS volume keys out of the box; v2 firmware unlocks native Mac keyboard volume keys in USB mode too with zero accessibility prompts',
      },
      {
        zh: '可选透明桌面伙伴（米娅 / 小晴 / 露娜）随音乐律动，工作时也可一键切入纯净监听模式',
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
      zh: '多声卡精准识别，静默驻留任务栏',
      en: 'Accurate Multi-DAC Detection & Quiet Tray Control',
    },
    subtitle: {
      zh: '桌面同时接了耳机解码器和音箱也能精准锁定 MM3A，支持任务栏快捷浮窗、开机自启与键盘多媒体音量键联动。',
      en: 'Accurately targets your MM3A even on desks with multiple DACs and headphones, paired with a quick system-tray popover, auto-start, and keyboard volume sync.',
    },
    highlights: [
      {
        zh: '标准 Windows x64 安装包（.msi / .exe），支持开机静默常驻右下角托盘',
        en: 'Standard x64 installer (.msi / .exe) with silent system-tray residency and auto-start',
      },
      {
        zh: '精准识别 MM3A 音频设备，与外置解码器、监听耳机共存互不打架',
        en: 'Precise MM3A device binding avoids conflicts with headphone amps and external DACs',
      },
      {
        zh: '支持全局快捷键、实时采样率显示，以及 USB 有线与蓝牙无线无缝衔接',
        en: 'Global hotkeys, live sample-rate display, and smooth USB / Bluetooth handoff',
      },
    ],
    specs: ['Windows 10/11 x64', 'USB + Bluetooth', 'MSI & EXE'],
    kind: 'windows',
  },
  {
    id: 'linux',
    label: { zh: 'Linux', en: 'Linux' },
    title: {
      zh: '主流桌面音频栈开箱适配，免 Root 插线即用',
      en: 'Native PipeWire / ALSA & Rootless Plug-and-Play',
    },
    subtitle: {
      zh: '原生适配 PipeWire / ALSA 与蓝牙低功耗连接；DEB / RPM 安装包自动配好免 Root USB 权限，Wayland 桌面也能轻松绑定快捷键。',
      en: 'Works out of the box with PipeWire, ALSA, and Bluetooth; DEB/RPM packages configure rootless USB access automatically with clean Wayland hotkey support.',
    },
    highlights: [
      {
        zh: '提供 AppImage / .deb / .rpm 三种打包形态，覆盖 Ubuntu、Fedora 与 Arch',
        en: 'Available in AppImage, .deb, and .rpm for Ubuntu, Fedora, and Arch Linux',
      },
      {
        zh: '安装包自动配置免 Root USB 权限，便携版也能一条命令轻松完成授权',
        en: 'Packages set up rootless USB rules automatically; portable builds include one-command setup',
      },
      {
        zh: '配合命令行工具，轻松对接 GNOME / KDE / Hyprland 桌面全局快捷键',
        en: 'Pairs with mm3a-cli for effortless GNOME, KDE, or Hyprland global keybindings',
      },
    ],
    specs: ['DEB / RPM / AppImage', 'PipeWire / ALSA', 'Rootless USB'],
    kind: 'linux',
  },
  {
    id: 'android',
    label: { zh: 'Android', en: 'Android' },
    title: {
      zh: '原生 Android 蓝牙控制台，随手调音与无线升级',
      en: 'Native Android Bluetooth Console & Wireless Updates',
    },
    subtitle: {
      zh: '适配 Android 10–17 全面屏，支持蓝牙无线控制、社区曲线试听、只读 AI 声学顾问与纯蓝牙无线固件升级（暂不支持 Android USB 有线控制）。',
      en: 'Built for Android 10–17 Edge-to-Edge screens with Bluetooth control, MOONDROP Hub tuning, read-only AI advisor, and wireless firmware updates (USB wired control is not supported on Android).',
    },
    highlights: [
      {
        zh: '免 Root 原生 ARM64 安装包，通过蓝牙无线连接 MM3A 直接调节参数（暂不含 USB-C 有线控制）',
        en: 'Rootless native ARM64 app connecting wirelessly over Bluetooth (no USB-C wired control yet)',
      },
      {
        zh: '支持浏览、收藏并无损试听水月雨社区曲线，以及随时咨询只读 AI 声学顾问',
        en: 'Browse, favorite, and losslessly audition MOONDROP Hub curves alongside the read-only AI advisor',
      },
      {
        zh: '内置无线固件升级向导，一键自动获取并校验官方 1.2.5 基线后合成升级或安全回滚原厂',
        en: 'Built-in wireless update wizard auto-fetches and verifies the official 1.2.5 baseline for upgrades or clean stock rollback',
      },
      {
        zh: '完整适配最新 Android 15–17 系统规范与全面屏手势导航',
        en: 'Ready for modern Android 15–17 system bars and Edge-to-Edge gestures',
      },
    ],
    specs: ['ARM64 APK', 'Android 10–17', 'Bluetooth Wireless'],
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
      zh: '通过蓝牙直接连接 MM3A，不需要任何转接头；配备原生 iOS 液态玻璃底栏，支持蓝牙控制、社区调音、只读 AI 顾问与无线固件升级。',
      en: 'Connects straight to MM3A over Bluetooth with no dongles required, wrapped in native iOS 26/27 Liquid Glass with community tuning, read-only AI advice, and wireless updates.',
    },
    highlights: [
      {
        zh: '四页原生底栏结构：主控台、调音与社区、设备偏好、外观与系统',
        en: 'Four clean native tabs: Console, PEQ & Community, Device Settings, and Appearance',
      },
      {
        zh: '专为触屏优化的频响曲线调音台，支持社区曲线无损试听与只读 AI 声学顾问',
        en: 'Touch-friendly parametric EQ editor with lossless MOONDROP Hub auditioning and read-only AI advisor',
      },
      {
        zh: '内置纯蓝牙无线固件升级向导，一键自动获取官方基线并合成升级或安全回滚原厂，一部手机即可搞定',
        en: 'Built-in wireless update wizard auto-fetches & verifies the official baseline to build or cleanly roll back from your phone',
      },
    ],
    specs: ['iPhone & iPad', 'iOS 17–27', 'Bluetooth Wireless'],
    kind: 'ios',
  },
  {
    id: 'cli',
    label: { zh: '命令行', en: 'CLI' },
    title: {
      zh: '面向效率玩家与自动化脚本的命令行工具',
      en: 'Scriptable CLI for Power Users & Automation',
    },
    subtitle: {
      zh: '独立命令行工具 mm3a-cli 与本地守护服务，支持标准 JSON 输出，可轻松接入 Raycast、Alfred、Stream Deck 或桌面快捷键。',
      en: 'Standalone mm3a-cli and local background service with structured JSON output—plug straight into Raycast, Alfred, Stream Deck, or shell scripts.',
    },
    highlights: [
      {
        zh: '提供稳定的 --json 输出格式，写脚本或做快捷指令清晰好解析',
        en: 'Stable versioned --json output makes scripting and shortcuts predictable',
      },
      {
        zh: '后台守护服务统一管理音箱连接，多个脚本同时触发也不会抢占报错',
        en: 'Local daemon coordinates device access so concurrent scripts never collide',
      },
      {
        zh: '内置固件校验与本地构建命令，适合喜欢全键盘操作的极客玩家',
        en: 'Includes local firmware verification and build commands for keyboard-first workflows',
      },
    ],
    specs: ['--json Output', 'Background Service', 'Raycast / Stream Deck'],
    kind: 'cli',
  },
];

export const CLI_SNIPPET: BiText = {
  zh: `# 查看当前音箱状态与已解锁功能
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

# 一键切到 USB 输入并启用监听平直模式
$ mm3a-cli input set usb && mm3a-cli eq preset monitor`,
  en: `# Inspect live speaker status and unlocked features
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

# Switch straight to USB input and apply Monitor Flat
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
    name: { zh: '免刷机·原厂 1.2.5', en: 'Stock 1.2.5 (No Flash)' },
    tagline: {
      zh: '不想折腾，装好软件连上直接用',
      en: 'Zero flashing—install the app and go',
    },
    description: {
      zh: '完全不改动音箱固件，连上即可使用 8 段调音与实时曲线、一键 AutoEQ、社区无损试听、只读 AI 顾问、提示音静音与 Sony LDAC。蓝牙模式下原厂可用系统音量键和临时声道互换（断电不保存）；USB 模式下音量仅限旋钮。',
      en: 'Keep your speaker untouched. Enjoy 8-band EQ, AutoEQ, lossless Hub auditioning, read-only AI, prompt mute, and Sony LDAC. On stock 1.2.5, system volume keys and temporary L/R swap work on Bluetooth only; USB volume stays knob-only.',
    },
    flashPolicy: {
      zh: '自动拦截会损耗音箱内置存储的高频音量写入，长期使用更安心',
      en: 'Automatically blocks flash-wearing volume drags to protect onboard memory',
    },
  },
  {
    id: 'v2-lite',
    name: { zh: 'v2-lite 轻量防爆音', en: 'v2-lite (Pop-Free)' },
    tagline: {
      zh: '调音与切源防爆音 · USB 键盘音量 · 双模互换',
      en: 'Anti-pop guard · USB OS keys · persistent swap',
    },
    description: {
      zh: '已同步包含全三档共享的调音防爆音护栏，同时提供切源无爆音、快速切源防断联、USB 键盘音量键与应用滑块、有线+蓝牙双模声道互换开机保持，以及关闭无信号自动待机。',
      en: 'Includes the shared tuning anti-pop guard across all v2 editions, plus pop-free switching, anti-drop protection, USB keyboard volume keys and sliders, persistent USB + Bluetooth L/R swap, and disabled idle auto-sleep.',
    },
    flashPolicy: {
      zh: '音量调节与 8 段调音试听全程在内存中实时生效，支持一键清洗回滚原厂 1.2.5',
      en: 'Volume and 8-band EQ previews stay in memory with 1-click clean rollback to stock 1.2.5',
    },
  },
  {
    id: 'v2-full',
    name: { zh: 'v2-full 全能旗舰', en: 'v2-full (Complete)' },
    badge: { zh: '推荐', en: 'Recommended' },
    tagline: {
      zh: '解锁 18 段调音、0.05 dB 平衡与面板调光',
      en: '18-band PEQ, 0.05 dB balance & LED dimming',
    },
    description: {
      zh: '把 MM3A 的硬件潜能全部打开：原生对称 18 段专业调音与全三档共享的调音防爆音护栏、0.05 dB 超精细左右声道平衡、全通路静音无爆音切源、开机默认输入源、面板指示灯无级调光/夜间熄屏、自定义休眠与游戏低延迟模式。',
      en: 'Unlocks everything MM3A can do: symmetric 18-band PEQ with the shared anti-pop guard, 0.05 dB L/R balance, pop-free switching across every mode, boot default input, stepless LED dimming & night blackout, custom sleep, and game mode.',
    },
    flashPolicy: {
      zh: '调音试听留在内存中即时生效，确认保存才写入一次；回滚原厂前自动清洗自定义调音',
      en: 'Instant memory preview while tuning; writes only on Save and auto-cleans custom tuning before stock rollback',
    },
  },
  {
    id: 'v2-debug',
    name: { zh: 'v2-debug 进阶调试', en: 'v2-debug (Advanced)' },
    tagline: {
      zh: '面向硬件开发者与发烧友，免拆机看日志',
      en: 'For hardware developers & enthusiasts',
    },
    description: {
      zh: '包含全能旗舰版的全部功能（含共享调音防爆音护栏），并额外为硬件开发者与折腾党开放免拆机运行日志与功放工作状态监测（普通听音用户无需选择此版本）。',
      en: 'Includes every feature from v2-full (and the shared anti-pop guard) plus non-invasive runtime logs and amplifier status monitoring for hardware developers and enthusiasts (not needed for everyday listening).',
    },
    flashPolicy: {
      zh: '完整保留内存试听与高音分频保护，一键自动获取并校验官方基线后合成（支持离线导入）',
      en: 'Keeps memory-wear and tweeter protections intact; auto-fetches and verifies the official baseline locally (offline import fallback)',
    },
  },
];

export const FIRMWARE_MATRIX: readonly FirmwareRow[] = [
  {
    feature: {
      zh: '5 路输入源一键直切 + 开机默认源',
      en: 'Direct 5-input switch & power-on default',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '仅旋钮循环切换', en: 'Rear knob only' } },
      'v2-lite': { level: 'partial', label: { zh: '5 路一键直切', en: '5-input direct' } },
      'v2-full': { level: 'yes', label: { zh: '直切 + 开机默认源', en: 'Direct + boot default' } },
      'v2-debug': { level: 'yes', label: { zh: '直切 + 开机默认源', en: 'Direct + boot default' } },
    },
  },
  {
    feature: {
      zh: '系统音量键 + USB/全输入音量滑块',
      en: 'OS volume keys & USB/all-input sliders',
    },
    status: {
      'stock-125': {
        level: 'partial',
        label: { zh: '蓝牙可调 · USB 仅旋钮', en: 'BT OS keys · USB knob only' },
      },
      'v2-lite': {
        level: 'yes',
        label: { zh: '解锁 USB 键盘音量键 + 滑块', en: 'USB OS keys + RAM slider' },
      },
      'v2-full': {
        level: 'yes',
        label: { zh: '键盘音量键 + 全输入主音量', en: 'OS keys + all-input slider' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '键盘音量键 + 全输入主音量', en: 'OS keys + all-input slider' },
      },
    },
  },
  {
    feature: { zh: '专业调音 (PEQ) 与内存即时试听', en: 'Pro PEQ & zero-wear RAM preview' },
    status: {
      'stock-125': {
        level: 'partial',
        label: { zh: '8 段（带防削波保护）', en: '8-band (anti-clip)' },
      },
      'v2-lite': { level: 'yes', label: { zh: '8 段内存即时试听', en: '8-band RAM preview' } },
      'v2-full': { level: 'yes', label: { zh: '原生对称 18 段', en: 'Native 18-band' } },
      'v2-debug': { level: 'yes', label: { zh: '原生对称 18 段', en: 'Native 18-band' } },
    },
  },
  {
    feature: {
      zh: '调音与切源防爆音 & 快速切源防断联',
      en: 'Pop-free EQ/switching & anti-drop guard',
    },
    status: {
      'stock-125': { level: 'partial', label: { zh: '断线自动重连', en: 'Auto-reconnect' } },
      'v2-lite': {
        level: 'yes',
        label: { zh: '共享调音护栏 + 切源防爆音', en: 'Anti-pop guard + soft-mute' },
      },
      'v2-full': {
        level: 'yes',
        label: { zh: '共享调音护栏 + 全通路零爆音', en: 'Anti-pop guard + zero-pop' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '共享调音护栏 + 全通路零爆音', en: 'Anti-pop guard + zero-pop' },
      },
    },
  },
  {
    feature: {
      zh: '左右声道互换 & 0.05 dB 精细平衡',
      en: 'L/R speaker swap & 0.05 dB balance',
    },
    status: {
      'stock-125': {
        level: 'partial',
        label: { zh: '仅蓝牙可用（断电不保存）', en: 'BT only (this session)' },
      },
      'v2-lite': {
        level: 'partial',
        label: { zh: '有线 + 蓝牙互换（开机保持）', en: 'USB + BT (persistent)' },
      },
      'v2-full': {
        level: 'yes',
        label: { zh: '双模持久互换 + 0.05 dB 平衡', en: 'Persistent + 0.05 dB' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '双模持久互换 + 0.05 dB 平衡', en: 'Persistent + 0.05 dB' },
      },
    },
  },
  {
    feature: {
      zh: '自动休眠控制与面板指示灯调光',
      en: 'Auto-sleep control & front LED dimming',
    },
    status: {
      'stock-125': {
        level: 'no',
        label: { zh: '仅基础开关 / 定时关机', en: 'Basic toggle / timer' },
      },
      'v2-lite': {
        level: 'partial',
        label: { zh: '关闭无信号自动待机', en: 'Disable idle sleep' },
      },
      'v2-full': {
        level: 'yes',
        label: { zh: '自定义休眠 + 无级调光/熄屏', en: 'Custom sleep + LED dim' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '自定义休眠 + 无级调光/熄屏', en: 'Custom sleep + LED dim' },
      },
    },
  },
  {
    feature: {
      zh: '蓝牙低延迟游戏模式 & 实时电平',
      en: 'Low-latency Bluetooth & live level meter',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '常规蓝牙延迟', en: 'Standard latency' } },
      'v2-lite': { level: 'no', label: { zh: '常规蓝牙延迟', en: 'Standard latency' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '60/80 ms 游戏模式 + 电平', en: '60/80 ms + live meter' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '60/80 ms 游戏模式 + 电平', en: '60/80 ms + live meter' },
      },
    },
  },
  {
    feature: {
      zh: '免拆机运行日志与功放监测（进阶）',
      en: 'Non-invasive runtime logs & amp monitor',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '不支持', en: 'Unavailable' } },
      'v2-lite': { level: 'no', label: { zh: '不支持', en: 'Unavailable' } },
      'v2-full': { level: 'no', label: { zh: '基础设备状态', en: 'Basic status only' } },
      'v2-debug': {
        level: 'labs',
        label: { zh: '开放运行日志与功放观测', en: 'Runtime logs & amp read' },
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
    title: {
      zh: '升级前自动检查，提醒拔掉 USB-C 线',
      en: 'Pre-Flight Check & Unplug USB-C Prompt',
    },
    detail: {
      zh: '软件严格禁止有线刷机，升级向导会在开始前自动检测连接状态，引导您保持电源稳定并拔掉 USB-C 线，全程通过稳定的纯蓝牙无线完成更新。',
      en: 'Wired flashing is disabled for safety. Before starting, the wizard checks your link and reminds you to unplug USB-C so the update runs cleanly over Bluetooth.',
    },
  },
  {
    step: '02',
    title: {
      zh: '一键自动获取官方基线并多重校验',
      en: 'One-Click Verified Fetch & Offline Checks',
    },
    detail: {
      zh: '全 5 端均可一键匿名从水月雨官方源下载 1.2.5 基线、完成完整性与 SHA-256 校验并缓存本地，自动合成目标固件（保留离线导入兜底）；每版发布前均通过全自动离线模拟验证。',
      en: 'All 5 platforms anonymously download the official 1.2.5 baseline from MOONDROP, verify integrity and SHA-256, cache it locally, and build your image (with offline import fallback)—all backed by automated offline simulation.',
    },
  },
  {
    step: '03',
    title: {
      zh: '一键清洗安全回滚，兼容官方新版',
      en: 'Clean Stock Rollback & Newer FW Safe',
    },
    detail: {
      zh: '支持一键自动获取官方 1.2.5 固件安全回滚；回滚前会自动清洗自定义调音并切回监听平直，杜绝回滚原厂后偶发爆音。升级到 v2 系列后内置重启护栏，后续升级不再停在蓝灯待机。',
      en: 'Auto-fetch official 1.2.5 anytime for a safe rollback—custom tuning is cleaned and switched to Monitor Flat first to prevent post-rollback pops. v2 firmware includes a reboot guard so future updates restart automatically.',
    },
  },
];

export type VerificationTone = 'hardware' | 'simulator' | 'ci';

export interface DownloadCardSpec {
  id: 'macos' | 'windows' | 'linux' | 'android' | 'ios' | 'cli';
  assetSlot: 'macos' | 'windows' | 'linux' | 'android' | 'ios' | 'cli';
  matchPlatforms: readonly VisitorPlatform[];
  name: BiText;
  format: BiText;
  requirements: BiText;
  transport: BiText;
  verificationStatus: BiText;
  verificationTone: VerificationTone;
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
      zh: 'USB 有线直连 · 键盘音量键 · 蓝牙',
      en: 'USB Wired · OS Volume Keys · Bluetooth',
    },
    verificationStatus: {
      zh: '已实机验证（实体 MM3A）',
      en: 'Hardware verified (MM3A)',
    },
    verificationTone: 'hardware',
    actionLabel: { zh: '下载 macOS 版', en: 'Download macOS DMG' },
    brewCommand: HOMEBREW_CASK_SNIPPET,
    secondaryNote: {
      zh: '主控台 + 菜单栏浮窗 + 可选透明桌面伙伴',
      en: 'Studio, Menu Bar Popover & optional Companion',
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
      zh: '多声卡精准识别 · USB 有线 · 蓝牙',
      en: 'Multi-DAC Detection · USB Wired · Bluetooth',
    },
    verificationStatus: {
      zh: 'CI 打包构建 · 欢迎反馈',
      en: 'CI build · Feedback welcome',
    },
    verificationTone: 'ci',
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
    verificationStatus: {
      zh: 'CI 打包构建 · 欢迎反馈',
      en: 'CI build · Feedback welcome',
    },
    verificationTone: 'ci',
    actionLabel: { zh: '下载 Linux 安装包', en: 'Download Linux Package' },
    secondaryNote: {
      zh: 'DEB / RPM 自动配好免 Root USB 权限',
      en: 'Packages auto-configure rootless USB access',
    },
  },
  {
    id: 'android',
    assetSlot: 'android',
    matchPlatforms: ['android'],
    name: { zh: 'Android', en: 'Android' },
    format: { zh: 'ARM64 通用 APK', en: 'ARM64 Universal APK' },
    requirements: {
      zh: 'Android 10–17 · 全面屏适配',
      en: 'Android 10–17 · Edge-to-Edge UI',
    },
    transport: {
      zh: '蓝牙无线控制 · 社区 · AI · 无线升级',
      en: 'Bluetooth · Hub · AI · Wireless OTA',
    },
    verificationStatus: {
      zh: 'CI 构建与界面预览验证',
      en: 'CI build & UI preview verified',
    },
    verificationTone: 'ci',
    actionLabel: { zh: '下载 Android APK', en: 'Download Android APK' },
    secondaryNote: {
      zh: '免 Root 原生 ARM64 包，支持蓝牙控制、社区调音、只读 AI 与无线升级（暂不含 USB 有线控制）',
      en: 'Rootless ARM64 APK with Bluetooth control, Hub, read-only AI & wireless OTA (no USB wired control)',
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
      zh: '纯蓝牙无线控制（无需转接头）',
      en: 'Pure Bluetooth Wireless (No Adapters)',
    },
    verificationStatus: {
      zh: '模拟器与 CI 验证（侧载）',
      en: 'Simulator & CI verified',
    },
    verificationTone: 'simulator',
    actionLabel: { zh: '获取 iOS 发行包', en: 'Get iOS Release' },
    secondaryHref: `${REPO_URL}/blob/main/packaging/README.md`,
    secondaryLabel: { zh: '安装指南', en: 'Setup Guide' },
    secondaryNote: {
      zh: '支持蓝牙控制、社区调音、只读 AI 与无线升级',
      en: 'Bluetooth control, Hub sync, read-only AI & wireless OTA',
    },
  },
  {
    id: 'cli',
    assetSlot: 'cli',
    matchPlatforms: [],
    name: { zh: '命令行工具 (CLI)', en: 'CLI & Daemon' },
    format: {
      zh: 'mm3a-cli & mm3a-daemon',
      en: 'mm3a-cli & mm3a-daemon',
    },
    requirements: {
      zh: 'macOS / Windows / Linux 预编译或源码',
      en: 'macOS / Windows / Linux binaries or source',
    },
    transport: {
      zh: '稳定 --json 输出 · 后台单连接协同',
      en: 'Structured --json · Single-owner daemon',
    },
    verificationStatus: {
      zh: 'macOS 已实机 · 其余 CI 构建',
      en: 'macOS verified · Win/Linux CI',
    },
    verificationTone: 'hardware',
    actionLabel: { zh: '下载命令行工具', en: 'Download CLI Binaries' },
    brewCommand: HOMEBREW_CLI_SNIPPET,
    secondaryNote: {
      zh: '适配 Raycast、Alfred、Stream Deck 与脚本',
      en: 'Built for Raycast, Alfred, Stream Deck & scripts',
    },
  },
];

export const HERO_PRIMARY_CTA: Record<VisitorPlatform, BiText> = {
  macos: { zh: '免费下载 v1.0.0', en: 'Download v1.0.0 Free' },
  windows: { zh: '免费下载 v1.0.0', en: 'Download v1.0.0 Free' },
  linux: { zh: '免费下载 v1.0.0', en: 'Download v1.0.0 Free' },
  android: { zh: '免费下载 v1.0.0', en: 'Download v1.0.0 Free' },
  ios: { zh: '免费下载 v1.0.0', en: 'Download v1.0.0 Free' },
};

export const CLI_INSTALL_SNIPPET: BiText = {
  zh: `# 从源码安装命令行工具与后台服务（需 Rust 1.85+）
cargo install --git https://github.com/awsl1414/mm3a-studio mm3a-cli mm3a-daemon

# Linux 便携版一键配置免 Root USB 权限
make install-udev`,
  en: `# Install standalone CLI and background daemon from source (Rust 1.85+)
cargo install --git https://github.com/awsl1414/mm3a-studio mm3a-cli mm3a-daemon

# Configure rootless USB permissions on portable Linux setups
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
    id: 'why-studio',
    question: {
      zh: '官方已经有手机 App 和网页版了，为什么还需要 MM3A Studio？',
      en: 'MOONDROP already has a mobile app and web portal—why use MM3A Studio?',
    },
    answer: {
      zh: '官方手机 App 与网页版适合偶尔调整基础参数。MM3A Studio 提供原生常驻桌面三窗（主控台、菜单栏小窗与可选桌面伙伴）与全局快捷键，免浏览器离线可用；支持蓝牙与 USB 双模协同和防削波安全保护、一键社区无损试听（退出自动还原）、只读 AI 声学顾问，并可通过可选 v2 固件解锁 18 段 PEQ、USB 键盘音量键、五路一键切源、切源防爆音与 0.05 dB 声道平衡。',
      en: 'The official mobile app and web portal cover basic one-off adjustments. MM3A Studio adds a native three-window desktop workspace (Studio, menu bar popover, and optional companion) with global hotkeys and offline support, dual USB + Bluetooth sync with anti-clipping protection, lossless community preset auditioning, a read-only AI acoustic advisor, and optional v2 firmware unlocking 18-band PEQ, USB keyboard volume keys, direct 5-input switching, pop-free transitions, and 0.05 dB L/R balance.',
    },
  },
  {
    id: 'ota-blue-led',
    question: {
      zh: '无线升级到 100% 后音箱蓝灯常亮或自动关机怎么办？',
      en: 'What if the speaker stays solid blue or powers off after a wireless update reaches 100%?',
    },
    answer: {
      zh: '原厂 1.2.5 升级完成后偶尔会出现蓝灯常亮未自动重启或自动关机，属于正常收尾现象并非损坏。请先保持连接等待约 5–10 秒；若仍未自动重启，长按音箱旋钮 2–3 秒重新开机（或断电 5 秒后重新通电）即可正常进入新固件。升级到 v2 系列固件后已内置重启护栏，后续升级不再出现此现象。',
      en: 'Occasionally after upgrading from stock 1.2.5, the speaker pauses on a solid blue light or powers off instead of rebooting—this is harmless and the speaker is not damaged. Keep the Bluetooth link open for 5–10 seconds; if it has not rebooted, hold the speaker knob for 2–3 seconds (or unplug power for 5 seconds and reconnect) to boot into the new firmware. Once on v2 firmware, a built-in reboot guard prevents this on future updates.',
    },
  },
  {
    id: 'zero-flash',
    question: {
      zh: '不刷固件也能直接用吗？有哪些功能开箱可用？',
      en: 'Can I use MM3A Studio without flashing custom firmware?',
    },
    answer: {
      zh: '完全可以。装好 MM3A Studio 连上音箱就能直接用：支持原厂 8 段参数均衡与实时曲线、一键 AutoEQ、桌面端房间校准、水月雨社区无损试听、只读 AI 声学顾问、提示音静音与 Sony LDAC 开关；原厂蓝牙模式下系统音量键和临时左右声道互换（本次开机有效）也直接可用，软件同时会自动保护音箱内置存储寿命。',
      en: 'Yes. Out of the box on stock 1.2.5, you get 8-band PEQ with live curves, one-click AutoEQ, room calibration on desktop, lossless MOONDROP Hub auditioning, the read-only AI advisor, prompt mute, and Sony LDAC. On Bluetooth, OS volume keys and temporary L/R swap (current session) also work directly, all with automatic onboard memory protection.',
    },
  },
  {
    id: 'flash-guard',
    question: {
      zh: '为什么停留在原厂固件时，USB 模式下不能拖动软件音量条？',
      en: 'Why is software volume dragging blocked in USB mode on stock 1.2.5 firmware?',
    },
    answer: {
      zh: '原厂 1.2.5 在蓝牙模式下本就可以直接用系统音量键调音；只有在 USB 有线模式下，原厂将音量调节锁在音箱旋钮上，且经软件改动会直接写入不可更换的内置存储芯片。因此 MM3A Studio 在原厂 USB 模式下会自动拦截连续拖动。升级到轻量版 v2-lite 或全能版 v2-full 后，USB 音量调节全程在内存中实时生效，就能放心使用电脑键盘音量键与应用滑块了。',
      en: 'On stock 1.2.5, system volume keys already work over Bluetooth—only USB mode is locked to the physical knob because software changes write straight to non-replaceable onboard storage. MM3A Studio blocks continuous drags in stock USB mode to protect your speaker. Upgrading to v2-lite or v2-full moves USB volume control completely into memory so keyboard keys and app sliders work smoothly.',
    },
  },
  {
    id: 'ble-ota-usb',
    question: {
      zh: '纯蓝牙无线升级和回滚原厂安全吗？为什么必须拔掉 USB-C 线？',
      en: 'Are wireless updates and stock rollbacks safe, and why unplug USB-C first?',
    },
    answer: {
      zh: '安全可靠。每版固件发布前都会经过全自动离线安全模拟验证，也支持一键自动获取官方 1.2.5 固件安全回滚；回滚前会自动清洗自定义调音并切回监听平直，杜绝回滚原厂后偶发爆音。由于音箱在写入固件期间只保留了蓝牙升级通道，插着 USB-C 线可能引发通信中断，所以升级向导会提醒您在稳定供电下先拔掉 USB-C 线，全程通过纯蓝牙无线完成更新。',
      en: 'Yes. Every firmware build passes automated offline verification before release, and you can auto-fetch stock 1.2.5 anytime for a safe rollback—the app automatically clears custom tuning and switches to Monitor Flat first to prevent post-rollback pops. Because only the Bluetooth updater stays active during writes, the wizard asks you to unplug USB-C on steady AC power before starting.',
    },
  },
  {
    id: 'no-binary',
    question: {
      zh: '为什么安装包里没有自带官方固件？需要我自己找包吗？',
      en: 'Why are official firmware files not bundled—do I need to find them myself?',
    },
    answer: {
      zh: '为了尊重水月雨官方版权并保持透明合规，仓库和安装包不内置官方专有固件文件。不过您完全不用四处找包——全 5 端应用打开升级向导即可一键匿名从水月雨官方源下载 1.2.5 基线、自动完成完整性与 SHA-256 校验并缓存本地，自动合成目标固件或安全回滚原厂 1.2.5；离线环境下桌面端也保留本地导入方式。',
      en: 'To respect upstream copyright and stay transparent, the repo and installers never bundle proprietary firmware binaries. Still, you never need to hunt for files: open the update wizard on any platform to anonymously download the official 1.2.5 baseline from MOONDROP, verify integrity and SHA-256 automatically, cache it locally, and build your target image or cleanly roll back to stock. Local offline import remains available on desktop.',
    },
  },
  {
    id: 'newer-official',
    question: {
      zh: '水月雨发布官方新版固件时会不会误打补丁？',
      en: 'What happens if MOONDROP releases a newer official firmware?',
    },
    answer: {
      zh: '不会。自定义固件基于已校验的 1.2.5 基线构建，客户端内置官方新版感知机制，不会向不兼容的新版固件误打补丁。如果您的音箱已经升级到较新的原厂版本，软件会自动以原厂安全兼容模式运行；同时项目端每日自动巡检官方固件目录，及时提醒维护者适配更新。',
      en: 'No incompatible patch will ever be applied. Custom v2 builds stay anchored to the verified 1.2.5 baseline, and the app automatically detects newer official releases. Speakers running newer stock firmware stay safely in stock compatibility mode, while the project monitors the official firmware catalog daily to prepare future updates.',
    },
  },
  {
    id: 'privacy',
    question: {
      zh: '我的调音预设、房间测量数据或 AI 对话会上传收集吗？',
      en: 'Are my EQ presets, room measurements, or AI chats ever collected?',
    },
    answer: {
      zh: '不会。软件完全开源且零统计、零广告、零后台上报，您的调音预设与偏好设置全部保存在本机离线存储中。只有当您主动登录水月雨社区同步收藏，或主动填入自己的云端 / 局域网 AI 接口咨询听感时，才会连接您指定的服务；且 AI 顾问严格保持只读，不会擅自修改音箱设置。',
      en: 'Never. MM3A Studio is open source with zero analytics, zero ads, and zero background reporting—all presets and preferences stay locally on your device. Network traffic happens only when you choose to sign into MOONDROP Hub or query your own AI endpoint, and the AI advisor is strictly read-only.',
    },
  },
  {
    id: 'disclaimer',
    question: {
      zh: '这是水月雨官方出品的软件吗？遇到问题去哪反馈？',
      en: 'Is this an official MOONDROP app, and where can I report issues?',
    },
    answer: {
      zh: '不是。MM3A Studio 是由社区爱好者独立开发并持续维护的免费开源项目，专攻水月雨 MOONDROP MM3A（MD-SP-007），与水月雨官方无任何商业或隶属关系。全部源代码、使用说明与更新记录公开托管在 GitHub，欢迎随时在 Issues 反馈体验或提交建议。',
      en: 'No. MM3A Studio is an independent, free open-source community project built specifically for MOONDROP MM3A (MD-SP-007), with no official affiliation with MOONDROP. All source code, guides, and release notes are open on GitHub—feel free to share feedback or open an issue anytime.',
    },
  },
];
