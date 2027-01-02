import type { GlossaryTermEntry } from './types';

export const AUDIO_BASICS_GLOSSARY_TERMS: readonly GlossaryTermEntry[] = [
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
        'SBC 是通用基础编码；AAC 是苹果设备主力编码，听感均衡省电；Sony LDAC 在安卓设备上最高可达 990 kbps，细节更丰富，但对无线环境与缓冲要求更高，与「蓝牙一拖二」互斥，延迟也会略大于常规编码。',
      tip: 'Mac 与 iPhone 保持 AAC 即可；安卓听歌选 LDAC 时若偶发卡顿可临时关闭，靠近 USB 3.0 集线器或无线接收器时优先拉远距离。',
    },
    en: {
      term: 'Bluetooth Codecs (SBC / AAC / Sony LDAC) & Latency (ms)',
      badge: 'Bluetooth Codec',
      oneLiner:
        'Each Bluetooth codec balances audio bitrate, wireless stability, and audio-video delay.',
      detail:
        'SBC is the universal baseline, AAC is the primary codec on Apple devices with balanced quality, and Sony LDAC reaches up to 990 kbps on Android for higher detail while needing stronger signal headroom, slightly more buffering, and turning off Bluetooth Multipoint.',
      tip: 'Keep AAC on Apple devices; on Android switch off LDAC temporarily if congestion causes stutter, and keep distance from USB 3.0 hubs or 2.4 GHz receivers.',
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
];
