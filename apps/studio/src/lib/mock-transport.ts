import {
  AUDIO_DEFAULTS,
  AUTOEQ_LIMITS,
  BT_CODEC_CODES,
  capabilitiesForTrack,
  clampPreGainDb,
  createFlatPeqBands,
  DEFAULT_PEQ_FREQS_HZ,
  EQ_PRESETS,
  FOT_CONSTANTS,
  I2C_LIMITS,
  LED_DEFAULTS,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  SLEEP_UI_LIMITS,
  volumeStepToDb,
} from './constants';
import { createMockCommunityPresets, createMockSnapshot, DEV_MOCK_I2C_REGISTERS } from './defaults';
import { cascadeMagnitudeDb, recommendedPreGainDb } from './peq-math';
import type { StudioTransport } from './transport';
import type {
  ApoImportResult,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  AutoEqTargetCurve,
  BuildPatchFotRequest,
  CommandError,
  CommunityLoginRequest,
  CommunityPresetRemoteDto,
  CommunitySessionDto,
  DebugRamSnapshotDto,
  EqPreset,
  FilterType,
  FirmwareTrack,
  I2cRegisterSnapshot,
  InputSource,
  LedConfig,
  OtaPreflightDto,
  OtaStatusDto,
  PatchFotInspectDto,
  PeqBand,
  PublishPresetRequest,
  SleepConfig,
  StartBleOtaRequest,
  StudioSnapshotDto,
  VisualPreferencesDto,
} from './types';

function cloneSnapshot(snap: StudioSnapshotDto): StudioSnapshotDto {
  return structuredClone(snap);
}

function makeError(
  code: CommandError['code'],
  message: string,
  details?: Record<string, unknown>,
): CommandError {
  return { code, message, recoverable: true, details };
}

function validatePeqBand(band: PeqBand): void {
  if (band.index < 0 || band.index >= PEQ_LIMITS.BAND_COUNT) {
    throw makeError('INVALID_ARGS', `PEQ band index out of range: ${band.index}`, {
      reason: 'peq_band_index_out_of_range',
      index: band.index,
      bandCount: PEQ_LIMITS.BAND_COUNT,
    });
  }
  if (band.freq_hz < PEQ_LIMITS.FREQ_MIN || band.freq_hz > PEQ_LIMITS.FREQ_MAX) {
    throw makeError('INVALID_ARGS', `PEQ frequency out of range: ${band.freq_hz} Hz`, {
      reason: 'peq_freq_out_of_range',
      freqHz: band.freq_hz,
      minHz: PEQ_LIMITS.FREQ_MIN,
      maxHz: PEQ_LIMITS.FREQ_MAX,
    });
  }
  if (!Number.isFinite(band.q) || band.q < PEQ_LIMITS.Q_MIN || band.q > PEQ_LIMITS.Q_MAX) {
    throw makeError('INVALID_ARGS', `PEQ Q out of range: ${band.q}`, {
      reason: 'peq_q_out_of_range',
      q: band.q,
      minQ: PEQ_LIMITS.Q_MIN,
      maxQ: PEQ_LIMITS.Q_MAX,
    });
  }
  if (
    !Number.isFinite(band.gain_db) ||
    band.gain_db < PEQ_LIMITS.GAIN_MIN ||
    band.gain_db > PEQ_LIMITS.GAIN_MAX
  ) {
    throw makeError('INVALID_ARGS', `PEQ gain out of range: ${band.gain_db} dB`, {
      reason: 'peq_gain_out_of_range',
      gainDb: band.gain_db,
      minDb: PEQ_LIMITS.GAIN_MIN,
      maxDb: PEQ_LIMITS.GAIN_MAX,
    });
  }
}

function validatePreGain(preGainDb: number): number {
  if (
    !Number.isFinite(preGainDb) ||
    preGainDb < PEQ_LIMITS.PRE_GAIN_MIN ||
    preGainDb > PEQ_LIMITS.PRE_GAIN_MAX
  ) {
    throw makeError(
      'INVALID_ARGS',
      `PRE_GAIN out of range [${PEQ_LIMITS.PRE_GAIN_MIN}, ${PEQ_LIMITS.PRE_GAIN_MAX}] dB (E-07)`,
      {
        reason: 'pre_gain_out_of_range',
        preGainDb,
        minDb: PEQ_LIMITS.PRE_GAIN_MIN,
        maxDb: PEQ_LIMITS.PRE_GAIN_MAX,
      },
    );
  }
  return Math.round(preGainDb * 100) / 100;
}

function maskAccountHint(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.length <= 3) return '***';
  const atIndex = trimmed.indexOf('@');
  if (atIndex > 1) {
    return `${trimmed.slice(0, 2)}***${trimmed.slice(atIndex)}`;
  }
  return `${trimmed.slice(0, 2)}***${trimmed.slice(-2)}`;
}

function parseMeasurementText(text: string): Array<{ freqHz: number; splDb: number }> {
  const points: Array<{ freqHz: number; splDb: number }> = [];
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#') || line.startsWith('*') || line.startsWith('//')) {
      continue;
    }
    const tokens = line.split(/[,\t;\s]+/).filter(Boolean);
    if (tokens.length < 2) continue;
    const freqHz = Number(tokens[0]);
    const splDb = Number(tokens[1]);
    if (
      Number.isFinite(freqHz) &&
      Number.isFinite(splDb) &&
      freqHz >= PEQ_LIMITS.FREQ_MIN &&
      freqHz <= PEQ_LIMITS.FREQ_MAX
    ) {
      points.push({ freqHz, splDb });
    }
  }
  return points.sort((a, b) => a.freqHz - b.freqHz);
}

