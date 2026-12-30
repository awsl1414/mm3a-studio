import type { SiteLocale, VisitorPlatform } from './site-state.svelte';

export interface BiText {
  zh: string;
  en: string;
}

export function pickText(text: BiText, locale: SiteLocale): string {
  return locale === 'zh-CN' ? text.zh : text.en;
}

export const REPO_URL = 'https://github.com/awsl1414/mm3a-studio';
export const RELEASES_URL = 'https://github.com/awsl1414/mm3a-studio/releases/latest';
export const RELEASES_ALL_URL = 'https://github.com/awsl1414/mm3a-studio/releases';
export const RELEASES_API_URL = 'https://api.github.com/repos/awsl1414/mm3a-studio/releases/latest';
export const DOCS_SPEC_URL =
  'https://github.com/awsl1414/mm3a-studio/blob/main/docs/HARDWARE_PROTOCOL_SPEC.md';
export const DOCS_FEATURE_URL =
  'https://github.com/awsl1414/mm3a-studio/blob/main/docs/FEATURE_TREE.md';

export interface NavLinkItem {
  href: string;
  label: BiText;
}

export const NAV_LINKS: readonly NavLinkItem[] = [
  { href: '#features', label: { zh: '核心特性', en: 'Capabilities' } },
  { href: '#platforms', label: { zh: '多端体验', en: 'Platforms' } },
  { href: '#firmware', label: { zh: '固件对比', en: 'Firmware' } },
  { href: '#download', label: { zh: '立即下载', en: 'Download' } },
  { href: '#faq', label: { zh: '常见问题', en: 'FAQ' } },
];

export interface MetricItem {
  value: string;
  label: BiText;
  detail: BiText;
}

export const HERO_METRICS: readonly MetricItem[] = [
  {
    value: '5 + CLI',
    label: { zh: '全平台原生覆盖', en: 'Native Platforms' },
    detail: {
      zh: 'macOS / Win / Linux / Android / iOS',
      en: 'macOS / Win / Linux / Android / iOS',
    },
  },
  {
    value: '18-Band',
    label: { zh: '120fps 参数均衡', en: '120fps Parametric EQ' },
    detail: { zh: 'HiFi4 对称 PEQ + 0.05 dB 平衡', en: 'HiFi4 symmetric PEQ & 0.05 dB balance' },
  },
  {
    value: 'BLE FF15',
    label: { zh: '安全无线固件升级', en: 'Safe Wireless OTA' },
    detail: { zh: '离线仿真门禁 + 原厂回滚保护', en: 'Offline simulation gate & clean rollback' },
  },
  {
    value: '0 Telemetry',
    label: { zh: '开源透明零遥测', en: 'Open Source, Zero Telemetry' },
    detail: { zh: '本地数据存储，无强制联网', en: 'Local-first storage, no forced cloud' },
  },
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
      zh: 'Sony LDAC · 60/80 ms 游戏模式可选',
      en: 'Sony LDAC · Optional 60/80 ms Game Mode',
    },
    channel: { zh: 'BLE GAIA F23 / USB HID 0x2D', en: 'BLE GAIA F23 / USB HID 0x2D' },
  },
  {
    id: 'usb',
    name: { zh: 'USB DAC', en: 'USB DAC' },
    ledName: { zh: '白灯', en: 'White LED' },
    ledColor: '#f8fafc',
    ledRingLight: true,
    rate: '24-bit / 96 kHz',
    codec: {
      zh: 'UAC 1.0 原生数字直通 · FU2 系统音量键',
      en: 'UAC 1.0 PCM · Native System Volume Keys',
    },
    channel: { zh: 'VID 35D8 / PID 012E · HID 0x4B', en: 'VID 35D8 / PID 012E · HID 0x4B' },
  },
  {
    id: 'aux',
    name: { zh: 'AUX 模拟', en: 'AUX Analog' },
    ledName: { zh: '绿灯', en: 'Green LED' },
    ledColor: '#22c55e',
    rate: '48 kHz ADC',
    codec: { zh: '自动异或补偿 L/R 声道互换', en: 'Auto XOR-compensated L/R channel swap' },
    channel: { zh: 'ACM8625S 主动 2.5 kHz 分频保护', en: 'ACM8625S 2.5 kHz crossover safe' },
  },
  {
    id: 'opt',
    name: { zh: '光纤', en: 'Optical' },
    ledName: { zh: '红灯', en: 'Red LED' },
    ledColor: '#ef4444',
    rate: '24-bit / 96 kHz',
    codec: { zh: 'TOSLINK 电气隔离数字输入', en: 'Galvanically isolated TOSLINK input' },
    channel: { zh: '全 5 路输入支持独立开机默认源', en: 'Supports power-on default input' },
  },
  {
    id: 'coax',
    name: { zh: '同轴', en: 'Coaxial' },
    ledName: { zh: '黄灯', en: 'Amber LED' },
    ledColor: '#eab308',
    rate: '24-bit / 96 kHz',
    codec: { zh: 'S/PDIF 同轴低抖动数字直入', en: 'Low-jitter S/PDIF coaxial digital input' },
    channel: { zh: '单点直切，告别物理旋钮循环盲切', en: 'Direct switch without knob cycling' },
  },
];

