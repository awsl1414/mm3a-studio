import {
  AUDIO_DEFAULTS,
  BT_CODEC_CODES,
  BUNDLED_V2_FIRMWARE_META,
  capabilitiesForTrack,
  computeSteppedVolume,
  createFirmwareUpdateStatus,
  I2C_LIMITS,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  resolveMasterVolumeMax,
  SLEEP_UI_LIMITS,
  V2_FLAG_USB_KEEPALIVE,
  volumeStepToDb,
} from '../constants';
import {
  canUsePersistenceMode,
  policyEntryForTrack,
  switchPolicyTableForTrack,
} from '../switch-policy';
import type { StudioTransport } from '../transport';
import type { FirmwareTrack, I2cRegisterSnapshot, InputSource, StudioSnapshotDto } from '../types';
import { VERSION_BY_TRACK } from './seeds';
import { type MockContext, makeError } from './state';

const fmtHex = (v: number) => `0x${v.toString(16).toUpperCase().padStart(2, '0')}`;
const SRC_CODE: Record<InputSource, number> = { Bluetooth: 0, Usb: 1, Aux: 2, Optical: 3, Coax: 4 };

const invalid = (reason: string, msg: string, extra?: Record<string, unknown>) =>
  makeError('INVALID_ARGS', msg, { reason, ...extra });

const requireCap = (
  ctx: MockContext,
  ok: boolean,
  feature: string,
  requiredTrack: FirmwareTrack,
) => {
  if (!ok) {
    throw makeError('UNSUPPORTED_CAPABILITY', `${feature} requires ${requiredTrack}`, {
      reason: 'unsupported_capability',
      feature,
      requiredTrack,
      currentTrack: ctx.state.firmwareTrack,
    });
  }
};

const guardFlash = (ctx: MockContext, action: string) => {
  if (ctx.state.capabilities.has_stock_pre_gain_flash_wear_bug) {
    throw makeError('FLASH_PROTECTION_BLOCKED', `Stock 1.2.5 ${action} blocked (ADR-002)`, {
      reason: 'flash_wear_guard',
      action,
      requiredTrack: 'V2Lite',
      adr: 'ADR-002',
    });
  }
};

const validateByte = (field: string, value: number) => {
  if (!Number.isInteger(value) || value < I2C_LIMITS.BYTE_MIN || value > I2C_LIMITS.BYTE_MAX) {
    throw invalid('invalid_i2c_byte', `${field} must be 0..=255, got ${value}`, { field, value });
  }
  return value;
};

const i2cEntry = (
  busAddress: '0x58' | '0x5C',
  page: number,
  reg: number,
  valueHex: string,
  decoded: string,
): I2cRegisterSnapshot => {
  const pageHex = fmtHex(validateByte('page', page));
  const regHex = fmtHex(validateByte('reg', reg));
  return {
    busAddress,
    channelLabel: busAddress === '0x58' ? '右声道 · 主箱' : '左声道 · 副箱',
    pageHex,
    regHex,
    name: `PAGE_${pageHex.slice(2)} / REG_${regHex}`,
    valueHex,
    decoded: decoded.replace('$P', pageHex).replace('$R', regHex).replace('$V', valueHex),
  };
};

const STREAM_BY_SOURCE: Record<InputSource, (ldac: boolean) => StudioSnapshotDto['stream']> = {
  Usb: () => ({
    transport: 'USB',
    bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
    sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
    codecLabel: 'UAC 1.0 PCM',
    linkLabel: '35D8:012E',
  }),
  Bluetooth: (ldac) => ({
    transport: 'BT',
    bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
    sampleRateHz: ldac ? AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
    codecLabel: ldac ? 'Sony LDAC 990 kbps' : 'AAC 256 kbps',
    linkLabel: 'BLE GATT',
  }),
  Aux: () => ({
    transport: 'AUX',
    bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
    sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
    codecLabel: 'ADC Line-In',
    linkLabel: 'Analog TRS',
  }),
  Optical: () => ({
    transport: 'OPT',
    bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
    sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
    codecLabel: 'S/PDIF TOSLINK',
    linkLabel: 'Optical RX',
  }),
  Coax: () => ({
    transport: 'COAX',
    bitDepth: AUDIO_DEFAULTS.BIT_DEPTH,
    sampleRateHz: AUDIO_DEFAULTS.SAMPLE_RATE_96K_HZ,
    codecLabel: 'S/PDIF Coaxial',
    linkLabel: 'Coax RX',
  }),
};

