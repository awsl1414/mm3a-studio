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
    title: { zh: '原厂 App + 原厂固件', en: 'Official App + Stock' },
    subtitle: { zh: '仅手机端基础功能', en: 'Mobile baseline' },
  },
  {
    id: 'studio-stock',
    title: { zh: '免刷机直接使用', en: 'Zero-Flash Studio' },
    subtitle: { zh: '不改固件，装好即用', en: 'Works right away' },
  },
  {
    id: 'studio-lite',
    title: { zh: '轻量防爆音版 (v2-lite)', en: 'Lightweight (v2-lite)' },
    subtitle: { zh: '修好爆音、断联与按键音量', en: 'Pop-free & OS keys' },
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
      official: { text: { zh: '仅手机端', en: 'Mobile app only' }, muted: true },
      'studio-stock': { text: { zh: '电脑手机全 5 端 + 命令行', en: 'All 5 platforms + CLI' } },
      'studio-lite': { text: { zh: '电脑手机全 5 端 + 命令行', en: 'All 5 platforms + CLI' } },
      'studio-full': {
        text: { zh: '全 5 端原生 + 自动识别硬件能力', en: 'All 5 apps + auto capability sync' },
        checked: true,
      },
    },
  },
  {
    id: 'peq',
    title: { zh: '专业调音', en: 'Acoustic EQ' },
    cells: {
      official: { text: { zh: '8–9 段基础滑块', en: '8–9 basic sliders' }, muted: true },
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
        text: { zh: '快速切源防断联 · 静音无爆音', en: 'Anti-drop · pop-free mute' },
      },
      'studio-full': {
        text: { zh: '全通路静音无爆音 · 5 路一键直切', en: 'Zero-pop · 5-input direct' },
        checked: true,
      },
    },
  },
  {
    id: 'hardware',
    title: { zh: '声道与灯光', en: 'Balance & LED' },
    cells: {
      official: { text: { zh: '仅基础指示灯开关', en: 'Basic LED on/off' }, muted: true },
      'studio-stock': {
        text: { zh: '永久提示音静音 · 蓝牙声道互换', en: 'Prompt mute · BT L/R swap' },
      },
      'studio-lite': {
        text: { zh: '键盘音量键 · 有线蓝牙互换', en: 'OS volume keys · L/R swap' },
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
        text: { zh: '一键取包合成 · 无线升级', en: '1-click fetch & build · wireless' },
      },
      'studio-full': {
        text: {
          zh: '一键取包恢复 · 兼容官方新版',
          en: '1-click restore & newer FW safe',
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
        zh: '升级 v2 固件后，直接用 Mac 键盘音量键调节音箱音量，无需授予辅助功能权限',
        en: 'With v2 firmware, control speaker volume directly from Mac keyboard keys with zero accessibility prompts',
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
      zh: '原生 Android 移动控制台（蓝牙路径与完整调音界面）',
      en: 'Native Android Console (Bluetooth Path & Tuning UI)',
    },
    subtitle: {
      zh: '适配 Android 10–17 全面屏，提供与桌面端一致的调音预览与社区界面并规划蓝牙无线路径；USB-C OTG 有线直连仍在筹备中。',
      en: 'Built for Android 10–17 Edge-to-Edge screens with desktop-parity tuning previews, Hub UI, and Bluetooth wireless path. USB-C OTG wired direct control is planned and not yet enabled.',
    },
    highlights: [
      {
        zh: '提供触控调音预览与蓝牙无线路径界面，免 Root 安装即用（USB-C 有线直连筹备中）',
        en: 'Touch tuning preview and Bluetooth path UI with zero root required (USB-C OTG planned)',
      },
      {
        zh: '与桌面端共享调音工作台布局，支持登录水月雨社区浏览与同步收藏曲线',
        en: 'Shared tuning workbench layout with MOONDROP Hub cloud preset browsing and sync',
      },
      {
        zh: '集成固件升级向导界面，支持预览流程与官方基线状态（完整桌面端另支持本地导入与离线合成）',
        en: 'Includes the guided update wizard UI and baseline status (desktop also adds local import and offline build)',
      },
      {
        zh: '原生 ARM64 安装包，兼容最新 Android 15–17 系统规范',
        en: 'Native ARM64 APK ready for modern Android 15–17 devices',
      },
    ],
    specs: ['ARM64 APK', 'Android 10–17', 'Bluetooth Path'],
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
      zh: '通过蓝牙直接连接 MM3A，不需要任何转接头；配备原生 iOS 液态玻璃底栏，躺在沙发上也能精调 18 段均衡与面板灯效。',
      en: 'Connects straight to MM3A over Bluetooth with no dongles required, wrapped in native iOS 26/27 Liquid Glass navigation for effortless sofa-side tuning.',
    },
    highlights: [
      {
        zh: '四页原生底栏结构：主控台、调音与社区、设备偏好、外观与系统',
        en: 'Four clean native tabs: Console, PEQ & Community, Device Settings, and Appearance',
      },
      {
        zh: '专为触屏优化的频响曲线调音台，支持双指细调与社区曲线无损试听',
        en: 'Touch-friendly parametric EQ curve editor with lossless MOONDROP Hub auditioning',
      },
      {
        zh: '内置纯蓝牙无线固件升级向导，一键自动获取官方基线并合成或恢复原厂，一部手机即可搞定',
        en: 'Built-in wireless update wizard auto-fetches & verifies the official baseline to build or restore stock from your phone',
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
      zh: '完全不改动音箱固件，装好软件即可在电脑和手机上使用 8 段调音与实时曲线、一键 AutoEQ、水月雨社区无损试听、只读 AI 顾问、永久关闭提示音与 Sony LDAC 开关。',
      en: 'Keep your speaker completely untouched. Use 8-band EQ with live curves, AutoEQ, lossless MOONDROP Hub auditioning, read-only AI advisor, prompt mute, and Sony LDAC right away.',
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
      zh: '修好切源爆音、快速切源断联与键盘音量',
      en: 'Fixes pops, switch drops & OS volume keys',
    },
    description: {
      zh: '适合只想解决原厂痛点、追求极简稳健的用户：恢复电脑键盘直接调音量、解锁 5 路输入静音无爆音直切与快速切源防断联，并关闭无信号自动待机。',
      en: 'Ideal if you just want the core annoyances fixed: restores native keyboard volume keys, adds pop-free 5-input switching with anti-drop protection, and stops idle auto-sleep.',
    },
    flashPolicy: {
      zh: '音量调节与 8 段调音试听都在内存中实时生效，不损耗音箱存储寿命',
      en: 'Volume changes and 8-band EQ previews stay in memory with zero storage wear',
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
      zh: '把 MM3A 的硬件潜能全部打开：原生对称 18 段专业调音、0.05 dB 超精细左右声道平衡、全通路静音无爆音切源、开机默认输入源、面板指示灯无级调光/夜间熄屏、自定义休眠与游戏低延迟模式。',
      en: 'Unlocks everything MM3A can do: symmetric 18-band PEQ, 0.05 dB L/R balance, pop-free switching across every mode, boot default input, stepless LED dimming & night blackout, custom sleep, and game mode.',
    },
    flashPolicy: {
      zh: '调音试听 100% 留在内存中即时生效，只有您主动点「保存」时才写入一次',
      en: '100% zero-wear instant RAM preview while tuning; writes only when you click Save',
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
      zh: '包含全能旗舰版的全部功能，并额外为硬件开发者与折腾党开放免拆机运行日志与功放工作状态监测（普通听音用户无需选择此版本）。',
      en: 'Includes every feature from v2-full plus non-invasive runtime logs and amplifier status monitoring for hardware developers and enthusiasts (not needed for everyday listening).',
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
      zh: '电脑音量键 + 全输入硬件主音量',
      en: 'Keyboard volume keys & all-input master volume',
    },
    status: {
      'stock-125': {
        level: 'no',
        label: { zh: '原厂保护（防损耗）', en: 'Blocked for wear safety' },
      },
      'v2-lite': { level: 'yes', label: { zh: '内存实时系统音量键', en: 'Zero-wear OS keys' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '键盘音量键 + 全输入音量', en: 'OS keys + all inputs' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '键盘音量键 + 全输入音量', en: 'OS keys + all inputs' },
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
      zh: '静音无爆音切源 & 快速切源防断联',
      en: 'Pop-free switching & anti-drop guard',
    },
    status: {
      'stock-125': { level: 'partial', label: { zh: '断线自动重连', en: 'Auto-reconnect' } },
      'v2-lite': { level: 'yes', label: { zh: '软静音 + 防断联', en: 'Soft-mute + anti-drop' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '全通路零爆音 + 防断联', en: 'Full zero-pop + guard' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '全通路零爆音 + 防断联', en: 'Full zero-pop + guard' },
      },
    },
  },
  {
    feature: {
      zh: '左右声道互换 & 0.05 dB 精细平衡',
      en: 'L/R speaker swap & 0.05 dB balance',
    },
    status: {
      'stock-125': { level: 'partial', label: { zh: '仅蓝牙临时互换', en: 'BT temporary swap' } },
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
      zh: '随时恢复原厂，自动兼容官方新版',
      en: 'Restorable Anytime & Newer FW Compatible',
    },
    detail: {
      zh: '无线写入完成后保持连接等待平稳重启；随时可一键无损恢复原厂 1.2.5。若官方发布新版固件，客户端会自动感知且不对不兼容新版误打补丁，并安全进入原厂兼容模式。',
      en: 'After flashing, the wizard holds the link briefly for a clean reboot. Restore stock 1.2.5 anytime in one click—and if MOONDROP ships a newer version, the app detects it and runs safely in stock compatibility mode.',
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
      zh: '蓝牙无线路径（USB-C 有线直连筹备中）',
      en: 'Bluetooth path (USB-C OTG planned)',
    },
    verificationStatus: {
      zh: 'CI 构建与界面预览验证',
      en: 'CI build & UI preview verified',
    },
    verificationTone: 'ci',
    actionLabel: { zh: '下载 Android APK', en: 'Download Android APK' },
    secondaryNote: {
      zh: '免 Root 原生 ARM64 包，提供调音预览、社区与蓝牙路径（USB-C 直连筹备中）',
      en: 'Rootless ARM64 APK with tuning preview, Hub & Bluetooth path (USB-C OTG planned)',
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
      zh: '纯蓝牙无线直连（无需转接头）',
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
      zh: '完整支持 18 段均衡、水月雨社区与无线升级',
      en: 'Full 18-band PEQ, Hub sync & wireless update',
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
    id: 'zero-flash',
    question: {
      zh: '不刷固件也能直接用吗？有哪些功能开箱可用？',
      en: 'Can I use MM3A Studio without flashing custom firmware?',
    },
    answer: {
      zh: '完全可以。装好 MM3A Studio 连上音箱就能直接用：支持在电脑与手机上查看实时频响曲线、使用原厂 8 段参数均衡与一键 AutoEQ、房间麦克风校准、水月雨社区无损试听、只读 AI 声学顾问、永久关闭提示音、Sony LDAC 开关与蓝牙左右声道互换，而且软件会自动帮您保护音箱内置存储寿命。',
      en: 'Yes. Out of the box on official 1.2.5 firmware, you get desktop control, mobile preview UI, 8-band PEQ with live curves, one-click AutoEQ, room calibration on supported hosts, lossless MOONDROP Hub auditioning, the read-only AI advisor, persistent prompt mute, Sony LDAC toggle, and Bluetooth L/R channel swap—all with automatic memory-wear protection.',
    },
  },
  {
    id: 'flash-guard',
    question: {
      zh: '为什么停留在原厂固件时，软件不让连续拖动音量条？',
      en: 'Why is continuous software volume dragging blocked on official 1.2.5 firmware?',
    },
    answer: {
      zh: 'MM3A 内置存储芯片无法更换，而原厂 1.2.5 固件每次通过软件改音量都会直接写入存储芯片，高频拖动滑块会快速消耗存储寿命。MM3A Studio 在原厂状态下会自动拦截这种高损耗写入；当您升级到轻量版 v2-lite 或全能版 v2-full 后，音量调节全程在内存中实时生效，就能放心使用电脑键盘音量键与软件主音量条了。',
      en: 'MM3A has non-replaceable onboard storage, and official 1.2.5 writes every software volume change straight to it—frequent dragging wears it down. MM3A Studio protects your speaker by blocking continuous drags on stock firmware; upgrading to v2-lite or v2-full moves volume control completely into memory so OS volume keys and software sliders work safely.',
    },
  },
  {
    id: 'ble-ota-usb',
    question: {
      zh: '纯蓝牙无线升级安全吗？为什么升级前必须拔掉 USB-C 线？',
      en: 'Is wireless Bluetooth updating safe, and why must I unplug USB-C first?',
    },
    answer: {
      zh: '非常安全。每版固件出厂前都会经过全自动离线安全模拟验证，升级完成后也随时可以一键无损恢复原厂 1.2.5。由于音箱在写入新固件期间只保留了蓝牙升级通道，如果在写入时插着 USB-C 线可能引发通信中断，所以升级向导会严格禁止有线刷机，并引导您在稳定电源下先拔掉 USB-C 线再完成纯蓝牙无线更新（首次从原厂升级后音箱会停在蓝灯待机，长按背面旋钮 2–3 秒即可开机；后续 v2 版本间升级均会自动重启）。',
      en: 'Yes. Every firmware build passes automated offline safety verification before release, and you can restore official 1.2.5 losslessly anytime. Because the speaker only keeps its Bluetooth updater active during writes, USB activity could interrupt the process—so the wizard disables wired flashing and asks you to unplug USB-C first (after your very first upgrade from official 1.2.5, the speaker pauses on a solid blue light—hold the knob for 2–3 seconds to power on; future v2 updates reboot automatically).',
    },
  },
  {
    id: 'no-binary',
    question: {
      zh: '为什么安装包里没有自带官方固件？需要我自己找包吗？',
      en: 'Why are official firmware files not bundled—do I need to find them myself?',
    },
    answer: {
      zh: '为了尊重水月雨官方版权并保持透明合规，仓库和安装包不内置官方专有固件文件。不过您完全不用四处找包——在桌面端打开升级向导即可一键匿名从水月雨官方源下载 1.2.5 基线、自动完成完整性与 SHA-256 校验并缓存本地，自动合成目标固件或直接恢复原厂 1.2.5；离线环境下桌面端也保留本地导入方式（移动端离线导入正在完善中）。',
      en: 'To respect upstream copyright and stay transparent, the repo and installers never bundle proprietary firmware binaries. Still, you never need to hunt for files: open the update wizard on desktop to anonymously download the official 1.2.5 baseline from MOONDROP, verify integrity and SHA-256 automatically, cache it locally, and build your target image or restore stock. Local offline .fot import remains available on desktop while mobile offline import is being finalized.',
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