export type PlatformTabId = 'macos' | 'ios' | 'android' | 'desktop' | 'cli';

export interface PlatformShowcaseTab {
  id: PlatformTabId;
  label: BiText;
  title: BiText;
  subtitle: BiText;
  highlights: readonly BiText[];
  specs: readonly string[];
  kind: 'macos' | 'ios' | 'android' | 'desktop' | 'cli';
}

export const PLATFORM_TABS: readonly PlatformShowcaseTab[] = [
  {
    id: 'macos',
    label: { zh: 'macOS 桌面端', en: 'macOS Desktop' },
    title: { zh: '三窗口桌面形态与原生液态玻璃', en: 'Three-Window Desktop & Native Liquid Glass' },
    subtitle: {
      zh: '主控台、托盘快捷浮窗与纯透明桌面伙伴窗口独立协作；在 macOS 26/27 上原生接入系统 Liquid Glass 材质，并支持休眠唤醒代际围栏自动重连。',
      en: 'Main Studio, Tray Quick Popover, and a transparent Desktop Mascot work in concert with native macOS 26/27 Liquid Glass and wake-from-sleep reconnect.',
    },
    highlights: [
      {
        zh: '60/40 主控台布局：五路色标切源、主输出音量与快捷声效一屏直达',
        en: '60/40 Studio layout: color-coded 5-input switch, master output, and sound modes at a glance',
      },
      {
        zh: 'v2 恢复 UAC1 Feature Unit ID=2，原生 F10/F11/F12 音量键零辅助功能权限',
        en: 'Restores UAC1 Feature Unit ID=2 on v2 for native macOS volume keys without TCC prompts',
      },
      {
        zh: '独立透明星月·米娅桌宠窗口支持 11 种音频联动姿态，一键切入纯净监听模式',
        en: 'Optional transparent Mia mascot with 11 reactive poses, or one-click Pure Monitor Mode',
      },
    ],
    specs: ['Apple Silicon arm64', 'macOS 14–27', 'USB HID + UAC1 + BLE'],
    kind: 'macos',
  },
  {
    id: 'ios',
    label: { zh: 'iOS 液态玻璃', en: 'iOS Liquid Glass' },
    title: {
      zh: '纯 BLE 零 MFi 认证，原生 iOS 导航体验',
      en: 'Pure BLE, Zero MFi, Native iOS Chrome',
    },
    subtitle: {
      zh: '通过标准 BLE GATT 与 MM3A 建立稳定无线链路，不受 Apple MFi 认证限制；采用原生 UITabBarController 液态玻璃底栏，随时调校 18 段 PEQ 与灯效。',
      en: 'Connects directly over standard BLE GATT without MFi hardware gates, paired with native iOS 26/27 Liquid Glass UITabBar navigation.',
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
        zh: '完整内置 BLE FF15 无线固件升级与回滚向导，移动设备独立完成刷机',
        en: 'Full built-in BLE FF15 wireless OTA wizard and official rollback support',
      },
    ],
    specs: ['iPhone & iPad', 'iOS 17–27', 'Pure BLE GATT'],
    kind: 'ios',
  },
  {
    id: 'android',
    label: { zh: 'Android 17', en: 'Android 17' },
    title: {
      zh: 'BLE 无线 + USB OTG 双通道移动工作台',
      en: 'BLE Wireless + USB OTG Dual-Transport Mobile',
    },
    subtitle: {
      zh: '适配 Android 10–17 Edge-to-Edge 全面屏与 16 KB 内存页规范；日常走蓝牙低功耗控制，插上 USB-C OTG 即可开启有线 HID 高频遥测与调参。',
      en: 'Built for Android 10–17 Edge-to-Edge displays and 16 KB page alignment, pairing effortless BLE control with direct USB-C OTG HID telemetry.',
    },
    highlights: [
      {
        zh: 'BLE GATT 与 USB OTG HID 自动探测切换，无需 Root 权限',
        en: 'Automatic BLE GATT and USB OTG HID transport detection with zero root required',
      },
      {
        zh: '与桌面端共享完整 Rust 核心协议栈与社区云端调音收藏',
        en: 'Shares the exact Rust protocol core and MOONDROP Hub cloud preset library',
      },
      {
        zh: 'ARM64 原生打包并符合 Google Play 16 KB ELF 对齐要求',
        en: 'Native ARM64 APK compliant with Android 16 KB ELF page alignment',
      },
    ],
    specs: ['ARM64 APK', 'Android 10–17', 'BLE + USB OTG HID'],
    kind: 'android',
  },
  {
    id: 'desktop',
    label: { zh: 'Windows & Linux', en: 'Windows & Linux' },
    title: {
      zh: '系统级音频身份门控与 Linux 免 Root 授权',
      en: 'System-Level Audio Identity & Rootless Linux',
    },
    subtitle: {
      zh: 'Windows 采用 WASAPI ContainerId 精确绑定设备身份；Linux 完整支持 PipeWire / ALSA syspath 匹配、BlueZ 蓝牙与一键 udev 非 Root 权限规则。',
      en: 'WASAPI ContainerId identity gating on Windows, paired with PipeWire/ALSA syspath matching, BlueZ BLE, and one-click rootless udev rules on Linux.',
    },
    highlights: [
      {
        zh: 'Windows：x64 安装包、静默托盘驻留、开机自启与全局媒体热键',
        en: 'Windows: x64 installer, silent tray residency, auto-start, and global hotkeys',
      },
      {
        zh: 'Linux：.deb / .rpm / AppImage 自动内置 70-mm3a-studio.rules (35d8:012e)',
        en: 'Linux: .deb, .rpm, and AppImage packages ship 70-mm3a-studio.rules (35d8:012e)',
      },
      {
        zh: 'Wayland 环境支持经 XDG Portal 或调用 mm3a-cli 绑定桌面快捷键',
        en: 'Wayland global shortcut integration via XDG Portal or direct mm3a-cli bindings',
      },
    ],
    specs: ['Windows 10/11 x64', 'Linux DEB / RPM / AppImage', 'WASAPI / PipeWire'],
    kind: 'desktop',
  },
  {
    id: 'cli',
    label: { zh: 'mm3a-cli', en: 'mm3a-cli' },
    title: {
      zh: '稳定 JSON 契约，为脚本与效率工具而生',
      en: 'Stable JSON Contract for Automation & Workflows',
    },
    subtitle: {
      zh: '独立 Rust 命令行工具 mm3a-cli 与单拥有者守护进程 mm3a-daemon，提供版本化 --json 输出，无缝对接 Raycast、Alfred、Stream Deck 与 Shell 自动化。',
      en: 'Standalone Rust CLI (mm3a-cli) and single-owner daemon (mm3a-daemon) with versioned --json output for Raycast, Alfred, Stream Deck, and shell scripts.',
    },
    highlights: [
      {
        zh: '严格遵循 api/cli-json/ 1.0.0 Schema，错误经稳定 code + details 透传',
        en: 'Strictly conforms to api/cli-json/ 1.0.0 schema with structured error codes',
      },
      {
        zh: '经 mm3a-daemon 本地 RPC 复用单设备连接，避免多进程争抢 USB HID',
        en: 'Multiplexes device access via mm3a-daemon RPC to prevent USB HID contention',
      },
      {
        zh: '内置固件离线校验与安全构建子命令，适合开发者与持续集成',
        en: 'Includes offline .fot verification and deterministic firmware build subcommands',
      },
    ],
    specs: ['--json Schema 1.0.0', 'mm3a-daemon RPC', 'Raycast / Stream Deck'],
    kind: 'cli',
  },
];

