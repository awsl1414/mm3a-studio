import type { Messages } from '../../types';

export const automation = {
  hotkeys: {
    title: 'Global Shortcut Bindings',
    subtitle: 'Triggers instantly even while minimized to the system tray',
    actions: {
      toggleMute: 'Toggle Mute / Unmute',
      switchUsb: 'Switch to USB DAC',
      switchBluetooth: 'Switch to Bluetooth Input',
      toggleLedBlackout: 'Toggle Night LED Blackout',
      openTray: 'Open System Tray Quick Panel',
    },
  },
  scenes: {
    title: 'Foreground App Auto-Scenes',
    subtitle: 'Automatically switches source and EQ when a target app or game gains focus',
    ruleAriaLabel: (appName: string) => `Scene rule for ${appName}`,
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
    minimizeDesc: 'Intercepts window close and hides to tray so hotkeys and device link stay alive',
    minimizeAriaLabel: 'Minimize to system tray on close',
    launchAtLoginTitle: 'Launch Silently at Login',
    launchAtLoginDesc: 'Auto-connects MOONDROP MM3A in the background on macOS, Windows and Linux',
    launchAtLoginAriaLabel: 'Launch silently at login',
  },
} satisfies Messages['automation'];
