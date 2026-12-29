import type { AppSceneRule, HotkeyBinding } from '../types';

const INITIAL_HOTKEYS: readonly HotkeyBinding[] = [
  { id: 'hk-mute', actionKey: 'toggleMute', shortcut: 'Ctrl + Alt + M', enabled: true },
  { id: 'hk-usb', actionKey: 'switchUsb', shortcut: 'Ctrl + Alt + 1', enabled: true },
  { id: 'hk-bt', actionKey: 'switchBluetooth', shortcut: 'Ctrl + Alt + 2', enabled: true },
  { id: 'hk-led', actionKey: 'toggleLedBlackout', shortcut: 'Ctrl + Alt + L', enabled: true },
  { id: 'hk-tray', actionKey: 'openTray', shortcut: 'Ctrl + Alt + Space', enabled: false },
];

const INITIAL_SCENE_RULES: readonly AppSceneRule[] = [
  {
    id: 'rule-daw',
    appName: 'Ableton Live / REAPER',
    processHint: 'reaper / live',
    inputSource: 'Usb',
    eqPreset: 'Monitor',
    btGameMode: false,
    enabled: true,
  },
  {
    id: 'rule-fps',
    appName: 'CS2 / Valorant',
    processHint: 'cs2 / valorant',
    inputSource: 'Usb',
    eqPreset: 'Game',
    btGameMode: true,
    enabled: true,
  },
  {
    id: 'rule-media',
    appName: 'mpv / PotPlayer',
    processHint: 'mpv / potplayer',
    inputSource: 'Optical',
    eqPreset: 'Cinema',
    btGameMode: false,
    enabled: false,
  },
];

export class AutomationStore {
  hotkeys = $state<HotkeyBinding[]>(INITIAL_HOTKEYS.map((item) => ({ ...item })));
  sceneRules = $state<AppSceneRule[]>(INITIAL_SCENE_RULES.map((item) => ({ ...item })));

  toggleHotkey(id: string): void {
    this.hotkeys = this.hotkeys.map((item) =>
      item.id === id ? { ...item, enabled: !item.enabled } : item,
    );
  }

  toggleSceneRule(id: string): void {
    this.sceneRules = this.sceneRules.map((item) =>
      item.id === id ? { ...item, enabled: !item.enabled } : item,
    );
  }
}
