import type { StudioLocale } from '../i18n/types';

export type GlossaryCategoryId = 'audio_basics' | 'app_features';

export interface GlossaryTermCopy {
  readonly term: string;
  readonly badge?: string;
  readonly oneLiner: string;
  readonly detail: string;
  readonly tip?: string;
}

export interface GlossaryTermEntry {
  readonly id: string;
  readonly category: GlossaryCategoryId;
  readonly zh: GlossaryTermCopy;
  readonly en: GlossaryTermCopy;
  readonly keywords: readonly string[];
}

export const GLOSSARY_CATEGORIES: readonly GlossaryCategoryId[] = ['audio_basics', 'app_features'];

export const GLOSSARY_TERMS: readonly GlossaryTermEntry[] = [
  // ==================== 通用音响与声学名词 (14) ====================
  {
    id: 'peq',
    category: 'audio_basics',
    zh: {
      term: 'PEQ（参数均衡器）',
      badge: 'Parametric EQ',
      oneLiner: '可自由指定频率、增减幅度与影响宽度的精细调音工具。',
      detail:
        '传统图示均衡器只能拖动几个固定频点，而参数均衡器允许你精确选中任意频率（例如 125 Hz 的桌面低频嗡嗡声），再单独调节增减幅度与带宽，既能精准修补房间缺陷，也能微调个人喜欢的音色。',
      tip: '新手建议先从削减明显突兀的频段开始，往往比大幅拉高其他频段更自然耐听。',
    },
    en: {
      term: 'PEQ (Parametric Equalizer)',
      badge: 'Parametric EQ',
      oneLiner: 'A precision tone-shaping tool with free control over frequency, gain, and width.',
      detail:
        'Unlike fixed-band graphic equalizers, a parametric EQ lets you target any exact frequency (such as a 125 Hz desk resonance) and control both how much to adjust it and how wide the change spreads.',
      tip: 'Start by gently cutting harsh or boomy peaks before boosting other regions.',
    },
    keywords: ['peq', 'eq', 'parametric', '均衡器', '参数均衡', '调音', '频段'],
  },
  {
    id: 'freq-hz',
    category: 'audio_basics',
    zh: {
      term: '频响曲线与赫兹（Hz）',
      badge: '20 Hz – 20 kHz',
      oneLiner: '赫兹表示声音的高低，频响曲线展示各频段响度的整体分布。',
      detail:
        '人耳听觉范围约在 20 Hz 到 20 kHz 之间。一般可粗略分为三段：20–250 Hz 负责鼓点与低音厚实感，250 Hz–4 kHz 承载人声主干与乐器主体，4–20 kHz 带来清脆细节与空气感泛音。',
      tip: '觉得声音闷可留意 3–8 kHz，觉得低音糊可先排查 80–200 Hz 是否偏多。',
    },
    en: {
      term: 'Frequency Response & Hertz (Hz)',
      badge: '20 Hz – 20 kHz',
      oneLiner:
        'Hertz measures pitch height, and a response curve maps loudness across all pitches.',
      detail:
        'Human hearing spans roughly 20 Hz to 20 kHz: 20–250 Hz carries kick drums and warmth, 250 Hz–4 kHz holds vocals and instrument bodies, and 4–20 kHz adds crisp detail and airy harmonics.',
      tip: 'For muffled vocals check 3–8 kHz; for muddy bass check 80–200 Hz first.',
    },
    keywords: ['hz', 'khz', 'frequency', 'fr', '赫兹', '频响', '曲线', '低频', '中频', '高频'],
  },
  {
    id: 'gain-db',
    category: 'audio_basics',
    zh: {
      term: '增益与分贝（dB）',
      badge: 'Decibel',
      oneLiner: '衡量音量或频段响度增减的对数单位，小幅改动就能听出差别。',
      detail:
        '分贝采用对数刻度：大约 +3 dB 代表能量翻倍，+10 dB 听感上约接近响一倍。在均衡器里，正值表示加强该频段，负值表示减弱该频段。',
      tip: '日常微调控制在 ±1 到 ±3 dB 通常最顺耳，过度猛拉容易让音色发虚或失真。',
    },
    en: {
      term: 'Gain & Decibels (dB)',
      badge: 'Decibel',
      oneLiner: 'A logarithmic unit for loudness changes where small adjustments go a long way.',
      detail:
        'Because decibels are logarithmic, +3 dB roughly doubles acoustic power and +10 dB sounds about twice as loud. Positive gain boosts a frequency region, while negative gain attenuates it.',
      tip: 'Subtle tweaks of ±1 to ±3 dB usually sound cleaner and more natural than steep boosts.',
    },
    keywords: ['db', 'gain', 'decibel', '增益', '分贝', '响度', '音量'],
  },
  {
    id: 'q-factor',
    category: 'audio_basics',
    zh: {
      term: 'Q 值（品质因数 / 带宽）',
      badge: 'Q Factor',
      oneLiner: '决定一个调音频段影响的胖瘦范围：Q 越大越窄，Q 越小越宽。',
      detail:
        '高 Q 值（例如 4.0–8.0）像手术刀，只精准削掉某一个刺耳尖峰或房间驻波，不连累旁边频段；低 Q 值（例如 0.5–1.2）像宽刷子，用来平滑润色一整片暖度或明亮度。',
      tip: '修补共振尖峰用高 Q 配合负增益，整体风格微调优先用 0.7–1.4 的偏宽 Q 值。',
    },
    en: {
      term: 'Q Factor (Bandwidth)',
      badge: 'Q Factor',
      oneLiner:
        'Controls how narrow or wide an EQ filter is: higher Q is narrower, lower Q is wider.',
      detail:
        'A high Q (such as 4.0–8.0) acts like a scalpel to tame a single harsh peak or room resonance without disturbing neighboring notes, while a low Q (0.5–1.2) gently tilts a broad tonal region.',
      tip: 'Use higher Q for surgical cuts on resonances and wider Q (0.7–1.4) for broad tonal shaping.',
    },
    keywords: ['q', 'q值', 'q 值', 'q-factor', 'bandwidth', '品质因数', '带宽', '胖瘦'],
  },
  {
    id: 'filter-types',
    category: 'audio_basics',
    zh: {
      term: '滤波类型（PK 峰值 / LS 低架 / HS 高架）',
      badge: 'PK · LS · HS',
      oneLiner: '决定均衡器拉出曲线的形状：局部小山丘或整片台阶。',
      detail:
        'PK（峰值滤波）像一座钟形小山丘，只抬高或压低中心频点附近；LS（低架滤波）像台阶一样整体抬升或压低该频点以下的全部低频；HS（高架滤波）则统一调整该频点以上的整片高频亮度。',
      tip: '想让整首曲子更有氛围感或更柔和，优先用 LS / HS；想改某个具体频点再用 PK。',
    },
    en: {
      term: 'Filter Types (PK / LS / HS)',
      badge: 'PK · LS · HS',
      oneLiner: 'Defines the shape of an EQ adjustment: a local bell curve or a broad shelf.',
      detail:
        'PK (Peaking) forms a bell curve around one target frequency. LS (Low Shelf) lifts or lowers all bass below the chosen frequency like a step, and HS (High Shelf) lifts or softens all treble above it.',
      tip: 'Use LS or HS for broad warmth and brightness shifts; use PK for focused spot fixes.',
    },
    keywords: ['pk', 'ls', 'hs', 'peaking', 'shelf', '滤波', '峰值', '低架', '高架'],
  },
  {
    id: 'pregain-clipping',
    category: 'audio_basics',
    zh: {
      term: '预增益与削波（Clipping / 0 dBFS）',
      badge: 'Headroom',
      oneLiner: '给数字信号留出顶棚余量，避免抬高 EQ 后出现破音炸耳。',
      detail:
        '数字音频的最大不失真顶棚是 0 dBFS。如果你在均衡器里把某些频段抬高了 +4 dB，大动态段落就可能撞到顶棚被硬切平，产生沙哑破音（削波）。配合约 -4 dB 的负预增益就能留出安全余量。',
      tip: '只要方案里存在正增益频段，记得顺手把预增益设成不小于最高正增益的负值。',
    },
    en: {
      term: 'Pre-Gain & Clipping (0 dBFS)',
      badge: 'Headroom',
      oneLiner:
        'Lowers overall digital level before EQ so boosted frequencies stay clean and distortion-free.',
      detail:
        'Digital audio hits a hard ceiling at 0 dBFS. Boosting any band by +4 dB can push loud peaks past that ceiling, flattening the waveform into audible crackling (clipping). Adding negative pre-gain restores safe headroom.',
      tip: 'Whenever you boost bands above 0 dB, match the tallest boost with negative pre-gain.',
    },
    keywords: [
      'pregain',
      'pre-gain',
      'clipping',
      '0 dbfs',
      'headroom',
      '预增益',
      '削波',
      '破音',
      '防削波',
    ],
  },
  {
    id: 'sample-rate-bit-depth',
    category: 'audio_basics',
    zh: {
      term: '采样率与位深（如 24-bit / 96 kHz）',
      badge: 'PCM Format',
      oneLiner: '采样率是每秒记录音频的次数，位深决定动态强弱的细腻程度。',
      detail:
        '常见规格有 CD 的 44.1 kHz、视频与游戏常用的 48 kHz，以及高解析音乐的 96 kHz；位深通常为 16-bit 或 24-bit。24-bit 能提供充裕的音量调节余量，但并不是采样率越高听感就一定越好。',
      tip: '桌面日常使用保持系统默认 24-bit / 48 kHz 或与片源一致即可，无需盲目升频。',
    },
    en: {
      term: 'Sample Rate & Bit Depth (e.g. 24-bit / 96 kHz)',
      badge: 'PCM Format',
      oneLiner:
        'Sample rate is how often audio is captured per second; bit depth sets dynamic precision.',
      detail:
        'CD music uses 44.1 kHz, video and games typically use 48 kHz, and hi-res audio often uses 96 kHz. 24-bit gives generous headroom for digital volume control, while upsampling beyond the source rarely adds real detail.',
      tip: '24-bit / 48 kHz or matching your music source is a sensible default without forced upsampling.',
    },
    keywords: [
      'sample rate',
      'bit depth',
      'khz',
      '24-bit',
      '96 khz',
      '48 khz',
      '采样率',
      '位深',
      '高解析',
    ],
  },
  {
    id: 'dac-inputs',
    category: 'audio_basics',
    zh: {
      term: 'DAC 与五路输入（USB / 光纤 / 同轴 / 蓝牙 / AUX）',
      badge: '5 Inputs',
      oneLiner: 'DAC 负责把数字信号转成声音，五路接口覆盖电脑、电视、手机与模拟器材。',
      detail:
        'USB（支持 macOS / Windows / Linux 电脑及 Android USB OTG）、光纤与同轴都属于数字直连，抗干扰最好，其中光纤还能隔离电脑地环路杂音；蓝牙无线覆盖 iOS（纯蓝牙控制）、Android 与电脑端；AUX 走模拟线适合接黑胶唱放或桌面解码器。',
      tip: '电脑或安卓手机直连优先 USB，有电流滋滋声时换光纤立竿见影；iPhone / iPad 通过蓝牙即可无线操控与聆听。',
    },
    en: {
      term: 'DAC & Five Inputs (USB / Optical / Coaxial / Bluetooth / AUX)',
      badge: '5 Inputs',
      oneLiner:
        'A DAC converts digital audio into sound across computers, TVs, phones, and analog gear.',
      detail:
        'USB (macOS, Windows, Linux, and Android USB OTG), Optical, and Coaxial carry clean digital audio with strong noise immunity, and Optical also breaks ground-loop hum. Bluetooth covers iOS (pure Bluetooth control), Android, and desktops; AUX handles analog turntables or external DACs.',
      tip: 'Use USB or Optical on desktops and Android OTG; use Bluetooth on iOS for wireless playback and control.',
    },
    keywords: [
      'dac',
      'usb',
      'otg',
      'optical',
      'coaxial',
      'aux',
      'bluetooth',
      'ios',
      'android',
      'macos',
      'windows',
      'linux',
      '光纤',
      '同轴',
      '蓝牙',
      '输入',
      '解码',
    ],
  },
  {
    id: 'monitor-vdsf',
    category: 'audio_basics',
    zh: {
      term: '监听平直（Monitor）与 VDSF 目标曲线',
      badge: 'Target Curve',
      oneLiner: '两种典型调音方向：原汁原味中性还原，或自然耐听的水月雨声学参考。',
      detail:
        '监听平直强调不额外染色，方便剪辑、编曲或听清录音原本的细节；VDSF 是水月雨结合人耳声学偏好建立的自然目标曲线，在保持还原度的同时让中高频衔接更顺滑、久听不累。',
      tip: '混音审片用监听模式，日常听歌追剧不妨对比试试 VDSF，选耳朵最舒服的即可。',
    },
    en: {
      term: 'Flat Monitor vs. VDSF Target Curve',
      badge: 'Target Curve',
      oneLiner:
        'Two reference voicing philosophies: neutral studio flatness versus natural long-session balance.',
      detail:
        'Monitor mode aims for uncolored accuracy suited to editing, mixing, and critical listening. VDSF is MOONDROP’s acoustic reference curve designed for natural vocal timbre and fatigue-free enjoyment.',
      tip: 'Use Monitor for production work and compare VDSF for relaxed music listening.',
    },
    keywords: ['monitor', 'vdsf', 'target', '监听', '平直', '目标曲线', '水月雨'],
  },
  {
    id: 'balance-mono',
    category: 'audio_basics',
    zh: {
      term: '左右平衡与单声道监听（Mono）',
      badge: 'Balance & Mono',
      oneLiner: '左右平衡用来拉正偏心的声音结像，单声道把左右合并检查人声与相位。',
      detail:
        '书桌靠墙或坐姿偏左偏右时，一侧声音可能显得更响，微调左右声道平衡即可把人声重新拉回正中央。开启单声道后左右声道混合输出，适合听清播客人声或排查混音里的相位抵消问题。',
      tip: '播一首熟悉的人声独唱，一边闭眼听一边微调平衡，直到歌手稳稳站在屏幕正中。',
    },
    en: {
      term: 'L/R Balance & Mono Monitoring',
      badge: 'Balance & Mono',
      oneLiner:
        'Balance re-centers off-axis stereo imaging; Mono sums left and right to check vocals and phase.',
      detail:
        'When a desk sits near a side wall or you sit slightly off-center, small L/R balance trims bring vocals back to the middle. Mono combines both channels to clarify podcasts or reveal phase cancellations in mixes.',
      tip: 'Play a centered vocal track and trim balance in small steps until the voice locks onto screen center.',
    },
    keywords: ['balance', 'mono', 'stereo', '左右平衡', '平衡', '单声道', '结像', '相位'],
  },
  {
    id: 'bt-codecs',
    category: 'audio_basics',
    zh: {
      term: '蓝牙编码（SBC / AAC / Sony LDAC）与延迟（ms）',
      badge: 'Bluetooth Codec',
      oneLiner: '不同蓝牙编码在音质码率、抗干扰稳定性与音画延迟之间各有侧重。',
      detail:
        'SBC 是通用基础编码；AAC 是苹果设备主力编码，听感均衡省电；Sony LDAC 在安卓设备上最高可达 990 kbps，细节更丰富，但对无线环境与缓冲要求更高，延迟也会略大于常规编码。',
      tip: 'Mac 与 iPhone 保持 AAC 即可；安卓听无损选 LDAC，看剧打游戏则优先关注低延迟。',
    },
    en: {
      term: 'Bluetooth Codecs (SBC / AAC / Sony LDAC) & Latency (ms)',
      badge: 'Bluetooth Codec',
      oneLiner:
        'Each Bluetooth codec balances audio bitrate, wireless stability, and audio-video delay.',
      detail:
        'SBC is the universal baseline, AAC is the primary codec on Apple devices with balanced quality, and Sony LDAC reaches up to 990 kbps on Android for higher detail while needing stronger signal headroom and slightly more buffering.',
      tip: 'Keep AAC on Apple devices; use LDAC on Android for music and favor lower latency for games.',
    },
    keywords: ['sbc', 'aac', 'ldac', 'codec', 'latency', 'ms', '蓝牙编码', '码率', '延迟'],
  },
  {
    id: 'autoeq-room-cal',
    category: 'audio_basics',
    zh: {
      term: 'AutoEQ、房间校准与 APO / REW 文件',
      badge: 'Calibration',
      oneLiner: '自动拟合目标曲线、修正桌面低频驻波，并与常见电脑调音文件互通。',
      detail:
        '书桌和墙面反射常在特定低频处堆出嗡嗡声。用麦克风测出实测曲线后，AutoEQ 会自动计算一组 PEQ 参数逼近目标曲线；生成的参数还可与 Equalizer APO 或 REW 文本格式互相导入导出。',
      tip: '校准时重点修正 300 Hz 以下的明显低频峰，高频区域适度保留自然特性会更耐听。',
    },
    en: {
      term: 'AutoEQ, Room Calibration & APO / REW Files',
      badge: 'Calibration',
      oneLiner:
        'Automatically fits your speaker response to a target curve and exchanges standard EQ files.',
      detail:
        'Desks and walls often reinforce narrow bass frequencies into boomy resonances. AutoEQ computes PEQ filters from a measurement curve toward a target, and standard APO or REW text formats let you import and share results easily.',
      tip: 'Focus room correction mainly on pronounced bass peaks below 300 Hz for the most natural result.',
    },
    keywords: [
      'autoeq',
      'apo',
      'rew',
      'room',
      'calibration',
      '房间校准',
      '驻波',
      '自动拟合',
      '麦克风',
    ],
  },
  {
    id: 'vu-meter',
    category: 'audio_basics',
    zh: {
      term: '实时电平表（VU Meter）',
      badge: 'Level Meter',
      oneLiner: '用动态光柱直观展示左右声道当前响度与接近满幅的余量。',
      detail:
        '电平表能帮你一眼看清左右声道是否对称、信号是否已经正常进入音箱，以及大动态瞬间是否逼近 0 dBFS 满幅区域，是排查没声音、偏音和过载失真的直观仪表。',
      tip: '如果指针或光柱长期顶在红区不动，说明前端输出或增益偏高，适当调低更安全。',
    },
    en: {
      term: 'Real-Time Level Meter (VU Meter)',
      badge: 'Level Meter',
      oneLiner: 'Visualizes left and right signal loudness and remaining headroom in real time.',
      detail:
        'A level meter lets you verify signal flow, check left-right symmetry, and spot when loud transients approach full scale so you can avoid overload distortion.',
      tip: 'If the meter stays pinned near the top red zone, lower the source level or EQ pre-gain.',
    },
    keywords: ['vu', 'meter', 'level', '电平表', '实时电平', '满幅', '余量'],
  },
  {
    id: 'active-crossover',
    category: 'audio_basics',
    zh: {
      term: '有源二分频监听',
      badge: 'Bi-Amped Active',
      oneLiner: '音箱内置独立功放分别驱动高音与低音单元，频段分工清晰、失真更低。',
      detail:
        '有源音箱无需外接大块头功放，插电接音源即可开声；二分频设计先把音频按高低频精准分流，再分别交给对应功放驱动高音与低音喇叭，动态响应更利落、桌面近场听感更干净。',
      tip: '摆放时尽量让高音单元朝向耳朵高度，能显著提升高频清晰度与声场定位。',
    },
    en: {
      term: 'Active Two-Way Monitor',
      badge: 'Bi-Amped Active',
      oneLiner:
        'Built-in amplifiers independently drive the tweeter and woofer for cleaner separation.',
      detail:
        'Active speakers include dedicated power amplifiers inside the cabinet, eliminating external amps. Splitting highs and lows before amplification keeps each driver in its ideal range with lower distortion.',
      tip: 'Aim the tweeters near ear level for clearer treble focus and sharper stereo imaging.',
    },
    keywords: [
      'active',
      'crossover',
      'monitor',
      'bi-amp',
      '有源',
      '二分频',
      '功放',
      '高音',
      '低音',
    ],
  },

  // ==================== MM3A Studio 软件与音箱功能 (12) ====================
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
      oneLiner: '缩短蓝牙缓冲让音画更同步，Mac / iPhone 可安心同开，安卓高码率卡顿可临时关 LDAC。',
      detail:
        '开启低延迟模式后会压缩蓝牙接收缓冲，把延迟压低至约 60–80 ms（SBC 约 60 ms、AAC 约 80 ms），看剧打游戏口型更贴合。Mac 和 iPhone 走 AAC 编码，同开十分稳定；安卓走 LDAC 990 kbps 时若因环境干扰偶发卡顿，可临时关闭 LDAC。',
      tip: '音游或竞技游戏时若桌面条件允许，优先用 USB 有线直连可获得更低延迟。',
    },
    en: {
      term: 'Low-Latency Mode (60–80 ms) & LDAC Coexistence',
      badge: 'Low Latency',
      oneLiner:
        'Shrinks Bluetooth buffering for tighter lip-sync; stable with AAC on Apple devices.',
      detail:
        'Low-Latency Mode trims Bluetooth buffering to roughly 60–80 ms (about 60 ms on SBC and 80 ms on AAC) for snappier games and video. Apple devices use AAC and run smoothly alongside it; on Android with 990 kbps LDAC, switch off LDAC temporarily if wireless interference causes stutters.',
      tip: 'For rhythm or competitive games at a desk, wired USB remains the lowest-latency choice.',
    },
    keywords: [
      'low latency',
      'game',
      'ldac',
      'aac',
      '60ms',
      '80ms',
      '游戏低延迟',
      '低延迟',
      '卡顿',
      '音画同步',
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
        '默认切到 USB 有线输入（电脑或 Android USB OTG）后蓝牙可能会休眠断开；开启该选项后，音箱在用 USB 播放高解析音频的同时仍保持蓝牙控制通道在线，你可以直接用 iOS 或 Android 手机端随时微调音量、灯光或均衡器。',
      tip: '开启后 macOS / Windows 声音输出列表会同时出现两个同名 MM3A 设备（USB 与蓝牙），在 USB 模式下请务必选择 USB 音频设备，选到蓝牙输出会没有声音。',
    },
    en: {
      term: 'Keep Bluetooth Alive in USB Mode',
      badge: 'Dual Link',
      oneLiner:
        'Keeps Bluetooth control connected while playing lossless USB audio from your computer or Android OTG.',
      detail:
        'Normally Bluetooth can go idle during USB playback. Enabling this option keeps the Bluetooth control link awake alongside USB audio so you can still adjust volume, lighting, or EQ from your iOS or Android phone.',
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
        '绝对音量滑块把音箱音量直接设定到指定档位，适合一次拉到位；相对步进音量则以当前音量为基准做等量增减，并会随固件分辨率自动调整步长（0–100 精细模式提供 ±1 / ±5 快捷步进，扩展 ±10；旧版 0–16 档模式提供 ±1 / ±2，扩展 ±3），在托盘快捷浮窗或全局快捷键里操作更顺手、不易突然炸耳。',
      tip: '深夜听歌推荐在状态栏浮窗用 ±1 步进微调，避免误拖滑块导致音量骤增。',
    },
    en: {
      term: 'Absolute Volume vs. Relative Step Volume',
      badge: 'Volume Mode',
      oneLiner:
        'Absolute jumps straight to a target level; Relative nudges with step sizes matched to your firmware scale.',
      detail:
        'Absolute mode drags directly to an exact speaker volume step. Relative mode applies fine offsets from wherever the volume currently sits, dynamically scaling with the active volume range (±1 / ±5, extended ±10 on 0–100 fine mode; ±1 / ±2, extended ±3 on legacy 0–16 mode) so shortcuts and the quick tray popover stay smooth and predictable.',
      tip: 'For late-night listening, ±1 relative steps in the quick popover help prevent accidental volume jumps.',
    },
    keywords: [
      'volume',
      'absolute',
      'relative',
      'step',
      '绝对音量',
      '相对音量',
      '步进',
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

export const GLOSSARY_CATEGORY_COUNTS: Readonly<Record<GlossaryCategoryId, number>> = {
  audio_basics: GLOSSARY_TERMS.filter((entry) => entry.category === 'audio_basics').length,
  app_features: GLOSSARY_TERMS.filter((entry) => entry.category === 'app_features').length,
};

export function getGlossaryTermCopy(
  entry: GlossaryTermEntry,
  locale: StudioLocale,
): GlossaryTermCopy {
  return locale === 'en-US' ? entry.en : entry.zh;
}

function normalizeSearchToken(raw: string): string {
  // 仅折叠汉字相邻空白（如「Q 值」与「Q值」等价），保留英文单词边界避免跨词误命中
  return raw
    .trim()
    .toLowerCase()
    .replace(/(?<=[\u4e00-\u9fff])\s+|\s+(?=[\u4e00-\u9fff])/g, '');
}

export function matchesGlossaryQuery(entry: GlossaryTermEntry, rawQuery: string): boolean {
  const trimmed = rawQuery.trim().toLowerCase();
  if (!trimmed) return true;
  const compact = normalizeSearchToken(rawQuery);

  const fields = [
    entry.id,
    entry.zh.term,
    entry.zh.badge ?? '',
    entry.zh.oneLiner,
    entry.zh.detail,
    entry.zh.tip ?? '',
    entry.en.term,
    entry.en.badge ?? '',
    entry.en.oneLiner,
    entry.en.detail,
    entry.en.tip ?? '',
    ...entry.keywords,
  ];

  return fields.some((field) => {
    const lower = field.toLowerCase();
    return lower.includes(trimmed) || normalizeSearchToken(lower).includes(compact);
  });
}

export function filterGlossaryTerms(
  category: GlossaryCategoryId,
  rawQuery: string,
): GlossaryTermEntry[] {
  return GLOSSARY_TERMS.filter(
    (entry) => entry.category === category && matchesGlossaryQuery(entry, rawQuery),
  );
}

export function countGlossaryMatches(rawQuery: string): Record<GlossaryCategoryId, number> {
  let audioBasics = 0;
  let appFeatures = 0;
  for (const entry of GLOSSARY_TERMS) {
    if (!matchesGlossaryQuery(entry, rawQuery)) continue;
    if (entry.category === 'audio_basics') {
      audioBasics += 1;
    } else {
      appFeatures += 1;
    }
  }
  return {
    audio_basics: audioBasics,
    app_features: appFeatures,
  };
}
