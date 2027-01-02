import type { GlossaryTermEntry } from './types';

export const APP_FEATURES_GLOSSARY_TERMS: readonly GlossaryTermEntry[] = [
  {
    id: 'bypass',
    category: 'app_features',
    zh: {
      term: '直通（Bypass / 一键对比原声）',
      badge: 'A/B 原声',
      oneLiner: '一键临时跳过全部 PEQ 频段，立刻对比调音前后与原声的差别。',
      detail:
        '调音时间久了耳朵容易适应当前音色。点击直通会暂时绕过所有均衡频段，让你瞬间听回音箱原声；在支持内存试听的固件下会实时作用于音箱且不写入机身存储，再点一次或按 Esc 即可恢复。',
      tip: '每调完一组参数都顺手按一下直通盲听对比，能很快判断改动是真的更好听还是单纯更响了。',
    },
    en: {
      term: 'Bypass (Instant Original Sound Compare)',
      badge: 'Bypass',
      oneLiner:
        'Temporarily skips all PEQ bands with one click so you can compare against the raw speaker.',
      detail:
        'Your ears quickly adapt during long tuning sessions. Bypass lets you hear the un-equalized speaker right away; on firmware with live RAM preview it acts in real time without writing to storage. Click again or press Esc to return.',
      tip: 'Toggle Bypass after each tweak to check whether the tone actually improved rather than just getting louder.',
    },
    keywords: ['bypass', 'esc', '直通', '原声', '对比', '跳过'],
  },
  {
    id: 'temp-vs-persist',
    category: 'app_features',
    zh: {
      term: '临时 vs 持久（开机保持）',
      badge: '存储策略',
      oneLiner: '临时仅本次开机生效不写存储；持久在确认改动后保存一次，断电也能记住。',
      detail:
        '日常频繁滑动的音量或试听调音适合用临时模式，即时响应且不消耗机身存储寿命；已经定稿的左右平衡、灯光或常用调音则适合切到持久模式，只在你松手确认且数值确实变化时写入一次，下次通电自动保持。',
      tip: '反复试听阶段先保持临时，听满意后再切换持久保存，兼顾顺手与耐用。',
    },
    en: {
      term: 'Temporary vs. Persistent (Keep Across Power Cycles)',
      badge: 'Save Mode',
      oneLiner:
        'Temporary lasts for the current session only; Persistent saves once on commit so it survives power-off.',
      detail:
        'Frequent adjustments like volume or experimental EQ previews work best in Temporary mode without writing to onboard storage. Finalized preferences like balance, lighting, or finished EQ profiles use Persistent mode, saving once when you release a changed value.',
      tip: 'Experiment in Temporary mode first, then switch to Persistent once you finalize your setup.',
    },
    keywords: [
      'temporary',
      'persistent',
      'save',
      '临时',
      '持久',
      '开机保持',
      '断电',
      '保存',
      '闪存',
    ],
  },
  {
    id: 'compare-device-ab',
    category: 'app_features',
    zh: {
      term: '对比设备与暂存 A/B',
      badge: 'A/B Compare',
      oneLiner: '把当前草稿与音箱内现有调音或暂存方案叠加对比，放心修改不怕改丢。',
      detail:
        '你可以把一条满意的思路先存进暂存槽，再继续大胆微调，并在曲线图上叠加查看当前草稿、音箱现有设置与暂存方案的差异，随时一键切回任意一版听感。',
      tip: '同时纠结两套人声或低频思路时，先暂存 A 再调 B，来回切换几秒就能定夺。',
    },
    en: {
      term: 'Compare Device & Stash A/B',
      badge: 'A/B Compare',
      oneLiner:
        'Overlay and switch between your current draft, the speaker’s active EQ, and stashed snapshots.',
      detail:
        'Save a promising draft into a stash slot before making bold changes. You can overlay curves side by side against what is currently on the speaker and flip back and forth without losing earlier work.',
      tip: 'Stash version A before experimenting with version B so you can audition both effortlessly.',
    },
    keywords: ['compare', 'stash', 'a/b', '对比设备', '暂存', '草稿', '快照'],
  },
  {
    id: 'community-sandbox',
    category: 'app_features',
    zh: {
      term: '水月雨社区无损试听',
      badge: '沙盒试听',
      oneLiner: '试听他人分享的调音只进入临时运行区，退出即自动完整还原你原来的设置。',
      detail:
        '浏览水月雨社区调音方案时，点击试听只会把对方参数临时加载到当前运行区，方便立刻上耳体验；如果不合口味，退出试听后会自动恢复你原先的调音，确定喜欢后再手动保存即可。',
      tip: '看到热门曲风或同款桌面方案时可以放心多试几条，不会覆盖你的个人常用调音。',
    },
    en: {
      term: 'Community Safe Audition',
      badge: 'Sandbox Preview',
      oneLiner:
        'Auditioning community presets runs in a temporary preview space and restores your settings on exit.',
      detail:
        'When browsing MOONDROP community tunings, previewing loads the preset temporarily so you can hear it right away. Leaving preview automatically restores your previous EQ, and nothing is saved until you choose to keep it.',
      tip: 'Feel free to try several community presets back-to-back without risking your own tuning.',
    },
    keywords: ['community', 'sandbox', 'preview', '社区', '无损试听', '试听', '还原', '沙盒'],
  },
  {
    id: 'sleep-vs-off-timer',
    category: 'app_features',
    zh: {
      term: '无信号自动休眠 / 常亮待机 vs 定时关机',
      badge: '电源管理',
      oneLiner: '无信号休眠按静音时长自动省电，关掉即常亮待机；定时关机则是倒计时到点彻底关机。',
      detail:
        '无信号自动休眠覆盖全部 5 路输入，并会联动蓝牙断连 3 分钟后的自动关机；如果你介意久停后再播音频前头轻微吞音，关闭自动休眠即可保持常亮待机。定时关机则像睡前闹钟，无论有没有声音到点都会彻底关机。',
      tip: '剪辑、游戏或频繁间歇播放推荐常亮待机；睡前伴听推荐配合定时关机。',
    },
    en: {
      term: 'Auto-Sleep / Always-On Standby vs. Off Timer',
      badge: 'Power',
      oneLiner:
        'Auto-sleep saves power after silence (turn off for always-on standby); Off Timer shuts down on a countdown.',
      detail:
        'Auto-sleep monitors all five inputs and also coordinates with the 3-minute Bluetooth disconnect shutdown. Disabling it keeps the speaker in always-on standby so sudden audio cues never get clipped on wake. Off Timer runs a global countdown to full power-off.',
      tip: 'Use Always-On Standby for editing or sporadic desktop notifications, and Off Timer for bedtime listening.',
    },
    keywords: ['sleep', 'standby', 'timer', '休眠', '常亮待机', '定时关机', '吞音', '电源'],
  },
  {
    id: 'low-latency-ldac',
    category: 'app_features',
    zh: {
      term: '游戏低延迟（60–80ms）与 LDAC 同开',
      badge: '低延迟',
      oneLiner: '缩短缓冲让音画更同步（常规音乐约 280ms），无线干扰环境下听歌建议关闭。',
      detail:
        '开启低延迟模式后会把蓝牙音频缓冲从常规约 280 ms 缩短至约 60–80 ms（SBC 约 60 ms、AAC 约 80 ms），看剧打游戏口型更贴合。Mac 和 iPhone 走 AAC 编码通常稳定；安卓走 LDAC 990 kbps 时，高码率叠加短缓冲对 2.4 GHz 拥塞更敏感。若同时开启「蓝牙一拖二」，v2-full 固件会自动追加 +40 ms 安全缓冲（约 100 / 120 ms）以降低断续。',
      tip: '如果听歌时在 USB 3.0 集线器或 2.4 GHz 无线接收器附近出现卡顿，关闭游戏低延迟即可恢复完整抗卡顿缓冲；桌面竞技游戏优先用 USB 有线直连。',
    },
    en: {
      term: 'Low-Latency Mode (60–80 ms) & LDAC Coexistence',
      badge: 'Low Latency',
      oneLiner:
        'Shrinks buffering from ~280 ms for tighter lip-sync; keep it off for music in busy wireless spaces.',
      detail:
        'Low-Latency Mode trims Bluetooth buffering from ~280 ms down to roughly 60–80 ms (~60 ms on SBC and ~80 ms on AAC) for snappier games and video. Apple devices use AAC and generally stay steady; on Android with 990 kbps LDAC, high bitrate plus a short buffer is very sensitive to 2.4 GHz congestion. When paired with Multipoint, v2-full firmware automatically adds a +40 ms safety buffer floor (~100 / 120 ms).',
      tip: 'If music stutters near USB 3.0 hubs or 2.4 GHz wireless receivers, turn off Low-Latency Mode to restore full anti-stutter buffering. Wired USB remains the lowest-latency choice at a desk.',
    },
    keywords: [
      'low latency',
      'game',
      'ldac',
      'aac',
      '60ms',
      '80ms',
      '280ms',
      '游戏低延迟',
      '低延迟',
      '卡顿',
      '音画同步',
    ],
  },
  {
    id: 'bt-multipoint',
    category: 'app_features',
    zh: {
      term: '蓝牙一拖二（双设备连接）',
      badge: '实验功能',
      oneLiner: '让两台蓝牙设备同时保持待机并随时切换，开启时会自动关闭 Sony LDAC。',
      detail:
        '开启蓝牙一拖二后，音箱会持续监听第二台设备连接，方便电脑与手机轮流播放。代价是双设备待机监听会占用额外的无线时间，并自动关闭 Sony LDAC 以保持稳定；与「游戏低延迟」双开时虽有 v2-full 自动 +40 ms 安全缓冲兜底，但仍会放大卡顿风险。若同时开启「USB 模式保持蓝牙连接」，USB 播放期间两台蓝牙设备仍会待机，可能出现手机意外抢占播放。',
      tip: '平时只连接单台设备听歌或偶发断续时，关闭一拖二可获得更稳定的蓝牙连接并重新启用 LDAC。',
    },
    en: {
      term: 'Bluetooth Multipoint (Dual-Device Standby)',
      badge: 'Labs',
      oneLiner:
        'Keeps two Bluetooth devices connected for quick switching while disabling Sony LDAC.',
      detail:
        'Bluetooth Multipoint keeps a second device on standby so you can alternate between a computer and a phone. Trade-off: secondary-device standby uses extra wireless airtime and automatically disables Sony LDAC for stability. Pairing it with Low-Latency Mode magnifies stutter risk (even with the v2-full +40 ms safety buffer floor), and pairing it with USB Bluetooth Keepalive keeps two wireless devices awake during USB playback, risking unintended playback takeover.',
      tip: 'If you listen from only one device or hear occasional hiccups, turn off Multipoint for maximum stability and to re-enable LDAC.',
    },
    keywords: [
      'multipoint',
      'dual',
      '2acl',
      'ldac',
      '一拖二',
      '蓝牙一拖二',
      '双设备',
      '双连',
      '卡顿',
      '抢占',
    ],
  },
  {
    id: 'usb-keepalive',
    category: 'app_features',
    zh: {
      term: 'USB 模式保持蓝牙连接',
      badge: '双通道协同',
      oneLiner: '插 USB 听无损音乐的同时，保留蓝牙控制待机让手机端随时遥控微调。',
      detail:
        '默认切到 USB 有线输入（电脑或 Android USB OTG）后蓝牙可能会休眠断开；开启该选项后，音箱在用 USB 播放高解析音频的同时仍保持蓝牙控制通道在线，你可以直接用 iOS 或 Android 手机端随时微调音量、灯光或均衡器。若同时开启「蓝牙一拖二」，USB 播放期间会有两台蓝牙设备保持待机。',
      tip: '开启后 macOS / Windows 声音输出列表会同时出现两个同名 MM3A 设备（USB 与蓝牙），在 USB 模式下请务必选择 USB 音频设备，选到蓝牙输出会没有声音。',
    },
    en: {
      term: 'Keep Bluetooth Alive in USB Mode',
      badge: 'Dual Link',
      oneLiner:
        'Keeps Bluetooth control connected while playing lossless USB audio from your computer or Android OTG.',
      detail:
        'Normally Bluetooth goes idle during USB playback. Enabling this option keeps the Bluetooth control link awake alongside USB audio so you can still adjust volume, lighting, or EQ from your iOS or Android phone. When paired with Multipoint, two Bluetooth devices stay on standby during USB playback and may trigger unintended takeover.',
      tip: 'When enabled, macOS and Windows sound output lists show two identically named MM3A devices (USB and Bluetooth); pick the USB device in USB mode, as selecting the Bluetooth entry will be silent.',
    },
    keywords: [
      'usb',
      'otg',
      'bluetooth',
      'keepalive',
      'ios',
      'android',
      '保持蓝牙',
      '双连',
      '遥控',
      '手机控制',
      '无声',
      '同名设备',
    ],
  },
  {
    id: 'firmware-tracks',
    category: 'app_features',
    zh: {
      term: '原厂 1.2.5 / v2-lite / v2-full 固件区别',
      badge: '固件轨道',
      oneLiner: '原厂免刷直用，v2-lite 专注日常稳定性修复，v2-full 解锁完整高阶调音与控制。',
      detail:
        '软件会自动识别音箱当前固件并匹配对应能力：原厂 1.2.5（0–16 档音量）无需刷机开箱即用；v2-lite 在保留原厂习惯的基础上修好了防爆音、快切防断联、0–100 精细音量（0.5 dB 步进）以及桌面端（macOS / Windows / Linux）系统 USB 音频双向音量与静音同步；v2-full 完整继承以上全部优化，并开放 18 段 PEQ、0.05 dB 精细平衡、单声道、面板调光与通电默认源。已刷入 v2 的音箱也支持同轨道覆盖重刷，以获取新版补丁（如 0–100 精细音量与最新防爆音修复）或调整高级合成选项。',
      tip: '想完整体验本软件全部高级功能推荐升级至 v2-full；旧版 v2（仍为 16 档音量）重新生成并覆盖刷入同轨道即可升级，随时也可按引导安全切回原厂 1.2.5。',
    },
    en: {
      term: 'Stock 1.2.5 / v2-lite / v2-full Firmware Tracks',
      badge: 'Firmware Tracks',
      oneLiner:
        'Use Stock 1.2.5 as-is, pick v2-lite for core stability fixes, or choose v2-full for the full feature set.',
      detail:
        'MM3A Studio adapts automatically to your speaker’s firmware. Stock 1.2.5 (0–16 volume steps) works out of the box; v2-lite fixes pop noise, fast-switch dropouts, 0–100 fine volume (0.5 dB steps), and bidirectional Studio ↔ OS USB audio volume & mute sync on macOS / Windows / Linux; v2-full inherits all of those improvements and unlocks 18-band PEQ, 0.05 dB L/R balance, Mono mode, panel dimming, and default power-on input. Speakers already on v2 can also reflash the same track to receive newer patch updates (such as 0–100 fine volume and anti-pop fixes) or change advanced build options.',
      tip: 'Upgrade to v2-full for every advanced control. Earlier v2 builds still on 16-step volume can rebuild and reflash the same track to update, and you can return to Stock 1.2.5 anytime via the guide.',
    },
    keywords: [
      'firmware',
      '1.2.5',
      'v2-lite',
      'v2-full',
      'stock',
      'reflash',
      'same-track',
      '固件',
      '原厂',
      '区别',
      '18段',
      '同轨道',
      '重刷',
      '覆盖',
    ],
  },
  {
    id: 'readonly-ai',
    category: 'app_features',
    zh: {
      term: '只读 AI 声学顾问',
      badge: '只读顾问',
      oneLiner: '用大白话帮你分析听感问题并给出调音建议，物理级只读不会自行改动音箱。',
      detail:
        '你可以直接描述“人声有点闷”或“桌面低音发嗡”，AI 声学顾问会结合当前状态用通俗语言解释原因并给出参考频段建议。它采用严格只读设计，只提供分析与方案参考，所有实际改动仍完全由你亲手确认。',
      tip: '描述问题时顺带说清听的音乐类型和摆放位置（如靠墙、贴桌），建议会更贴切。',
    },
    en: {
      term: 'Read-Only AI Acoustic Advisor',
      badge: 'Read-Only',
      oneLiner:
        'Explains listening issues in plain language and suggests EQ moves without altering your speaker.',
      detail:
        'Describe what you hear—such as muffled vocals or boomy desk bass—and the AI advisor interprets your current state and proposes clear parameter ideas. It is strictly read-only, so every actual speaker change remains under your direct control.',
      tip: 'Mention your music genre and desk placement (such as near a wall) for more tailored advice.',
    },
    keywords: ['ai', 'readonly', 'advisor', '只读', '声学顾问', '调音建议', '助手'],
  },
  {
    id: 'blue-led-reboot',
    category: 'app_features',
    zh: {
      term: '蓝灯常亮待机（首次升级长按 2–3 秒开机）',
      badge: '升级提示',
      oneLiner: '首次从原厂 1.2.5 无线蓝牙升级完成后，长按机身旋钮 2–3 秒即可正常开机进入新固件。',
      detail:
        '无论在 macOS、Windows、Linux 还是 Android、iOS 端进行无线蓝牙升级，首次从原厂 1.2.5 升完后音箱都会停在蓝灯常亮待机并暂时断开蓝牙，这是正常收尾现象。长按机身旋钮 2–3 秒重新开机即可顺利进入新固件。',
      tip: '看到蓝灯常亮先别急着拔电源，直接长按旋钮 2–3 秒唤醒即可。',
    },
    en: {
      term: 'Solid Blue Standby After First Upgrade',
      badge: 'Upgrade Tip',
      oneLiner:
        'After your first wireless Bluetooth upgrade from Stock 1.2.5, hold the knob for 2–3 seconds to power on.',
      detail:
        'Whether upgraded from macOS, Windows, Linux, Android, or iOS over Bluetooth, the first upgrade from Stock 1.2.5 finishes in a solid blue standby state with Bluetooth disconnected. Press and hold the physical knob for 2–3 seconds to boot into the new firmware.',
      tip: 'No need to unplug power when you see the solid blue light; a 2–3 second knob hold completes startup.',
    },
    keywords: [
      'blue',
      'led',
      'reboot',
      'ota',
      'ble',
      'ios',
      'android',
      '蓝灯',
      '常亮',
      '待机',
      '长按',
      '旋钮',
      '首次升级',
    ],
  },
  {
    id: 'abs-vs-rel-vol',
    category: 'app_features',
    zh: {
      term: '绝对音量 vs 相对步进音量',
      badge: '音量模式',
      oneLiner:
        '绝对模式直接拖到目标档位；相对模式按当前固件档位自动适配步进微调，适合快捷键与浮窗。',
      detail:
        '绝对音量滑块把音箱音量直接设定到指定档位，适合一次拉到位；相对步进音量则以当前音量为基准做等量增减，并会随固件分辨率自动调整步长（0–100 精细模式提供 ±1 / ±5 快捷步进，扩展 ±10；旧版 0–16 档模式提供 ±1 / ±2，扩展 ±3），在托盘快捷浮窗或全局快捷键里操作更顺手、不易突然炸耳。另外，本应用在 v2 0–100 档下按 0.5 dB 线性步进（-50.0 至 0.0 dB），而 macOS、Windows 与 Linux 系统音量滑块采用非线性听感曲线（如 Studio 10% / -45.0 dB 在 macOS 控制中心约显示 1%），两边滑块位置不同属于正常现象，实际 dB 响度完全同步。',
      tip: '深夜听歌推荐在状态栏浮窗用 ±1 步进微调，避免误拖滑块导致音量骤增。',
    },
    en: {
      term: 'Absolute Volume vs. Relative Step Volume',
      badge: 'Volume Mode',
      oneLiner:
        'Absolute jumps straight to a target level; Relative nudges with step sizes matched to your firmware scale.',
      detail:
        'Absolute mode drags directly to an exact speaker volume step. Relative mode applies fine offsets from wherever the volume currently sits, dynamically scaling with the active volume range (±1 / ±5, extended ±10 on 0–100 fine mode; ±1 / ±2, extended ±3 on legacy 0–16 mode) so shortcuts and the quick tray popover stay smooth and predictable. Note that Studio uses linear 0.5 dB steps on v2 0–100 (-50.0 to 0.0 dB), whereas macOS, Windows, and Linux system sliders apply a nonlinear perceptual curve (for example, 10% / -45.0 dB in Studio appears near 1% in macOS Control Center), so different bar positions are normal while actual dB loudness stays 100% synced.',
      tip: 'For late-night listening, ±1 relative steps in the quick popover help prevent accidental volume jumps.',
    },
    keywords: [
      'volume',
      'absolute',
      'relative',
      'step',
      'curve',
      'scale',
      'sync',
      '绝对音量',
      '相对音量',
      '步进',
      '曲线',
      '刻度',
      '同步',
      '快捷键',
      '浮窗',
    ],
  },
  {
    id: 'boot-default-source',
    category: 'app_features',
    zh: {
      term: '通电默认输入源',
      badge: '开机直达',
      oneLiner: '指定每次通电开机自动切入的音源通道，省去伸手摸音箱背面旋钮切源。',
      detail:
        '如果你的 MM3A 长期固定接在电脑 USB 或电视光纤上，可以提前把通电默认输入源设为对应通道。下次重新通电开机时音箱会自动直达该输入，无需再手动按旋钮逐个轮切。',
      tip: '该功能需在 v2-full 固件下启用；如果多台设备轮流用，也可选择记住上次通道。',
    },
    en: {
      term: 'Power-On Default Input Source',
      badge: 'Boot Source',
      oneLiner:
        'Automatically selects your preferred input channel on power-on so you skip manual switching.',
      detail:
        'If your MM3A stays dedicated to a computer over USB or a TV over Optical, set that input as the power-on default. Every startup will land straight on your chosen source without reaching behind the speaker.',
      tip: 'Available on v2-full firmware; choose last-used if you rotate between several devices.',
    },
    keywords: ['boot', 'default', 'source', 'input', '通电默认', '默认输入源', '开机', '切源'],
  },
];