export const CLI_SNIPPET = `# 查询实时硬件状态与固件能力位图
$ mm3a-cli status --json
{
  "schema_version": "1.0.0",
  "device": { "model": "MD-SP-007", "firmware": "v2-full", "transport": "usb-hid" },
  "audio": { "input": "usb", "sample_rate_hz": 96000, "volume_step": 10, "volume_db": -16.9 },
  "capabilities": { "peq_bands": 18, "uac_fu2": true, "volatile_volume": true }
}

# 一键直切 USB DAC 并切换监听平直声效
$ mm3a-cli input set usb && mm3a-cli eq preset monitor`;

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
      en: 'Zero-flash out of the box with Flash protection',
    },
    description: {
      zh: '无需修改硬件固件，连接即可使用原厂 8 段 PEQ、蓝牙 GAIA 声道互换（F30）、永久静音提示音（F14）、Sony LDAC（F16）与远程关机，同时主动拦截高频 HID 0x23 写盘操作。',
      en: 'Works immediately without flashing: 8-band PEQ, BLE GAIA L/R swap (F30), persistent mute prompt (F14), Sony LDAC (F16), and active blocking of Flash-wearing HID 0x23 drags.',
    },
    flashPolicy: {
      zh: '自动封锁高频 HID 0x23 音量拖动，保护不可更换的 16 Mbit SPI NOR Flash',
      en: 'Blocks high-frequency HID 0x23 volume writes to protect the 16 Mbit SPI NOR Flash',
    },
  },
  {
    id: 'v2-lite',
    name: { zh: 'v2-lite', en: 'v2-lite' },
    tagline: {
      zh: '轻量核心增强：系统音量键 + 五路直切',
      en: 'Essential upgrade: native volume keys & 5-input switch',
    },
    description: {
      zh: '仅包含最稳健的核心补丁：13 字节原地恢复 UAC1 Feature Unit ID=2（原生系统音量键零磨损）、USB/BLE 五路输入源直切、静态禁用无信号休眠，以及 Module D OTA 防蓝灯重启保护。',
      en: 'Minimal, high-confidence patch set: 13-byte in-place UAC1 Feature Unit ID=2 restore for native OS volume keys, 5-input USB/BLE switching, no-idle sleep, and Module D OTA reboot guard.',
    },
    flashPolicy: {
      zh: 'UAC1 FU2 易失音量（cm_sync=0）+ 修复 HID 0x23 仅写 RAM，零额外擦写',
      en: 'Volatile UAC1 FU2 volume (cm_sync=0) and RAM-only HID 0x23 with zero extra Flash wear',
    },
  },
  {
    id: 'v2-full',
    name: { zh: 'v2-full', en: 'v2-full' },
    badge: { zh: '推荐', en: 'Recommended' },
    tagline: {
      zh: '完全体声学工作台：18 段 PEQ + 全维度硬件控制',
      en: 'Complete studio unlock: 18-band PEQ & full hardware control',
    },
    description: {
      zh: '原生解锁对称 18 段 PEQ、0.05 dB 演播室级左右平衡、易失全局主音量、WS2812B 24-bit RGB 调光与夜间熄屏、动态自定义休眠超时、真 60/80 ms 蓝牙低延迟游戏模式与 Guard v2 全模式 BLE 后台放行。',
      en: 'Unlocks native symmetric 18-band PEQ, 0.05 dB studio L/R balance, volatile master volume, 24-bit WS2812B RGB & blackout, custom auto-sleep timeout, 60/80 ms BT low-latency mode, and Guard v2 background BLE.',
    },
    flashPolicy: {
      zh: '调音编辑期 100% 驻留 RAM，仅在用户显式点击保存（0x01 / 0x04）时刷盘一次',
      en: '100% RAM-resident during EQ editing; flushes to NVRAM only on explicit save (0x01 / 0x04)',
    },
  },
  {
    id: 'v2-debug',
    name: { zh: 'v2-debug', en: 'v2-debug' },
    tagline: {
      zh: '受控硬件诊断：双 ACM8625S 观测与环形日志',
      en: 'Controlled hardware diagnostics & dual ACM8625S inspection',
    },
    description: {
      zh: '在 v2-full 基础上为声学开发者开放受控诊断面板：免拆机读取固件环形日志、观测实时硬件遥测内存，并在 2.5 kHz 分频护栏下执行双 ACM8625S I2C 寄存器只读/受控校验。',
      en: 'Extends v2-full for acoustic developers with firmware ring-buffer logs, live telemetry snapshots, and crossover-guarded dual ACM8625S I2C register diagnostics.',
    },
    flashPolicy: {
      zh: '保持 v2-full 全部存储保护与分频安全护栏，需用户本地基线镜像自行编译构建',
      en: 'Preserves all v2-full Flash and crossover guards; built locally from user-supplied baseline',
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
      zh: '原生系统音量键 & 易失硬件主音量',
      en: 'Native OS volume keys & volatile master volume',
    },
    status: {
      'stock-125': {
        level: 'no',
        label: { zh: '禁用 0x23 防磨损', en: '0x23 blocked (Flash guard)' },
      },
      'v2-lite': { level: 'yes', label: { zh: 'UAC1 FU2 零磨损', en: 'UAC1 FU2 zero wear' } },
      'v2-full': {
        level: 'yes',
        label: { zh: 'UAC1 + 跨输入 0x24/F31', en: 'UAC1 + cross-input' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: 'UAC1 + 跨输入 0x24/F31', en: 'UAC1 + cross-input' },
      },
    },
  },
  {
    feature: { zh: '自定义参数均衡 (PEQ) 与编辑期零磨损', en: 'Custom PEQ & RAM-only editing' },
    status: {
      'stock-125': { level: 'partial', label: { zh: '8 段 (含防爆音)', en: '8-band (ducked)' } },
      'v2-lite': { level: 'yes', label: { zh: '8 段零磨损', en: '8-band RAM edit' } },
      'v2-full': { level: 'yes', label: { zh: '原生对称 18 段', en: 'Native 18-band' } },
      'v2-debug': { level: 'yes', label: { zh: '原生对称 18 段', en: 'Native 18-band' } },
    },
  },
  {
    feature: {
      zh: '分频安全 L/R 声道互换 & 0.05 dB 平衡',
      en: 'Crossover-safe L/R swap & 0.05 dB balance',
    },
    status: {
      'stock-125': { level: 'partial', label: { zh: 'BLE F30 临时互换', en: 'BLE F30 RAM swap' } },
      'v2-lite': { level: 'partial', label: { zh: 'USB + BLE 互换', en: 'USB + BLE swap' } },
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
        label: { zh: '仅关机定时 0x2E', en: 'Shutdown timer only' },
      },
      'v2-lite': { level: 'partial', label: { zh: '静态禁用待机', en: 'Static no-idle' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '实时开关 + 自定义秒数', en: 'Dynamic + custom timer' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '实时开关 + 自定义秒数', en: 'Dynamic + custom timer' },
      },
    },
  },
  {
    feature: {
      zh: 'WS2812B 24-bit RGB 调光与夜间全黑',
      en: 'WS2812B 24-bit RGB dimming & blackout',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '仅基础开关', en: 'On/off toggle only' } },
      'v2-lite': { level: 'no', label: { zh: '仅基础开关', en: 'On/off toggle only' } },
      'v2-full': {
        level: 'yes',
        label: { zh: '0–255 调光 / RGB / 律动', en: '0–255 / RGB / VU sync' },
      },
      'v2-debug': {
        level: 'yes',
        label: { zh: '0–255 调光 / RGB / 律动', en: '0–255 / RGB / VU sync' },
      },
    },
  },
  {
    feature: {
      zh: '60/80 ms 蓝牙低延迟 & 硬件 VU 遥测',
      en: '60/80 ms BT low latency & hardware VU',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '280 ms 常规延迟', en: '280 ms standard' } },
      'v2-lite': { level: 'no', label: { zh: '280 ms 常规延迟', en: '280 ms standard' } },
      'v2-full': { level: 'yes', label: { zh: '60/80 ms + 实时 VU', en: '60/80 ms + live VU' } },
      'v2-debug': { level: 'yes', label: { zh: '60/80 ms + 实时 VU', en: '60/80 ms + live VU' } },
    },
  },
  {
    feature: {
      zh: '免拆机双 ACM8625S 诊断与环形日志',
      en: 'Non-invasive dual ACM8625S diagnostics',
    },
    status: {
      'stock-125': { level: 'no', label: { zh: '不支持', en: 'Unavailable' } },
      'v2-lite': { level: 'no', label: { zh: '不支持', en: 'Unavailable' } },
      'v2-full': { level: 'no', label: { zh: '仅基础遥测', en: 'Telemetry only' } },
      'v2-debug': {
        level: 'labs',
        label: { zh: '受控 I2C + 环形日志', en: 'Guarded I2C + ring log' },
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
    title: { zh: '基线镜像与离线仿真双门禁', en: 'Baseline Verification & Offline Simulation' },
    detail: {
      zh: '严格校验 857,088 B 精确体积、FOT\\0 头、Boot Tag QUEN 与 ROM Product ID 0xC6A3A868（自动拦截误标固件），每版补丁均经 Unicorn RV32IMC 7/7 离线仿真回归。',
      en: 'Strictly verifies exact 857,088 B size, FOT\\0 header, QUEN boot tag, and ROM Product ID 0xC6A3A868, backed by 7/7 Unicorn RV32IMC offline simulation tests.',
    },
  },
  {
    step: '02',
    title: { zh: '纯蓝牙无线通道，严禁 USB 刷机', en: 'Pure BLE FF15 Only — Unplug USB-C' },
    detail: {
      zh: '因为 XCOD 采用单 Bank 原地覆写，升级前必须切至稳定蓝牙模式、保持交流供电并物理拔除 USB-C 数据线，使用默认 token 0xFFFFFFFF 全新会话写入。',
      en: 'Because XCOD is overwritten in-place on a single bank, switch to stable Bluetooth mode, ensure steady AC power, and unplug USB-C before starting a clean BLE FF15 session.',
    },
  },
  {
    step: '03',
    title: { zh: '提交后强制保连 ≥ 5 秒并支持回滚', en: '≥ 5 s Post-Commit Hold & Clean Rollback' },
    detail: {
      zh: '收到固件提交确认帧 90 8B FF 后，向导强制保持 BLE 连接不少于 5 秒以避开重启前断连死锁；随时可使用本地原厂 1.2.5 基线包一键无损回滚。',
      en: 'After receiving commit acknowledgement 90 8B FF, the wizard holds BLE open for at least 5 seconds to prevent blue-LED stalls, and supports clean rollback to official 1.2.5 anytime.',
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
      zh: 'USB HID 0x4B · UAC1 FU2 · BLE GATT',
      en: 'USB HID 0x4B · UAC1 FU2 · BLE GATT',
    },
    actionLabel: { zh: '下载 macOS DMG', en: 'Download macOS DMG' },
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
      zh: 'WASAPI ContainerId · USB HID · BLE',
      en: 'WASAPI ContainerId · USB HID · BLE',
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
    transport: { zh: 'PipeWire / ALSA · hidraw + udev', en: 'PipeWire / ALSA · hidraw + udev' },
    actionLabel: { zh: '下载 Linux 安装包', en: 'Download Linux Package' },
    secondaryNote: {
      zh: 'DEB/RPM 自动部署 70-mm3a-studio.rules 免 Root 权限',
      en: 'Packages auto-install 70-mm3a-studio.rules',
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
    transport: { zh: 'BLE GATT + USB-C OTG HID 双通道', en: 'BLE GATT + USB-C OTG HID' },
    actionLabel: { zh: '下载 Android APK', en: 'Download Android APK' },
    secondaryNote: {
      zh: '免 Root 支持蓝牙调音、社区与 USB OTG 直连',
      en: 'Rootless BLE control, community & USB OTG',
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
      zh: 'iOS 17–27 · 原生 UITabBarController',
      en: 'iOS 17–27 · Native UITabBarController',
    },
    transport: {
      zh: '纯 BLE GATT 无线直连（无需 MFi 认证）',
      en: 'Pure BLE GATT (Zero MFi Required)',
    },
    actionLabel: { zh: '获取 iOS 发行包', en: 'Get iOS Release' },
    secondaryHref: `${REPO_URL}/blob/main/packaging/README.md`,
    secondaryLabel: { zh: '安装指南', en: 'Setup Guide' },
    secondaryNote: {
      zh: '完整支持 18 段 PEQ、MOONDROP 社区与 BLE OTA',
      en: 'Full 18-band PEQ, Hub sync & BLE OTA',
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
      zh: '单拥有者本地 RPC · 脚本与热键集成',
      en: 'Single-owner local RPC · Scriptable',
    },
    actionLabel: { zh: '下载 CLI 发行包', en: 'Download CLI Binaries' },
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

export const CLI_INSTALL_SNIPPET = `# 从源码安装独立 CLI 与本地守护进程（需 Rust 1.85+）
cargo install --git https://github.com/awsl1414/mm3a-studio mm3a-cli mm3a-daemon

# Linux 非安装包环境一键配置 USB HID 权限 (35d8:012e)
make install-udev`;

export const SHA256_VERIFY_SNIPPET = `# macOS / Linux 校验安装包完整性
shasum -a 256 MM3A-Studio-*.dmg`;

export interface FaqItem {
  id: string;
  question: BiText;
  answer: BiText;
}

export const FAQ_ITEMS: readonly FaqItem[] = [
  {
    id: 'flash-guard',
    question: {
      zh: '为什么在原厂 1.2.5 固件上禁用软件连续拖动音量？',
      en: 'Why is continuous software volume dragging blocked on official 1.2.5 firmware?',
    },
    answer: {
      zh: 'MM3A 主控 BT8961B 内置 16 Mbit SPI NOR Flash 且不可更换。原厂 1.2.5 的 USB HID 0x23 (PRE_GAIN) 每次写入都会直接擦写 Flash 扇区，高频拖动音量滑块会快速消耗存储寿命。MM3A Studio 在原厂轨道下主动拦截该操作，升级至 v2-lite 或 v2-full 后则会解锁零磨损的 UAC1 系统原生音量键与易失硬件主音量。',
      en: 'The BT8961B SoC uses a non-replaceable 16 Mbit SPI NOR Flash. On official 1.2.5, every USB HID 0x23 write commits straight to Flash. MM3A Studio blocks continuous dragging on stock firmware, and upgrading to v2-lite or v2-full unlocks zero-wear UAC1 OS volume keys and volatile RAM master volume.',
    },
  },
  {
    id: 'ble-ota-usb',
    question: {
      zh: '为什么 BLE 无线固件升级前必须拔掉 USB-C 数据线？',
      en: 'Why must I unplug the USB-C cable before running BLE OTA firmware updates?',
    },
    answer: {
      zh: 'MM3A 的程序区（XCOD）采用单 Bank 原地覆写，而片上锁定到 RAM 的升级代码仅包含 BLE 路径，不包含 USB 协议栈。如果在擦写期间插入 USB-C 并触发未锁定的 USB 代码中断，可能导致无法自救的硬砖。因此软件严格禁用有线刷机，并要求在纯蓝牙供电稳定状态下完成 BLE FF15 无线升级，提交确认后保持连接至少 5 秒。',
      en: 'MM3A overwrites its XCOD program partition in-place on a single bank, and the RAM-locked FOTA routine only covers BLE—not the USB stack. USB activity during erase/write can trigger uncached XIP faults. Therefore wired flashing is strictly disabled, and upgrades run exclusively over BLE FF15 with USB-C unplugged and a ≥ 5 second post-commit hold.',
    },
  },
  {
    id: 'no-binary',
    question: {
      zh: '为什么仓库和安装包里不直接附带官方固件文件？',
      en: 'Why are official firmware binaries not bundled in the repository or installers?',
    },
    answer: {
      zh: '为尊重上游版权与固件完整边界，MM3A Studio 绝不分发任何官方专有二进制（*.fot / *.bin）。自定义固件 v2 通过声明式补丁引擎在您的本机离线生成：只需导入官方原厂 MM3A-1.2.5.fot 基线镜像，软件会自动核验精确体积（857,088 B）与 ROM Product ID（0xC6A3A868）后再本地合成。',
      en: 'To respect upstream copyright, MM3A Studio never redistributes proprietary firmware binaries (*.fot / *.bin). Custom v2 images are built offline on your machine from your own official MM3A-1.2.5.fot baseline after strict 857,088 B size and 0xC6A3A868 ROM Product ID verification.',
    },
  },
  {
    id: 'privacy',
    question: {
      zh: '我的调音配置、房间校准曲线或 AI 对话会上传到第三方服务器吗？',
      en: 'Are my EQ presets, room measurements, or AI chats uploaded anywhere?',
    },
    answer: {
      zh: '软件本身零内置遥测、零统计埋点，本地偏好与预设全部保存在本机 SQLite 存储中。仅当您主动登录水月雨社区账号（hub.moondroplab.tech）同步调音，或主动配置自定义 AI 接口（OpenAI / Claude / Gemini）发起听感咨询时，才会向您指定的端点发起请求；AI 助手严格保持只读，不会自动改写硬件参数。',
      en: 'MM3A Studio includes zero telemetry or analytics; preferences and presets stay in local SQLite storage. Network requests occur only when you explicitly sign into MOONDROP Hub (hub.moondroplab.tech) or send a query to your own configured AI provider (OpenAI, Claude, or Gemini). The AI assistant is strictly read-only.',
    },
  },
  {
    id: 'hardware-scope',
    question: {
      zh: '支持哪些硬件型号？原厂不刷机能用多少功能？',
      en: 'Which speaker models are supported, and what works without flashing?',
    },
    answer: {
      zh: '本工具专攻水月雨 MOONDROP MM3A（型号 MD-SP-007，USB VID 0x35D8 / PID 0x012E）。即使完全不刷机停留在原厂 1.2.5，您依然可以开箱使用 8 段自定义 PEQ 与防爆音保护、蓝牙 GAIA 声道互换、永久提示音静音、Sony LDAC 开关、房间麦克风校准与官方社区调音库。',
      en: 'Built specifically for MOONDROP MM3A (MD-SP-007, USB VID 0x35D8 / PID 0x012E). Without flashing (on stock 1.2.5), you still get 8-band PEQ with anti-pop ducking, BLE L/R swap, persistent prompt mute, Sony LDAC toggle, room sweep calibration, and MOONDROP Hub community presets.',
    },
  },
  {
    id: 'disclaimer',
    question: {
      zh: '这是水月雨官方软件吗？遇到问题如何反馈？',
      en: 'Is this an official MOONDROP product, and how do I report issues?',
    },
    answer: {
      zh: '不是。MM3A Studio 是由社区独立发起与维护的开源项目，与水月雨（MOONDROP）无任何商业或官方隶属关系。所有协议研究文档、离线仿真测试套件与完整源代码均公开托管在 GitHub，欢迎在 Issues 提交真机日志或参与贡献。',
      en: 'No. MM3A Studio is an independent open-source community project with no affiliation with MOONDROP. All protocol documentation, offline simulation suites, and source code are hosted openly on GitHub Issues & PRs.',
    },
  },
];
