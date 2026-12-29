import {
  clampPreGainDb,
  createDisconnectedSnapshot,
  decodeBtCodecLabel,
  INPUT_SOURCE_MAP,
  LED_DEFAULTS,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  rgbToHex,
  UI_THROTTLE_MS,
} from '../constants';
import { recommendedPreGainDb } from '../peq-math';
import { normalizeCommandError, type StudioTransport } from '../transport';
import { resolveStudioTransport } from '../transport-factory';
import type {
  ActionNotice,
  ApoImportResult,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  CommandError,
  CommunityLoginRequest,
  CommunityPreset,
  CommunityPresetRemoteDto,
  CommunitySessionDto,
  DebugRamSnapshotDto,
  DeviceCapabilities,
  EqPreset,
  FirmwareTrack,
  I2cRegisterSnapshot,
  InputSource,
  LedConfig,
  NavSection,
  OtaStatusDto,
  PeqBand,
  PlatformCapabilities,
  PublishPresetRequest,
  SleepConfig,
  StudioSnapshotDto,
  VisualPreferencesDto,
} from '../types';
import type { LogsStore } from './logs.svelte';

export interface DeviceStoreOptions {
  transport?: StudioTransport;
  logs: LogsStore;
  onPreferencesSynced?: (prefs: VisualPreferencesDto) => void;
  onOtaStatusSynced?: (ota: OtaStatusDto) => void;
}

export class DeviceStore {
  snapshot = $state.raw<StudioSnapshotDto>(createDisconnectedSnapshot());
  loading = $state(true);
  lastError = $state<CommandError | null>(null);
  lastActionNotice = $state<ActionNotice | null>(null);
  activeSection = $state<NavSection>('console');
  isPreviewMode = $state(false);
  communitySession = $state<CommunitySessionDto>({
    signedIn: false,
    region: 'cn',
    accountHint: null,
    nickname: null,
    expiresAtEpochSec: null,
  });
  communityPresets = $state<CommunityPresetRemoteDto[]>([]);
  communityLoading = $state(false);
  debugRamSnapshot = $state<DebugRamSnapshotDto | null>(null);
  debugRegisters = $state<I2cRegisterSnapshot[]>([]);

  /** 高频滑块拖动期间的本地即时预览值，避免每次 oninput 阻塞等待 IPC。 */
  pendingVolume = $state<number | null>(null);
  pendingBalanceDb = $state<number | null>(null);
  pendingLedBrightness = $state<number | null>(null);

  private transport: StudioTransport | null;
  private readonly injectedTransport: StudioTransport | null;
  private readonly logs: LogsStore;
  private readonly onPreferencesSynced?: (prefs: VisualPreferencesDto) => void;
  private readonly onOtaStatusSynced?: (ota: OtaStatusDto) => void;
  private unlistenSnapshot: (() => void) | null = null;
  private initGeneration = 0;
  private volumeThrottleTimer: ReturnType<typeof setTimeout> | null = null;
  private balanceThrottleTimer: ReturnType<typeof setTimeout> | null = null;
  private ledThrottleTimer: ReturnType<typeof setTimeout> | null = null;

