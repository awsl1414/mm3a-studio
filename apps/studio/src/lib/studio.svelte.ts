import { listen } from '@tauri-apps/api/event';
import {
  createDefaultSnapshot,
  DEFAULT_HOTKEYS,
  DEFAULT_SCENE_RULES,
  INITIAL_DEBUG_LOGS,
  INPUT_SOURCE_MAP,
} from './defaults';
import * as ipc from './ipc';
import type {
  AppSceneRule,
  AutoSleepConfig,
  CommunityPreset,
  DebugLogEntry,
  EqPresetId,
  FirmwareTrack,
  HotkeyBinding,
  InputSource,
  LedConfig,
  NavSection,
  PeqBand,
  StudioSnapshot,
} from './types';

class StudioStore {
  snapshot = $state<StudioSnapshot>(createDefaultSnapshot('custom_v2_full'));
  activeSection = $state<NavSection>('console');
  loading = $state(true);
  runtimeLabel = $state<'Tauri Desktop' | 'Browser Preview'>(
    ipc.isTauriRuntime() ? 'Tauri Desktop' : 'Browser Preview',
  );
  logs = $state<DebugLogEntry[]>(INITIAL_DEBUG_LOGS.map((entry) => ({ ...entry })));
  hotkeys = $state<HotkeyBinding[]>(DEFAULT_HOTKEYS.map((item) => ({ ...item })));
  sceneRules = $state<AppSceneRule[]>(DEFAULT_SCENE_RULES.map((item) => ({ ...item })));
  lastActionNotice = $state<string | null>(null);
  minimizeToTray = $state(true);
  autostartEnabled = $state(true);
  hubSignedIn = $state(false);
  hubAccountName = $state('未登录水月雨账号');

  private logSeq = INITIAL_DEBUG_LOGS.length + 1;
  private unlistenSnapshot: (() => void) | null = null;

  isCustomV2Full = $derived(this.snapshot.firmware.track === 'custom_v2_full');
  activeInputMeta = $derived(INPUT_SOURCE_MAP[this.snapshot.inputSource]);
  effectiveLedHex = $derived(
    this.snapshot.led.blackout || !this.snapshot.led.enabled
      ? '#1f232e'
      : this.snapshot.led.followInputColor
        ? INPUT_SOURCE_MAP[this.snapshot.inputSource].ledColorHex
        : this.snapshot.led.colorHex,
  );

  async init(): Promise<void> {
    this.loading = true;
    try {
      this.snapshot = await ipc.getStudioSnapshot();
      if (ipc.isTauriRuntime() && !this.unlistenSnapshot) {
        this.unlistenSnapshot = await listen<StudioSnapshot>(
          'studio://snapshot-updated',
          (event) => {
            this.snapshot = event.payload;
          },
        );
      }
    } finally {
      this.loading = false;
    }
  }

  destroy(): void {
    if (this.unlistenSnapshot) {
      this.unlistenSnapshot();
      this.unlistenSnapshot = null;
    }
  }

