import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  type ApoImportResult,
  type AutoEqSolveRequest,
  type AutoEqSolveResult,
  type BuildPatchFotRequest,
  type CommandError,
  type CommunityLoginRequest,
  type CommunityPresetRemoteDto,
  type CommunitySessionDto,
  type DebugRamSnapshotDto,
  type EqPreset,
  type FirmwareTrack,
  type I2cRegisterSnapshot,
  type InputSource,
  isCommandError,
  type LedConfig,
  type OtaPreflightDto,
  type OtaStatusDto,
  type PatchFotInspectDto,
  type PeqBand,
  type PublishPresetRequest,
  type SleepConfig,
  type StartBleOtaRequest,
  type StudioSnapshotDto,
  type VisualPreferencesDto,
} from './types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export const SNAPSHOT_EVENT_NAME = 'studio://snapshot-updated';
export const PREFERENCES_EVENT_NAME = 'studio://preferences-updated';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__ !== 'undefined';
}

export function normalizeCommandError(err: unknown): CommandError {
  if (isCommandError(err)) {
    return err;
  }
  if (typeof err === 'string' && err.trim().length > 0) {
    try {
      const parsed: unknown = JSON.parse(err);
      if (isCommandError(parsed)) {
        return parsed;
      }
    } catch {
      // 保留原始文本消息。
    }
    return {
      code: 'INTERNAL_ERROR',
      message: err,
      recoverable: true,
    };
  }
  if (err instanceof Error) {
    return {
      code: 'INTERNAL_ERROR',
      message: err.message || 'Unknown IPC error',
      recoverable: true,
    };
  }
  return {
    code: 'INTERNAL_ERROR',
    message: 'Backend IPC command invocation failed',
    recoverable: true,
  };
}

/**
 * MM3A Studio 前端与宿主通信的依赖注入边界：
 * - 生产环境默认使用 `TauriStudioTransport`；
 * - 仅在 `import.meta.env.DEV` 浏览器预览与 Vitest 单元测试中注入 `MockStudioTransport`。
 */
export interface StudioTransport {
  readonly isPreview: boolean;
  subscribeSnapshot(handler: (snapshot: StudioSnapshotDto) => void): Promise<() => void>;
  subscribePreferences(handler: (prefs: VisualPreferencesDto) => void): Promise<() => void>;
  getStudioSnapshot(): Promise<StudioSnapshotDto>;
  setInputSource(inputSource: InputSource): Promise<StudioSnapshotDto>;
  setMasterVolume(volume: number): Promise<StudioSnapshotDto>;
  setMute(muted: boolean): Promise<StudioSnapshotDto>;
  setLrReverse(reversed: boolean): Promise<StudioSnapshotDto>;
  setAutoSleep(sleep: SleepConfig): Promise<StudioSnapshotDto>;
  setEqPreset(preset: EqPreset): Promise<StudioSnapshotDto>;
  setPeqBand(band: PeqBand): Promise<StudioSnapshotDto>;
  applyPeqBands(bands: PeqBand[], preGainDb: number, persist: boolean): Promise<StudioSnapshotDto>;
  setPreGainDb(preGainDb: number): Promise<StudioSnapshotDto>;
  setLedState(led: LedConfig): Promise<StudioSnapshotDto>;
  setLrBalance(balanceDb: number): Promise<StudioSnapshotDto>;
  setMonoDownmix(enabled: boolean): Promise<StudioSnapshotDto>;
  setBtGameMode(enabled: boolean): Promise<StudioSnapshotDto>;
  setPromptToneMuted(muted: boolean): Promise<StudioSnapshotDto>;
  setBootDefaultInput(bootDefaultSource: InputSource | null): Promise<StudioSnapshotDto>;
  setLdacEnabled(enabled: boolean): Promise<StudioSnapshotDto>;
  setMultipointEnabled(enabled: boolean): Promise<StudioSnapshotDto>;
  setMinimizeToTray(enabled: boolean): Promise<VisualPreferencesDto>;
  setVisualPreferences(preferences: VisualPreferencesDto): Promise<VisualPreferencesDto>;
  setFirmwareTrackPreview?(track: FirmwareTrack): Promise<StudioSnapshotDto>;
  openMainWindow(): Promise<void>;
  hideTrayWindow(): Promise<void>;

