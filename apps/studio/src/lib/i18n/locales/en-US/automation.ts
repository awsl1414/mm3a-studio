import type { Messages } from '../../types';

export const automation = {
  status: {
    nativeActiveBadge: 'Desktop Scheduler Active',
    waylandFallbackBadge: 'Wayland Compatibility Mode',
    mobileBadge: 'Mobile Mode',
    waylandBannerTitle: 'Running in a Wayland Desktop Session',
    waylandBannerBody:
      'Wayland restricts direct global key grabs. Bind the mm3a-cli commands below in your desktop shortcut settings; in-app shortcuts remain active while focused.',
    waylandFocusLimitedHint:
      'Active window inspection is restricted by the current compositor. Use the simulator below to test or trigger scene rules manually.',
    activeBannerTitle: 'Automation Scheduler Ready',
    activeBannerBody: (hotkeyCount: number) =>
      `${hotkeyCount} shortcut actions enabled, with foreground app scene switching ready.`,
    lastTriggered: (appName: string) => `Last triggered: ${appName}`,
    noSceneTriggeredYet: 'No auto-scene triggered yet',
    powerRecoveryLabel: (settleMs: number, wakes: number) =>
      `Sleep/wake recovery active (${settleMs} ms settle, ${wakes} recoveries)`,
  },
  hotkeys: {
    title: 'Global Shortcut Bindings',
    subtitle: 'Supports relative volume steps, mute toggle, source switching and panel blackout',
    triggerNowButton: 'Run',
    copyCliButton: 'Copy CLI',
    copiedCliButton: 'Copied',
    actions: {
      volumeStepDown2: 'Volume Down 2 Steps (-2)',
      volumeStepDown1: 'Volume Down 1 Step (-1)',
      volumeStepUp1: 'Volume Up 1 Step (+1)',
      volumeStepUp2: 'Volume Up 2 Steps (+2)',
      toggleMute: 'Toggle Mute / Unmute',
      switchUsb: 'Switch to USB Input',
      switchBluetooth: 'Switch to Bluetooth Input',
      toggleLedBlackout: 'Toggle Panel Indicator Blackout',
      openTray: 'Open System Tray Quick Panel',
    },
  },
  scenes: {
    title: 'Foreground App Auto-Scenes',
    subtitle: 'Automatically switches input source, EQ preset and low-latency mode by active app',
    ruleAriaLabel: (appName: string) => `Scene rule for ${appName}`,
    activeRuleBadge: 'Active',
    testProcessPlaceholder: 'Test process name (e.g. cs2, reaper, mpv)',
    testProcessButton: 'Test Match',
  },
  cli: {
    title: 'mm3a-cli Automation Snippet',
    copiedButton: 'Copied',
    copyButton: 'Copy Commands',
    snippetComment: '# Automate MOONDROP MM3A via mm3a-cli (macOS / Windows / Linux)',
  },
  trayAndStartup: {
    title: 'System Tray & Startup',
    minimizeTitle: 'Minimize to System Tray on Close',
    minimizeDesc: 'Hides the main window to the system tray on close while keeping controls ready',
    minimizeAriaLabel: 'Minimize to system tray on close',
    launchAtLoginTitle: 'Launch Silently at Login',
    launchAtLoginDesc: 'Automatically connects in the background when you sign in',
    launchAtLoginAriaLabel: 'Launch silently at login',
    autoReconnectTitle: 'Auto-Reconnect After System Wake',
    autoReconnectDesc: 'Waits 1 second after wake before re-establishing device control',
    autoReconnectAriaLabel: 'Auto-reconnect after system wake',
  },
} satisfies Messages['automation'];
