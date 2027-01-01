import type { Messages } from '../../types';

export const automation = {
  status: {
    nativeActiveBadge: 'In-App Shortcuts Ready',
    waylandFallbackBadge: 'Wayland Mode',
    mobileBadge: 'Mobile',
    waylandBannerTitle: 'Wayland Session',
    waylandBannerBody:
      'Bind the mm3a-cli commands below in your desktop shortcuts; in-app hotkeys still work when focused.',
    waylandFocusLimitedHint:
      'Active window inspection is restricted; test or trigger scene rules manually below.',
    activeBannerTitle: 'In-App Shortcuts Ready',
    activeBannerBody: (hotkeyCount: number) =>
      `${hotkeyCount} hotkeys enabled (active when Studio or Quick Panel is focused; use CLI below for system-wide binding)`,
    lastTriggered: (appName: string) => `Last: ${appName}`,
    noSceneTriggeredYet: 'Last: none',
    powerRecoveryLabel: (settleMs: number, wakes: number) =>
      `Wake settle ${settleMs} ms · ${wakes} recoveries`,
  },
  hotkeys: {
    title: 'Keyboard Shortcuts',
    subtitle: 'Volume, mute, source and blackout hotkeys',
    triggerNowButton: 'Test',
    copyCliButton: 'Copy CLI',
    copiedCliButton: 'Copied',
    volumeStepDown: (delta: number) => `Volume -${delta}`,
    volumeStepUp: (delta: number) => `Volume +${delta}`,
    actions: {
      volumeStepDown2: 'Volume -5',
      volumeStepDown1: 'Volume -1',
      volumeStepUp1: 'Volume +1',
      volumeStepUp2: 'Volume +5',
      toggleMute: 'Toggle Mute',
      switchUsb: 'Switch to USB',
      switchBluetooth: 'Switch to Bluetooth',
      toggleLedBlackout: 'Panel Blackout',
      openTray: 'Toggle Quick Panel',
    },
  },
  scenes: {
    title: 'App Auto-Scenes',
    subtitle: 'Auto-switch input and EQ by active app',
    ruleAriaLabel: (appName: string) => `Scene rule for ${appName}`,
    activeRuleBadge: 'Active',
    backgroundHint:
      'Keep Studio running in the background (menu bar or tray). Rules trigger automatically when apps like Safari, Music, or IINA take focus.',
    testProcessPlaceholder: 'Process name (e.g. Safari, Music, IINA, cs2)',
    testProcessButton: 'Test',
  },
  cli: {
    title: 'CLI Scripts',
    summary: 'mm3a-cli automation snippets',
    copiedButton: 'Copied',
    copyButton: 'Copy',
    snippetComment: '# Automate MOONDROP MM3A via mm3a-cli (macOS / Windows / Linux)',
  },
} satisfies Messages['automation'];
