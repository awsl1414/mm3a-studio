export const mascot = {
  departure: {
    user_summon: {
      tag: '星轨召唤',
      speech: '收到召唤，星月传送环开启，我这就跳出来陪你听歌。',
      note: '收到召唤，在桌面陪你一起听歌啦',
    },
    music_groove: {
      tag: '旋律律动',
      speech: '这段旋律太抓耳啦，我去桌面跟着节拍晃两圈。',
      note: '去桌面跟着节拍晃两圈啦',
    },
    popover_visit: {
      tag: '浮窗巡视',
      speech: '快捷控制面板打开啦，我去浮窗边上帮你看着音量。',
      note: '去快捷浮窗边上帮你看着音量',
    },
    weather_wonder: {
      tag: '光景漫游',
      speech: '窗外飘起好看的光景啦，我去桌面伸手接一片看看。',
      note: '去桌面伸手接窗外飘落的光景啦',
    },
    curious_patrol: {
      tag: '桌角巡逻',
      speech: '在侧栏坐久啦，我去桌角伸个懒腰顺便巡逻一圈。',
      note: '去桌角伸懒腰顺便巡逻一圈',
    },
  },
  returnHome: {
    user_recall: {
      speech: '收到召回信号，星轨收束，马上跳回监听席。',
      landedNote: '星轨收束完成，稳稳回到侧栏监听席啦。',
    },
    focus_tuning: {
      speech: '要进入专业调音和护航环节啦，我回侧栏帮你盯紧频响。',
      landedNote: '已回到侧栏就位，专注陪你盯紧频响与状态。',
    },
    sleepy_rest: {
      speech: '夜深了有点困，我先溜回星月侧栏打个小盹。',
      landedNote: '悄悄缩回星月侧栏打个小盹，随时叫我哦。',
    },
    pure_monitor: {
      speech: '切入纯净监听模式啦，我乖乖先回星月空间不打扰你。',
      landedNote: '已切入纯净监听，我先在星月空间安静待命。',
    },
    drag_home: {
      speech: '哇，被你亲手送回监听席啦，安全着陆。',
      landedNote: '被你亲手接回监听席啦，安全着陆开心。',
    },
  },
  slot: {
    noteTitle: (name: string) => `${name}的留守便签`,
    whistleRecallLabel: '吹哨召回',
    departingHint: '星月传送环开启中...',
    nearHomeSlotHint: '松手接米娅跳回监听席',
    nearHomeSlotSubHint: '星轨磁吸感应已就绪',
    patrolInviteHint: '想去桌面晃一圈',
    patrolInviteTooltip: '点一下放米娅去桌面伸个懒腰',
  },
  interactions: {
    doubleTapLines: [
      '星光小跳跃完成，今天这首歌的鼓点听起来好轻快。',
      '旋转音符撒花中，感觉整个桌面声场都亮起来啦。',
      '连续点我两下触发开心星轨，继续一起沉浸听歌吧。',
    ] as const,
    menuOfferCocoa: '递热可可',
    menuOfferCocoaAria: '递一杯热可可给米娅',
    menuEarListen: '贴耳试听',
    menuEarListenAria: '请米娅贴耳试听当前声场',
    cocoaLines: [
      '双手捧住暖呼呼的热可可，听人声都变得更丝滑温暖啦。',
      '抿一口热可可补充能量，接下来继续帮你看好桌面音场。',
      '谢谢你的热可可，香气配上柔和的低频简直太治愈了。',
    ] as const,
    earListenLines: [
      '贴近听了一下，中频人声结像稳稳立在中央，细节很舒展。',
      '仔细听了一圈，声场左右衔接自然，高频泛音清透不刺耳。',
      '凑近音箱听完啦，低频收放干净利落，很适合久听不累。',
    ] as const,
    dragNearHomeBubble: '感应到侧栏星月传送环啦，松手我就跳回监听席。',
  },
} as const;