  // AutoEQ 与 Equalizer APO / REW
  solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult>;
  importApoText(text: string): Promise<ApoImportResult>;
  exportApoText(bands: PeqBand[], preGainDb: number): Promise<string>;

  // 水月雨官方社区账号与互动（mm3a-community）
  getCommunitySession(): Promise<CommunitySessionDto>;
  loginCommunity(req: CommunityLoginRequest): Promise<CommunitySessionDto>;
  logoutCommunity(): Promise<CommunitySessionDto>;
  listCommunityPresets(query?: string): Promise<CommunityPresetRemoteDto[]>;
  toggleCommunityLike(presetId: string): Promise<{ liked: boolean; likes: number }>;
  publishCommunityPreset(req: PublishPresetRequest): Promise<CommunityPresetRemoteDto>;

  // 安全 BLE FF15 离线构建、刷机与回滚向导
  buildOfflinePatchFot(req: BuildPatchFotRequest): Promise<PatchFotInspectDto>;
  inspectFotFile(path: string): Promise<PatchFotInspectDto>;
  runOtaPreflight(fotPath: string): Promise<OtaPreflightDto>;
  startBleFf15Ota(req: StartBleOtaRequest): Promise<OtaStatusDto>;

  // 蓝牙控制、高危 HID 0x05 与免拆机调试台
  btEnterPairing(): Promise<StudioSnapshotDto>;
  btClearPdl(): Promise<StudioSnapshotDto>;
  clearBtPairAndPowerOff(confirmed: boolean): Promise<StudioSnapshotDto>;
  setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<StudioSnapshotDto>;
  readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot>;
  writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot>;
  readDebugRamSnapshot(): Promise<DebugRamSnapshotDto>;
}

async function invokeChecked<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw normalizeCommandError(err);
  }
}

export class TauriStudioTransport implements StudioTransport {
  readonly isPreview = false;

  async subscribeSnapshot(handler: (snapshot: StudioSnapshotDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<StudioSnapshotDto>(SNAPSHOT_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  async subscribePreferences(handler: (prefs: VisualPreferencesDto) => void): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => undefined;
    }
    return listen<VisualPreferencesDto>(PREFERENCES_EVENT_NAME, (event) => {
      handler(event.payload);
    });
  }

  getStudioSnapshot(): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('get_studio_snapshot');
  }

