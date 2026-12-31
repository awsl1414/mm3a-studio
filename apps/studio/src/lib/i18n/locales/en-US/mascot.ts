export const mascot = {
  departure: {
    user_summon: {
      tag: 'Star Summon',
      speech: 'Summon received, hopping out to listen with you.',
      note: 'Listening with you on desktop',
    },
    music_groove: {
      tag: 'Beat Groove',
      speech: 'Catchy groove, hopping onto the desk to sway.',
      note: 'Swaying to the beat on desktop',
    },
    popover_visit: {
      tag: 'Panel Watch',
      speech: 'Quick panel open, watching volume beside it.',
      note: 'Watching volume by quick panel',
    },
    weather_wonder: {
      tag: 'Scenic Drift',
      speech: 'Pretty scenery drifting by, stepping out to watch.',
      note: 'Enjoying the scenery on desktop',
    },
    curious_patrol: {
      tag: 'Desk Patrol',
      speech: 'Time for a quick stretch and desk patrol.',
      note: 'Patrolling the desktop corner',
    },
  },
  returnHome: {
    user_recall: {
      speech: 'Recall received, hopping back to the dock.',
      landedNote: 'Safely back at the monitor dock.',
    },
    focus_tuning: {
      speech: 'Precision tuning time, watching the curve from dock.',
      landedNote: 'Back in sidebar, watching your curve.',
    },
    sleepy_rest: {
      speech: 'Getting sleepy late at night, taking a quick nap.',
      landedNote: 'Resting in sidebar, call anytime.',
    },
    pure_monitor: {
      speech: 'Pure monitor mode on, resting quietly.',
      landedNote: 'Quietly standing by in pure mode.',
    },
    drag_home: {
      speech: 'Carried right back home, safe landing.',
      landedNote: 'Welcomed home by hand, safe landing.',
    },
  },
  slot: {
    noteTitle: (name: string) => `${name} Note`,
    whistleRecallLabel: 'Recall',
    departingHint: 'Opening portal...',
    nearHomeSlotHint: 'Release to welcome home',
    nearHomeSlotSubHint: 'Dock magnet ready',
    patrolInviteHint: 'Ready for a stroll',
    patrolInviteTooltip: 'Click to step onto the desktop',
  },
  interactions: {
    doubleTapLines: [
      'Starlight hop complete, percussion feels crisp today.',
      'Twirling musical notes, the soundstage feels brighter.',
      'Double-tap combo unlocked, enjoy clean listening.',
    ] as const,
    menuOfferCocoa: 'Hot Cocoa',
    menuOfferCocoaAria: 'Offer warm hot cocoa to your companion',
    menuEarListen: 'Listen Close',
    menuEarListenAria: 'Ask your companion to audition the soundstage',
    cocoaLines: [
      'Warm cocoa makes the vocals sound even cozier.',
      'One sip recharged my focus for your soundstage.',
      'Thanks for the cocoa, pairs softly with the low end.',
    ] as const,
    earListenLines: [
      'Midrange vocals sit dead center with natural air.',
      'Left and right balance feels seamless and crisp.',
      'Bass transients stop cleanly for long sessions.',
    ] as const,
    dragNearHomeBubble: 'Sidebar dock nearby, release to hop home.',
  },
} as const;
