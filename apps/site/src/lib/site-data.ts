import type { SiteLocale } from './site-state.svelte';

export interface BiText {
  zh: string;
  en: string;
}

export function pickText(text: BiText, locale: SiteLocale): string {
  return locale === 'zh-CN' ? text.zh : text.en;
}

export const REPO_URL = 'https://github.com/awsl1414/mm3a-studio';
export const ISSUES_URL = 'https://github.com/awsl1414/mm3a-studio/issues';
export const RELEASES_URL = 'https://github.com/awsl1414/mm3a-studio/releases/latest';
export const RELEASES_ALL_URL = 'https://github.com/awsl1414/mm3a-studio/releases';
export const RELEASES_API_URL = 'https://api.github.com/repos/awsl1414/mm3a-studio/releases/latest';
export const RELEASES_LIST_API_URL =
  'https://api.github.com/repos/awsl1414/mm3a-studio/releases?per_page=20';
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
  { href: '#compare', label: { zh: '对比', en: 'Compare' } },
  { href: '#platforms', label: { zh: '多端', en: 'Platforms' } },
  { href: '#capabilities', label: { zh: '体验', en: 'Features' } },
  { href: '#firmware', label: { zh: '固件', en: 'Firmware' } },
  { href: '#download', label: { zh: '下载', en: 'Download' } },
  { href: '#faq', label: { zh: '问答', en: 'FAQ' } },
];

export interface MetricItem {
  id: string;
  value: BiText;
  label: BiText;
}

export const HERO_METRICS: readonly MetricItem[] = [
  {
    id: 'platforms',
    value: { zh: '全 5 端 + CLI', en: '5 Platforms + CLI' },
    label: { zh: 'macOS / Win / Linux / 手机', en: 'Desktop, Mobile & Terminal' },
  },
  {
    id: 'peq',
    value: { zh: '18 段 PEQ', en: '18-Band PEQ' },
    label: { zh: 'AutoEQ 与 0.05 dB 声道平衡', en: 'AutoEQ & 0.05 dB L/R balance' },
  },
  {
    id: 'ota',
    value: { zh: '免刷机 / 无线升级', en: 'Zero-Flash or Wireless' },
    label: { zh: '随时一键清洗回滚原厂 1.2.5', en: 'Clean 1-click rollback to stock' },
  },
  {
    id: 'open',
    value: { zh: '开源免费', en: 'Open Source' },
    label: { zh: '稳定 · 预览双通道 · 零遥测', en: 'Stable & preview · Zero telemetry' },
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
    subtitle: { zh: '手机 App + 网页版', en: 'Mobile App + Web' },
  },
  {
    id: 'studio-stock',
    title: { zh: '免刷机直接用', en: 'Zero-Flash' },
    subtitle: { zh: '保留原厂固件', en: 'Stock 1.2.5 untouched' },
  },
  {
    id: 'studio-lite',
    title: { zh: 'v2-lite', en: 'v2-lite' },
    subtitle: { zh: '防爆音 + USB 音量', en: 'Pop-free & USB keys' },
  },
  {
    id: 'studio-full',
    title: { zh: 'v2-full', en: 'v2-full' },
    subtitle: { zh: '全能旗舰解锁', en: 'Complete unlock' },
    badge: { zh: '推荐', en: 'Recommended' },
    highlighted: true,
  },
];

