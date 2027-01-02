import type { BiText } from './site-data';

export type FullTrackId = 'official' | 'studio-stock' | 'v2-lite' | 'v2-full' | 'v2-debug';
export type FullCellTone = 'none' | 'muted' | 'check' | 'accent' | 'labs';

export interface FullTrackMeta {
  id: FullTrackId;
  shortTitle: BiText;
  title: BiText;
  subtitle: BiText;
  badge?: BiText;
  highlighted?: boolean;
  flashNote: BiText;
}

export interface FullCompareCell {
  tone: FullCellTone;
  text: BiText;
}

export interface FullCompareRow {
  id: string;
  label: BiText;
  hint?: BiText;
  cells: Record<FullTrackId, FullCompareCell>;
}

export type CompareCategoryId = 'platforms' | 'acoustics' | 'hardware' | 'community' | 'safety';

export interface FullCompareCategory {
  id: CompareCategoryId;
  anchor: string;
  navLabel: BiText;
  title: BiText;
  subtitle: BiText;
  dimensionTag: BiText;
  rows: readonly FullCompareRow[];
}

export const FULL_TRACKS: readonly FullTrackMeta[] = [
  {
    id: 'official',
    shortTitle: { zh: '原厂基准', en: 'Official' },
    title: { zh: '原厂 App / 网页版 + 原厂固件', en: 'Official App / Web + Stock' },
    subtitle: { zh: '手机 App + 浏览器网页版', en: 'Mobile app + Web browser' },
    flashNote: { zh: '原厂 1.2.5 出厂状态', en: 'Stock 1.2.5 out of box' },
  },
  {
    id: 'studio-stock',
    shortTitle: { zh: '免刷机版', en: 'Zero-Flash' },
    title: { zh: 'Studio + 原厂（免刷机）', en: 'Studio + Stock FW' },
    subtitle: { zh: '不改固件，装好即用', en: 'Zero-flash out of box' },
    flashNote: { zh: '免刷机 · 自动防存储损耗', en: 'No flash · wear guard' },
  },
  {
    id: 'v2-lite',
    shortTitle: { zh: 'v2-lite', en: 'v2-lite' },
    title: { zh: 'Studio + v2-lite', en: 'Studio + v2-lite' },
    subtitle: { zh: '轻量防爆音版', en: 'Lightweight pop-free' },
    flashNote: { zh: '调音防爆音 · USB 键盘音量', en: 'Anti-pop guard · USB OS keys' },
  },
  {
    id: 'v2-full',
    shortTitle: { zh: 'v2-full', en: 'v2-full' },
    title: { zh: 'Studio + v2-full', en: 'Studio + v2-full' },
    subtitle: { zh: '全能旗舰版', en: 'Complete edition' },
    badge: { zh: '推荐', en: 'Recommended' },
    highlighted: true,
    flashNote: { zh: '18 段 PEQ · 0.05 dB 平衡', en: '18-band · 0.05 dB balance' },
  },
  {
    id: 'v2-debug',
    shortTitle: { zh: 'v2-debug', en: 'v2-debug' },
    title: { zh: 'Studio + v2-debug', en: 'Studio + v2-debug' },
    subtitle: { zh: '进阶调试版（开发者）', en: 'Advanced debug (devs)' },
    flashNote: { zh: '含全能版 + 运行日志监测', en: 'Full edition + live logs' },
  },
];