  private pushLog(level: DebugLogEntry['level'], source: string, message: string): void {
    const now = new Date();
    const pad = (n: number, len = 2) => String(n).padStart(len, '0');
    const timestamp = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}.${pad(now.getMilliseconds(), 3)}`;
    this.logs = [
      {
        id: this.logSeq++,
        timestamp,
        level,
        source,
        message,
      },
      ...this.logs,
    ].slice(0, 60);
  }

  private notify(message: string): void {
    this.lastActionNotice = message;
  }

  async setInputSource(input: InputSource): Promise<void> {
    this.snapshot = await ipc.setInputSource(input);
    const meta = INPUT_SOURCE_MAP[input];
    this.pushLog('USB', 'CMD_INPUT', `Switch input -> ${meta.shortLabel} (${meta.ledName})`);
    this.notify(`已切换输入源：${meta.label}`);
  }

  async setMasterVolume(volume: number): Promise<void> {
    this.snapshot = await ipc.setMasterVolume(volume);
    this.pushLog(
      'I2C',
      'ACM8625S',
      `Set master volume=${this.snapshot.masterVolume}% (${this.snapshot.volumeDb.toFixed(1)} dB)`,
    );
  }

  async toggleMute(): Promise<void> {
    const next = !this.snapshot.muted;
    this.snapshot = await ipc.setMute(next);
    this.pushLog('I2C', 'ACM8625S', next ? 'SOFT_MUTE=1 (0x58/0x5C)' : 'SOFT_MUTE=0');
    this.notify(next ? '已静音输出' : '已恢复输出');
  }

  async toggleLrReverse(): Promise<void> {
    const next = !this.snapshot.lrReverse;
    this.snapshot = await ipc.setLrReverse(next);
    this.pushLog('I2C', 'ACM8625S', `LR_SWAP=${next ? '1 (副箱在左)' : '0 (标准左右)'}`);
    this.notify(next ? '已开启左右声道互换' : '已恢复标准左右声道');
  }

  async setLrBalance(balanceDb: number): Promise<void> {
    this.snapshot = await ipc.setLrBalance(balanceDb);
    this.pushLog('I2C', 'FINE_TRIM', `L/R balance=${this.snapshot.lrBalanceDb.toFixed(2)} dB`);
  }

  async toggleMonoDownmix(): Promise<void> {
    const next = !this.snapshot.monoDownmix;
    this.snapshot = await ipc.setMonoDownmix(next);
    this.pushLog('I2C', 'DSP_MIXER', `MONO_DOWNMIX=${next ? 'ON' : 'OFF'}`);
    this.notify(next ? '已切换单声道监听校验' : '已恢复立体声监听');
  }

  async toggleBtGameMode(): Promise<void> {
    const next = !this.snapshot.btGameMode;
    this.snapshot = await ipc.setBtGameMode(next);
    this.pushLog('USB', 'BT_LATENCY', `60ms game_mode=${next ? 'ENABLED' : 'DISABLED'}`);
    this.notify(next ? '蓝牙 60ms 游戏模式已开启' : '蓝牙 60ms 游戏模式已关闭');
  }

  async setEqPreset(preset: EqPresetId): Promise<void> {
    this.snapshot = await ipc.setEqPreset(preset);
    this.pushLog('I2C', 'DSP_EQ', `Load EQ preset=${preset}`);
    this.notify('已应用均衡预设');
  }

  async updatePeqBand(band: PeqBand): Promise<void> {
    this.snapshot = await ipc.setPeqBand(band);
    this.pushLog(
      'I2C',
      'PEQ_BIQUAD',
      `Band#${band.index + 1} ${band.freqHz}Hz gain=${band.gainDb.toFixed(1)}dB Q=${band.q.toFixed(1)}`,
    );
  }

  async applyCommunityPreset(preset: CommunityPreset): Promise<void> {
    for (let i = 0; i < this.snapshot.peqBands.length; i++) {
      const current = this.snapshot.peqBands[i];
      const nextGain = preset.gains[i] ?? current.gainDb;
      this.snapshot = await ipc.setPeqBand({
        ...current,
        gainDb: nextGain,
        enabled: true,
      });
    }
    this.pushLog('INFO', 'MOONDROP_HUB', `Applied community preset "${preset.title}"`);
    this.notify(`已加载社区调音：${preset.title}`);
  }

  async updateLed(partial: Partial<LedConfig>): Promise<void> {
    const next: LedConfig = {
      ...this.snapshot.led,
      ...partial,
    };
    this.snapshot = await ipc.setLedState(next);
    this.pushLog(
      'INFO',
      'WS2812B',
      `LED enabled=${next.enabled} blackout=${next.blackout} level=${next.brightness}/255 color=${this.snapshot.led.colorHex}`,
    );
  }

  async updateAutoSleep(partial: Partial<AutoSleepConfig>): Promise<void> {
    const next: AutoSleepConfig = {
      ...this.snapshot.autoSleep,
      ...partial,
    };
    this.snapshot = await ipc.setAutoSleep(next);
    this.pushLog(
      'USB',
      'POWER_MGR',
      `AutoSleep enabled=${next.enabled} timeout=${next.timeoutMinutes}min`,
    );
  }

  async togglePromptToneMuted(): Promise<void> {
    const next = !this.snapshot.promptToneMuted;
    this.snapshot = await ipc.setPromptToneMuted(next);
    this.pushLog('USB', 'PROMPT_TONE', `System prompt tone muted=${next}`);
  }

  async switchFirmwareTrack(track: FirmwareTrack): Promise<void> {
    this.snapshot = await ipc.setFirmwareTrackPreview(track);
    this.pushLog(
      'INFO',
      'FW_TRACK',
      `Preview track switched -> ${this.snapshot.firmware.displayLabel}`,
    );
    this.notify(`预览轨道切换：${this.snapshot.firmware.displayLabel}`);
  }

  toggleBootInput(input: InputSource): void {
    this.snapshot = { ...this.snapshot, bootDefaultInput: input };
    this.pushLog('USB', 'NVRAM', `Boot default input=${input.toUpperCase()}`);
    this.notify(`开机默认输入源已设为 ${INPUT_SOURCE_MAP[input].label}`);
  }

  toggleLdac(): void {
    const next = !this.snapshot.ldacEnabled;
    this.snapshot = { ...this.snapshot, ldacEnabled: next };
    this.pushLog('USB', 'BT_CODEC', `LDAC high-bitrate=${next ? 'ON' : 'OFF'}`);
  }

  toggleMultipoint(): void {
    const next = !this.snapshot.multipointEnabled;
    this.snapshot = { ...this.snapshot, multipointEnabled: next };
    this.pushLog('USB', 'BT_MULTIPOINT', `Dual-device multipoint=${next ? 'ON' : 'OFF'}`);
  }

  toggleHubAuth(): void {
    this.hubSignedIn = !this.hubSignedIn;
    this.hubAccountName = this.hubSignedIn ? 'logan@moondrop.hub' : '未登录水月雨账号';
    this.pushLog(
      'INFO',
      'MOONDROP_HUB',
      this.hubSignedIn
        ? 'Session synced with hub.moondroplab.tech'
        : 'Signed out from MOONDROP Hub',
    );
  }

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

  clearLogs(): void {
    this.logs = [];
  }

  async openMainWindow(): Promise<void> {
    await ipc.openMainWindow();
  }

  async hideTrayWindow(): Promise<void> {
    await ipc.hideTrayWindow();
  }
}

export const studio = new StudioStore();