export const COMPARE_SUMMARY_ROWS: readonly CompareSummaryRow[] = [
  {
    id: 'platforms',
    title: { zh: '支持平台', en: 'Platforms' },
    cells: {
      official: { text: { zh: '手机 App + 网页版', en: 'Mobile App + Web' }, muted: true },
      'studio-stock': { text: { zh: '全 5 端原生 + CLI', en: '5 Native Apps + CLI' } },
      'studio-lite': { text: { zh: '全 5 端原生 + CLI', en: '5 Native Apps + CLI' } },
      'studio-full': {
        text: { zh: '全 5 端 · 托盘与热键', en: '5 Apps · Tray & Keys' },
        checked: true,
      },
    },
  },
  {
    id: 'peq',
    title: { zh: '参数调音', en: 'Acoustic EQ' },
    cells: {
      official: { text: { zh: '8 段基础滑块', en: '8-band sliders' }, muted: true },
      'studio-stock': { text: { zh: '8 段曲线 · 直通 · AutoEQ', en: '8-band · Bypass · AutoEQ' } },
      'studio-lite': { text: { zh: '8 段内存试听与直通', en: '8-band RAM & Bypass' } },
      'studio-full': {
        text: { zh: '18 段 · 实时直通对比', en: '18-band · Live Bypass' },
        checked: true,
      },
    },
  },
  {
    id: 'stability',
    title: { zh: '切源防爆音', en: 'Anti-Pop' },
    cells: {
      official: { text: { zh: '旋钮循环 · 偶发爆音', en: 'Knob cycle · Pops' }, muted: true },
      'studio-stock': { text: { zh: '防削波 · 双模协同', en: 'Anti-clip · Dual-link' } },
      'studio-lite': {
        text: { zh: '切源防爆音 · 快切无缝衔接', en: 'Pop-free · Seamless handoff' },
      },
      'studio-full': {
        text: { zh: '全通路防爆音 · 快切不断联', en: 'Full-path safe · No drops' },
        checked: true,
      },
    },
  },
  {
    id: 'hardware',
    title: { zh: '音量与灯光', en: 'Vol & LED' },
    cells: {
      official: { text: { zh: 'USB 音量锁旋钮', en: 'USB knob only' }, muted: true },
      'studio-stock': { text: { zh: '提示音静音 · 蓝牙互换', en: 'Mute chime · BT swap' } },
      'studio-lite': { text: { zh: '0–100 精细音量 · 系统同步', en: '0–100 fine vol · OS sync' } },
      'studio-full': {
        text: { zh: '0.5 dB 音量 · 双向同步 · 平衡', en: '0.5 dB vol · OS sync · bal' },
        checked: true,
      },
    },
  },
  {
    id: 'community',
    title: { zh: '社区与 AI', en: 'Hub & AI' },
    cells: {
      official: { text: { zh: '试听覆盖原调音', en: 'Overwrites EQ' }, muted: true },
      'studio-stock': { text: { zh: '无损试听 · 词典 · AI', en: 'Hub · Glossary · AI' } },
      'studio-lite': { text: { zh: '无损试听 · 词典 · AI', en: 'Hub · Glossary · AI' } },
      'studio-full': {
        text: { zh: '18 段无损 · 词典 · AI', en: '18-band · Glossary · AI' },
        checked: true,
      },
    },
  },
  {
    id: 'safety',
    title: { zh: '安全回滚', en: 'Rollback' },
    cells: {
      official: { text: { zh: '无法退回原版', en: 'No rollback' }, muted: true },
      'studio-stock': { text: { zh: '零改动 · 开源透明', en: 'Untouched · Open' } },
      'studio-lite': { text: { zh: '一键清洗回滚原厂', en: 'Clean stock rollback' } },
      'studio-full': {
        text: { zh: '一键回滚原厂 1.2.5', en: '1-click 1.2.5 rollback' },
        checked: true,
      },
    },
  },
];

export const SPONSOR_QR_SRC = './sponsor/wechat-reward.jpg';

export const SPONSOR_TRUST_PILLS: readonly BiText[] = [
  { zh: '开源免费 · MIT', en: 'Open Source · MIT' },
  { zh: '零广告 · 零追踪', en: 'Zero Ads · Zero Tracking' },
  { zh: '补丁透明可查', en: 'Transparent Patches' },
];

export interface HardwareInputPreview {
  id: 'bt' | 'usb' | 'aux' | 'opt' | 'coax';
  name: BiText;
  ledName: BiText;
  ledColor: string;
  ledRingLight?: boolean;
  rate: string;
  note: BiText;
}

