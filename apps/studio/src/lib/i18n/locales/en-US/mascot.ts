export const mascot = {
  departure: {
    user_summon: {
      tag: 'Star Summon',
      speech: 'Summon received, opening the starlight ring and hopping out to listen with you.',
      note: 'Summoned to the desktop to enjoy music with you',
    },
    music_groove: {
      tag: 'Beat Groove',
      speech: 'This groove is too catchy, hopping onto the desk to sway along with the beat.',
      note: 'Out on the desk swaying along with the beat',
    },
    popover_visit: {
      tag: 'Panel Watch',
      speech: 'Quick panel opened, hopping beside the popover to help keep an eye on volume.',
      note: 'Keeping an eye on volume beside the quick panel',
    },
    weather_wonder: {
      tag: 'Scenic Drift',
      speech: 'Such pretty scenery drifting by, stepping out onto the desk to catch a glimpse.',
      note: 'Stepped onto the desk to enjoy the drifting scenery',
    },
    curious_patrol: {
      tag: 'Desk Patrol',
      speech: 'Sat in the sidebar long enough, going for a quick stretch and desk corner patrol.',
      note: 'Stretching out for a quick desk corner patrol',
    },
  },
  returnHome: {
    user_recall: {
      speech: 'Recall signal received, gathering starlight trails and hopping back to the dock.',
      landedNote: 'Starlight trails gathered, safely back at the monitor dock.',
    },
    focus_tuning: {
      speech: 'Time for precision tuning and escort work, heading back to watch the curve closely.',
      landedNote: 'Back in the sidebar seat, keeping a steady eye on your tuning curve.',
    },
    sleepy_rest: {
      speech:
        'Getting a little sleepy late at night, slipping back to the sidebar for a quick nap.',
      landedNote: 'Tucked back into the starlight sidebar for a quiet nap, call anytime.',
    },
    pure_monitor: {
      speech:
        'Switching to pure monitor mode, tucking myself back quietly so I will not distract you.',
      landedNote: 'Pure monitor mode active, resting quietly inside the starlight dock.',
    },
    drag_home: {
      speech: 'Carried right back to the monitor dock by hand, smooth and safe landing.',
      landedNote: 'Welcomed home by hand, safe landing right on the monitor seat.',
    },
  },
  slot: {
    noteTitle: (name: string) => `${name} Desk Note`,
    whistleRecallLabel: 'Call Back',
    departingHint: 'Opening starlight portal...',
    nearHomeSlotHint: 'Release to welcome Mia home',
    nearHomeSlotSubHint: 'Starlight dock magnet ready',
    patrolInviteHint: 'Ready for a desk stroll',
    patrolInviteTooltip: 'Click to let Mia stretch out on the desktop',
  },
  interactions: {
    doubleTapLines: [
      'Starlight hop complete, the percussion on this track feels wonderfully crisp today.',
      'Twirling musical notes in the air, the whole desktop soundstage feels brighter now.',
      'Double tap starlight combo unlocked, let us keep enjoying clean nearfield listening.',
    ] as const,
    menuOfferCocoa: 'Hot Cocoa',
    menuOfferCocoaAria: 'Offer a warm cup of hot cocoa to Mia',
    menuEarListen: 'Listen Close',
    menuEarListenAria: 'Ask Mia to lean in and audition the soundstage',
    cocoaLines: [
      'Holding this warm hot cocoa makes the vocals sound even smoother and cozier.',
      'One warm sip of cocoa recharged my focus, ready to watch your desktop soundstage.',
      'Thanks for the hot cocoa, the warm aroma pairs wonderfully with gentle low end.',
    ] as const,
    earListenLines: [
      'Leaned in closely, midrange vocals sit dead center with clean and natural air.',
      'Auditioned the imaging closely, left and right balance feels seamless and unstrained.',
      'Gave a close nearfield listen, bass transients stop cleanly for fatigue-free sessions.',
    ] as const,
    dragNearHomeBubble: 'I can feel the sidebar starlight ring nearby, release to let me hop home.',
  },
} as const;