  capabilities = $derived<DeviceCapabilities>(this.snapshot.capabilities);
  platform = $derived<PlatformCapabilities>(this.snapshot.platform);
  flashWearOnPreGain = $derived(this.snapshot.capabilities.has_stock_pre_gain_flash_wear_bug);
  canSwitchInput = $derived(
    this.snapshot.capabilities.supports_hid_input_switch ||
      this.snapshot.capabilities.supports_ble_gaia_f23,
  );
  canControlMasterVolume = $derived(!this.snapshot.capabilities.has_stock_pre_gain_flash_wear_bug);
  canControlAutoSleep = $derived(this.snapshot.capabilities.supports_hid_auto_sleep);
  canControlLedRgb = $derived(this.snapshot.capabilities.supports_hid_led_rgb);
  canControlBootConfig = $derived(this.snapshot.capabilities.supports_hid_boot_config);
  canControlBalanceAndMono = $derived(this.snapshot.capabilities.supports_hid_master_vol);
  canReverseLr = $derived(
    this.snapshot.capabilities.supports_hid_lr_reverse ||
      this.snapshot.capabilities.supports_ble_gaia_f30,
  );
  canUseBtAdvanced = $derived(
    this.snapshot.capabilities.supports_hid_snapshot ||
      this.snapshot.capabilities.supports_ble_gaia_f31,
  );
  isDebugTrack = $derived(this.snapshot.firmwareTrack === 'V2Debug');
  telemetryCodecLabel = $derived(decodeBtCodecLabel(this.snapshot.vu?.bt_codec));
  hubSignedIn = $derived(this.communitySession.signedIn);
  hubAccountName = $derived(this.communitySession.accountHint ?? this.communitySession.nickname);
  activeInputMeta = $derived(INPUT_SOURCE_MAP[this.snapshot.inputSource]);
  displayedVolume = $derived(this.pendingVolume ?? this.snapshot.masterVolume);
  displayedBalanceDb = $derived(this.pendingBalanceDb ?? this.snapshot.lrBalanceDb);
  displayedLedBrightness = $derived(this.pendingLedBrightness ?? this.snapshot.led.brightness);
  effectiveLedHex = $derived(
    this.displayedLedBrightness === 0
      ? 'var(--color-studio-elevated)'
      : this.snapshot.led.custom_rgb_enabled
        ? rgbToHex(this.snapshot.led.r, this.snapshot.led.g, this.snapshot.led.b)
        : INPUT_SOURCE_MAP[this.snapshot.inputSource].ledColorHex,
  );

  constructor(options: DeviceStoreOptions) {
    this.injectedTransport = options.transport ?? null;
    this.transport = options.transport ?? null;
    this.logs = options.logs;
    this.onPreferencesSynced = options.onPreferencesSynced;
    this.onOtaStatusSynced = options.onOtaStatusSynced;
  }

  getTransport(): StudioTransport | null {
    return this.transport;
  }

  /**
   * 严格按“先订阅 `studio://snapshot-updated`，再拉取 `get_studio_snapshot()`”初始化，
   * 并使用 `initGeneration` 令牌防止快速卸载造成事件监听器永久泄漏。
   */
  async init(): Promise<StudioTransport | null> {
    const gen = ++this.initGeneration;
    this.teardownListenerOnly();
    this.loading = true;
    this.lastError = null;

    try {
      const transport = this.injectedTransport ?? (await resolveStudioTransport());
      if (gen !== this.initGeneration) {
        return null;
      }
      this.transport = transport;
      this.isPreviewMode = transport.isPreview;

      const unsub = await transport.subscribeSnapshot((incoming) => {
        if (gen !== this.initGeneration) return;
        this.applySnapshot(incoming);
      });
      if (gen !== this.initGeneration) {
        unsub();
        return null;
      }
      this.unlistenSnapshot = unsub;

      const initial = await transport.getStudioSnapshot();
      if (gen !== this.initGeneration) {
        return null;
      }
      this.applySnapshot(initial);
      return transport;
    } catch (err) {
      if (gen === this.initGeneration) {
        const normalized = normalizeCommandError(err);
        this.lastError = normalized;
        this.logs.push('WARN', 'INIT', `${normalized.code}: ${normalized.message}`);
      }
      return null;
    } finally {
      if (gen === this.initGeneration) {
        this.loading = false;
      }
    }
  }

  destroy(): void {
    this.initGeneration += 1;
    this.teardownListenerOnly();
    if (this.volumeThrottleTimer) {
      clearTimeout(this.volumeThrottleTimer);
      this.volumeThrottleTimer = null;
    }
    if (this.balanceThrottleTimer) {
      clearTimeout(this.balanceThrottleTimer);
      this.balanceThrottleTimer = null;
    }
    if (this.ledThrottleTimer) {
      clearTimeout(this.ledThrottleTimer);
      this.ledThrottleTimer = null;
    }
  }