export type DeviceHandlers = Required<
  Pick<
    StudioTransport,
    | 'setInputSource'
    | 'setMasterVolume'
    | 'stepMasterVolume'
    | 'setMute'
    | 'toggleMute'
    | 'getSwitchPolicyTable'
    | 'setSwitchWithPersistence'
    | 'setLrReverse'
    | 'setAutoSleep'
    | 'setLedState'
    | 'setLrBalance'
    | 'setMonoDownmix'
    | 'setBtGameMode'
    | 'setPromptToneMuted'
    | 'setBootDefaultInput'
    | 'setUsbKeepalive'
    | 'setLdacEnabled'
    | 'setFirmwareTrackPreview'
    | 'btEnterPairing'
    | 'btClearPdl'
    | 'clearBtPairAndPowerOff'
    | 'setMultipointLabs'
    | 'readAcmI2cRegister'
    | 'writeAcmI2cRegister'
    | 'getDebugAgentArmed'
    | 'setDebugAgentArmed'
    | 'readDebugRamSnapshot'
  >
>;

export function createDeviceHandlers(ctx: MockContext): DeviceHandlers {
  const c = () => ctx.state.capabilities;
  const volCap = () => c().supports_hid_master_vol || c().supports_ble_gaia_f31;
  const btCap = () => c().supports_hid_snapshot || c().supports_ble_gaia_f31;
  const ledCap = () => c().supports_hid_led_rgb || c().supports_ble_gaia_f31;
  const isDebug = () => ctx.state.firmwareTrack === 'V2Debug';

  const h: DeviceHandlers = {
    async setInputSource(src) {
      await ctx.beforeRpcCall('setInputSource');
      requireCap(
        ctx,
        c().supports_hid_input_switch || c().supports_ble_gaia_f23,
        'input_source_switch',
        'V2Lite',
      );
      return ctx.commit((s) => {
        s.inputSource = src;
        if (src === 'Usb' && !s.canControlOffTimer && s.capabilities.supports_ble_gaia_f31) {
          s.bootConfig = {
            ...s.bootConfig,
            v2_flags: s.bootConfig.v2_flags | V2_FLAG_USB_KEEPALIVE,
          };
        }
        s.stream = STREAM_BY_SOURCE[src](s.ldacEnabled);
      });
    },
    async setMasterVolume(volume, persist = false) {
      await ctx.beforeRpcCall('setMasterVolume');
      const maxVol = resolveMasterVolumeMax(ctx.state.masterVolumeMax);
      if (volume < 0 || volume > maxVol) {
        throw invalid('master_volume_out_of_range', `Master volume must be 0..=${maxVol}`, {
          volume,
          max: maxVol,
        });
      }
      guardFlash(ctx, 'set_master_volume');
      requireCap(ctx, volCap(), 'master_volume', 'V2Full');
      return ctx.commit((s) => {
        s.masterVolume = Math.round(volume);
        s.volumeDb = volumeStepToDb(s.masterVolume, maxVol);
        if (persist) ctx.persistedMasterVolume = s.masterVolume;
        else if (s.masterVolume > 0 && s.muted) s.muted = false;
      });
    },
    async stepMasterVolume(delta, unmuteOnUp = true) {
      await ctx.beforeRpcCall('stepMasterVolume');
      const maxVol = resolveMasterVolumeMax(ctx.state.masterVolumeMax);
      if (!Number.isInteger(delta) || delta === 0 || Math.abs(delta) > maxVol) {
        throw invalid('volume_step_delta_invalid', `Invalid delta: ${delta}`, {
          delta,
          maxDelta: maxVol,
        });
      }
      guardFlash(ctx, 'step_master_volume');
      requireCap(ctx, volCap(), 'master_volume', 'V2Full');
      const target = computeSteppedVolume(ctx.state.masterVolume, delta, maxVol);
      return ctx.commit((s) => {
        s.masterVolume = target;
        s.volumeDb = volumeStepToDb(target, maxVol);
        if (delta > 0 && unmuteOnUp && s.muted) s.muted = false;
      });
    },
    async setMute(muted) {
      await ctx.beforeRpcCall('setMute');
      guardFlash(ctx, 'set_mute');
      requireCap(ctx, volCap(), 'master_volume', 'V2Full');
      return ctx.commit((s) => {
        s.muted = muted;
      });
    },
    toggleMute: () => h.setMute(!ctx.state.muted),
    async getSwitchPolicyTable(track) {
      await ctx.beforeRpcCall('getSwitchPolicyTable');
      return switchPolicyTableForTrack(track ?? ctx.state.firmwareTrack);
    },
    async setSwitchWithPersistence({ action: a, persistence }) {
      await ctx.beforeRpcCall('setSwitchWithPersistence');
      const pureBle = ctx.state.transportMode === 'ble_gaia';
      const entry = policyEntryForTrack(a.switchId, ctx.state.firmwareTrack, { pureBle });
      const resolved = persistence ?? entry.defaultMode;
      if (!canUsePersistenceMode(a.switchId, resolved, ctx.state.firmwareTrack, { pureBle })) {
        if (a.switchId === 'lr_reverse' && pureBle && resolved === 'temporary') {
          throw makeError('UNSUPPORTED_CAPABILITY', 'Temporary L/R reverse requires USB', {
            reason: 'lr_reverse_temporary_requires_usb',
            switchId: a.switchId,
          });
        }
        throw invalid(
          entry.policy === 'temporary_only'
            ? 'switch_persistence_temporary_only'
            : 'switch_persistence_persistent_only',
          `Invalid persistence ${resolved}`,
          { switchId: a.switchId },
        );
      }
      switch (a.switchId) {
        case 'lr_reverse':
          return h.setLrReverse(a.reversed);
        case 'auto_sleep':
          return h.setAutoSleep(a.sleep);
        case 'led_state':
          return h.setLedState({ ...a.led, persist: resolved === 'persistent' });
        case 'lr_balance':
          return h.setLrBalance(a.balanceDb);
        case 'prompt_tone_muted':
          return h.setPromptToneMuted(a.muted);
        case 'bt_game_mode':
          return h.setBtGameMode(a.enabled);
        case 'mono_downmix':
          return h.setMonoDownmix(a.enabled);
        case 'boot_default_input':
          return h.setBootDefaultInput(a.bootDefaultSource ?? null);
        case 'multipoint_labs':
          return h.setMultipointLabs(a.enabled, a.acknowledgeLabsRisk, a.disableLdacAutomatically);
        case 'off_timer': {
          if (a.enabled && a.minutes === 0)
            throw invalid('off_timer_minutes_invalid', 'Off timer must be 1..=255', {
              minutes: a.minutes,
            });
          const t = ctx.state.transportMode;
          if (
            !ctx.state.canControlOffTimer ||
            t === 'ble_gaia' ||
            t === 'ble_gatt' ||
            t === 'preview_ble_gatt'
          ) {
            throw makeError('DEVICE_NOT_FOUND', 'off_timer requires USB HID', {
              reason: 'hid_not_connected',
              feature: 'off_timer',
            });
          }
          return ctx.commit((s) => {
            s.sleep = {
              ...s.sleep,
              off_timer_enabled: a.enabled,
              off_timer_minutes: a.enabled ? a.minutes : 0,
            };
          });
        }
      }
    },
    async setLrReverse(reversed) {
      await ctx.beforeRpcCall('setLrReverse');
      requireCap(
        ctx,
        c().supports_hid_lr_reverse || c().supports_ble_gaia_f30,
        'lr_reverse',
        'V2Lite',
      );
      return ctx.commit((s) => {
        s.lrReverse = reversed;
      });
    },
    async setAutoSleep(sleep) {
      await ctx.beforeRpcCall('setAutoSleep');
      if (
        sleep.timeout_sec !== 0 &&
        (sleep.timeout_sec < SLEEP_UI_LIMITS.MIN_CUSTOM_SEC ||
          sleep.timeout_sec > SLEEP_UI_LIMITS.MAX_CUSTOM_SEC)
      ) {
        throw invalid('auto_sleep_timeout_out_of_range', `Invalid timeout: ${sleep.timeout_sec}s`, {
          timeoutSec: sleep.timeout_sec,
          minSec: SLEEP_UI_LIMITS.MIN_CUSTOM_SEC,
          maxSec: SLEEP_UI_LIMITS.MAX_CUSTOM_SEC,
        });
      }
      requireCap(
        ctx,
        c().supports_hid_auto_sleep || c().supports_ble_gaia_f31,
        'auto_sleep',
        'V2Full',
      );
      return ctx.commit((s) => {
        s.sleep = {
          ...s.sleep,
          auto_sleep_enabled: sleep.auto_sleep_enabled,
          timeout_sec: sleep.timeout_sec,
        };
      });
    },
    async setLedState(led) {
      await ctx.beforeRpcCall('setLedState');
      requireCap(ctx, ledCap(), 'led_rgb_dimming', 'V2Full');
      const mode = led.mode ?? (led.custom_rgb_enabled ? 'custom_rgb' : 'stock');
      return ctx.commit((s) => {
        s.led = { ...led, mode, custom_rgb_enabled: mode === 'custom_rgb' };
      });
    },
    async setLrBalance(balanceDb) {
      await ctx.beforeRpcCall('setLrBalance');
      if (
        !Number.isFinite(balanceDb) ||
        balanceDb < LR_BALANCE_LIMITS.MIN_DB ||
        balanceDb > LR_BALANCE_LIMITS.MAX_DB
      ) {
        throw invalid('lr_balance_out_of_range', `LR balance out of range: ${balanceDb}`, {
          balanceDb,
          minDb: LR_BALANCE_LIMITS.MIN_DB,
          maxDb: LR_BALANCE_LIMITS.MAX_DB,
        });
      }
      requireCap(ctx, volCap(), 'lr_balance', 'V2Full');
      return ctx.commit((s) => {
        s.lrBalanceDb =
          Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
      });
    },
    async setMonoDownmix(enabled) {
      await ctx.beforeRpcCall('setMonoDownmix');
      requireCap(ctx, volCap(), 'mono_downmix', 'V2Full');
      return ctx.commit((s) => {
        s.monoDownmix = enabled;
      });
    },
    async setBtGameMode(enabled) {
      await ctx.beforeRpcCall('setBtGameMode');
      requireCap(ctx, ledCap(), 'bt_game_mode', 'V2Full');
      return ctx.commit((s) => {
        s.btGameMode = enabled;
        if (s.vu) s.vu = { ...s.vu, bt_game_mode: enabled, bt_latency_ms: enabled ? 60 : 180 };
      });
    },
    async setPromptToneMuted(muted) {
      await ctx.beforeRpcCall('setPromptToneMuted');
      return ctx.commit((s) => {
        s.promptToneMuted = muted;
        s.bootConfig.prompt_tone_muted = muted;
      });
    },
    async setBootDefaultInput(src) {
      await ctx.beforeRpcCall('setBootDefaultInput');
      requireCap(
        ctx,
        c().supports_hid_boot_config || c().supports_ble_gaia_f31,
        'boot_default_input',
        'V2Full',
      );
      return ctx.commit((s) => {
        s.bootConfig = { ...s.bootConfig, boot_default_source: src };
      });
    },
    async setUsbKeepalive(enabled) {
      await ctx.beforeRpcCall('setUsbKeepalive');
      requireCap(
        ctx,
        c().supports_hid_boot_config || c().supports_ble_gaia_f31,
        'boot_default_input',
        'V2Full',
      );
      return ctx.commit((s) => {
        s.bootConfig = {
          ...s.bootConfig,
          v2_flags: enabled
            ? s.bootConfig.v2_flags | V2_FLAG_USB_KEEPALIVE
            : s.bootConfig.v2_flags & ~V2_FLAG_USB_KEEPALIVE,
        };
      });
    },
    async setLdacEnabled(enabled) {
      await ctx.beforeRpcCall('setLdacEnabled');
      return ctx.commit((s) => {
        s.ldacEnabled = enabled;
        if (enabled) s.multipointEnabled = false;
        if (s.inputSource === 'Bluetooth') s.stream = STREAM_BY_SOURCE.Bluetooth(enabled);
        if (s.vu)
          s.vu = {
            ...s.vu,
            bt_codec: enabled ? BT_CODEC_CODES.LDAC : BT_CODEC_CODES.AAC,
            bt_link_count: enabled ? 1 : (s.vu.bt_link_count ?? 1),
          };
      });
    },
    async setFirmwareTrackPreview(track) {
      await ctx.beforeRpcCall('setFirmwareTrackPreview');
      return ctx.commit((s) => {
        const prevMax = resolveMasterVolumeMax(s.masterVolumeMax);
        const nextMax =
          track === 'Stock125' ? PEQ_LIMITS.MASTER_VOL_MAX : PEQ_LIMITS.MASTER_VOL_MAX_FINE;
        const nextBuildRev = track === 'Stock125' ? null : BUNDLED_V2_FIRMWARE_META.BUILD_REV;
        s.firmwareTrack = track;
        s.firmwareVersion = VERSION_BY_TRACK[track];
        s.capabilities = {
          ...capabilitiesForTrack(track),
          master_vol_max: nextMax,
          firmware_build_rev: nextBuildRev,
        };
        s.firmwareUpdate = createFirmwareUpdateStatus(s.connected, track, nextBuildRev);
        if (prevMax !== nextMax) {
          s.masterVolumeMax = nextMax;
          s.masterVolume = Math.max(
            0,
            Math.min(nextMax, Math.round((s.masterVolume / prevMax) * nextMax)),
          );
          s.volumeDb = volumeStepToDb(s.masterVolume, nextMax);
        }
      });
    },
    async btEnterPairing() {
      await ctx.beforeRpcCall('btEnterPairing');
      requireCap(ctx, btCap(), 'bt_advanced_ctrl', 'V2Full');
      return ctx.commit((s) => {
        if (s.vu) s.vu = { ...s.vu, bt_state: 0x01 };
      });
    },
    async btClearPdl() {
      await ctx.beforeRpcCall('btClearPdl');
      requireCap(ctx, btCap(), 'bt_advanced_ctrl', 'V2Full');
      return ctx.commit((s) => {
        if (s.vu) s.vu = { ...s.vu, bt_state: 0x01, bt_link_count: 0 };
      });
    },
    async clearBtPairAndPowerOff(confirmed) {
      await ctx.beforeRpcCall('clearBtPairAndPowerOff');
      if (!confirmed)
        throw invalid('dangerous_confirm_required', 'HID 0x05 requires confirmation (E-11)', {
          cmd: '0x05',
        });
      return ctx.commit((s) => {
        s.connected = false;
        s.transportMode = 'powered_off';
        s.canControlOffTimer = false;
        s.firmwareUpdate = createFirmwareUpdateStatus(false, s.firmwareTrack, null);
        if (s.vu) s.vu = { ...s.vu, bt_state: 0, bt_link_count: 0 };
      });
    },
    async setMultipointLabs(enabled, ackRisk, disableLdac) {
      await ctx.beforeRpcCall('setMultipointLabs');
      requireCap(ctx, btCap(), 'bt_multipoint_labs', 'V2Full');
      if (enabled && (!ackRisk || !disableLdac))
        throw invalid(
          'multipoint_ldac_mutex',
          'Multipoint requires risk acknowledgement and disabling LDAC',
        );
      return ctx.commit((s) => {
        s.multipointEnabled = enabled;
        if (enabled) {
          s.ldacEnabled = false;
          if (s.inputSource === 'Bluetooth') s.stream = STREAM_BY_SOURCE.Bluetooth(false);
          if (s.vu) s.vu = { ...s.vu, bt_codec: BT_CODEC_CODES.AAC, bt_link_count: 2 };
        } else if (s.vu) s.vu = { ...s.vu, bt_link_count: 1 };
      });
    },
    async readAcmI2cRegister(bus, page, reg) {
      await ctx.beforeRpcCall('readAcmI2cRegister');
      requireCap(ctx, isDebug(), 'acm_i2c_debug', 'V2Debug');
      const fallback = i2cEntry(bus, page, reg, '0x00', '实读 Page $P 偏移 $R');
      const existing = ctx.registers.get(`${bus}:${fallback.pageHex}:${fallback.regHex}`);
      return existing ? { ...existing } : fallback;
    },
    async writeAcmI2cRegister(bus, page, reg, value) {
      await ctx.beforeRpcCall('writeAcmI2cRegister');
      requireCap(ctx, isDebug(), 'acm_i2c_debug', 'V2Debug');
      const entry = i2cEntry(
        bus,
        page,
        reg,
        fmtHex(validateByte('value', value)),
        '已写入 $V（Page $P 偏移 $R）',
      );
      ctx.registers.set(`${bus}:${entry.pageHex}:${entry.regHex}`, entry);
      return { ...entry };
    },
    async getDebugAgentArmed() {
      await ctx.beforeRpcCall('getDebugAgentArmed');
      return ctx.debugAgentArmed;
    },
    async setDebugAgentArmed(armed) {
      await ctx.beforeRpcCall('setDebugAgentArmed');
      requireCap(ctx, isDebug(), 'acm_i2c_debug', 'V2Debug');
      ctx.debugAgentArmed = armed;
      return armed;
    },
    async readDebugRamSnapshot() {
      await ctx.beforeRpcCall('readDebugRamSnapshot');
      requireCap(ctx, isDebug(), 'debug_ram_snapshot', 'V2Debug');
      const s = ctx.state;
      return {
        capturedAt: new Date().toISOString(),
        firmwareTrack: s.firmwareTrack,
        nvramPage0Hex: '56 32 01 3A 0C 00 A8 F8 FA FC B0 04 01 00 00 7E',
        v2CfgCrc8Hex: '0x7E',
        v2FlagsHex: fmtHex(s.bootConfig.v2_flags),
        activeSourceCode: SRC_CODE[s.inputSource],
        btStateCode: s.vu?.bt_state ?? 0,
        btCodecCode: s.vu?.bt_codec ?? BT_CODEC_CODES.LDAC,
        btLatencyMs: s.vu?.bt_latency_ms ?? 60,
        btLinkCount: s.vu?.bt_link_count ?? 1,
        sampleRateHz: s.stream.sampleRateHz,
        registers: [...ctx.registers.values()].map((i) => ({ ...i })),
        debugAgentArmed: ctx.debugAgentArmed,
        ringLogHead: 2,
        ringLogHex: '02 E1 D1 00 00 00',
        ringLogEvents: [
          { slot: 0, rawByte: 0xe1, rawHex: '0xE1', category: 'agent', name: 'ARM' },
          { slot: 1, rawByte: 0xd1, rawHex: '0xD1', category: 'i2c', name: 'I2C_WRITE' },
        ],
        regionsRawHex: {
          ring_log: '02 E1 D1 00 00 00',
          v2_cfg_ram: '56 32 01 3A 0C 00 A8 F8 FA FC B0 04 01 00 00 7E',
        },
      };
    },
  };
  return h;
}
