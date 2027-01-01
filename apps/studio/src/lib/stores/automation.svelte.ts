import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  ActionNotice,
  AppSceneRule,
  AutomationRuntimeStatusDto,
  AutomationStateDto,
  CommandError,
  HotkeyActionKey,
  HotkeyBinding,
} from '../types';

const DEFAULT_HOTKEYS: readonly HotkeyBinding[] = [
  {
    id: 'hk-vol-down-2',
    actionKey: 'volumeStepDown2',
    shortcut: 'Ctrl + Alt + Shift + Down',
    enabled: true,
  },
  {
    id: 'hk-vol-down-1',
    actionKey: 'volumeStepDown1',
    shortcut: 'Ctrl + Alt + Down',
    enabled: true,
  },
  { id: 'hk-vol-up-1', actionKey: 'volumeStepUp1', shortcut: 'Ctrl + Alt + Up', enabled: true },
  {
    id: 'hk-vol-up-2',
    actionKey: 'volumeStepUp2',
    shortcut: 'Ctrl + Alt + Shift + Up',
    enabled: true,
  },
  { id: 'hk-mute', actionKey: 'toggleMute', shortcut: 'Ctrl + Alt + M', enabled: true },
  { id: 'hk-usb', actionKey: 'switchUsb', shortcut: 'Ctrl + Alt + 1', enabled: true },
  { id: 'hk-bt', actionKey: 'switchBluetooth', shortcut: 'Ctrl + Alt + 2', enabled: true },
  { id: 'hk-led', actionKey: 'toggleLedBlackout', shortcut: 'Ctrl + Alt + L', enabled: true },
  { id: 'hk-tray', actionKey: 'openTray', shortcut: 'Ctrl + Alt + Space', enabled: false },
];

const DEFAULT_SCENE_RULES: readonly AppSceneRule[] = [
  {
    id: 'rule-daw',
    appName: 'Ableton Live / REAPER',
    processHint: 'reaper',
    inputSource: 'Usb',
    eqPreset: 'Monitor',
    btGameMode: false,
    priority: 20,
    cooldownMs: 1_500,
    enabled: true,
  },
  {
    id: 'rule-fps',
    appName: 'CS2 / Valorant',
    processHint: 'cs2',
    inputSource: 'Usb',
    eqPreset: 'Game',
    btGameMode: true,
    priority: 15,
    cooldownMs: 1_500,
    enabled: true,
  },
  {
    id: 'rule-media',
    appName: 'mpv / PotPlayer',
    processHint: 'mpv',
    inputSource: 'Optical',
    eqPreset: 'Cinema',
    btGameMode: false,
    priority: 10,
    cooldownMs: 1_500,
    enabled: false,
  },
];

const DEFAULT_RUNTIME_STATUS: AutomationRuntimeStatusDto = {
  shortcutBackend: 'native_active',
  foregroundMonitorMode: 'active_polling',
  isWayland: false,
  waylandCompositor: null,
  schedulerRunning: false,
  registeredHotkeyCount: DEFAULT_HOTKEYS.filter((h) => h.enabled).length,
  activeSceneRuleId: null,
  lastForegroundProcess: null,
  lastTriggeredRuleId: null,
  lastTriggeredAppName: null,
  lastTriggeredAt: null,
  lastHotkeyAction: null,
  degradationReason: null,
  recommendedCliCommands: [],
};

function isEditableEventTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

/** 将 `KeyboardEvent` 规范化为与快捷键绑定匹配的按键签名（如 `ctrl+alt+shift+up`）。 */
export function formatKeyboardEventShortcut(event: KeyboardEvent): string | null {
  const key = event.key;
  if (key === 'Control' || key === 'Alt' || key === 'Shift' || key === 'Meta') {
    return null;
  }
  const parts: string[] = [];
  if (event.ctrlKey) parts.push('ctrl');
  if (event.altKey) parts.push('alt');
  if (event.shiftKey) parts.push('shift');
  if (event.metaKey) parts.push('meta');
  if (parts.length === 0) return null;

  const keyNormMap: Record<string, string> = {
    ArrowUp: 'up',
    ArrowDown: 'down',
    ArrowLeft: 'left',
    ArrowRight: 'right',
    ' ': 'space',
  };
  const keyPart = keyNormMap[key] ?? key.toLowerCase();
  parts.push(keyPart);
  return parts.join('+');
}

export function normalizeShortcutBinding(shortcut: string): string {
  return shortcut
    .split('+')
    .map((tok) => tok.trim().toLowerCase())
    .filter(Boolean)
    .join('+');
}

export interface AutomationStoreOptions {
  onError?: (err: CommandError) => void;
  onNotice?: (notice: ActionNotice) => void;
}

export class AutomationStore {
  hotkeys = $state<HotkeyBinding[]>(DEFAULT_HOTKEYS.map((item) => ({ ...item })));
  sceneRules = $state<AppSceneRule[]>(DEFAULT_SCENE_RULES.map((item) => ({ ...item })));
  runtimeStatus = $state<AutomationRuntimeStatusDto>({ ...DEFAULT_RUNTIME_STATUS });
  syncing = $state(false);
  evaluating = $state(false);