export const HARDWARE_INPUTS: readonly HardwareInputPreview[] = [
  {
    id: 'bt',
    name: { zh: '蓝牙', en: 'Bluetooth' },
    ledName: { zh: '蓝灯', en: 'Blue' },
    ledColor: '#3b82f6',
    rate: '24-bit / 96 kHz',
    note: { zh: '支持 Sony LDAC 与游戏低延迟', en: 'Sony LDAC & low-latency mode' },
  },
  {
    id: 'usb',
    name: { zh: 'USB', en: 'USB' },
    ledName: { zh: '白灯', en: 'White' },
    ledColor: '#f8fafc',
    ledRingLight: true,
    rate: '24-bit / 96 kHz',
    note: { zh: '免驱无损直通，支持键盘音量键', en: 'Lossless USB with OS volume keys' },
  },
  {
    id: 'aux',
    name: { zh: 'AUX', en: 'AUX' },
    ledName: { zh: '绿灯', en: 'Green' },
    ledColor: '#22c55e',
    rate: '48 kHz',
    note: { zh: '模拟输入，自动对齐声道相位', en: 'Analog line-in with phase alignment' },
  },
  {
    id: 'opt',
    name: { zh: '光纤', en: 'Optical' },
    ledName: { zh: '红灯', en: 'Red' },
    ledColor: '#ef4444',
    rate: '24-bit / 96 kHz',
    note: { zh: '适配主机与电视，可设开机默认', en: 'For consoles & TV · boot default' },
  },
  {
    id: 'coax',
    name: { zh: '同轴', en: 'Coaxial' },
    ledName: { zh: '黄灯', en: 'Amber' },
    ledColor: '#eab308',
    rate: '24-bit / 96 kHz',
    note: { zh: '直切同轴输入，无需摸背面旋钮', en: 'Direct switch without rear knob' },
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
    name: { zh: '星月·米娅', en: 'Mia' },
    shortName: { zh: '米娅', en: 'Mia' },
    role: { zh: '声学研究员', en: 'Acoustic Researcher' },
    idleQuote: {
      zh: '点我切换表情 · 纯净模式可一键隐藏',
      en: 'Click to react · Hide in Pure Mode',
    },
    happyQuote: { zh: '“24-bit / 96 kHz 已就绪。”', en: '"24-bit / 96 kHz ready."' },
    idleSrc: './media/mia-portrait-idle.webp',
    happySrc: './media/mia-portrait-happy.webp',
  },
  {
    id: 'haru',
    name: { zh: '樱羽·小晴', en: 'Haru' },
    shortName: { zh: '小晴', en: 'Haru' },
    role: { zh: '桌面搭档', en: 'Desk Partner' },
    idleQuote: { zh: '点我切换表情 · 随音乐律动陪伴', en: 'Click to react · Moves with music' },
    happyQuote: { zh: '“今天的人声曲线很通透。”', en: '"Vocals sound crisp today."' },
    idleSrc: './media/haru-portrait-idle.webp',
    happySrc: './media/haru-portrait-happy.webp',
  },
  {
    id: 'luna',
    name: { zh: '夜航·露娜', en: 'Luna' },
    shortName: { zh: '露娜', en: 'Luna' },
    role: { zh: '深夜陪伴', en: 'Night Companion' },
    idleQuote: { zh: '点我切换表情 · 夜间低打扰', en: 'Click to react · Late-night calm' },
    happyQuote: { zh: '“面板指示灯已调暗。”', en: '"Front LED dimmed for tonight."' },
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
  specs: readonly BiText[];
  kind: PlatformTabId;
}

export const PLATFORM_TABS: readonly PlatformShowcaseTab[] = [
  {
    id: 'macos',
    label: { zh: 'macOS', en: 'macOS' },
    title: { zh: '原生液态玻璃，三窗协同', en: 'Native Liquid Glass Workspace' },
    subtitle: {
      zh: '主控台、菜单栏小窗与可选桌面伙伴各司其职，休眠唤醒即刻重连。',
      en: 'Main studio, menu bar popover, and optional companion with instant wake reconnect.',
    },
    specs: [
      { zh: 'Apple Silicon', en: 'Apple Silicon' },
      { zh: '菜单栏小窗', en: 'Menu Bar' },
      { zh: 'USB + 蓝牙', en: 'USB + Bluetooth' },
    ],
    kind: 'macos',
  },
  {
    id: 'windows',
    label: { zh: 'Windows', en: 'Windows' },
    title: { zh: '多声卡精准锁定，托盘秒开', en: 'Multi-DAC Lock & System Tray' },
    subtitle: {
      zh: '外接耳放与音箱共存不冲突，支持托盘常驻、全局热键与键盘音量同步。',
      en: 'Targets MM3A cleanly alongside external DACs with tray control and media keys.',
    },
    specs: [
      { zh: 'Win 10/11 x64', en: 'Win 10/11 x64' },
      { zh: 'EXE / MSI', en: 'EXE / MSI' },
      { zh: '托盘与热键', en: 'Tray & Hotkeys' },
    ],
    kind: 'windows',
  },
  {
    id: 'linux',
    label: { zh: 'Linux', en: 'Linux' },
    title: { zh: 'x86_64 与 ARM64 全覆盖，免 Root', en: 'x86_64 & ARM64, Rootless USB' },
    subtitle: {
      zh: '原生适配 PipeWire / ALSA，提供 AppImage、DEB、Pacman 与 RPM，Arch 支持 AUR 正式与预览双包。',
      en: 'PipeWire & ALSA ready with AppImage, DEB, Pacman, RPM, and dual stable/preview AUR packages.',
    },
    specs: [
      { zh: 'x86_64 / ARM64', en: 'x86_64 / ARM64' },
      { zh: 'Pacman / DEB / RPM', en: 'Pacman / DEB / RPM' },
      { zh: '免 Root USB', en: 'Rootless USB' },
    ],
    kind: 'linux',
  },
  {
    id: 'android',
    label: { zh: 'Android', en: 'Android' },
    title: { zh: '纯蓝牙无线控制台与无线升级', en: 'Bluetooth Console & Wireless OTA' },
    subtitle: {
      zh: '全面屏悬浮液态底栏，随时蓝牙调音、社区试听与升级固件（暂不含 USB 有线控制）。',
      en: 'Floating liquid glass dock for Bluetooth tuning, Hub presets, AI, and OTA (Bluetooth only).',
    },
    specs: [
      { zh: 'ARM64 APK', en: 'ARM64 APK' },
      { zh: '纯蓝牙无线', en: 'Bluetooth' },
      { zh: '无线升级', en: 'Wireless OTA' },
    ],
    kind: 'android',
  },
  {
    id: 'ios',
    label: { zh: 'iOS', en: 'iOS' },
    title: { zh: '纯蓝牙直连，原生液态玻璃底栏', en: 'Pure Bluetooth, Native Glass Tabs' },
    subtitle: {
      zh: '免转接头直连音箱，悬浮液态底栏顺滑切换主控、18 段曲线、灯效与无线升级。',
      en: 'No dongles needed—floating liquid glass tabs for control, 18-band PEQ, LED, and wireless OTA.',
    },
    specs: [
      { zh: 'iOS 17–27', en: 'iOS 17–27' },
      { zh: '纯蓝牙直连', en: 'Bluetooth' },
      { zh: '无线升级', en: 'Wireless OTA' },
    ],
    kind: 'ios',
  },
  {
    id: 'cli',
    label: { zh: '命令行', en: 'CLI' },
    title: { zh: '脚本化控制与本地守护服务', en: 'Scriptable CLI & Local Daemon' },
    subtitle: {
      zh: '标准 JSON 输出与单连接守护，轻松接入 Raycast、Stream Deck 与桌面快捷键。',
      en: 'Versioned JSON output and local daemon for Raycast, Stream Deck, and shell scripts.',
    },
    specs: [
      { zh: '--json 输出', en: '--json Output' },
      { zh: '4 架构预编译', en: '4 Arch Binaries' },
      { zh: 'Homebrew', en: 'Homebrew' },
    ],
    kind: 'cli',
  },
];

export const CLI_SNIPPET: BiText = {
  zh: `# 查看实时状态与能力
$ mm3a-cli status --json
{
  "device": { "model": "MD-SP-007", "firmware": "v2-full", "transport": "usb" },
  "audio": { "input": "usb", "sample_rate_hz": 96000, "volume_db": -16.9 },
  "capabilities": { "peq_bands": 18, "os_volume_keys": true }
}

# 一键切到 USB 并启用监听平直
$ mm3a-cli input set usb && mm3a-cli eq preset monitor`,
  en: `# Inspect live speaker status and capabilities
$ mm3a-cli status --json
{
  "device": { "model": "MD-SP-007", "firmware": "v2-full", "transport": "usb" },
  "audio": { "input": "usb", "sample_rate_hz": 96000, "volume_db": -16.9 },
  "capabilities": { "peq_bands": 18, "os_volume_keys": true }
}

# Switch to USB input and apply Monitor Flat
$ mm3a-cli input set usb && mm3a-cli eq preset monitor`,
};

export type FirmwareTrackId = 'stock-125' | 'v2-lite' | 'v2-full' | 'v2-debug';

export interface FirmwareTrackMeta {
  id: FirmwareTrackId;
  name: BiText;
  badge?: BiText;
  tagline: BiText;
  points: readonly BiText[];
  flashPolicy: BiText;
}

export const FIRMWARE_TRACKS: readonly FirmwareTrackMeta[] = [
  {
    id: 'stock-125',
    name: { zh: '原厂 1.2.5（免刷）', en: 'Stock 1.2.5' },
    tagline: { zh: '不改固件，装好连上直接用', en: 'Zero flashing, ready now' },
    points: [
      { zh: '8 段实时曲线与 AutoEQ', en: '8-band curve & AutoEQ' },
      { zh: '社区无损试听与只读 AI', en: 'Lossless Hub & read-only AI' },
      { zh: '蓝牙系统音量与提示音静音', en: 'BT OS keys & chime mute' },
    ],
    flashPolicy: {
      zh: '自动保护内置存储：原厂 USB 模式下拦截连续拖拽，蓝牙模式与 8 段调音开箱即用。',
      en: 'Protects onboard storage by blocking continuous drags on stock USB; Bluetooth & 8-band EQ work out of the box.',
    },
  },
  {
    id: 'v2-lite',
    name: { zh: 'v2-lite 轻量版', en: 'v2-lite' },
    tagline: { zh: '修好爆音、断联与 USB 音量', en: 'Pop-free & USB OS keys' },
    points: [
      { zh: '切源防爆音与快切无缝衔接', en: 'Pop-free & seamless fast switch' },
      { zh: '0–100（0.5 dB）音量与系统双向同步', en: '0–100 (0.5 dB) vol & OS sync' },
      { zh: '双模声道互换开机保持', en: 'Persistent L/R swap' },
    ],
    flashPolicy: {
      zh: '音量与 8 段试听（含实时直通对比）全程在内存中即时生效，支持 macOS / Windows / Linux USB 音量与静音双向同步，随时一键清洗回滚原厂 1.2.5。',
      en: 'Volume and 8-band previews (with live Bypass A/B) run in memory with macOS / Windows / Linux bidirectional USB audio sync and 1-click clean rollback to stock 1.2.5.',
    },
  },
  {
    id: 'v2-full',
    name: { zh: 'v2-full 旗舰版', en: 'v2-full' },
    badge: { zh: '推荐', en: 'Recommended' },
    tagline: { zh: '解锁全部专业调音与硬件精控', en: 'Full pro EQ & hardware control' },
    points: [
      { zh: '原生 18 段与实时直通', en: '18-band PEQ & Bypass' },
      { zh: '0.5 dB 音量 · 系统同步 · 0.05 dB 平衡', en: '0.5 dB vol · OS sync · 0.05 dB bal' },
      { zh: '5 路快切稳连与面板调光', en: '5-input handoff & LED dim' },
    ],
    flashPolicy: {
      zh: '试听留存内存，确认保存才写入一次；回滚原厂前自动清洗自定义调音防爆音。',
      en: 'Previews stay in memory and write only on Save; auto-cleans custom tuning before rolling back to stock.',
    },
  },
  {
    id: 'v2-debug',
    name: { zh: 'v2-debug 调试版', en: 'v2-debug' },
    tagline: { zh: '面向硬件开发者的进阶调试版', en: 'For hardware developers' },
    points: [
      { zh: '包含 v2-full 全部功能', en: 'Everything in v2-full' },
      { zh: '免拆机查看运行日志', en: 'Non-invasive runtime logs' },
      { zh: '实时观测功放工作状态', en: 'Live amplifier telemetry' },
    ],
    flashPolicy: {
      zh: '完整保留内存试听与高音分频保护，普通听音用户选择 v2-full 即可。',
      en: 'Keeps all memory and tweeter safeguards intact; everyday listeners should pick v2-full.',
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
    title: { zh: '纯蓝牙无线更新', en: 'Pure Bluetooth Wireless' },
    detail: {
      zh: '向导自动提醒保持交流供电并拔掉 USB-C 线，全程无线传输。',
      en: 'Wizard checks steady AC power and reminds you to unplug USB-C first.',
    },
  },
  {
    step: '02',
    title: { zh: '一键获取校验基线', en: 'Verified 1-Click Baseline' },
    detail: {
      zh: '匿名从官方源获取 1.2.5 基线并完成 SHA-256 校验，全版经离线模拟验证。',
      en: 'Anonymously fetches & SHA-256 verifies official 1.2.5 with offline simulation checks.',
    },
  },
  {
    step: '03',
    title: { zh: '随时安全回滚原厂', en: 'Clean Stock Rollback' },
    detail: {
      zh: '一键清洗自定义调音并回滚 1.2.5；v2 内置重启护栏，更新完自动重启。',
      en: 'Auto-cleans tuning before rolling back to 1.2.5; v2 adds automatic reboot guard.',
    },
  },
];

export interface OtaRiskNotice {
  title: BiText;
  body: BiText;
  precautions: BiText;
}

export const OTA_RISK_NOTICE: OtaRiskNotice = {
  title: {
    zh: '刷写风险与免责提示',
    en: 'Flashing Risk & Disclaimer',
  },
  body: {
    zh: '自定义 v2（v2-lite / v2-full / v2-debug）为社区开源非官方修改固件，与水月雨（MOONDROP）官方无关；不刷机亦可正常使用原厂 1.2.5。固件刷写存在固有硬件风险：途中突然断电、蓝牙断开、关闭或切后台应用以及硬件个体差异，均可能导致设备无法正常启动并可能影响官方保修，请知悉并自行承担刷写风险。',
    en: 'Custom v2 firmware (v2-lite / v2-full / v2-debug) is an unofficial, open-source community modification unrelated to MOONDROP; Studio works out of the box with stock 1.2.5 without flashing. Firmware flashing carries inherent hardware risk: sudden AC power loss, Bluetooth drops, closing or backgrounding the app mid-transfer, or hardware variance may cause boot failure and may affect official manufacturer warranty. You flash at your own risk.',
  },
  precautions: {
    zh: '安全前提：全程保持稳定交流供电、先拔除 USB-C 数据线、保持音箱靠近设备并维持蓝牙连接，完成前请勿关闭应用或休眠设备。首次从原厂 1.2.5 升级后若停留在蓝灯常亮待机（短按无效），长按音箱旋钮 2–3 秒即可进入新固件。设备可正常开机且蓝牙可达时，随时可刷回官方原厂 1.2.5。',
    en: 'Safe-flashing precautions: keep stable AC power, unplug USB-C before flashing, stay close over Bluetooth, and do not close the app or sleep the device until completion. If the speaker stays solid blue after the first upgrade from stock 1.2.5, hold the knob for 2–3 seconds to boot into the new firmware. Official stock 1.2.5 can be flashed back anytime while the speaker is bootable and reachable over Bluetooth.',
  },
};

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
      zh: '官方手机 App 与网页版适合偶尔调整基础参数。MM3A Studio 提供原生常驻桌面三窗（主控台、菜单栏小窗与可选桌面伙伴）与全局快捷键，离线可用；支持蓝牙与 USB 双模协同、社区无损试听（退出自动还原）与只读 AI 顾问，并可通过可选 v2 固件解锁 18 段 PEQ、USB 键盘音量键、五路直切防爆音与 0.05 dB 声道平衡。',
      en: 'The official mobile app and web portal cover basic one-off adjustments. MM3A Studio adds a native three-window desktop workspace with global hotkeys and offline support, dual USB + Bluetooth sync, lossless community auditioning, a read-only AI advisor, and optional v2 firmware unlocking 18-band PEQ, USB keyboard volume keys, pop-free 5-input switching, and 0.05 dB balance.',
    },
  },
  {
    id: 'ota-blue-led',
    question: {
      zh: '无线升级到 100% 后音箱蓝灯常亮或自动关机怎么办？',
      en: 'What if the speaker stays solid blue or powers off after a wireless update reaches 100%?',
    },
    answer: {
      zh: '首次从原厂 1.2.5 升级到 100% 后，音箱可能会断开蓝牙并停留在蓝灯常亮待机或自动关机，属于正常收尾现象并非损坏（此时短按旋钮无效）。无需拔插电源或反复重刷，直接长按音箱旋钮 2–3 秒重新开机即可进入新固件（若仍无反应可断电 5 秒后重新通电）。升级到 v2 系列固件后已内置重启护栏，后续升级不再出现此现象。',
      en: 'After the first upgrade from stock 1.2.5 reaches 100%, the speaker may disconnect Bluetooth and pause on a solid blue light or power off—this is harmless and not a defect (short presses will not wake it). Without unplugging power or reflashing, hold the speaker knob for 2–3 seconds to boot cleanly into the new firmware (or unplug power for 5 seconds if needed). Once on v2, a built-in reboot guard prevents this on future updates.',
    },
  },
  {
    id: 'auto-sleep-standby',
    question: {
      zh: '无信号自动休眠和常亮待机怎么选？小音量时开头会漏音吗？',
      en: 'Should I choose auto-sleep or always-on standby, and what about low-volume wakeups?',
    },
    answer: {
      zh: '原厂 1.2.5 固定约 19 分钟无信号自动待机，不支持关闭；v2-lite 默认保持常亮待机（关闭无信号自动休眠）；v2-full 可在「设备 → 电源与休眠」自由开关无信号自动休眠或自定义超时时长。若你习惯极小音量听歌，且在自动休眠唤醒瞬间感觉第一拍声音偏轻或被吞掉，建议切换为常亮待机，或适当提高播放器音量后再用音箱旋钮压低听感音量。',
      en: 'Stock 1.2.5 uses a fixed ~19-minute no-signal standby that cannot be disabled. v2-lite keeps always-on standby (idle sleep off), while v2-full lets you toggle no-signal auto-sleep or set a custom timeout under Device → Power & Sleep. If you listen at very low levels and notice clipped first syllables when waking from standby, switch to always-on standby—or raise your playback volume slightly and turn down the speaker knob instead.',
    },
  },
  {
    id: 'game-mode-ldac',
    question: {
      zh: '蓝牙游戏低延迟和 Sony LDAC 有什么区别？能同时用吗？',
      en: 'How do Bluetooth game low-latency mode and Sony LDAC differ?',
    },
    answer: {
      zh: 'Sony LDAC 专注音乐高码率传输（最高 96 kHz）；游戏低延迟模式（需 v2-full）则用于打游戏或看视频，可将蓝牙延迟从常规约 280 ms 降至约 60 ms（SBC）或 80 ms（AAC）。若开启实验性的蓝牙一拖二多点连接，系统会自动关闭 Sony LDAC 并回退到 AAC / SBC 以保证双设备连接稳定。MM3A 硬件支持的是 Sony LDAC，不虚标其他音频编码。',
      en: 'Sony LDAC prioritizes high-bitrate music playback up to 96 kHz, while Game Low-Latency mode (on v2-full) cuts Bluetooth delay from roughly 280 ms to about 60 ms (SBC) or 80 ms (AAC) for gaming and video. When enabling the experimental Bluetooth Multipoint toggle, Sony LDAC is automatically turned off in favor of AAC / SBC for rock-solid dual-device stability. MM3A hardware supports Sony LDAC—with zero fake codec switches.',
    },
  },
  {
    id: 'zero-flash',
    question: {
      zh: '不刷固件也能直接用吗？有哪些功能开箱可用？',
      en: 'Can I use MM3A Studio without flashing custom firmware?',
    },
    answer: {
      zh: '可以。装好连上音箱即可使用原厂 8 段实时曲线、一键 AutoEQ、桌面端房间校准、水月雨社区无损试听、只读 AI 声学顾问、提示音静音与 Sony LDAC；原厂蓝牙模式下系统音量键和临时左右声道互换也直接可用，同时自动保护音箱内置存储寿命。',
      en: 'Yes. On stock 1.2.5 you immediately get 8-band live curves, AutoEQ, desktop room calibration, lossless MOONDROP Hub auditioning, read-only AI advice, chime mute, and Sony LDAC, plus OS volume keys and temporary L/R swap over Bluetooth with automatic onboard memory protection.',
    },
  },
  {
    id: 'flash-guard',
    question: {
      zh: '为什么停留在原厂固件时，USB 模式下不能拖动软件音量条？',
      en: 'Why is software volume dragging blocked in USB mode on stock 1.2.5 firmware?',
    },
    answer: {
      zh: '原厂 1.2.5 在蓝牙模式下可直接用系统音量键调音；只有在 USB 有线模式下，软件改音量会直接写入不可更换的内置存储芯片。因此 MM3A Studio 在原厂 USB 模式下会自动拦截连续拖动。升级到 v2-lite 或 v2-full 后，USB 音量调节全程在内存中实时生效，即可放心使用键盘音量键与应用滑块。',
      en: 'On stock 1.2.5, OS volume keys work over Bluetooth, while USB volume changes write directly to non-replaceable onboard storage. MM3A Studio blocks continuous drags in stock USB mode to protect your speaker. Upgrading to v2-lite or v2-full moves USB volume into memory so keyboard keys and sliders work smoothly.',
    },
  },
  {
    id: 'same-track-reflash',
    question: {
      zh: '已经刷了 v2 固件（但音量仍是 16 档），可以直接覆盖重刷同版本轨道吗？',
      en: 'Already on v2 (still showing 16-step volume)—can I reflash the same track to update?',
    },
    answer: {
      zh: '可以。升级向导会自动识别旧版 v2 固件并提示可升级。直接重新生成并覆盖刷入新版同轨道（如 v2-full → v2-full），即可解锁 0–100 精细音量（0.5 dB/格）与最新防爆音修复，也适用于修改静音提示音包等合成选项。若已更新到最新版，日常使用无需重复刷写。',
      en: 'Yes. The update wizard automatically detects earlier v2 builds and highlights that a newer build is available. Simply rebuild and flash the same track (e.g. v2-full → v2-full) to unlock 0–100 fine volume (0.5 dB/step) and the latest anti-pop fixes, or to change baked-in options like the silent prompt pack. Once up to date, no reflash is needed for everyday use.',
    },
  },
  {
    id: 'ble-ota-usb',
    question: {
      zh: '纯蓝牙无线升级和回滚原厂安全吗？为什么必须拔掉 USB-C 线？',
      en: 'Are wireless updates and stock rollbacks safe, and why unplug USB-C first?',
    },
    answer: {
      zh: '每版固件发布前均通过全自动离线模拟验证，并支持在设备可正常开机且蓝牙可达时自动获取官方 1.2.5 回滚（回滚前自动清洗自定义调音）。但任何固件刷写都存在固有风险：由于写入期间音箱仅保留蓝牙升级通道，插着 USB-C 线、突然断电、蓝牙中断或中途关闭应用都可能导致无法启动。向导会提醒在稳定交流供电下先拔掉 USB-C 线，请保持设备靠近并等待完成。',
      en: 'Every firmware build passes automated offline simulation checks before release, and official stock 1.2.5 can be restored anytime while the speaker is bootable and reachable over Bluetooth (with automatic tuning cleanup). Still, all firmware flashing carries inherent risk: only the Bluetooth updater stays active during writes, so leaving USB-C plugged in, losing AC power, dropping Bluetooth, or closing the app mid-transfer may cause boot failure. Keep steady AC power, unplug USB-C first, stay close, and wait until completion.',
    },
  },
  {
    id: 'flash-risk-disclaimer',
    question: {
      zh: '刷入自定义 v2 固件有哪些风险？会影响官方保修吗？',
      en: 'What are the risks of flashing custom v2 firmware, and could it affect warranty?',
    },
    answer: {
      zh: '自定义 v2（v2-lite / v2-full / v2-debug）为社区开源非官方修改固件，与水月雨（MOONDROP）官方无关，且完全可选——不刷机也能直接使用原厂 1.2.5。刷写涉及覆写设备内部存储，突然断电、蓝牙断开、中途关闭/切后台应用或硬件个体差异可能导致设备无法正常启动，并可能影响官方厂商保修，需由用户自行评估并承担风险。刷写前请保持稳定交流供电、拔除 USB-C 线并靠近音箱；若首次从原厂 1.2.5 升级后蓝灯常亮，长按旋钮 2–3 秒即可进入新固件。',
      en: 'Custom v2 firmware (v2-lite / v2-full / v2-debug) is an unofficial, open-source community modification unrelated to MOONDROP and strictly optional—Studio works out of the box on stock 1.2.5. Flashing overwrites onboard storage, so sudden AC power loss, Bluetooth drops, closing/backgrounding the app mid-transfer, or hardware variance may cause boot failure and may affect official manufacturer warranty. Users flash at their own risk. Keep steady AC power, unplug USB-C, and stay close over Bluetooth; if the speaker stays solid blue after the first upgrade from stock 1.2.5, hold the knob for 2–3 seconds to boot cleanly.',
    },
  },
  {
    id: 'no-binary',
    question: {
      zh: '为什么安装包里没有自带官方固件？需要我自己找包吗？',
      en: 'Why are official firmware files not bundled—do I need to find them myself?',
    },
    answer: {
      zh: '为尊重版权并保持开源合规，安装包不内置官方专有固件。无需手动寻找——全 5 端打开升级向导即可一键匿名从水月雨官方源下载 1.2.5 基线、完成 SHA-256 校验并本地合成，离线环境也可在桌面端本地导入。',
      en: 'To respect upstream copyright, installers never bundle proprietary firmware binaries. You never need to hunt for files: open the update wizard on any platform to anonymously fetch and SHA-256 verify the official 1.2.5 baseline locally, with offline import kept on desktop.',
    },
  },
  {
    id: 'newer-official',
    question: {
      zh: '水月雨发布官方新版固件时会不会误打补丁？',
      en: 'What happens if MOONDROP releases a newer official firmware?',
    },
    answer: {
      zh: '不会。自定义固件严格基于已校验的 1.2.5 基线，客户端检测到较新的原厂版本时会自动以原厂安全兼容模式运行，不会向不兼容版本打补丁。',
      en: 'No incompatible patch will ever be applied. Custom v2 builds stay anchored to the verified 1.2.5 baseline, and newer stock versions automatically stay in stock compatibility mode.',
    },
  },
  {
    id: 'privacy',
    question: {
      zh: '我的调音预设、房间测量数据或 AI 对话会上传收集吗？',
      en: 'Are my EQ presets, room measurements, or AI chats ever collected?',
    },
    answer: {
      zh: '不会。软件开源且零统计、零广告、零后台上报，预设与偏好全存本机。只有主动登录水月雨社区或填入自有 AI 接口时才会发起对应请求，且 AI 严格只读。',
      en: 'Never. MM3A Studio is open source with zero analytics, zero ads, and local-first storage. Network traffic occurs only when you sign into MOONDROP Hub or query your own AI endpoint, and AI remains strictly read-only.',
    },
  },
  {
    id: 'release-channels',
    question: {
      zh: '稳定版和预览版有什么区别？怎么选择与切换？',
      en: 'What is the difference between Stable and Preview, and how do I switch?',
    },
    answer: {
      zh: '稳定版（vX.Y.Z）追求长期稳定，由 Homebrew 与 Arch Linux 的 mm3a-studio-bin 默认跟进。预览版（vX.Y.Z-rc.N）提供新版本候选功能提前体验，且与正式版享有同等完整的应用自升级签名、Android 发布签名、SHA-256 校验与 Sigstore 构建溯源证明。当存在更新的预览版时，下载中心会自动出现通道切换开关，桌面端可在「设置 → 应用更新」开启「接收预览版更新」，Arch Linux 可用 mm3a-studio-pre-bin 独立追踪。两条通道严格隔离、互不干扰。',
      en: 'Stable releases (vX.Y.Z) prioritize long-term reliability and are tracked by Homebrew and Arch Linux mm3a-studio-bin. Preview releases (vX.Y.Z-rc.N) offer early access to upcoming candidate features and carry the exact same complete app auto-update signing, Android release signing, SHA-256 checksums, and Sigstore build provenance as stable releases. When a newer preview exists, the download center automatically reveals a channel switcher, desktop users can enable "Receive preview updates" in Settings → Updates, and Arch Linux users can track mm3a-studio-pre-bin separately. Both channels remain strictly isolated.',
    },
  },
  {
    id: 'package-manager-updates',
    question: {
      zh: '通过 Homebrew、AUR、DEB 或 RPM 安装的版本怎么更新？',
      en: 'How do updates work for Homebrew, Pacman/AUR, DEB, or RPM installs?',
    },
    answer: {
      zh: '通过包管理器（Homebrew / Pacman / AUR / DEB / RPM）安装的版本由对应包管理器统一更新（如 brew upgrade --cask mm3a-studio、yay -Syu mm3a-studio-bin 或预览版 mm3a-studio-pre-bin、apt / dnf 升级）；应用内仍会提醒新版本并给出对应升级命令，不原地覆写托管文件。直接安装包（macOS DMG、Windows .exe 与 Linux AppImage）支持应用内验签一键自升级。',
      en: 'Package-manager installs (Homebrew, Pacman/AUR, DEB, and RPM) are updated through their respective package managers (e.g. brew upgrade --cask mm3a-studio, yay -Syu mm3a-studio-bin or mm3a-studio-pre-bin, apt, or dnf). The app still notifies you of new versions with the matching upgrade command and does not overwrite managed files. Direct installers (macOS DMG, Windows .exe, and Linux AppImage) support signature-verified one-click in-app auto-updates.',
    },
  },
  {
    id: 'disclaimer',
    question: {
      zh: '这是水月雨官方出品的软件吗？遇到问题去哪反馈？',
      en: 'Is this an official MOONDROP app, and where can I report issues?',
    },
    answer: {
      zh: '不是。MM3A Studio 是社区独立开发维护的开源免费项目，与水月雨官方无隶属关系。全部源码与发行说明公开托管在 GitHub，欢迎在 Issues 反馈建议。',
      en: 'No. MM3A Studio is an independent, free open-source community project with no affiliation with MOONDROP. Source code and release notes are public on GitHub—open an issue anytime.',
    },
  },
];
