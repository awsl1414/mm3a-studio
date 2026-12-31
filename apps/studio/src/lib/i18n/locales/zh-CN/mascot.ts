export const mascot = {
  departure: {
    user_summon: {
      tag: '星轨召唤',
      speech: '收到召唤，这就跳出来陪你听歌。',
      note: '在桌面陪你一起听歌啦',
    },
    music_groove: {
      tag: '旋律律动',
      speech: '这段旋律真抓耳，我去桌面晃两圈。',
      note: '去桌面跟着节拍晃两圈',
    },
    popover_visit: {
      tag: '浮窗巡视',
      speech: '浮窗打开啦，我去边上帮你看音量。',
      note: '在快捷浮窗旁帮你看音量',
    },
    weather_wonder: {
      tag: '光景漫游',
      speech: '飘起好看的光景啦，我去桌面接一片。',
      note: '去桌面看窗外飘落的光景',
    },
    curious_patrol: {
      tag: '桌角巡逻',
      speech: '坐久啦，我去桌角伸个懒腰巡逻。',
      note: '去桌角伸懒腰巡逻一圈',
    },
  },
  returnHome: {
    user_recall: {
      speech: '收到召回，马上跳回监听席。',
      landedNote: '已回到侧栏监听席。',
    },
    focus_tuning: {
      speech: '进入专业调音啦，我回侧栏盯紧频响。',
      landedNote: '已回到侧栏，陪你盯紧频响。',
    },
    sleepy_rest: {
      speech: '夜深有点困，先回侧栏打个小盹。',
      landedNote: '缩回侧栏打个小盹，随时叫我。',
    },
    pure_monitor: {
      speech: '纯净监听开启，我先安静待命。',
      landedNote: '纯净模式中，安静待命。',
    },
    drag_home: {
      speech: '被你亲手送回监听席啦，安全着陆。',
      landedNote: '被你接回监听席，安全着陆。',
    },
  },
  slot: {
    noteTitle: (name: string) => `${name}的便签`,
    whistleRecallLabel: '召回',
    departingHint: '星月传送中…',
    nearHomeSlotHint: '松手接回监听席',
    nearHomeSlotSubHint: '磁吸感应就绪',
    patrolInviteHint: '想去桌面晃一圈',
    patrolInviteTooltip: '点击放声学伙伴去桌面陪伴',
  },
  interactions: {
    doubleTapLines: [
      '星光小跳跃，今天鼓点真轻快。',
      '旋转音符撒花，声场亮起来啦。',
      '触发开心星轨，继续沉浸听歌吧。',
    ] as const,
    menuOfferCocoa: '递热可可',
    menuOfferCocoaAria: '递一杯热可可给声学伙伴',
    menuEarListen: '贴耳试听',
    menuEarListenAria: '请声学伙伴贴耳试听当前声场',
    cocoaLines: [
      '捧着暖呼呼的热可可，人声更丝滑啦。',
      '抿一口热可可，继续帮你看好声场。',
      '谢谢热可可，香气配柔和低频好治愈。',
    ] as const,
    earListenLines: [
      '中频人声稳立中央，细节舒展。',
      '声场左右自然衔接，高频清透顺滑。',
      '低频收放利落，久听不累。',
    ] as const,
    dragNearHomeBubble: '感应到监听席啦，松手就跳回去。',
  },
} as const;
