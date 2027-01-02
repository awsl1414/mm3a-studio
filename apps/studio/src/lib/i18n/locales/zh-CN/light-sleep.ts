export const lightSleep = {
  led: {
    title: '面板指示灯',
    subtitle: '调光、熄屏与 RGB 色彩',
    previewTooltip: '实时灯色预览',
    blackoutTitle: '夜间熄屏',
    blackoutDesc: '仅关闭面板指示灯',
    blackoutAriaLabel: '夜间熄屏',
    dimmingLabel: '灯光亮度',
    brightnessAriaLabel: '灯光亮度',
    modeLabel: '灯效模式',
    modeAriaLabel: '灯效模式',
    modeStock: '跟随输入源',
    modeCustomRgb: '自定义颜色',
    modeMusicRhythm: '音乐律动',
    musicRhythmHint: '随播放音量动态律动，亮度为 0 时保持熄灯',
    selectColorAriaLabel: (hex: string) => `选择灯色 ${hex}`,
    rgbLabel: 'RGB',
  },
  sleepAndLabs: {
    title: '电源与休眠',
    subtitle: '无信号休眠与定时关机',
    soundAndBootTitle: '声音与启动',
    wirelessTitle: '蓝牙与无线',
    autoSleepTitle: '无信号自动休眠',
    autoSleepDesc:
      '作用于全部 5 路输入（蓝牙 / USB / AUX / 光纤 / 同轴）。开启后在长时间无信号时让功放进入低功耗待机（有声音自动唤醒）；关闭（常亮待机）会同时取消蓝牙断连 3 分钟自动关机，并避免极小音量起音时的唤醒截断。',
    autoSleepAriaLabel: '自动休眠开关',
    sleepDurationLabel: '休眠时长',
    sleepDurationValue: (minutes: number, _seconds: number) => `${minutes} 分钟`,
    sleepStockDefaultValue: (minutes: number) => `默认（约 ${minutes} 分钟）`,
    sleepDisabledValue: '常亮待机',
    sleepDurationAriaLabel: '休眠时长',
    offTimerTitle: '定时关机',
    offTimerDesc:
      '跨全部输入源的全局倒计时，到点后将完全关闭音箱电源（需长按旋钮重新开机）；重启后自动清零，不写音箱存储。',
    offTimerPureBleDisabledHint: '定时关机需通过 USB-C 连接设置，当前纯蓝牙模式不可用。',
    offTimerUsbOnlyBadge: '仅 USB',
    offTimerAriaLabel: '定时关机开关',
    offTimerMinutesLabel: (minutes: number) => `${minutes}m`,
    promptToneTitle: '静音提示音',
    promptToneDesc: '关闭开关机、切源、蓝牙配对/连接与最大音量提示音（可随时恢复）',
    promptToneAriaLabel: '静音提示音',
    bootDefaultTitle: '通电默认输入源',
    followLastShutdown: '上次',
    usbKeepBleTitle: 'USB 模式保持蓝牙连接',
    usbKeepBleDesc: '有线 USB 播放时保持蓝牙待机，方便手机遥控；会多出一个同名蓝牙音频入口',
    usbKeepBleInfoTip:
      '开启后，有线 USB 播放时蓝牙仍保持待机，方便手机端随时调音。代价是系统声音列表会同时出现 USB 与蓝牙两个同名设备，且与「蓝牙一拖二」同开时会维持双设备待机监听。',
    usbKeepBleDualDeviceNotice:
      '注意区分设备：开启后系统声音输出列表会同时出现「USB 有线」与「蓝牙」两个同名 MM3A 设备；当前在 USB 模式下请务必选中 USB 输出（选到蓝牙通道不会出声）。',
    usbKeepBleAriaLabel: 'USB 模式保持蓝牙连接开关',
    btGameTitle: '游戏低延迟（60–80ms）',
    btGameDesc: '缩短缓冲降低音画延迟（常规音乐 280ms），无线干扰环境下更易卡顿',
    btGameInfoTip:
      '开启后会将蓝牙音频缓冲从常规约 280ms 缩短至约 60–80ms（SBC 约 60ms / AAC 约 80ms），适合游戏与追剧音画同步；代价是抗干扰余量减小，靠近 USB 3.0 集线器或 2.4 GHz 无线接收器时听歌更易卡顿，建议日常听歌保持关闭。需 v2-full 固件支持。',
    btGameAriaLabel: '游戏低延迟（60–80ms）开关',
    ldacTitle: 'Sony LDAC 高码率',
    ldacDesc: '安卓最高 990 kbps，高码率对无线干扰更敏感（与一拖二互斥）',
    ldacInfoTip:
      '安卓设备支持最高 990 kbps 传输细节；苹果设备（Mac / iPhone）仍使用 AAC。高码率对 2.4 GHz 拥塞更敏感，若偶发卡顿可临时关闭 LDAC 或保持音箱远离 USB 3.0 与无线接收器。开启一拖二时会自动关闭 LDAC。',
    ldacMultipointDisabledHint: '与一拖二互斥，关闭一拖二后可重新开启 LDAC',
    ldacAriaLabel: 'Sony LDAC 开关',
    btLdacLowLatencyNotice:
      '同时开启说明：Mac / iPhone 走 AAC 正常享受 ~80ms 低延迟；安卓若正使用 LDAC 990kbps 出现延迟偏高或偶发卡顿，建议临时关闭 LDAC。',
    multipointTitle: '蓝牙一拖二',
    multipointLabsBadge: '实验',
    multipointDesc: '双设备同时待机切换（自动关闭 LDAC，单设备聆听关闭更稳）',
    multipointInfoTip:
      '允许两台蓝牙设备同时保持连接并随时切换播放，代价是会占用额外无线监听时间，并在开启时自动关闭 Sony LDAC。若仅用单台设备听歌或偶发卡顿，关闭一拖二可获得更稳定的蓝牙连接。',
    multipointAriaLabel: '蓝牙一拖二开关',
    multipointModalTitle: '启用蓝牙一拖二',
    multipointModalBody:
      '开启后将自动关闭 Sony LDAC 并回退至 AAC / SBC；当前蓝牙音频会短暂重连，同时自动开放第二台设备配对窗口。',
    multipointModalGameModeWarningTitle: '当前已开启游戏低延迟模式',
    multipointModalGameModeWarningBody:
      '同时开启「游戏低延迟」与「蓝牙一拖二」会显著增加无线卡顿风险。v2-full 固件会自动追加 +40ms 安全缓冲（约 100ms / 120ms），仍建议日常听歌关闭低延迟，或单设备使用时关闭一拖二。',
    multipointAckRiskLabel: '已知晓一拖二为实验功能，切源可能略增延迟',
    multipointDisableLdacLabel: '允许自动关闭 Sony LDAC 以保持稳定',
    multipointConfirmEnable: '确认开启',
    multipointEnabling: '开启中…',
    multipointCancel: '取消',
    multipointActiveBadge: '已开启 · LDAC 已关闭（双设备待机监听中，单设备建议关闭）',
    advisories: {
      gameAndMultipointTitle: '高风险组合：低延迟与一拖二同时开启',
      gameAndMultipointBodyV2Full:
        '双设备监听会占用额外无线时间，而低延迟会缩短音频缓冲，两者叠加会明显放大卡顿风险。v2-full 固件已自动追加 +40ms 安全缓冲（约 100ms / 120ms），仍建议听歌时关闭游戏低延迟，或单设备使用时关闭一拖二。',
      gameAndMultipointBodyGeneric:
        '双设备监听会占用额外无线时间，而低延迟会缩短音频缓冲，两者叠加会明显放大卡顿风险。建议听歌时关闭游戏低延迟，或仅用单台设备时关闭一拖二。',
      gameAndLdacTitle: '高风险组合：低延迟与 LDAC 同时开启',
      gameAndLdacBody:
        '高码率 LDAC 990kbps 叠加超短低延迟缓冲，对 2.4 GHz 环境拥塞十分敏感。Mac / iPhone 使用 AAC 可正常保持约 80ms 低延迟；若安卓播放出现卡顿或延迟偏高，建议关闭其中一项以换取流畅播放。',
      multipointAndUsbKeepaliveTitle: '组合提醒：一拖二与 USB 蓝牙保活同时开启',
      multipointAndUsbKeepaliveBody:
        '有线 USB 播放期间，两台蓝牙设备仍会保持待机连接，可能触发手机或平板的意外抢占播放，并带来额外的无线待机活动。如无需双设备遥控，建议关闭其中一项。',
      gameActiveTitle: '低延迟短缓冲已开启（约 80ms，常规约 280ms）',
      gameActiveBody:
        '适合游戏与影音口型同步。若听歌时在 USB 3.0 集线器或 2.4 GHz 无线接收器附近出现卡顿，可关闭低延迟恢复完整抗卡顿缓冲。',
      multipointActiveTitle: '一拖二双设备待机已开启',
      multipointActiveBody:
        '如需连接新的第二台设备，请直接打开另一台设备的蓝牙搜索「MOONDROP MM3A」；若当前已连接一台设备且新设备未搜到，点击下方「进入配对」即可在不中断第一台设备的情况下开放搜索。若仅单机聆听且偶发断续，关闭一拖二可提升无线稳定性。',
      btStandbyInUsbTitle: '当前为 USB 有线模式，蓝牙已休眠待机',
      btStandbyInUsbBody:
        '因「USB 模式保持蓝牙连接」未开启，实时蓝牙控制与配对操作已暂停。如需在 USB 播放时配对或调节蓝牙选项，请先开启该选项或切换至蓝牙输入。',
    },
    btMaintenanceLabel: '配对与重置',
    btEnterPairingButton: '进入配对',
    btEnterPairingTooltipMultipoint:
      '一拖二已开启：保持第一台已连接设备在线并开放第二台设备配对；若双连接槽位已满，将断开当前蓝牙音频以配对新设备。',
    btEnterPairingTooltipSingle: '断开当前蓝牙音频连接并开放配对窗口，供新设备搜索连接。',
    btEnterPairingToastMultipoint:
      '已开放配对窗口：有空位时保持第一台设备在线，双槽位已满时会断开当前音频。',
    btEnterPairingToastSingle:
      '已断开当前蓝牙音频并开放配对窗口，请在另一台设备搜索「MOONDROP MM3A」。',
    btClearPdlButton: '清空列表',
    btClearPdlModalTitle: '确认清空蓝牙配对列表',
    btClearPdlModalBody: '将立即断开当前蓝牙连接并清除音箱保存的全部已配对设备记录。',
    btClearPdlModalHint: '清空后需在手机或电脑端重新搜索并配对音箱，有线 USB 输入不受影响。',
    btClearPdlConfirmAction: '确认清空列表',
    btClearPdlClearing: '清空中…',
    btResetPowerOffButton: '重置并关机',
    btResetModalTitle: '确认清除蓝牙配对并关机',
    btResetModalBody: '将清空全部蓝牙配对记录并立即关闭音箱电源，后续需重新通电并手动配对。',
    btResetConfirmCheckbox: '我已了解将清空蓝牙配对记录并关闭电源',
    btResetConfirmExecute: '确认清除并关机',
    btResetExecuting: '执行中…',
  },
} as const;