  private teardownListenerOnly(): void {
    if (this.unlistenSnapshot) {
      this.unlistenSnapshot();
      this.unlistenSnapshot = null;
    }
  }

  /** 单调 revision 门控：仅接受 revision >= 当前值的快照，丢弃乱序旧包。 */
  applySnapshot(incoming: StudioSnapshotDto): boolean {
    if (this.snapshot.revision > 0 && incoming.revision < this.snapshot.revision) {
      return false;
    }
    this.snapshot = incoming;
    this.onPreferencesSynced?.(incoming.preferences);
    this.onOtaStatusSynced?.(incoming.ota);
    return true;
  }

  clearError(): void {
    this.lastError = null;
  }

  notify(notice: ActionNotice): void {
    this.lastActionNotice = notice;
  }

  private async runCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
  ): Promise<boolean> {
    if (!this.transport) {
      this.lastError = {
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      };
      return false;
    }
    try {
      this.lastError = null;
      const updated = await action(this.transport);
      this.applySnapshot(updated);
      onSuccess?.(updated);
      return true;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.lastError = normalized;
      this.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      return false;
    }
  }

  async refreshSnapshot(): Promise<void> {
    await this.runCommand(
      'HID 0x4B',
      (t) => t.getStudioSnapshot(),
      (snap) => {
        this.logs.push(
          'USB',
          'HID 0x4B',
          `Snapshot rev=${snap.revision} fw=${snap.firmwareVersion}`,
        );
        this.notify({ kind: 'snapshot_refreshed' });
      },
    );
  }

  async setInputSource(input: InputSource): Promise<void> {
    await this.runCommand(
      'CMD_INPUT',
      (t) => t.setInputSource(input),
      () => {
        const meta = INPUT_SOURCE_MAP[input];
        this.logs.push('USB', 'CMD_INPUT', `Input -> ${meta.shortLabel}`);
        this.notify({ kind: 'input_switched', input });
      },
    );
  }

  async setMasterVolume(volume: number): Promise<void> {
    const clamped = Math.round(Math.max(0, Math.min(PEQ_LIMITS.MASTER_VOL_MAX, volume)));
    if (this.flashWearOnPreGain) {
      this.pendingVolume = null;
      this.lastError = {
        code: 'FLASH_PROTECTION_BLOCKED',
        message: 'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
        recoverable: true,
        details: {
          reason: 'flash_wear_guard',
          action: 'set_master_volume',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      };
      this.logs.push('WARN', 'ADR-002', this.lastError.message);
      return;
    }
    const ok = await this.runCommand(
      'MASTER_VOL',
      (t) => t.setMasterVolume(clamped),
      (snap) => {
        this.logs.push(
          'I2C',
          'ACM8625S',
          `MasterVol=${snap.masterVolume}/${snap.masterVolumeMax} (${snap.volumeDb.toFixed(1)} dB)`,
        );
      },
    );
    if (ok || this.lastError) {
      this.pendingVolume = null;
    }
  }

  /** 高频拖动滑块时节流下发，并在松手调用 commitMasterVolume 确保最终值精准落位。 */
  previewMasterVolume(volume: number): void {
    if (this.flashWearOnPreGain) return;
    const clamped = Math.round(Math.max(0, Math.min(PEQ_LIMITS.MASTER_VOL_MAX, volume)));
    this.pendingVolume = clamped;
    if (this.volumeThrottleTimer) return;
    this.volumeThrottleTimer = setTimeout(() => {
      this.volumeThrottleTimer = null;
      const target = this.pendingVolume;
      if (target !== null) {
        void this.setMasterVolume(target);
      }
    }, UI_THROTTLE_MS.VOLUME);
  }

  async commitMasterVolume(volume: number): Promise<void> {
    if (this.volumeThrottleTimer) {
      clearTimeout(this.volumeThrottleTimer);
      this.volumeThrottleTimer = null;
    }
    await this.setMasterVolume(volume);
  }

  async toggleMute(): Promise<void> {
    const next = !this.snapshot.muted;
    await this.runCommand(
      'SOFT_MUTE',
      (t) => t.setMute(next),
      () => {
        this.logs.push('I2C', 'ACM8625S', next ? 'SOFT_MUTE=1 (0x58/0x5C)' : 'SOFT_MUTE=0');
        this.notify({ kind: 'mute_changed', muted: next });
      },
    );
  }

  async toggleLrReverse(): Promise<void> {
    const next = !this.snapshot.lrReverse;
    await this.runCommand(
      'LR_REVERSE',
      (t) => t.setLrReverse(next),
      () => {
        this.logs.push('I2C', 'ACM8625S', `LR_SWAP=${next ? '1' : '0'}`);
        this.notify({ kind: 'lr_reverse_changed', reversed: next });
      },
    );
  }

  previewLrBalance(balanceDb: number): void {
    if (!this.canControlBalanceAndMono) return;
    this.pendingBalanceDb =
      Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
    if (this.balanceThrottleTimer) return;
    this.balanceThrottleTimer = setTimeout(() => {
      this.balanceThrottleTimer = null;
      const target = this.pendingBalanceDb;
      if (target !== null) {
        void this.setLrBalance(target);
      }
    }, UI_THROTTLE_MS.BALANCE);
  }

  async setLrBalance(balanceDb: number): Promise<void> {
    if (this.balanceThrottleTimer) {
      clearTimeout(this.balanceThrottleTimer);
      this.balanceThrottleTimer = null;
    }
    const ok = await this.runCommand(
      'FINE_TRIM',
      (t) => t.setLrBalance(balanceDb),
      (snap) => {
        this.logs.push('I2C', 'FINE_TRIM', `LR_BALANCE=${snap.lrBalanceDb.toFixed(2)} dB`);
      },
    );
    if (ok || this.lastError) {
      this.pendingBalanceDb = null;
    }
  }

  async toggleMonoDownmix(): Promise<void> {
    const next = !this.snapshot.monoDownmix;
    await this.runCommand(
      'DSP_MIXER',
      (t) => t.setMonoDownmix(next),
      () => {
        this.logs.push('I2C', 'DSP_MIXER', `MONO_DOWNMIX=${next ? 'ON' : 'OFF'}`);
        this.notify({ kind: 'mono_downmix_changed', enabled: next });
      },
    );
  }

  async toggleBtGameMode(): Promise<void> {
    const next = !this.snapshot.btGameMode;
    await this.runCommand(
      'BT_LATENCY',
      (t) => t.setBtGameMode(next),
      () => {
        this.logs.push('USB', 'BT_LATENCY', `BT_GAME_60MS=${next ? 'ON' : 'OFF'}`);
        this.notify({ kind: 'bt_game_mode_changed', enabled: next });
      },
    );
  }

  async setEqPreset(preset: EqPreset): Promise<void> {
    await this.runCommand(
      'DSP_EQ',
      (t) => t.setEqPreset(preset),
      () => {
        this.logs.push('I2C', 'DSP_EQ', `EQ_PRESET=${preset}`);
        this.notify({ kind: 'eq_preset_applied', preset });
      },
    );
  }

  async updatePeqBand(band: PeqBand): Promise<void> {
    await this.runCommand(
      'PEQ_BIQUAD',
      (t) => t.setPeqBand(band),
      () => {
        this.logs.push(
          'I2C',
          'PEQ_BIQUAD',
          `Band#${band.index + 1} ${band.freq_hz}Hz ${band.filter_type} gain=${band.gain_db.toFixed(1)}dB Q=${band.q.toFixed(2)}`,
        );
      },
    );
  }

  async setPreGainDb(preGainDb: number): Promise<void> {
    const clamped = clampPreGainDb(preGainDb);
    await this.runCommand(
      'PRE_GAIN',
      (t) => t.setPreGainDb(clamped),
      (snap) => {
        this.logs.push('USB', 'PRE_GAIN', `PRE_GAIN=${snap.preGainDb.toFixed(2)} dB`);
      },
    );
  }

  async applyPeqBands(bands: PeqBand[], preGainDb: number, persist = true): Promise<void> {
    const clamped = clampPreGainDb(preGainDb);
    await this.runCommand(
      'PEQ_ATOMIC',
      (t) => t.applyPeqBands(bands, clamped, persist),
      (snap) => {
        this.logs.push(
          'I2C',
          'PEQ_ATOMIC',
          `Atomic 8-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB (persist=${persist})`,
        );
      },
    );
  }

  async applyCommunityPreset(preset: CommunityPreset): Promise<void> {
    const nextBands: PeqBand[] = this.snapshot.peqBands.map((band, idx) => ({
      ...band,
      gain_db: preset.gains[idx] ?? band.gain_db,
      filter_type: 'Peaking',
    }));
    const headroom = recommendedPreGainDb(nextBands, this.snapshot.stream.sampleRateHz);
    const ok = await this.runCommand(
      'MOONDROP_HUB',
      (t) => t.applyPeqBands(nextBands, headroom, true),
      () => {
        this.logs.push(
          'INFO',
          'MOONDROP_HUB',
          `Applied preset "${preset.id}" (headroom=${headroom.toFixed(1)} dB)`,
        );
        this.notify({ kind: 'community_preset_applied', presetId: preset.id });
      },
    );
    if (!ok) {
      this.notify({ kind: 'community_preset_failed' });
    }
  }

  previewLedBrightness(brightness: number): void {
    if (!this.canControlLedRgb) return;
    const clamped = Math.round(
      Math.max(LED_DEFAULTS.BRIGHTNESS_MIN, Math.min(LED_DEFAULTS.BRIGHTNESS_MAX, brightness)),
    );
    this.pendingLedBrightness = clamped;
    if (this.ledThrottleTimer) return;
    this.ledThrottleTimer = setTimeout(() => {
      this.ledThrottleTimer = null;
      const target = this.pendingLedBrightness;
      if (target !== null) {
        void this.updateLed({ brightness: target });
      }
    }, UI_THROTTLE_MS.LED_BRIGHTNESS);
  }

  async updateLed(partial: Partial<LedConfig>): Promise<void> {
    if (this.ledThrottleTimer) {
      clearTimeout(this.ledThrottleTimer);
      this.ledThrottleTimer = null;
    }
    const next: LedConfig = {
      ...this.snapshot.led,
      ...partial,
    };
    const ok = await this.runCommand(
      'WS2812B',
      (t) => t.setLedState(next),
      (snap) => {
        this.logs.push(
          'INFO',
          'WS2812B',
          `LED brightness=${snap.led.brightness}/${LED_DEFAULTS.BRIGHTNESS_MAX} customRGB=${snap.led.custom_rgb_enabled} (${rgbToHex(snap.led.r, snap.led.g, snap.led.b)})`,
        );
      },
    );
    if (ok || this.lastError) {
      this.pendingLedBrightness = null;
    }
  }

  async updateSleep(partial: Partial<SleepConfig>): Promise<void> {
    const next: SleepConfig = {
      ...this.snapshot.sleep,
      ...partial,
    };
    await this.runCommand(
      'POWER_MGR',
      (t) => t.setAutoSleep(next),
      (snap) => {
        this.logs.push(
          'USB',
          'POWER_MGR',
          `AUTO_SLEEP enabled=${snap.sleep.auto_sleep_enabled} timeout=${snap.sleep.timeout_sec}s`,
        );
      },
    );
  }

  async togglePromptToneMuted(): Promise<void> {
    const next = !this.snapshot.promptToneMuted;
    await this.runCommand(
      'PROMPT_TONE',
      (t) => t.setPromptToneMuted(next),
      () => {
        this.logs.push('USB', 'PROMPT_TONE', `PROMPT_TONE_MUTED=${next}`);
      },
    );
  }

  async setBootDefaultInput(source: InputSource | null): Promise<void> {
    await this.runCommand(
      'BOOT_CFG',
      (t) => t.setBootDefaultInput(source),
      () => {
        this.logs.push('USB', 'NVRAM', `BOOT_DEFAULT_INPUT=${source ?? 'FOLLOW_LAST'}`);
        this.notify({ kind: 'boot_default_input_changed', source });
      },
    );
  }

  async toggleLdac(): Promise<void> {
    const next = !this.snapshot.ldacEnabled;
    await this.runCommand(
      'BT_CODEC',
      (t) => t.setLdacEnabled(next),
      () => {
        this.logs.push('USB', 'BT_CODEC', `SONY_LDAC=${next ? 'ON' : 'OFF'}`);
      },
    );
  }

  async toggleMultipoint(): Promise<void> {
    const next = !this.snapshot.multipointEnabled;
    await this.runCommand(
      'BT_MULTIPOINT',
      (t) => t.setMultipointEnabled(next),
      () => {
        this.logs.push('USB', 'BT_MULTIPOINT', `BT_MULTIPOINT=${next ? 'ON' : 'OFF'}`);
      },
    );
  }

  async switchFirmwareTrackPreview(track: FirmwareTrack): Promise<void> {
    const transport = this.transport;
    if (!transport?.setFirmwareTrackPreview) return;
    const switchFn = transport.setFirmwareTrackPreview.bind(transport);
    await this.runCommand(
      'FW_PREVIEW',
      () => switchFn(track),
      (snap) => {
        this.logs.push('INFO', 'FW_TRACK', `Preview track -> ${snap.firmwareTrack}`);
        this.notify({ kind: 'firmware_preview_switched', track: snap.firmwareTrack });
      },
    );
  }

  private async runTransportQuery<T>(
    logSource: string,
    action: (transport: StudioTransport) => Promise<T>,
  ): Promise<T | null> {
    if (!this.transport) {
      this.lastError = {
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      };
      return null;
    }
    try {
      this.lastError = null;
      return await action(this.transport);
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.lastError = normalized;
      this.logs.push('WARN', logSource, `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  async solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult | null> {
    const result = await this.runTransportQuery('AUTOEQ', (t) => t.solveAutoEq(req));
    if (result) {
      this.logs.push(
        'INFO',
        'AUTOEQ',
        `Solved ${result.targetCurve}: RMS ${result.rmsErrorBeforeDb.toFixed(2)} -> ${result.rmsErrorAfterDb.toFixed(2)} dB, preGain=${result.recommendedPreGainDb.toFixed(1)} dB`,
      );
    }
    return result;
  }

  async applyAutoEqSolution(solution: AutoEqSolveResult): Promise<boolean> {
    const clamped = clampPreGainDb(solution.recommendedPreGainDb);
    return this.runCommand(
      'AUTOEQ',
      (t) => t.applyPeqBands(solution.bands, clamped, true),
      (snap) => {
        this.logs.push(
          'I2C',
          'AUTOEQ',
          `Applied ${solution.targetCurve} 8-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB`,
        );
        this.notify({ kind: 'autoeq_applied', targetCurve: solution.targetCurve });
      },
    );
  }

  async importApoText(text: string): Promise<ApoImportResult | null> {
    const result = await this.runTransportQuery('APO_IMPORT', (t) => t.importApoText(text));
    if (result) {
      this.logs.push(
        'INFO',
        'APO_IMPORT',
        `Parsed ${result.activeBandCount} active filters (safe PRE_GAIN=${result.safePreGainDb.toFixed(1)} dB)`,
      );
      this.notify({ kind: 'apo_imported', bandCount: result.activeBandCount });
    }
    return result;
  }

  async exportCurrentApoText(): Promise<string | null> {
    const text = await this.runTransportQuery('APO_EXPORT', (t) =>
      t.exportApoText(this.snapshot.peqBands, this.snapshot.preGainDb),
    );
    if (text !== null) {
      this.logs.push('INFO', 'APO_EXPORT', 'Exported 8-band Equalizer APO / REW text');
      this.notify({ kind: 'apo_exported' });
    }
    return text;
  }

  async loadCommunityState(query?: string): Promise<void> {
    if (!this.transport) return;
    this.communityLoading = true;
    try {
      const [session, presets] = await Promise.all([
        this.runTransportQuery('MOONDROP_HUB', (t) => t.getCommunitySession()),
        this.runTransportQuery('MOONDROP_HUB', (t) => t.listCommunityPresets(query)),
      ]);
      if (session) {
        this.communitySession = session;
      }
      if (presets) {
        this.communityPresets = presets;
      }
    } finally {
      this.communityLoading = false;
    }
  }

  async searchCommunityPresets(query?: string): Promise<void> {
    this.communityLoading = true;
    try {
      const presets = await this.runTransportQuery('MOONDROP_HUB', (t) =>
        t.listCommunityPresets(query),
      );
      if (presets) {
        this.communityPresets = presets;
      }
    } finally {
      this.communityLoading = false;
    }
  }

  async loginCommunity(req: CommunityLoginRequest): Promise<boolean> {
    const session = await this.runTransportQuery('MOONDROP_HUB', (t) => t.loginCommunity(req));
    if (!session) return false;
    this.communitySession = session;
    // 严禁在日志中输出明文密码、验证码或 Token。
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Session authenticated (region=${session.region}, authMode=${req.authMode})`,
    );
    this.notify({ kind: 'community_signed_in', region: session.region });
    return true;
  }

  async logoutCommunity(): Promise<boolean> {
    const session = await this.runTransportQuery('MOONDROP_HUB', (t) => t.logoutCommunity());
    if (!session) return false;
    this.communitySession = session;
    this.logs.push('INFO', 'MOONDROP_HUB', 'Signed out of MOONDROP Hub');
    this.notify({ kind: 'community_signed_out' });
    return true;
  }

  async toggleCommunityLike(presetId: string): Promise<boolean> {
    const result = await this.runTransportQuery('MOONDROP_HUB', (t) =>
      t.toggleCommunityLike(presetId),
    );
    if (!result) return false;
    this.communityPresets = this.communityPresets.map((item) =>
      item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item,
    );
    return true;
  }

  async publishCurrentPeqToCommunity(
    req: Omit<PublishPresetRequest, 'bands' | 'preGainDb'>,
  ): Promise<CommunityPresetRemoteDto | null> {
    const payload: PublishPresetRequest = {
      ...req,
      bands: this.snapshot.peqBands.map((b) => ({ ...b })),
      preGainDb: clampPreGainDb(this.snapshot.preGainDb),
    };
    const published = await this.runTransportQuery('MOONDROP_HUB', (t) =>
      t.publishCommunityPreset(payload),
    );
    if (!published) return null;
    this.communityPresets = [published, ...this.communityPresets];
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Published 8-band PEQ preset "${published.title}" (region=${published.region})`,
    );
    this.notify({ kind: 'community_preset_published', title: published.title });
    return published;
  }

  async applyRemoteCommunityPreset(preset: CommunityPresetRemoteDto): Promise<boolean> {
    const safePreGain = clampPreGainDb(
      Math.min(
        preset.preGainDb,
        recommendedPreGainDb(preset.bands, this.snapshot.stream.sampleRateHz),
      ),
    );
    const ok = await this.runCommand(
      'MOONDROP_HUB',
      (t) => t.applyPeqBands(preset.bands, safePreGain, true),
      () => {
        this.logs.push(
          'INFO',
          'MOONDROP_HUB',
          `Applied remote preset "${preset.id}" (preGain=${safePreGain.toFixed(1)} dB)`,
        );
        this.notify({ kind: 'community_remote_preset_applied', title: preset.title });
      },
    );
    if (!ok) {
      this.notify({ kind: 'community_preset_failed' });
    }
    return ok;
  }

  async btEnterPairing(): Promise<boolean> {
    return this.runCommand(
      'BT_CTRL',
      (t) => t.btEnterPairing(),
      () => {
        this.logs.push('USB', 'BT_CTRL', 'Bluetooth pairing mode triggered');
        this.notify({ kind: 'bt_pairing_entered' });
      },
    );
  }

  async btClearPdl(): Promise<boolean> {
    return this.runCommand(
      'BT_CTRL',
      (t) => t.btClearPdl(),
      () => {
        this.logs.push('USB', 'BT_CTRL', 'Bluetooth PDL cleared');
        this.notify({ kind: 'bt_pdl_cleared' });
      },
    );
  }

  async clearBtPairAndPowerOff(confirmed: boolean): Promise<boolean> {
    return this.runCommand(
      'HID_0x05',
      (t) => t.clearBtPairAndPowerOff(confirmed),
      () => {
        this.logs.push(
          'WARN',
          'HID_0x05',
          'Executed confirmed HID 0x05: BT pairing cleared & powered off (E-11)',
        );
        this.notify({ kind: 'bt_pair_cleared_and_powered_off' });
      },
    );
  }

  async setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<boolean> {
    return this.runCommand(
      'BT_MULTIPOINT',
      (t) => t.setMultipointLabs(enabled, acknowledgeLabsRisk, disableLdacAutomatically),
      (snap) => {
        this.logs.push(
          'USB',
          'BT_MULTIPOINT',
          `BT_MULTIPOINT_LABS=${snap.multipointEnabled ? 'ON' : 'OFF'} (LDAC=${snap.ldacEnabled ? 'ON' : 'OFF'})`,
        );
        this.notify({ kind: 'multipoint_labs_changed', enabled: snap.multipointEnabled });
      },
    );
  }

  async readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot | null> {
    const result = await this.runTransportQuery('ACM_I2C', (t) =>
      t.readAcmI2cRegister(busAddress, page, reg),
    );
    if (result) {
      this.upsertDebugRegister(result);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `READ page=0x${page.toString(16).toUpperCase().padStart(2, '0')} ${result.regHex} -> ${result.valueHex}`,
      );
      this.notify({ kind: 'i2c_register_read', busAddress, regHex: result.regHex });
    }
    return result;
  }

  async writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot | null> {
    const result = await this.runTransportQuery('ACM_I2C', (t) =>
      t.writeAcmI2cRegister(busAddress, page, reg, value),
    );
    if (result) {
      this.upsertDebugRegister(result);
      this.logs.push(
        'I2C',
        `ACM8625S@${busAddress}`,
        `WRITE page=0x${page.toString(16).toUpperCase().padStart(2, '0')} ${result.regHex}=${result.valueHex}`,
      );
      this.notify({ kind: 'i2c_register_written', busAddress, regHex: result.regHex });
    }
    return result;
  }

  async readDebugRamSnapshot(): Promise<DebugRamSnapshotDto | null> {
    const snapshot = await this.runTransportQuery('DEBUG_RAM', (t) => t.readDebugRamSnapshot());
    if (snapshot) {
      this.debugRamSnapshot = snapshot;
      this.debugRegisters = snapshot.registers.map((item) => ({ ...item }));
      this.logs.push(
        'INFO',
        'DEBUG_RAM',
        `Captured RAM snapshot flags=${snapshot.v2FlagsHex} crc8=${snapshot.v2CfgCrc8Hex}`,
      );
      this.notify({ kind: 'debug_ram_snapshot_captured' });
    }
    return snapshot;
  }

  private upsertDebugRegister(entry: I2cRegisterSnapshot): void {
    const idx = this.debugRegisters.findIndex(
      (item) => item.busAddress === entry.busAddress && item.regHex === entry.regHex,
    );
    if (idx >= 0) {
      this.debugRegisters = this.debugRegisters.map((item, i) => (i === idx ? entry : item));
    } else {
      this.debugRegisters = [entry, ...this.debugRegisters];
    }
  }

  async openMainWindow(): Promise<void> {
    if (!this.transport) return;
    try {
      await this.transport.openMainWindow();
    } catch (err) {
      this.lastError = normalizeCommandError(err);
    }
  }

  async hideTrayWindow(): Promise<void> {
    if (!this.transport) return;
    try {
      await this.transport.hideTrayWindow();
    } catch (err) {
      this.lastError = normalizeCommandError(err);
    }
  }
}