function targetCurveOffsetDb(target: AutoEqTargetCurve, freqHz: number): number {
  switch (target) {
    case 'monitor':
      return 0;
    case 'hifi':
      if (freqHz < 120) return 1.8;
      if (freqHz > 6_000) return -0.8;
      return 0;
    case 'movie':
      if (freqHz < 100) return 3.2;
      if (freqHz >= 1_000 && freqHz <= 4_000) return 1.2;
      return 0;
    case 'vocal':
      if (freqHz < 120) return -1.5;
      if (freqHz >= 1_500 && freqHz <= 4_000) return 1.8;
      return 0;
  }
}

function interpolateSpl(
  points: ReadonlyArray<{ freqHz: number; splDb: number }>,
  freqHz: number,
): number {
  if (freqHz <= points[0].freqHz) return points[0].splDb;
  const last = points[points.length - 1];
  if (freqHz >= last.freqHz) return last.splDb;
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[i];
    const b = points[i + 1];
    if (freqHz >= a.freqHz && freqHz <= b.freqHz) {
      const span = Math.log(b.freqHz) - Math.log(a.freqHz);
      const t = span > 0 ? (Math.log(freqHz) - Math.log(a.freqHz)) / span : 0;
      return a.splDb + (b.splDb - a.splDb) * t;
    }
  }
  return last.splDb;
}

const APO_TYPE_MAP: Record<string, FilterType> = {
  PK: 'Peaking',
  PEQ: 'Peaking',
  LS: 'LowShelf',
  LSC: 'LowShelf',
  HS: 'HighShelf',
  HSC: 'HighShelf',
  LP: 'LowPass',
  LPQ: 'LowPass',
  HP: 'HighPass',
  HPQ: 'HighPass',
};

const APO_TYPE_REVERSE: Record<FilterType, string> = {
  Peaking: 'PK',
  LowShelf: 'LS',
  HighShelf: 'HS',
  LowPass: 'LP',
  HighPass: 'HP',
  Off: 'PK',
};

function validateByteParam(field: string, value: number): number {
  if (!Number.isInteger(value) || value < I2C_LIMITS.BYTE_MIN || value > I2C_LIMITS.BYTE_MAX) {
    throw makeError('INVALID_ARGS', `${field} must be an integer in 0..=255, got ${value}`, {
      reason: 'invalid_i2c_byte',
      field,
      value,
    });
  }
  return value;
}

/**
 * 面向浏览器开发预览与 Vitest 单元测试的内存传输实现，
 * 镜像 Rust `StudioState` 的能力门控、ADR-002 Flash 磨损防护、结构化错误 `details.reason` 与单调递增 `revision`。
 */
export class MockStudioTransport implements StudioTransport {
  readonly isPreview = true;
  private state: StudioSnapshotDto;
  private snapshotListeners = new Set<(snapshot: StudioSnapshotDto) => void>();
  private prefListeners = new Set<(prefs: VisualPreferencesDto) => void>();
  private communitySession: CommunitySessionDto = {
    signedIn: false,
    region: 'cn',
    accountHint: null,
    nickname: null,
    expiresAtEpochSec: null,
  };
  private communityPresets: CommunityPresetRemoteDto[] = createMockCommunityPresets();
  private registers: Map<string, I2cRegisterSnapshot> = new Map(
    DEV_MOCK_I2C_REGISTERS.map((entry) => [`${entry.busAddress}:${entry.regHex}`, { ...entry }]),
  );

  constructor(initialTrack: FirmwareTrack = 'V2Full') {
    this.state = createMockSnapshot(initialTrack);
  }

  emitExternalSnapshot(snapshot: StudioSnapshotDto): void {
    for (const listener of this.snapshotListeners) {
      listener(cloneSnapshot(snapshot));
    }
  }

  private commit(mutator: (snap: StudioSnapshotDto) => void): StudioSnapshotDto {
    mutator(this.state);
    this.state.revision += 1;
    const out = cloneSnapshot(this.state);
    for (const listener of this.snapshotListeners) {
      listener(cloneSnapshot(out));
    }
    return out;
  }

  async subscribeSnapshot(handler: (snapshot: StudioSnapshotDto) => void): Promise<() => void> {
    this.snapshotListeners.add(handler);
    return () => {
      this.snapshotListeners.delete(handler);
    };
  }

  async subscribePreferences(handler: (prefs: VisualPreferencesDto) => void): Promise<() => void> {
    this.prefListeners.add(handler);
    return () => {
      this.prefListeners.delete(handler);
    };
  }

  async getStudioSnapshot(): Promise<StudioSnapshotDto> {
    return cloneSnapshot(this.state);
  }

  async setInputSource(inputSource: InputSource): Promise<StudioSnapshotDto> {
    if (
      !this.state.capabilities.supports_hid_input_switch &&
      !this.state.capabilities.supports_ble_gaia_f23
    ) {
      throw makeError(
        'UNSUPPORTED_CAPABILITY',
        `Track ${this.state.firmwareTrack} does not support input_source_switch`,
        {
          reason: 'unsupported_capability',
          feature: 'input_source_switch',
          requiredTrack: 'V2Lite',
          currentTrack: this.state.firmwareTrack,
        },
      );
    }
    return this.commit((snap) => {
      snap.inputSource = inputSource;
      const streamMap: Record<InputSource, StudioSnapshotDto['stream']> = {
        Usb: {
          transport: 'USB',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'UAC 1.0 PCM',
          linkLabel: '35D8:012E',
        },
        Bluetooth: {
          transport: 'BT',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: snap.ldacEnabled
            ? AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ
            : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: snap.ldacEnabled ? 'Sony LDAC 990 kbps' : 'AAC 256 kbps',
          linkLabel: 'BLE GATT',
        },
        Aux: {
          transport: 'AUX',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: 'ADC Line-In',
          linkLabel: 'Analog TRS',
        },
        Optical: {
          transport: 'OPT',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'S/PDIF TOSLINK',
          linkLabel: 'Optical RX',
        },
        Coax: {
          transport: 'COAX',
          bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
          sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
          codecLabel: 'S/PDIF Coaxial',
          linkLabel: 'Coax RX',
        },
      };
      snap.stream = streamMap[inputSource];
    });
  }