export const FULL_COMPARE_CATEGORIES: readonly FullCompareCategory[] = [
  {
    id: 'platforms',
    anchor: 'cat-platforms',
    navLabel: { zh: '平台与连接', en: 'Platforms' },
    title: { zh: '支持设备与连接稳定性', en: 'Platforms & Link Stability' },
    subtitle: {
      zh: '官方提供手机 App 与浏览器网页版；MM3A Studio 扩展到桌面、手机与命令行全 5 端原生覆盖，离线可用且有线蓝牙协同。',
      en: 'Go beyond mobile app and web browser tabs with native desktop, mobile, and CLI control—offline-ready with seamless USB and Bluetooth switching.',
    },
    dimensionTag: { zh: '7 项对比', en: '7 items' },
    rows: [
      {
        id: 'desktop-apps',
        label: { zh: '电脑桌面控制软件', en: 'Native Desktop Studio' },
        hint: {
          zh: 'macOS / Windows / Linux (x86_64 & ARM64)',
          en: 'macOS / Windows / Linux (x86_64 & ARM64)',
        },
        cells: {
          official: { tone: 'muted', text: { zh: '浏览器网页版', en: 'Web browser tab' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '主控台 + 托盘浮窗 + 桌宠', en: 'Studio + tray + companion' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '三窗口 + USB 键盘音量', en: '3 windows + USB OS keys' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '全套能力自动识别适配', en: 'Full capability auto-sync' },
          },
          'v2-debug': {
            tone: 'labs',
            text: { zh: '额外开放调试诊断面板', en: 'Includes debug panel' },
          },
        },
      },
      {
        id: 'linux-packages',
        label: { zh: 'Linux 全架构与原生包', en: 'Linux Arches & Native Packages' },
        hint: {
          zh: 'x86_64 & ARM64 · AppImage / DEB / Pacman (.pkg.tar.zst) / RPM · AUR 双通道',
          en: 'x86_64 & ARM64 · AppImage / DEB / Pacman (.pkg.tar.zst) / RPM · Dual AUR',
        },
        cells: {
          official: { tone: 'muted', text: { zh: '仅网页版（无原生包）', en: 'Web tab only' } },
          'studio-stock': {
            tone: 'check',
            text: {
              zh: 'x86_64/ARM64 · 全格式免 Root',
              en: 'x86_64/ARM64 · Rootless',
            },
          },
          'v2-lite': {
            tone: 'check',
            text: {
              zh: 'x86_64/ARM64 · 全格式免 Root',
              en: 'x86_64/ARM64 · Rootless',
            },
          },
          'v2-full': {
            tone: 'accent',
            text: {
              zh: '全架构 · AUR 正式/预览双包',
              en: 'All arches · Dual AUR',
            },
          },
          'v2-debug': {
            tone: 'check',
            text: {
              zh: '同全能版（含 ARM64）',
              en: 'Same as v2-full (incl. ARM64)',
            },
          },
        },
      },
      {
        id: 'mobile-apps',
        label: { zh: '手机和平板端应用', en: 'Mobile Native Apps' },
        hint: {
          zh: 'iOS / Android 蓝牙控制、社区、AI 与无线升级（暂不含 Android USB 有线）',
          en: 'iOS & Android Bluetooth, Hub, AI & wireless OTA (no Android USB wired)',
        },
        cells: {
          official: { tone: 'muted', text: { zh: '官方手机 App', en: 'Official phone app' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: 'iOS · Android 蓝牙原生', en: 'Native iOS & Android BLE' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '蓝牙控制 · 社区 · AI · 升级', en: 'BLE · Hub · AI · OTA' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '18 段触屏调音 · 无线升级', en: '18-band touch EQ · OTA' },
          },
          'v2-debug': { tone: 'check', text: { zh: '同全能旗舰版', en: 'Same as v2-full' } },
        },
      },
      {
        id: 'cli-daemon',
        label: { zh: '命令行与自动化脚本', en: 'CLI & Script Automation' },
        hint: {
          zh: '适配 Raycast / Stream Deck / 快捷键',
          en: 'Works with Raycast, Stream Deck & hotkeys',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '支持标准 --json 输出', en: 'Structured --json output' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '脚本直切输入源与音量', en: 'Input & volume scripting' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '全部音箱参数脚本读写', en: 'Full parameter automation' },
          },
          'v2-debug': {
            tone: 'labs',
            text: { zh: '额外支持运行日志命令', en: 'Includes log inspection CLI' },
          },
        },
      },
      {
        id: 'dual-link',
        label: { zh: '有线 + 蓝牙智能协同与后台轻量化', en: 'USB + Bluetooth Sync & Efficiency' },
        hint: {
          zh: '原生轻巧常驻省电 · 休眠秒级回连',
          en: 'Whisper-light background · instant wake reconnect',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '网页 USB / App 蓝牙分开控', en: 'Separate web USB / app BT' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '有线蓝牙自动切换 · 轻量省电', en: 'Auto dual-link · light' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '有线蓝牙协同无冲突', en: 'Conflict-free dual link' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '双通道协同 + 蓝牙后台保活', en: 'Dual link + BT keepalive' },
          },
          'v2-debug': { tone: 'check', text: { zh: '同全能旗舰版', en: 'Same as v2-full' } },
        },
      },
      {
        id: 'input-switching',
        label: { zh: '5 路输入源切换与开机默认源', en: '5-Input Direct Switch & Boot Default' },
        hint: { zh: '蓝牙 / USB / AUX / 光纤 / 同轴', en: 'BT / USB / AUX / OPT / COAX' },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '只能摸背面旋钮循环切换', en: 'Rear knob cycling only' },
          },
          'studio-stock': {
            tone: 'muted',
            text: {
              zh: '仅显示连接方式（切源与采样率需 v2）',
              en: 'Active link only (switch & rate need v2)',
            },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '5 路输入桌面一键直切', en: 'Direct 5-input switch' },
          },
          'v2-full': {
            tone: 'accent',
            text: {
              zh: '一键直切 · 开机默认源 · 实时采样率',
              en: 'Direct switch · Boot default · Live rate',
            },
          },
          'v2-debug': {
            tone: 'check',
            text: {
              zh: '一键直切 · 开机默认源 · 实时采样率',
              en: 'Direct switch · Boot default · Live rate',
            },
          },
        },
      },
      {
        id: 'usb-debounce',
        label: { zh: '快速切源防断联', en: 'Anti-Drop Fast Switching' },
        hint: {
          zh: '连续快速切源时 USB 与蓝牙无缝衔接，不再短暂断连闪跳',
          en: 'Seamless USB ↔ Bluetooth handoff without brief disconnect flashes',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '快切 USB 时偶发掉线', en: 'Occasional USB drops' },
          },
          'studio-stock': {
            tone: 'muted',
            text: { zh: '断线后软件自动重连', en: 'Auto-reconnect recovery' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '快切防断联 · 双模无缝衔接', en: 'Anti-drop · Seamless handoff' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '无缝衔接 + 休眠唤醒稳连', en: 'Seamless + wake recovery' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '无缝衔接 + 连接状态日志', en: 'Seamless + link logs' },
          },
        },
      },
    ],
  },
  {
    id: 'acoustics',
    anchor: 'cat-acoustics',
    navLabel: { zh: '声学与调音', en: 'Acoustics' },
    title: { zh: '专业 PEQ 调音与防爆音保护', en: 'Pro PEQ & Pop-Free Protection' },
    subtitle: {
      zh: '实时频响曲线、一键 AutoEQ、内存即时试听、实时直通对比与全通路防爆音保护，放心精调每一段声音。',
      en: 'Live frequency curves, one-click AutoEQ, zero-wear RAM preview, live Bypass A/B, and full-path anti-pop protection for stress-free tuning.',
    },
    dimensionTag: { zh: '6 项对比', en: '6 items' },
    rows: [
      {
        id: 'peq-bands',
        label: { zh: '硬件参数均衡（PEQ）段数', en: 'Hardware PEQ Band Count' },
        cells: {
          official: { tone: 'muted', text: { zh: '8 段基础滑块', en: '8-band basic sliders' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '8 段 + 实时频响曲线', en: '8-band + live FR curve' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '8 段内存即时试听', en: '8-band instant RAM preview' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '原生对称 18 段专业 PEQ', en: 'Symmetric 18-band PEQ' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '原生对称 18 段专业 PEQ', en: 'Symmetric 18-band PEQ' },
          },
        },
      },
      {
        id: 'peq-bypass',
        label: { zh: 'PEQ 实时直通（Bypass）原声 A/B 对比', en: 'Live PEQ Bypass (A/B Compare)' },
        hint: {
          zh: '一键切回平直原声快速对比听感，v2 下全程内存切换不损耗存储',
          en: 'Flip cleanly between tuned and flat sound in memory with zero storage wear on v2',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '支持临时切平直对比', en: 'Temporary flat compare' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '纯内存无损实时直通', en: 'Lossless RAM bypass' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '纯内存无损原声 A/B 对比', en: 'Lossless RAM A/B compare' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '纯内存无损原声 A/B 对比', en: 'Lossless RAM A/B compare' },
          },
        },
      },
      {
        id: 'ram-audition',
        label: { zh: '内存即时试听（不损耗存储寿命）', en: 'Zero-Wear Instant RAM Preview' },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '每次拖动直接写入存储', en: 'Writes to storage every drag' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '拦截高频写入 · 合并保存', en: 'Blocks wear · batched save' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '8 段全程内存试听', en: '8-band RAM-only preview' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '全程内存试听 · 确认再保存', en: '100% RAM · save on confirm' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '全程内存试听 · 确认再保存', en: '100% RAM · save on confirm' },
          },
        },
      },
      {
        id: 'anti-pop',
        label: { zh: '切源与跨采样率防爆音保护', en: 'Anti-Pop & Cross-Sample-Rate Soft-Mute' },
        hint: {
          zh: 'USB / 蓝牙 / 光纤 / 同轴实时切 48k ↔ 96k、平衡与单声道切换全程软静音保护',
          en: 'Soft-mute protection across 48k ↔ 96k switches, balance, and mono toggles on all inputs',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '切源 / 调音时偶发爆音', en: 'Occasional loud pops' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '调音防削波预压保护', en: 'Anti-clipping gain protection' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '切源与跨采样率软静音', en: 'Switch & rate soft-mute' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '全通路跨采样率零爆音', en: 'Full-path 48/96k zero-pop' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '全通路跨采样率零爆音', en: 'Full-path 48/96k zero-pop' },
          },
        },
      },
      {
        id: 'autoeq-room',
        label: { zh: '一键 AutoEQ 与房间麦克风校准', en: 'One-Click AutoEQ & Room Calibration' },
        hint: {
          zh: '附带音量护栏，扫频不怕伤耳朵或音箱',
          en: 'Includes level guard for safe room sweeps',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '8 段自动拟合 + 扫频护栏', en: '8-band fit + sweep guard' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '8 段自动拟合 + 扫频护栏', en: '8-band fit + sweep guard' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '18 段高精度自动拟合', en: 'Full 18-band AutoEQ fit' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '18 段高精度自动拟合', en: 'Full 18-band AutoEQ fit' },
          },
        },
      },
      {
        id: 'apo-crossover',
        label: { zh: 'APO / REW 曲线互通 & 高音安全保护', en: 'APO/REW I/O & Tweeter Protection' },
        hint: {
          zh: '高音单元分频安全保护与削波预警',
          en: 'Tweeter crossover protection & clipping alert',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '导入导出 + 削波预警', en: 'APO/REW + clip warning' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '导入导出 + 削波预警', en: 'APO/REW + clip warning' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '完整互通 + 高音分频保护', en: 'Full I/O + tweeter guard' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '完整互通 + 高音分频保护', en: 'Full I/O + tweeter guard' },
          },
        },
      },
    ],
  },
  {
    id: 'hardware',
    anchor: 'cat-hardware',
    navLabel: { zh: '声道与灯光', en: 'Hardware' },
    title: { zh: '日常精细控制与硬件潜力解锁', en: 'Precision Balance, LED & Hardware Control' },
    subtitle: {
      zh: '把原厂藏起来的实用功能全部请上桌面：键盘音量键、0.05 dB 声道平衡、夜间指示灯调光与低延迟模式。',
      en: 'Brings everyday controls to your fingertips: keyboard volume keys, 0.05 dB L/R balance, night LED dimming, and low-latency Bluetooth.',
    },
    dimensionTag: { zh: '6 项对比', en: '6 items' },
    rows: [
      {
        id: 'os-volume',
        label: {
          zh: '系统音量键 & USB / 全输入音量滑块',
          en: 'OS Volume Keys & USB / Master Sliders',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '蓝牙可调 · USB 音量锁旋钮', en: 'BT OS keys · USB knob only' },
          },
          'studio-stock': {
            tone: 'muted',
            text: { zh: '蓝牙可调 · USB 护存储禁拖动', en: 'BT OS keys · USB drag blocked' },
          },
          'v2-lite': {
            tone: 'check',
            text: {
              zh: 'USB 0–100（0.5 dB）+ 系统同步',
              en: 'USB 0–100 (0.5 dB) + OS sync',
            },
          },
          'v2-full': {
            tone: 'accent',
            text: {
              zh: '全 5 路 0.5 dB 滑块 + 系统同步',
              en: 'All 5 inputs 0.5 dB + OS sync',
            },
          },
          'v2-debug': {
            tone: 'check',
            text: {
              zh: '全 5 路 0.5 dB 滑块 + 系统同步',
              en: 'All 5 inputs 0.5 dB + OS sync',
            },
          },
        },
      },
      {
        id: 'lr-balance',
        label: { zh: '0.05 dB 超精细左右声道平衡', en: '0.05 dB Precision L/R Balance' },
        hint: {
          zh: '精准修正桌面摆放不对称造成的偏音',
          en: 'Corrects off-center desk placement accurately',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': { tone: 'none', text: { zh: '—', en: '—' } },
          'v2-lite': { tone: 'none', text: { zh: '—', en: '—' } },
          'v2-full': {
            tone: 'accent',
            text: { zh: '0.05 dB 步进硬件精调', en: '0.05 dB precision balance' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '0.05 dB 步进硬件精调', en: '0.05 dB precision balance' },
          },
        },
      },
      {
        id: 'swap-mono',
        label: { zh: '左右声道互换 & 单声道相位监听', en: 'L/R Speaker Swap & Mono Check' },
        hint: {
          zh: '主箱放左边或右边都能正常摆，不破坏分频',
          en: 'Place the main speaker on either side safely',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '仅蓝牙可用（断电不保存）', en: 'BT only (this session)' },
          },
          'studio-stock': {
            tone: 'muted',
            text: { zh: '仅蓝牙可用（断电不保存）', en: 'BT only (this session)' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '有线 + 蓝牙互换（开机保持）', en: 'USB + BT swap (persistent)' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '双模持久互换 + 单声道检查', en: 'Persistent swap + mono' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '双模持久互换 + 单声道检查', en: 'Persistent swap + mono' },
          },
        },
      },
      {
        id: 'led-control',
        label: { zh: '面板指示灯调光与夜间熄屏', en: 'Front LED Dimming & Night Blackout' },
        cells: {
          official: { tone: 'muted', text: { zh: '仅开 / 关两档', en: 'On / off only' } },
          'studio-stock': { tone: 'muted', text: { zh: '仅开 / 关两档', en: 'On / off only' } },
          'v2-lite': { tone: 'muted', text: { zh: '仅开 / 关两档', en: 'On / off only' } },
          'v2-full': {
            tone: 'accent',
            text: { zh: '无级调光 · 夜间熄屏 · 律动', en: 'Dimming · night off · VU' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '无级调光 · 夜间熄屏 · 律动', en: 'Dimming · night off · VU' },
          },
        },
      },
      {
        id: 'sleep-latency',
        label: {
          zh: '自动休眠、提示音静音与游戏低延迟',
          en: 'Auto-Sleep, Prompt Mute & Game Mode',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '仅定时关机 · 常规延迟', en: 'Shutdown timer · standard' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '永久提示音静音 · LDAC', en: 'Prompt mute · LDAC' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '关闭无信号自动待机', en: 'Disable idle auto-sleep' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '自定义休眠 · 60/80 ms 游戏模式', en: 'Custom sleep · 60/80 ms' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '自定义休眠 · 60/80 ms 游戏模式', en: 'Custom sleep · 60/80 ms' },
          },
        },
      },
      {
        id: 'amp-diagnostics',
        label: { zh: '蓝牙重置与进阶运行监测', en: 'Bluetooth Reset & Advanced Monitoring' },
        hint: {
          zh: '清空蓝牙配对记录 / 开发者免拆机状态监测',
          en: 'Clear pairing history / developer live diagnostics',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': { tone: 'none', text: { zh: '—', en: '—' } },
          'v2-lite': { tone: 'none', text: { zh: '—', en: '—' } },
          'v2-full': {
            tone: 'muted',
            text: { zh: '设备状态 + 一键清配对', en: 'Status + clear BT pairings' },
          },
          'v2-debug': {
            tone: 'labs',
            text: { zh: '免拆机运行日志与功放监测', en: 'Live logs & amp diagnostics' },
          },
        },
      },
    ],
  },
  {
    id: 'community',
    anchor: 'cat-community',
    navLabel: { zh: '社区与 AI', en: 'Hub & AI' },
    title: { zh: '水月雨社区、只读 AI 与隐私体验', en: 'MOONDROP Hub, Read-Only AI & Privacy' },
    subtitle: {
      zh: '放心试听社区大神的调音不怕覆盖自己的配置，搭配只读 AI 听感顾问与零追踪隐私保护。',
      en: 'Audition community presets without losing your own tuning, get read-only AI guidance, and keep everything private.',
    },
    dimensionTag: { zh: '5 项对比', en: '5 items' },
    rows: [
      {
        id: 'glossary',
        label: { zh: '内置「声学与功能词典」', en: 'Built-In Audio & App Glossary' },
        hint: {
          zh: '通用音响名词与软件专属功能双分类速查，桌面与手机全 5 端可用',
          en: 'Two-category quick reference for PEQ, Q, clipping, Bypass & more across all 5 apps',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '双分类速查（全 5 端）', en: 'Dual-tab guide (5 apps)' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '双分类速查（全 5 端）', en: 'Dual-tab guide (5 apps)' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '18 段与全部专业术语速查', en: 'Full PEQ & feature glossary' },
          },
          'v2-debug': { tone: 'check', text: { zh: '同全能旗舰版', en: 'Same as v2-full' } },
        },
      },
      {
        id: 'hub-sandbox',
        label: { zh: '水月雨社区无损沙盒试听', en: 'MOONDROP Hub Lossless Audition' },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '试听直接覆盖原配置', en: 'Overwrites active EQ' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '退出 100% 无损还原', en: '100% lossless restore' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '退出 100% 无损还原', en: '100% lossless restore' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '18 段社区曲线无损直通', en: 'Full 18-band Hub audition' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '18 段社区曲线无损直通', en: 'Full 18-band Hub audition' },
          },
        },
      },
      {
        id: 'readonly-ai',
        label: { zh: '只读 AI 声学顾问', en: 'Read-Only AI Acoustic Advisor' },
        hint: {
          zh: '仅提供客观调音建议，不自动修改音箱设置',
          en: 'Strictly read-only; never changes speaker settings automatically',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '支持云端 / 局域网模型', en: 'Cloud & local LAN models' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '支持云端 / 局域网模型', en: 'Cloud & local LAN models' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '结合 18 段曲线给出建议', en: '18-band aware advice' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '结合设备状态给出建议', en: 'Status-aware advice' },
          },
        },
      },
      {
        id: 'liquid-glass',
        label: { zh: 'macOS / iOS 原生液态玻璃外观', en: 'Native Liquid Glass Appearance' },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '三档玻璃质感可调', en: '3 material levels' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '三档可调 · 纯净监听模式', en: '3 levels · Pure Mode' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '液态玻璃 + 实时音乐电平', en: 'Glass + live level sync' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '液态玻璃 + 实时音乐电平', en: 'Glass + live level sync' },
          },
        },
      },
      {
        id: 'mascot-privacy',
        label: {
          zh: '桌面伴听伙伴、全局热键与零遥测隐私',
          en: 'Companions, Hotkeys & Zero Telemetry',
        },
        hint: {
          zh: '本地离线保存 · 系统安全隔离登录凭证',
          en: 'Local-first storage · OS-secured credentials',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '需常开浏览器标签 · 依赖云账号', en: 'Browser tab · cloud account' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '伴听伙伴 + 热键 + 零遥测', en: 'Companion + hotkeys + 0 telemetry' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '伴听伙伴 + 热键 + 零遥测', en: 'Companion + hotkeys + 0 telemetry' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '音乐律动伙伴 · 零追踪', en: 'Music-reactive · 0 tracking' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '音乐律动伙伴 · 零追踪', en: 'Music-reactive · 0 tracking' },
          },
        },
      },
    ],
  },
  {
    id: 'safety',
    anchor: 'cat-safety',
    navLabel: { zh: '升级与安全', en: 'Safety & Updates' },
    title: { zh: '无线升级安全保障与透明分发', en: 'Safe Wireless Updates & Transparency' },
    subtitle: {
      zh: '全 5 端支持一键自动获取官方基线并 SHA-256 校验合成，经离线仿真验证后纯蓝牙无线升级，并自动兼容官方新版。',
      en: 'All 5 platforms auto-fetch and SHA-256 verify the official baseline locally, pass offline simulation, update wirelessly over Bluetooth, and stay safe on newer stock firmware.',
    },
    dimensionTag: { zh: '7 项对比', en: '7 items' },
    rows: [
      {
        id: 'declarative-patch',
        label: { zh: '固件来源与透明性', en: 'Firmware Transparency' },
        cells: {
          official: { tone: 'muted', text: { zh: '封闭不可查', en: 'Closed binary' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: '完全不改动原厂固件', en: 'Untouched stock FW' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '一键获取并校验官方基线合成', en: '1-click fetch, verify & build' },
          },
          'v2-full': {
            tone: 'accent',
            text: {
              zh: '一键获取 · SHA-256 校验 · 离线兜底',
              en: '1-click fetch · SHA-256 · fallback',
            },
          },
          'v2-debug': {
            tone: 'labs',
            text: { zh: '一键获取并校验 · 调试构建', en: '1-click fetch & debug build' },
          },
        },
      },
      {
        id: 'offline-sim',
        label: {
          zh: '出厂前全自动离线安全模拟验证',
          en: 'Automated Offline Safety Verification',
        },
        cells: {
          official: { tone: 'none', text: { zh: '—', en: '—' } },
          'studio-stock': {
            tone: 'muted',
            text: { zh: '免刷机不涉及', en: 'Not needed (zero-flash)' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '出厂前全流程模拟通过', en: 'Full offline simulation pass' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '每版出厂前全自动安全校验', en: 'Automated pre-release check' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '每版出厂前全自动安全校验', en: 'Automated pre-release check' },
          },
        },
      },
      {
        id: 'ble-ota',
        label: { zh: '纯蓝牙无线安全升级', en: 'Wireless Bluetooth Firmware Update' },
        hint: {
          zh: '升级前提醒拔掉 USB-C 线 · 完成后保连 5–10 秒防中断',
          en: 'Prompts to unplug USB-C · hold link 5–10 s after completion',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '仅官方单向升级', en: 'One-way official update' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '内置纯蓝牙升级向导', en: 'Built-in wireless wizard' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '内置重启护栏 · 插线风险检查', en: 'Reboot guard · cable check' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '内置重启护栏 · 后续免按键重启', en: 'Reboot guard · auto-reboot' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '内置重启护栏 · 后续免按键重启', en: 'Reboot guard · auto-reboot' },
          },
        },
      },
      {
        id: 'rollback',
        label: { zh: '一键获取官方 1.2.5 安全回滚', en: '1-Click Clean Rollback to Stock 1.2.5' },
        hint: {
          zh: '回滚前自动清洗自定义调音并切回监听平直，防止回滚后偶发爆音',
          en: 'Clears custom tuning and switches to Monitor Flat before rollback to prevent pops',
        },
        cells: {
          official: { tone: 'none', text: { zh: '无法恢复旧版', en: 'No rollback' } },
          'studio-stock': { tone: 'muted', text: { zh: '当前即原厂状态', en: 'Already on stock' } },
          'v2-lite': {
            tone: 'check',
            text: { zh: '一键获取并清洗回滚原厂', en: '1-click fetch & clean rollback' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '自动清洗调音 · 安全回滚原厂', en: 'Auto-clean · safe rollback' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '自动清洗调音 · 安全回滚原厂', en: 'Auto-clean · safe rollback' },
          },
        },
      },
      {
        id: 'upstream-compat',
        label: {
          zh: '官方新版固件感知与安全兼容',
          en: 'Newer Official FW Awareness & Compat',
        },
        hint: {
          zh: '不向不兼容新版误打补丁，每日自动巡检官方目录',
          en: 'Avoids incompatible patching; daily upstream catalog check',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '单向升级无回退', en: 'One-way official update' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '自动感知 · 安全兼容模式', en: 'Auto-detect · safe compat' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '锁定 1.2.5 基线防误刷', en: 'Anchored to 1.2.5 baseline' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '安全兼容 + 每日巡检适配提醒', en: 'Safe compat + daily watch' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '安全兼容 + 每日巡检适配提醒', en: 'Safe compat + daily watch' },
          },
        },
      },
      {
        id: 'dual-channel',
        label: {
          zh: '稳定 / 预览双通道应用更新',
          en: 'Stable & Preview Update Channels',
        },
        hint: {
          zh: '稳定版 vX.Y.Z 与预览版 vX.Y.Z-rc.N 同等完整签名与构建溯源 · Homebrew 仅追稳定版',
          en: 'Stable vX.Y.Z & preview vX.Y.Z-rc.N share identical signing & provenance · Homebrew tracks stable only',
        },
        cells: {
          official: {
            tone: 'muted',
            text: { zh: '仅单一商店更新', en: 'Single store channel' },
          },
          'studio-stock': {
            tone: 'check',
            text: { zh: '设置内开关接收预览版', en: 'In-app preview opt-in' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: '设置内开关接收预览版', en: 'In-app preview opt-in' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: '双通道隔离 · 同等签名溯源', en: 'Isolated · equal provenance' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: '双通道隔离 · 同等签名溯源', en: 'Isolated · equal provenance' },
          },
        },
      },
      {
        id: 'supply-chain',
        label: {
          zh: '校验清单、构建溯源与包管理器更新',
          en: 'Checksums, Provenance & Package Updates',
        },
        hint: {
          zh: 'Homebrew / Pacman / AUR / DEB / RPM 托管更新 · DMG / .exe / AppImage 验签自升级',
          en: 'Managed via Homebrew / Pacman / AUR / DEB / RPM · Verified auto-update for DMG / .exe / AppImage',
        },
        cells: {
          official: { tone: 'muted', text: { zh: '仅应用商店分发', en: 'App store only' } },
          'studio-stock': {
            tone: 'check',
            text: { zh: 'SHA-256 · Sigstore · 托管更新', en: 'SHA-256 · Sigstore · Pkg-managed' },
          },
          'v2-lite': {
            tone: 'check',
            text: { zh: 'SHA-256 · Sigstore · 托管更新', en: 'SHA-256 · Sigstore · Pkg-managed' },
          },
          'v2-full': {
            tone: 'accent',
            text: { zh: 'SHA-256 · Sigstore · 托管更新', en: 'SHA-256 · Sigstore · Pkg-managed' },
          },
          'v2-debug': {
            tone: 'check',
            text: { zh: 'SHA-256 · Sigstore · 托管更新', en: 'SHA-256 · Sigstore · Pkg-managed' },
          },
        },
      },
    ],
  },
];