  private transport: StudioTransport | null = null;
  private unlistenAutomation: (() => void) | null = null;
  private syncGeneration = 0;
  private readonly onError?: (err: CommandError) => void;
  private readonly onNotice?: (notice: ActionNotice) => void;

  constructor(options?: AutomationStoreOptions) {
    this.onError = options?.onError;
    this.onNotice = options?.onNotice;
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.syncGeneration;
    this.teardownListener();
    this.transport = transport;
    if (transport.subscribeAutomation) {
      const unsub = await transport.subscribeAutomation((incoming) => {
        if (gen !== this.syncGeneration) return;
        this.applyState(incoming);
      });
      if (gen !== this.syncGeneration) {
        unsub();
        return;
      }
      this.unlistenAutomation = unsub;
    }
    try {
      const initial = await transport.getAutomationState();
      if (gen !== this.syncGeneration) return;
      this.applyState(initial);
    } catch (err) {
      if (gen !== this.syncGeneration) return;
      this.onError?.(normalizeCommandError(err));
    }
  }

  destroy(): void {
    this.syncGeneration += 1;
    this.teardownListener();
    this.transport = null;
  }

  private teardownListener(): void {
    if (this.unlistenAutomation) {
      this.unlistenAutomation();
      this.unlistenAutomation = null;
    }
  }

  applyState(next: AutomationStateDto): void {
    const prevTriggeredAt = this.runtimeStatus.lastTriggeredAt;
    this.hotkeys = next.hotkeys.map((item) => ({ ...item }));
    this.sceneRules = next.sceneRules.map((item) => ({ ...item }));
    this.runtimeStatus = {
      ...next.status,
      recommendedCliCommands: next.status.recommendedCliCommands.map((cmd) => ({ ...cmd })),
    };
    if (
      next.status.lastTriggeredAt &&
      next.status.lastTriggeredAt !== prevTriggeredAt &&
      next.status.lastTriggeredAppName
    ) {
      this.onNotice?.({
        kind: 'scene_rule_triggered',
        appName: next.status.lastTriggeredAppName,
      });
    }
  }

  async syncToHost(nextHotkeys: HotkeyBinding[], nextRules: AppSceneRule[]): Promise<boolean> {
    if (!this.transport) {
      this.hotkeys = nextHotkeys;
      this.sceneRules = nextRules;
      return true;
    }
    this.syncing = true;
    try {
      const updated = await this.transport.syncAutomationConfig(nextHotkeys, nextRules);
      this.applyState(updated);
      this.onNotice?.({ kind: 'automation_saved' });
      return true;
    } catch (err) {
      this.onError?.(normalizeCommandError(err));
      return false;
    } finally {
      this.syncing = false;
    }
  }

  async toggleHotkey(id: string): Promise<boolean> {
    const nextHotkeys = this.hotkeys.map((item) =>
      item.id === id ? { ...item, enabled: !item.enabled } : item,
    );
    return this.syncToHost(nextHotkeys, this.sceneRules);
  }

  async toggleSceneRule(id: string): Promise<boolean> {
    const nextRules = this.sceneRules.map((item) =>
      item.id === id ? { ...item, enabled: !item.enabled } : item,
    );
    return this.syncToHost(this.hotkeys, nextRules);
  }

  async triggerHotkey(
    action: HotkeyActionKey,
    options?: { isOtaLocked?: boolean; maxVolume?: number },
  ): Promise<boolean> {
    if (options?.isOtaLocked && action !== 'openTray') {
      this.onError?.({
        code: 'OTA_IN_PROGRESS_BLOCKED',
        message: 'OTA in progress; hardware control blocked',
        recoverable: true,
        details: { reason: 'ota_in_progress_blocked', action },
      });
      return false;
    }
    if (!this.transport) return false;
    try {
      const snap = await this.transport.triggerHotkeyAction(action);
      this.onNotice?.({
        kind: 'hotkey_triggered',
        action,
        maxVolume: options?.maxVolume ?? snap.masterVolumeMax,
      });
      return true;
    } catch (err) {
      this.onError?.(normalizeCommandError(err));
      return false;
    }
  }

  async evaluateForegroundApp(processName: string, audioOutput?: string | null): Promise<boolean> {
    if (this.evaluating || !this.transport) return false;
    this.evaluating = true;
    try {
      const updated = await this.transport.evaluateForegroundApp(processName, audioOutput);
      this.applyState(updated);
      return true;
    } catch (err) {
      this.onError?.(normalizeCommandError(err));
      return false;
    } finally {
      this.evaluating = false;
    }
  }

  /** 应用获得焦点时拦截匹配已启用快捷键的按键组合（焦点在输入框内自动跳过）。 */
  handleWindowKeydown = (event: KeyboardEvent, options?: { isOtaLocked?: boolean }): boolean => {
    if (isEditableEventTarget(event.target)) return false;
    const pressed = formatKeyboardEventShortcut(event);
    if (!pressed) return false;
    const matched = this.hotkeys.find(
      (item) => item.enabled && normalizeShortcutBinding(item.shortcut) === pressed,
    );
    if (!matched) return false;
    event.preventDefault();
    void this.triggerHotkey(matched.actionKey, options);
    return true;
  };
}