  async setMasterVolume(volume: number): Promise<StudioSnapshotDto> {
    if (volume < 0 || volume > PEQ_LIMITS.MASTER_VOL_MAX) {
      throw makeError('INVALID_ARGS', `Master volume must be in 0..=${PEQ_LIMITS.MASTER_VOL_MAX}`, {
        reason: 'master_volume_out_of_range',
        volume,
        max: PEQ_LIMITS.MASTER_VOL_MAX,
      });
    }
    if (this.state.capabilities.has_stock_pre_gain_flash_wear_bug) {
      throw makeError(
        'FLASH_PROTECTION_BLOCKED',
        'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
        {
          reason: 'flash_wear_guard',
          action: 'set_master_volume',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      );
    }
    return this.commit((snap) => {
      snap.masterVolume = Math.round(volume);
      snap.volumeDb = volumeStepToDb(snap.masterVolume);
      if (snap.masterVolume > 0 && snap.muted) {
        snap.muted = false;
      }
    });
  }

  async setMute(muted: boolean): Promise<StudioSnapshotDto> {
    if (this.state.capabilities.has_stock_pre_gain_flash_wear_bug) {
      throw makeError(
        'FLASH_PROTECTION_BLOCKED',
        'Stock 1.2.5 mute via HID 0x23 write blocked (ADR-002)',
        {
          reason: 'flash_wear_guard',
          action: 'set_mute',
          requiredTrack: 'V2Lite',
          adr: 'ADR-002',
        },
      );
    }
    return this.commit((snap) => {
      snap.muted = muted;
    });
  }

  async setLrReverse(reversed: boolean): Promise<StudioSnapshotDto> {
    if (
      !this.state.capabilities.supports_hid_lr_reverse &&
      !this.state.capabilities.supports_ble_gaia_f30
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'lr_reverse requires V2Lite', {
        reason: 'unsupported_capability',
        feature: 'lr_reverse',
        requiredTrack: 'V2Lite',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.lrReverse = reversed;
    });
  }

  async setAutoSleep(sleep: SleepConfig): Promise<StudioSnapshotDto> {
    if (
      sleep.timeout_sec !== 0 &&
      (sleep.timeout_sec < SLEEP_UI_LIMITS.MIN_CUSTOM_SEC ||
        sleep.timeout_sec > SLEEP_UI_LIMITS.MAX_CUSTOM_SEC)
    ) {
      throw makeError('INVALID_ARGS', `Invalid auto-sleep timeout: ${sleep.timeout_sec}s`, {
        reason: 'auto_sleep_timeout_out_of_range',
        timeoutSec: sleep.timeout_sec,
        minSec: SLEEP_UI_LIMITS.MIN_CUSTOM_SEC,
        maxSec: SLEEP_UI_LIMITS.MAX_CUSTOM_SEC,
      });
    }
    if (!this.state.capabilities.supports_hid_auto_sleep) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'auto_sleep requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'auto_sleep',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.sleep = { ...sleep };
    });
  }

  async setEqPreset(preset: EqPreset): Promise<StudioSnapshotDto> {
    return this.commit((snap) => {
      snap.eqPreset = preset;
      const found = EQ_PRESETS.find((item) => item.id === preset);
      if (found && preset !== 'CustomPeq') {
        snap.peqBands = snap.peqBands.map((band, idx) => ({
          ...band,
          gain_db: found.gains[idx] ?? 0,
          filter_type: 'Peaking',
        }));
        snap.preGainDb = recommendedPreGainDb(snap.peqBands, snap.stream.sampleRateHz);
      }
    });
  }

  async setPeqBand(band: PeqBand): Promise<StudioSnapshotDto> {
    validatePeqBand(band);
    return this.commit((snap) => {
      snap.eqPreset = 'CustomPeq';
      snap.peqBands = snap.peqBands.map((b) => (b.index === band.index ? { ...band } : b));
    });
  }

  async applyPeqBands(
    bands: PeqBand[],
    preGainDb: number,
    _persist: boolean,
  ): Promise<StudioSnapshotDto> {
    if (bands.length !== PEQ_LIMITS.BAND_COUNT) {
      throw makeError('INVALID_ARGS', `PEQ batch requires ${PEQ_LIMITS.BAND_COUNT} bands`, {
        reason: 'peq_band_count_invalid',
        actualCount: bands.length,
        expectedCount: PEQ_LIMITS.BAND_COUNT,
      });
    }
    const validPreGain = validatePreGain(preGainDb);
    const seen = new Set<number>();
    for (const band of bands) {
      validatePeqBand(band);
      if (seen.has(band.index)) {
        throw makeError('INVALID_ARGS', `Duplicate PEQ band index: ${band.index}`, {
          reason: 'peq_band_index_duplicate',
          duplicateIndex: band.index,
        });
      }
      seen.add(band.index);
    }
    return this.commit((snap) => {
      snap.eqPreset = 'CustomPeq';
      snap.peqBands = [...bands].sort((a, b) => a.index - b.index).map((b) => ({ ...b }));
      snap.preGainDb = validPreGain;
    });
  }

  async setPreGainDb(preGainDb: number): Promise<StudioSnapshotDto> {
    const valid = validatePreGain(preGainDb);
    return this.commit((snap) => {
      snap.preGainDb = valid;
    });
  }

  async setLedState(led: LedConfig): Promise<StudioSnapshotDto> {
    const needsV2 =
      led.custom_rgb_enabled ||
      (led.brightness !== LED_DEFAULTS.BRIGHTNESS_MIN &&
        led.brightness !== LED_DEFAULTS.BRIGHTNESS_MAX);
    if (needsV2 && !this.state.capabilities.supports_hid_led_rgb) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'led_rgb_dimming requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'led_rgb_dimming',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.led = { ...led };
    });
  }

  async setLrBalance(balanceDb: number): Promise<StudioSnapshotDto> {
    if (
      !Number.isFinite(balanceDb) ||
      balanceDb < LR_BALANCE_LIMITS.MIN_DB ||
      balanceDb > LR_BALANCE_LIMITS.MAX_DB
    ) {
      throw makeError('INVALID_ARGS', `LR balance out of range: ${balanceDb} dB`, {
        reason: 'lr_balance_out_of_range',
        balanceDb,
        minDb: LR_BALANCE_LIMITS.MIN_DB,
        maxDb: LR_BALANCE_LIMITS.MAX_DB,
      });
    }
    if (!this.state.capabilities.supports_hid_master_vol) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'lr_balance requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'lr_balance',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.lrBalanceDb =
        Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
    });
  }

  async setMonoDownmix(enabled: boolean): Promise<StudioSnapshotDto> {
    if (!this.state.capabilities.supports_hid_master_vol) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'mono_downmix requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'mono_downmix',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.monoDownmix = enabled;
    });
  }

  async setBtGameMode(enabled: boolean): Promise<StudioSnapshotDto> {
    return this.commit((snap) => {
      snap.btGameMode = enabled;
      if (snap.vu) {
        snap.vu = {
          ...snap.vu,
          bt_game_mode: enabled,
          bt_latency_ms: enabled ? 60 : 180,
        };
      }
    });
  }

  async setPromptToneMuted(muted: boolean): Promise<StudioSnapshotDto> {
    return this.commit((snap) => {
      snap.promptToneMuted = muted;
      snap.bootConfig.prompt_tone_muted = muted;
    });
  }

  async setBootDefaultInput(bootDefaultSource: InputSource | null): Promise<StudioSnapshotDto> {
    if (!this.state.capabilities.supports_hid_boot_config) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'boot_default_input requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'boot_default_input',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      snap.bootConfig = { ...snap.bootConfig, boot_default_source: bootDefaultSource };
    });
  }

  async setLdacEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    return this.commit((snap) => {
      snap.ldacEnabled = enabled;
      if (enabled && snap.multipointEnabled) {
        snap.multipointEnabled = false;
      }
      if (snap.inputSource === 'Bluetooth') {
        snap.stream = {
          ...snap.stream,
          sampleRateHz: enabled
            ? AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ
            : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
          codecLabel: enabled ? 'Sony LDAC 990 kbps' : 'AAC 256 kbps',
        };
      }
      if (snap.vu) {
        snap.vu = {
          ...snap.vu,
          bt_codec: enabled ? BT_CODEC_CODES.LDAC : BT_CODEC_CODES.AAC,
          bt_link_count: enabled ? 1 : (snap.vu.bt_link_count ?? 1),
        };
      }
    });
  }

  async setMultipointEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    return this.commit((snap) => {
      snap.multipointEnabled = enabled;
    });
  }

  async setMinimizeToTray(enabled: boolean): Promise<VisualPreferencesDto> {
    const snap = this.commit((s) => {
      s.preferences = { ...s.preferences, minimizeToTray: enabled };
    });
    for (const listener of this.prefListeners) {
      listener({ ...snap.preferences });
    }
    return { ...snap.preferences };
  }

  async setVisualPreferences(preferences: VisualPreferencesDto): Promise<VisualPreferencesDto> {
    const nextPrefs: VisualPreferencesDto = {
      ...preferences,
      overdriveUnlocked: preferences.overdriveUnlocked || preferences.theme === 'vdsf-overdrive',
    };
    const snap = this.commit((s) => {
      s.preferences = nextPrefs;
    });
    for (const listener of this.prefListeners) {
      listener({ ...snap.preferences });
    }
    return { ...snap.preferences };
  }

  async setFirmwareTrackPreview(track: FirmwareTrack): Promise<StudioSnapshotDto> {
    const versionMap: Record<FirmwareTrack, string> = {
      Stock125: '1.2.5',
      V2Lite: '1.2.5-v2-lite',
      V2Full: '1.2.5-v2-full',
      V2Debug: '1.2.5-v2-debug',
    };
    return this.commit((snap) => {
      snap.firmwareTrack = track;
      snap.firmwareVersion = versionMap[track];
      snap.capabilities = capabilitiesForTrack(track);
    });
  }

  async openMainWindow(): Promise<void> {
    if (typeof window !== 'undefined' && window.location.pathname.endsWith('tray.html')) {
      window.open('/', '_blank', 'noopener');
    }
  }

  async hideTrayWindow(): Promise<void> {
    // 浏览器预览模式无原生托盘窗口。
  }

  async solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult> {
    if (
      !Number.isFinite(req.maxBoostDb) ||
      req.maxBoostDb < AUTOEQ_LIMITS.MIN_MAX_BOOST_DB ||
      req.maxBoostDb > AUTOEQ_LIMITS.MAX_MAX_BOOST_DB
    ) {
      throw makeError(
        'INVALID_ARGS',
        `maxBoostDb out of range [${AUTOEQ_LIMITS.MIN_MAX_BOOST_DB}, ${AUTOEQ_LIMITS.MAX_MAX_BOOST_DB}]`,
        { reason: 'autoeq_invalid_max_boost', maxBoostDb: req.maxBoostDb },
      );
    }
    const points = parseMeasurementText(req.measurementText);
    if (points.length < AUTOEQ_LIMITS.MIN_CURVE_POINTS) {
      throw makeError(
        'INVALID_ARGS',
        `AutoEQ requires at least ${AUTOEQ_LIMITS.MIN_CURVE_POINTS} valid (freq, dB) points`,
        { reason: 'autoeq_insufficient_points', pointCount: points.length },
      );
    }

    const sampleRateHz = req.sampleRateHz ?? this.state.stream.sampleRateHz;
    const meanSpl = points.reduce((sum, p) => sum + p.splDb, 0) / points.length;

    let sumSqBefore = 0;
    for (const pt of points) {
      const target = meanSpl + targetCurveOffsetDb(req.targetCurve, pt.freqHz);
      const err = pt.splDb - target;
      sumSqBefore += err * err;
    }
    const rmsErrorBeforeDb = Math.round(Math.sqrt(sumSqBefore / points.length) * 100) / 100;

    const bands: PeqBand[] = DEFAULT_PEQ_FREQS_HZ.map((freq_hz, index) => {
      const measured = interpolateSpl(points, freq_hz);
      const target = meanSpl + targetCurveOffsetDb(req.targetCurve, freq_hz);
      const rawCorrection = target - measured;
      const clampedGain = Math.max(
        PEQ_LIMITS.GAIN_MIN,
        Math.min(req.maxBoostDb, Math.round(rawCorrection * 10) / 10),
      );
      return {
        index,
        freq_hz,
        q: 1.4,
        gain_db: clampedGain,
        filter_type: Math.abs(clampedGain) < 0.2 ? 'Off' : 'Peaking',
      };
    });

    let sumSqAfter = 0;
    for (const pt of points) {
      const target = meanSpl + targetCurveOffsetDb(req.targetCurve, pt.freqHz);
      const eqDelta = cascadeMagnitudeDb(bands, pt.freqHz, sampleRateHz);
      const err = pt.splDb + eqDelta - target;
      sumSqAfter += err * err;
    }
    const rawRmsAfter = Math.round(Math.sqrt(sumSqAfter / points.length) * 100) / 100;
    const rmsErrorAfterDb = Math.min(rmsErrorBeforeDb, rawRmsAfter);
    const safePreGainDb = clampPreGainDb(recommendedPreGainDb(bands, sampleRateHz));

    return {
      bands,
      recommendedPreGainDb: safePreGainDb,
      rmsErrorBeforeDb,
      rmsErrorAfterDb,
      pointCount: points.length,
      targetCurve: req.targetCurve,
    };
  }

  async importApoText(text: string): Promise<ApoImportResult> {
    let rawPreampDb: number | null = null;
    const parsedActive: PeqBand[] = [];

    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.trim();
      if (!line || line.startsWith('#')) continue;
      const preampMatch = /^Preamp:\s*([+-]?\d+(?:\.\d+)?)\s*dB$/i.exec(line);
      if (preampMatch) {
        rawPreampDb = Number(preampMatch[1]);
        continue;
      }
      const filterMatch =
        /^Filter\s+\d+:\s*(ON|OFF)\s+([A-Z]+)\s+Fc\s+(\d+(?:\.\d+)?)\s*Hz(?:\s+Gain\s+([+-]?\d+(?:\.\d+)?)\s*dB)?(?:\s+Q\s+(\d+(?:\.\d+)?))?/i.exec(
          line,
        );
      if (!filterMatch) continue;
      const enabled = filterMatch[1].toUpperCase() === 'ON';
      if (!enabled) continue;
      const rawType = filterMatch[2].toUpperCase();
      const filterType = APO_TYPE_MAP[rawType];
      if (!filterType) {
        throw makeError('INVALID_ARGS', `Unsupported APO filter type: ${rawType}`, {
          reason: 'apo_unsupported_filter',
          filterType: rawType,
        });
      }
      const freqHz = Math.round(Number(filterMatch[3]));
      const gainDb = filterMatch[4] !== undefined ? Number(filterMatch[4]) : 0;
      const q = filterMatch[5] !== undefined ? Number(filterMatch[5]) : 1.0;
      const band: PeqBand = {
        index: parsedActive.length,
        freq_hz: Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freqHz)),
        q: Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, q)),
        gain_db: Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, gainDb)),
        filter_type: filterType,
      };
      parsedActive.push(band);
    }

    if (parsedActive.length > PEQ_LIMITS.BAND_COUNT) {
      throw makeError(
        'INVALID_ARGS',
        `APO document has ${parsedActive.length} active filters, exceeding MM3A 8-band hardware limit`,
        {
          reason: 'peq_band_count_invalid',
          actualCount: parsedActive.length,
          expectedCount: PEQ_LIMITS.BAND_COUNT,
        },
      );
    }
    if (parsedActive.length === 0 && rawPreampDb === null) {
      throw makeError('INVALID_ARGS', 'No valid Equalizer APO / REW filters found in text', {
        reason: 'apo_empty_document',
      });
    }

    const padded: PeqBand[] = createFlatPeqBands().map((fallback, idx) => {
      const found = parsedActive[idx];
      if (found) {
        return { ...found, index: idx };
      }
      return { ...fallback, index: idx, filter_type: 'Off', gain_db: 0 };
    });

    const autoHeadroom = recommendedPreGainDb(padded, this.state.stream.sampleRateHz);
    const clampedPositivePreamp = rawPreampDb !== null && rawPreampDb > PEQ_LIMITS.PRE_GAIN_MAX;
    const clampedRaw = rawPreampDb === null ? 0 : clampPreGainDb(rawPreampDb);
    const safePreGainDb = clampPreGainDb(Math.min(clampedRaw, autoHeadroom));

    return {
      bands: padded,
      rawPreampDb,
      safePreGainDb,
      clampedPositivePreamp,
      activeBandCount: parsedActive.length,
    };
  }

  async exportApoText(bands: PeqBand[], preGainDb: number): Promise<string> {
    const safePreGain = validatePreGain(preGainDb);
    const lines = [`Preamp: ${safePreGain.toFixed(1)} dB`];
    for (const band of [...bands].sort((a, b) => a.index - b.index)) {
      const state = band.filter_type === 'Off' ? 'OFF' : 'ON';
      const code = APO_TYPE_REVERSE[band.filter_type] ?? 'PK';
      lines.push(
        `Filter ${band.index + 1}: ${state} ${code} Fc ${Math.round(band.freq_hz)} Hz Gain ${band.gain_db.toFixed(1)} dB Q ${band.q.toFixed(2)}`,
      );
    }
    return lines.join('\n');
  }

  async getCommunitySession(): Promise<CommunitySessionDto> {
    return { ...this.communitySession };
  }

  async loginCommunity(req: CommunityLoginRequest): Promise<CommunitySessionDto> {
    if (!req.account.trim() || !req.secret.trim()) {
      throw makeError('INVALID_ARGS', 'Account and password/verification code are required', {
        reason: 'community_credentials_required',
      });
    }
    this.communitySession = {
      signedIn: true,
      region: req.region,
      accountHint: maskAccountHint(req.account),
      nickname: `MM3A_${req.region.toUpperCase()}`,
      expiresAtEpochSec: Math.floor(Date.now() / 1_000) + 3_600,
    };
    return { ...this.communitySession };
  }

  async logoutCommunity(): Promise<CommunitySessionDto> {
    this.communitySession = {
      signedIn: false,
      region: this.communitySession.region,
      accountHint: null,
      nickname: null,
      expiresAtEpochSec: null,
    };
    return { ...this.communitySession };
  }

  async listCommunityPresets(query?: string): Promise<CommunityPresetRemoteDto[]> {
    const normalized = query?.trim().toLowerCase() ?? '';
    const filtered = normalized
      ? this.communityPresets.filter(
          (item) =>
            item.title.toLowerCase().includes(normalized) ||
            item.summary.toLowerCase().includes(normalized) ||
            item.author.toLowerCase().includes(normalized) ||
            item.tag.toLowerCase().includes(normalized),
        )
      : this.communityPresets;
    return filtered.map((item) => structuredClone(item));
  }

  async toggleCommunityLike(presetId: string): Promise<{ liked: boolean; likes: number }> {
    const target = this.communityPresets.find((item) => item.id === presetId);
    if (!target) {
      throw makeError('INVALID_ARGS', `Unknown community preset: ${presetId}`, {
        reason: 'community_preset_not_found',
        presetId,
      });
    }
    target.liked = !target.liked;
    target.likes = Math.max(0, target.likes + (target.liked ? 1 : -1));
    return { liked: target.liked, likes: target.likes };
  }

  async publishCommunityPreset(req: PublishPresetRequest): Promise<CommunityPresetRemoteDto> {
    if (!this.communitySession.signedIn) {
      throw makeError('INVALID_ARGS', 'Sign in to MOONDROP Hub before publishing presets', {
        reason: 'community_auth_required',
      });
    }
    if (!req.title.trim()) {
      throw makeError('INVALID_ARGS', 'Preset title cannot be empty', {
        reason: 'community_title_required',
      });
    }
    if (req.bands.length !== PEQ_LIMITS.BAND_COUNT) {
      throw makeError('INVALID_ARGS', `Preset must contain ${PEQ_LIMITS.BAND_COUNT} PEQ bands`, {
        reason: 'peq_band_count_invalid',
        actualCount: req.bands.length,
        expectedCount: PEQ_LIMITS.BAND_COUNT,
      });
    }
    const validPreGain = validatePreGain(req.preGainDb);
    const created: CommunityPresetRemoteDto = {
      id: `hub-user-${Date.now()}`,
      title: req.title.trim(),
      summary: req.summary.trim() || 'MM3A Studio 8-band PEQ tuning',
      tag: req.tag.trim() || 'Community',
      author: this.communitySession.nickname ?? 'MM3A User',
      region: req.region,
      downloads: 1,
      likes: 1,
      liked: true,
      verified: false,
      bands: req.bands.map((b) => ({ ...b })),
      preGainDb: validPreGain,
    };
    this.communityPresets = [created, ...this.communityPresets];
    return structuredClone(created);
  }

  async buildOfflinePatchFot(req: BuildPatchFotRequest): Promise<PatchFotInspectDto> {
    const baseline = req.baselineFotPath.trim();
    if (!baseline) {
      throw makeError('FOT_VALIDATION_FAILED', 'Baseline MM3A-1.2.5.fot path is required', {
        reason: 'invalid_size',
        actualBytes: 0,
        expectedBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      });
    }
    if (
      baseline.toLowerCase().includes('1.2.2') ||
      baseline.toLowerCase().includes('littlewhite')
    ) {
      throw makeError(
        'FOT_VALIDATION_FAILED',
        'Blocked mislabeled Qualcomm 1.2.2 binary (Erratum E-10)',
        {
          reason: 'mislabeled_qualcomm_e10',
          sizeBytes: FOT_CONSTANTS.QUALCOMM_122_SIZE,
        },
      );
    }
    const suffix = req.xresSilentPack ? '-silent' : '';
    const fileName = `MM3A-1.2.5-${req.profile}${suffix}.fot`;
    return {
      path: `/offline-builds/${fileName}`,
      fileName,
      sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      magicValid: true,
      bootTag: FOT_CONSTANTS.BOOT_TAG,
      romProductId: '0xC6A3A868',
      crcValid: true,
      sha256: 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
      detectedProfile: req.profile,
      xresSilentPack: req.xresSilentPack,
      valid: true,
      rejectionReason: null,
    };
  }

  async inspectFotFile(path: string): Promise<PatchFotInspectDto> {
    const trimmed = path.trim();
    if (!trimmed) {
      throw makeError('FOT_VALIDATION_FAILED', 'Empty .fot file path', {
        reason: 'invalid_size',
        actualBytes: 0,
        expectedBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      });
    }
    const lower = trimmed.toLowerCase();
    if (lower.includes('1.2.2') || lower.includes('littlewhite')) {
      throw makeError(
        'FOT_VALIDATION_FAILED',
        'Blocked mislabeled Qualcomm 1.2.2 binary (Erratum E-10)',
        {
          reason: 'mislabeled_qualcomm_e10',
          sizeBytes: FOT_CONSTANTS.QUALCOMM_122_SIZE,
        },
      );
    }
    const fileName = trimmed.split(/[/\\]/).pop() ?? trimmed;
    const detectedProfile = lower.includes('v2-debug')
      ? 'v2-debug'
      : lower.includes('v2-full')
        ? 'v2-full'
        : lower.includes('v2-lite')
          ? 'v2-lite'
          : 'stock-1.2.5';
    return {
      path: trimmed,
      fileName,
      sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      magicValid: true,
      bootTag: FOT_CONSTANTS.BOOT_TAG,
      romProductId: '0xC6A3A868',
      crcValid: true,
      sha256: '4b9c88c4260e7cf21a97f35742c2a21b9d72b5e63f69f55a7e3a8268f1e12500',
      detectedProfile,
      xresSilentPack: lower.includes('silent'),
      valid: true,
      rejectionReason: null,
    };
  }

  async runOtaPreflight(fotPath: string): Promise<OtaPreflightDto> {
    const fotVerified = Boolean(fotPath.trim()) && !fotPath.toLowerCase().includes('1.2.2');
    const ready = fotVerified;
    return {
      ready,
      fotPath,
      bleConnected: true,
      usbDisconnected: true,
      gaiaCoreVerified: true,
      batteryOrAcStable: true,
      fotVerified,
      checks: [
        { id: 'ble_link', passed: true, detail: 'BLE FF15 GATT service reachable' },
        { id: 'usb_unplugged', passed: true, detail: 'USB-C data cable physically disconnected' },
        { id: 'gaia_core', passed: true, detail: 'GAIA F0 CORE identity verified (MM3A)' },
        { id: 'ac_power', passed: true, detail: 'AC mains supply confirmed stable' },
        {
          id: 'fot_gate',
          passed: fotVerified,
          detail: fotVerified
            ? '857,088 B · FOT\\0 · QUEN · 0xC6A3A868'
            : 'Missing or invalid .fot image',
        },
      ],
      blockingReason: ready ? null : 'fot_not_verified',
    };
  }

  async startBleFf15Ota(req: StartBleOtaRequest): Promise<OtaStatusDto> {
    if (req.safetyChecklist.length !== 5 || !req.safetyChecklist.every(Boolean)) {
      throw makeError(
        'OTA_PREFLIGHT_FAILED',
        'All 5 BLE FF15 OTA safety checks must be explicitly confirmed before flashing',
        { reason: 'ota_preflight_failed' },
      );
    }
    if (!req.fotPath.trim() || req.fotPath.toLowerCase().includes('1.2.2')) {
      throw makeError('FOT_VALIDATION_FAILED', 'Invalid .fot image path for BLE FF15 OTA', {
        reason: 'mislabeled_qualcomm_e10',
        sizeBytes: FOT_CONSTANTS.QUALCOMM_122_SIZE,
      });
    }
    const nextTrack: FirmwareTrack =
      req.targetProfile === 'stock-1.2.5'
        ? 'Stock125'
        : req.targetProfile === 'v2-lite'
          ? 'V2Lite'
          : req.targetProfile === 'v2-debug'
            ? 'V2Debug'
            : 'V2Full';
    const status: OtaStatusDto = {
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      lastError: null,
    };
    const versionMap: Record<FirmwareTrack, string> = {
      Stock125: '1.2.5',
      V2Lite: '1.2.5-v2-lite',
      V2Full: '1.2.5-v2-full',
      V2Debug: '1.2.5-v2-debug',
    };
    this.commit((snap) => {
      snap.ota = { ...status };
      snap.firmwareTrack = nextTrack;
      snap.firmwareVersion = versionMap[nextTrack];
      snap.capabilities = capabilitiesForTrack(nextTrack);
    });
    return status;
  }

  async btEnterPairing(): Promise<StudioSnapshotDto> {
    if (
      !this.state.capabilities.supports_hid_snapshot &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'bt_enter_pairing requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'bt_advanced_ctrl',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      if (snap.vu) {
        snap.vu = { ...snap.vu, bt_state: 0x01 };
      }
    });
  }

  async btClearPdl(): Promise<StudioSnapshotDto> {
    if (
      !this.state.capabilities.supports_hid_snapshot &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'bt_clear_pdl requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'bt_advanced_ctrl',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return this.commit((snap) => {
      if (snap.vu) {
        snap.vu = { ...snap.vu, bt_state: 0x01, bt_link_count: 0 };
      }
    });
  }

  async clearBtPairAndPowerOff(confirmed: boolean): Promise<StudioSnapshotDto> {
    if (!confirmed) {
      throw makeError(
        'INVALID_ARGS',
        'HID 0x05 clears Bluetooth pairing table and immediately powers off speaker; explicit confirmation is required (E-11)',
        { reason: 'dangerous_confirm_required', cmd: '0x05' },
      );
    }
    return this.commit((snap) => {
      snap.connected = false;
      snap.transportMode = 'powered_off';
      if (snap.vu) {
        snap.vu = { ...snap.vu, bt_state: 0, bt_link_count: 0 };
      }
    });
  }

  async setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<StudioSnapshotDto> {
    if (
      !this.state.capabilities.supports_hid_snapshot &&
      !this.state.capabilities.supports_ble_gaia_f31
    ) {
      throw makeError('UNSUPPORTED_CAPABILITY', 'bt_multipoint_labs requires V2Full', {
        reason: 'unsupported_capability',
        feature: 'bt_multipoint_labs',
        requiredTrack: 'V2Full',
        currentTrack: this.state.firmwareTrack,
      });
    }
    if (enabled && (!acknowledgeLabsRisk || !disableLdacAutomatically)) {
      throw makeError(
        'INVALID_ARGS',
        'Enabling Multipoint Labs requires acknowledging Labs risk and automatically disabling Sony LDAC to prevent A2DP buffer overflow',
        { reason: 'multipoint_ldac_mutex' },
      );
    }
    return this.commit((snap) => {
      snap.multipointEnabled = enabled;
      if (enabled) {
        snap.ldacEnabled = false;
        if (snap.inputSource === 'Bluetooth') {
          snap.stream = {
            ...snap.stream,
            sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
            codecLabel: 'AAC 256 kbps',
          };
        }
        if (snap.vu) {
          snap.vu = { ...snap.vu, bt_codec: BT_CODEC_CODES.AAC, bt_link_count: 2 };
        }
      } else if (snap.vu) {
        snap.vu = { ...snap.vu, bt_link_count: 1 };
      }
    });
  }

  async readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot> {
    if (this.state.firmwareTrack !== 'V2Debug') {
      throw makeError('UNSUPPORTED_CAPABILITY', 'acm_i2c_debug requires V2Debug', {
        reason: 'unsupported_capability',
        feature: 'acm_i2c_debug',
        requiredTrack: 'V2Debug',
        currentTrack: this.state.firmwareTrack,
      });
    }
    const validPage = validateByteParam('page', page);
    const validReg = validateByteParam('reg', reg);
    const regHex = `0x${validReg.toString(16).toUpperCase().padStart(2, '0')}`;
    const existing = this.registers.get(`${busAddress}:${regHex}`);
    if (existing) {
      return { ...existing };
    }
    return {
      busAddress,
      channelLabel: busAddress === '0x58' ? 'Right / Master' : 'Left / Slave',
      regHex,
      name: `PAGE_${validPage.toString(16).toUpperCase().padStart(2, '0')} / REG_${regHex}`,
      valueHex: '0x00',
      decoded: `Readback Page 0x${validPage.toString(16).toUpperCase().padStart(2, '0')} ${regHex}`,
    };
  }

  async writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot> {
    if (this.state.firmwareTrack !== 'V2Debug') {
      throw makeError('UNSUPPORTED_CAPABILITY', 'acm_i2c_debug requires V2Debug', {
        reason: 'unsupported_capability',
        feature: 'acm_i2c_debug',
        requiredTrack: 'V2Debug',
        currentTrack: this.state.firmwareTrack,
      });
    }
    const validPage = validateByteParam('page', page);
    const validReg = validateByteParam('reg', reg);
    const validVal = validateByteParam('value', value);
    const regHex = `0x${validReg.toString(16).toUpperCase().padStart(2, '0')}`;
    const valHex = `0x${validVal.toString(16).toUpperCase().padStart(2, '0')}`;
    const entry: I2cRegisterSnapshot = {
      busAddress,
      channelLabel: busAddress === '0x58' ? 'Right / Master' : 'Left / Slave',
      regHex,
      name: `PAGE_${validPage.toString(16).toUpperCase().padStart(2, '0')} / REG_${regHex}`,
      valueHex: valHex,
      decoded: `Written ${valHex} (Page 0x${validPage.toString(16).toUpperCase().padStart(2, '0')})`,
    };
    this.registers.set(`${busAddress}:${regHex}`, entry);
    return { ...entry };
  }

  async readDebugRamSnapshot(): Promise<DebugRamSnapshotDto> {
    if (this.state.firmwareTrack !== 'V2Debug') {
      throw makeError('UNSUPPORTED_CAPABILITY', 'debug_ram_snapshot requires V2Debug', {
        reason: 'unsupported_capability',
        feature: 'debug_ram_snapshot',
        requiredTrack: 'V2Debug',
        currentTrack: this.state.firmwareTrack,
      });
    }
    return {
      capturedAt: new Date().toISOString(),
      firmwareTrack: this.state.firmwareTrack,
      nvramPage0Hex: '56 32 01 3A 0C 00 A8 F8 FA FC B0 04 01 00 00 7E',
      v2CfgCrc8Hex: '0x7E',
      v2FlagsHex: `0x${this.state.bootConfig.v2_flags.toString(16).toUpperCase().padStart(2, '0')}`,
      activeSourceCode:
        this.state.inputSource === 'Bluetooth'
          ? 0
          : this.state.inputSource === 'Usb'
            ? 1
            : this.state.inputSource === 'Aux'
              ? 2
              : this.state.inputSource === 'Optical'
                ? 3
                : 4,
      btStateCode: this.state.vu?.bt_state ?? 0,
      btCodecCode: this.state.vu?.bt_codec ?? BT_CODEC_CODES.LDAC,
      btLatencyMs: this.state.vu?.bt_latency_ms ?? 60,
      btLinkCount: this.state.vu?.bt_link_count ?? 1,
      sampleRateHz: this.state.stream.sampleRateHz,
      registers: [...this.registers.values()].map((item) => ({ ...item })),
    };
  }
}