  setInputSource(inputSource: InputSource): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_input_source', { inputSource });
  }

  setMasterVolume(volume: number): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_master_volume', { volume });
  }

  setMute(muted: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_mute', { muted });
  }

  setLrReverse(reversed: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_lr_reverse', { reversed });
  }

  setAutoSleep(sleep: SleepConfig): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_auto_sleep', { sleep });
  }

  setEqPreset(preset: EqPreset): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_eq_preset', { preset });
  }

  setPeqBand(band: PeqBand): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_peq_band', { band });
  }

  applyPeqBands(bands: PeqBand[], preGainDb: number, persist: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('apply_peq_bands', { bands, preGainDb, persist });
  }

  setPreGainDb(preGainDb: number): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_pre_gain_db', { preGainDb });
  }

  setLedState(led: LedConfig): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_led_state', { led });
  }

  setLrBalance(balanceDb: number): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_lr_balance', { balanceDb });
  }

  setMonoDownmix(enabled: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_mono_downmix', { enabled });
  }

  setBtGameMode(enabled: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_bt_game_mode', { enabled });
  }

  setPromptToneMuted(muted: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_prompt_tone_muted', { muted });
  }

  setBootDefaultInput(bootDefaultSource: InputSource | null): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_boot_default_input', { bootDefaultSource });
  }

  setLdacEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_ldac_enabled', { enabled });
  }

  setMultipointEnabled(enabled: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_multipoint_enabled', { enabled });
  }

  setMinimizeToTray(enabled: boolean): Promise<VisualPreferencesDto> {
    return invokeChecked<VisualPreferencesDto>('set_minimize_to_tray', { enabled });
  }

  setVisualPreferences(preferences: VisualPreferencesDto): Promise<VisualPreferencesDto> {
    return invokeChecked<VisualPreferencesDto>('set_visual_preferences', { preferences });
  }

  setFirmwareTrackPreview(track: FirmwareTrack): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_firmware_track_preview', { track });
  }

  openMainWindow(): Promise<void> {
    return invokeChecked<void>('open_main_window');
  }

  hideTrayWindow(): Promise<void> {
    return invokeChecked<void>('hide_tray_window');
  }

  solveAutoEq(req: AutoEqSolveRequest): Promise<AutoEqSolveResult> {
    return invokeChecked<AutoEqSolveResult>('solve_autoeq', { req });
  }

  importApoText(text: string): Promise<ApoImportResult> {
    return invokeChecked<ApoImportResult>('import_apo_text', { text });
  }

  exportApoText(bands: PeqBand[], preGainDb: number): Promise<string> {
    return invokeChecked<string>('export_apo_text', { bands, preGainDb });
  }

  getCommunitySession(): Promise<CommunitySessionDto> {
    return invokeChecked<CommunitySessionDto>('get_community_session');
  }

  loginCommunity(req: CommunityLoginRequest): Promise<CommunitySessionDto> {
    return invokeChecked<CommunitySessionDto>('login_community', { req });
  }

  logoutCommunity(): Promise<CommunitySessionDto> {
    return invokeChecked<CommunitySessionDto>('logout_community');
  }

  listCommunityPresets(query?: string): Promise<CommunityPresetRemoteDto[]> {
    return invokeChecked<CommunityPresetRemoteDto[]>('list_community_presets', {
      query: query ?? null,
    });
  }

  toggleCommunityLike(presetId: string): Promise<{ liked: boolean; likes: number }> {
    return invokeChecked<{ liked: boolean; likes: number }>('toggle_community_like', { presetId });
  }

  publishCommunityPreset(req: PublishPresetRequest): Promise<CommunityPresetRemoteDto> {
    return invokeChecked<CommunityPresetRemoteDto>('publish_community_preset', { req });
  }

  buildOfflinePatchFot(req: BuildPatchFotRequest): Promise<PatchFotInspectDto> {
    return invokeChecked<PatchFotInspectDto>('build_offline_patch_fot', { req });
  }

  inspectFotFile(path: string): Promise<PatchFotInspectDto> {
    return invokeChecked<PatchFotInspectDto>('inspect_fot_file', { path });
  }

  runOtaPreflight(fotPath: string): Promise<OtaPreflightDto> {
    return invokeChecked<OtaPreflightDto>('run_ota_preflight', { fotPath });
  }

  startBleFf15Ota(req: StartBleOtaRequest): Promise<OtaStatusDto> {
    return invokeChecked<OtaStatusDto>('start_ble_ff15_ota', { req });
  }

  btEnterPairing(): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('bt_enter_pairing');
  }

  btClearPdl(): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('bt_clear_pdl');
  }

  clearBtPairAndPowerOff(confirmed: boolean): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('clear_bt_pair_and_power_off', { confirmed });
  }

  setMultipointLabs(
    enabled: boolean,
    acknowledgeLabsRisk: boolean,
    disableLdacAutomatically: boolean,
  ): Promise<StudioSnapshotDto> {
    return invokeChecked<StudioSnapshotDto>('set_multipoint_labs', {
      enabled,
      acknowledgeLabsRisk,
      disableLdacAutomatically,
    });
  }

  readAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
  ): Promise<I2cRegisterSnapshot> {
    return invokeChecked<I2cRegisterSnapshot>('read_acm_i2c_register', {
      busAddress,
      page,
      reg,
    });
  }

  writeAcmI2cRegister(
    busAddress: '0x58' | '0x5C',
    page: number,
    reg: number,
    value: number,
  ): Promise<I2cRegisterSnapshot> {
    return invokeChecked<I2cRegisterSnapshot>('write_acm_i2c_register', {
      busAddress,
      page,
      reg,
      value,
    });
  }

  readDebugRamSnapshot(): Promise<DebugRamSnapshotDto> {
    return invokeChecked<DebugRamSnapshotDto>('read_debug_ram_snapshot');
  }
}
