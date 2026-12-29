import { invoke } from '@tauri-apps/api/core';
import {
  buildFirmwareInfo,
  createDefaultSnapshot,
  EQ_PRESETS,
  INPUT_SOURCE_MAP,
  volumeToDb,
} from './defaults';
import type {
  AutoSleepConfig,
  EqPresetId,
  FirmwareTrack,
  InputSource,
  LedConfig,
  PeqBand,
  StudioSnapshot,
} from './types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__ !== 'undefined';
}

// Local browser-preview state so `vite dev` works smoothly outside Tauri.
const browserMockState: StudioSnapshot = createDefaultSnapshot('custom_v2_full');

function cloneSnapshot(snapshot: StudioSnapshot): StudioSnapshot {
  return {
    ...snapshot,
    firmware: { ...snapshot.firmware },
    led: { ...snapshot.led },
    autoSleep: { ...snapshot.autoSleep },
    stream: { ...snapshot.stream },
    peqBands: snapshot.peqBands.map((band) => ({ ...band })),
  };
}

function updateStreamForInput(snapshot: StudioSnapshot, input: InputSource): void {
  const streams: Record<InputSource, StudioSnapshot['stream']> = {
    usb: {
      transport: 'USB',
      bitDepth: 24,
      sampleRateKhz: 96,
      codecLabel: 'UAC 2.0 PCM',
      usbVidPid: '3353:3713',
    },
    bt: {
      transport: 'BT',
      bitDepth: 24,
      sampleRateKhz: 96,
      codecLabel: snapshot.ldacEnabled ? 'LDAC 990 kbps' : 'AAC 256 kbps',
      usbVidPid: 'BLE GATT',
    },
    aux: {
      transport: 'AUX',
      bitDepth: 24,
      sampleRateKhz: 48,
      codecLabel: 'ADC Line-In',
      usbVidPid: 'Analog TRS',
    },
    optical: {
      transport: 'OPT',
      bitDepth: 24,
      sampleRateKhz: 192,
      codecLabel: 'S/PDIF TOSLINK',
      usbVidPid: 'Optical RX',
    },
    coax: {
      transport: 'COAX',
      bitDepth: 24,
      sampleRateKhz: 192,
      codecLabel: 'S/PDIF Coaxial',
      usbVidPid: 'Coax RX',
    },
  };
  snapshot.stream = streams[input];
  if (snapshot.led.followInputColor) {
    snapshot.led.colorHex = INPUT_SOURCE_MAP[input].ledColorHex;
  }
}

async function callCommand<T>(
  command: string,
  args: Record<string, unknown> | undefined,
  fallback: () => T,
): Promise<T> {
  if (!isTauriRuntime()) {
    return fallback();
  }
  return invoke<T>(command, args);
}

export async function getStudioSnapshot(): Promise<StudioSnapshot> {
  return callCommand('get_studio_snapshot', undefined, () => cloneSnapshot(browserMockState));
}

export async function setInputSource(inputSource: InputSource): Promise<StudioSnapshot> {
  return callCommand('set_input_source', { inputSource }, () => {
    browserMockState.inputSource = inputSource;
    updateStreamForInput(browserMockState, inputSource);
    return cloneSnapshot(browserMockState);
  });
}

export async function setMasterVolume(volume: number): Promise<StudioSnapshot> {
  const clamped = Math.round(Math.min(100, Math.max(0, volume)));
  return callCommand('set_master_volume', { volume: clamped }, () => {
    browserMockState.masterVolume = clamped;
    browserMockState.volumeDb = volumeToDb(clamped);
    if (clamped > 0 && browserMockState.muted) {
      browserMockState.muted = false;
    }
    return cloneSnapshot(browserMockState);
  });
}

export async function setMute(muted: boolean): Promise<StudioSnapshot> {
  return callCommand('set_mute', { muted }, () => {
    browserMockState.muted = muted;
    return cloneSnapshot(browserMockState);
  });
}

export async function setLrReverse(reversed: boolean): Promise<StudioSnapshot> {
  return callCommand('set_lr_reverse', { reversed }, () => {
    browserMockState.lrReverse = reversed;
    return cloneSnapshot(browserMockState);
  });
}

export async function setAutoSleep(config: AutoSleepConfig): Promise<StudioSnapshot> {
  return callCommand(
    'set_auto_sleep',
    {
      enabled: config.enabled,
      timeoutMinutes: config.timeoutMinutes,
    },
    () => {
      browserMockState.autoSleep = { ...config };
      return cloneSnapshot(browserMockState);
    },
  );
}

export async function setEqPreset(preset: EqPresetId): Promise<StudioSnapshot> {
  return callCommand('set_eq_preset', { preset }, () => {
    browserMockState.eqPreset = preset;
    const found = EQ_PRESETS.find((item) => item.id === preset);
    if (found) {
      browserMockState.peqBands = browserMockState.peqBands.map((band, idx) => ({
        ...band,
        gainDb: found.gains[idx] ?? band.gainDb,
      }));
    }
    return cloneSnapshot(browserMockState);
  });
}

export async function setLedState(led: LedConfig): Promise<StudioSnapshot> {
  return callCommand('set_led_state', { led }, () => {
    browserMockState.led = { ...led };
    if (browserMockState.led.followInputColor) {
      browserMockState.led.colorHex = INPUT_SOURCE_MAP[browserMockState.inputSource].ledColorHex;
    }
    return cloneSnapshot(browserMockState);
  });
}

export async function setLrBalance(balanceDb: number): Promise<StudioSnapshot> {
  const stepped = Math.round(balanceDb * 20) / 20;
  return callCommand('set_lr_balance', { balanceDb: stepped }, () => {
    browserMockState.lrBalanceDb = stepped;
    return cloneSnapshot(browserMockState);
  });
}

export async function setMonoDownmix(enabled: boolean): Promise<StudioSnapshot> {
  return callCommand('set_mono_downmix', { enabled }, () => {
    browserMockState.monoDownmix = enabled;
    return cloneSnapshot(browserMockState);
  });
}

export async function setBtGameMode(enabled: boolean): Promise<StudioSnapshot> {
  return callCommand('set_bt_game_mode', { enabled }, () => {
    browserMockState.btGameMode = enabled;
    return cloneSnapshot(browserMockState);
  });
}

export async function setPromptToneMuted(muted: boolean): Promise<StudioSnapshot> {
  return callCommand('set_prompt_tone_muted', { muted }, () => {
    browserMockState.promptToneMuted = muted;
    return cloneSnapshot(browserMockState);
  });
}

export async function setPeqBand(band: PeqBand): Promise<StudioSnapshot> {
  return callCommand('set_peq_band', { band }, () => {
    browserMockState.eqPreset = 'custom_peq';
    browserMockState.peqBands = browserMockState.peqBands.map((item) =>
      item.index === band.index ? { ...band } : item,
    );
    return cloneSnapshot(browserMockState);
  });
}

export async function setFirmwareTrackPreview(track: FirmwareTrack): Promise<StudioSnapshot> {
  return callCommand('set_firmware_track_preview', { track }, () => {
    browserMockState.firmware = buildFirmwareInfo(track);
    return cloneSnapshot(browserMockState);
  });
}

export async function openMainWindow(): Promise<void> {
  await callCommand('open_main_window', undefined, () => {
    if (typeof window !== 'undefined' && window.location.pathname.endsWith('tray.html')) {
      window.open('/', '_blank', 'noopener');
    }
  });
}

export async function hideTrayWindow(): Promise<void> {
  await callCommand('hide_tray_window', undefined, () => undefined);
}
