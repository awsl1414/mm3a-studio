import {
  capabilitiesForTrack,
  FOT_CONSTANTS,
  PEQ_LIMITS,
  resolveMasterVolumeMax,
  volumeStepToDb,
} from '../constants';
import type { StudioTransport } from '../transport';
import type { FirmwareTrack, OtaStatusDto, StartBleOtaRequest } from '../types';
import { VERSION_BY_TRACK } from './seeds';
import { type MockContext, makeError } from './state';

const isMislabeledQualcomm = (lower: string) =>
  lower.includes('1.2.2') || lower.includes('littlewhite');
const rejectQualcommE10 = (): never => {
  throw makeError(
    'FOT_VALIDATION_FAILED',
    'Blocked mislabeled Qualcomm 1.2.2 binary (Erratum E-10)',
    {
      reason: 'mislabeled_qualcomm_e10',
      sizeBytes: FOT_CONSTANTS.QUALCOMM_122_SIZE,
    },
  );
};
const detectProfile = (lower: string): StartBleOtaRequest['targetProfile'] | null =>
  lower.includes('v2-debug')
    ? 'v2-debug'
    : lower.includes('v2-full')
      ? 'v2-full'
      : lower.includes('v2-lite')
        ? 'v2-lite'
        : lower.includes('1.2.5')
          ? 'stock-1.2.5'
          : null;
const TRACK_BY_PROFILE: Record<StartBleOtaRequest['targetProfile'], FirmwareTrack> = {
  'stock-1.2.5': 'Stock125',
  'v2-lite': 'V2Lite',
  'v2-debug': 'V2Debug',
  'v2-full': 'V2Full',
};

export type OtaHandlers = Pick<
  StudioTransport,
  | 'pickFotFile'
  | 'buildOfflinePatchFot'
  | 'inspectFotFile'
  | 'importFotBytes'
  | 'exportTextFile'
  | 'getOfficialFirmwareCacheStatus'
  | 'prepareOfficialFirmware'
  | 'runOtaPreflight'
  | 'startBleFf15Ota'
>;

export function createOtaHandlers(ctx: MockContext): OtaHandlers {
  let cachedOfficialBaselinePath: string | null = null;
  let cachedOfficialSha256: string | null = null;
  let latestOfficialVersion: string | null = null;
  let latestOfficialDesc: string | null = null;
  const hasNewerOfficialVersion = false;

  return {
    async pickFotFile() {
      await ctx.beforeRpcCall('pickFotFile');
      return '/mock/MM3A-1.2.5.fot';
    },
    async buildOfflinePatchFot(req) {
      await ctx.beforeRpcCall('buildOfflinePatchFot');
      const baseline = req.baselineFotPath.trim();
      if (!baseline)
        throw makeError('FOT_VALIDATION_FAILED', 'Baseline MM3A-1.2.5.fot path is required', {
          reason: 'invalid_size',
          actualBytes: 0,
          expectedBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        });
      if (isMislabeledQualcomm(baseline.toLowerCase())) rejectQualcommE10();
      const fileName = `MM3A-1.2.5-${req.profile}${req.xresSilentPack ? '-silent' : ''}.fot`;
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
    },
    async inspectFotFile(path) {
      await ctx.beforeRpcCall('inspectFotFile');
      const trimmed = path.trim();
      if (!trimmed)
        throw makeError('FOT_VALIDATION_FAILED', 'Empty .fot file path', {
          reason: 'invalid_size',
          actualBytes: 0,
          expectedBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        });
      const lower = trimmed.toLowerCase();
      if (isMislabeledQualcomm(lower)) rejectQualcommE10();
      return {
        path: trimmed,
        fileName: trimmed.split(/[/\\]/).pop() ?? trimmed,
        sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        magicValid: true,
        bootTag: FOT_CONSTANTS.BOOT_TAG,
        romProductId: '0xC6A3A868',
        crcValid: true,
        sha256: '4b9c88c4260e7cf21a97f35742c2a21b9d72b5e63f69f55a7e3a8268f1e12500',
        detectedProfile: detectProfile(lower) ?? 'stock-1.2.5',
        xresSilentPack: lower.includes('silent'),
        valid: true,
        rejectionReason: null,
      };
    },
    async importFotBytes(fileName, bytes) {
      await ctx.beforeRpcCall('importFotBytes');
      const lower = fileName.toLowerCase();
      if (isMislabeledQualcomm(lower)) rejectQualcommE10();
      if (bytes.byteLength !== FOT_CONSTANTS.EXPECTED_SIZE) {
        throw makeError('FOT_VALIDATION_FAILED', 'Invalid .fot file size', {
          reason: 'invalid_size',
          actualBytes: bytes.byteLength,
          expectedBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        });
      }
      const sha = '4b9c88c4260e7cf21a97f35742c2a21b9d72b5e63f69f55a7e3a8268f1e12500';
      return {
        path: `/mock/firmware/imported/${sha}.fot`,
        fileName: fileName.split(/[/\\]/).pop() ?? fileName,
        sizeBytes: bytes.byteLength,
        magicValid: true,
        bootTag: FOT_CONSTANTS.BOOT_TAG,
        romProductId: '0xC6A3A868',
        crcValid: true,
        sha256: sha,
        detectedProfile: detectProfile(lower) ?? 'stock-1.2.5',
        xresSilentPack: lower.includes('silent'),
        valid: true,
        rejectionReason: null,
      };
    },
    async exportTextFile(fileName, _content) {
      await ctx.beforeRpcCall('exportTextFile');
      const base = fileName.split(/[/\\]/).pop()?.trim() || 'mm3a-studio-export.json';
      return `/mock/exports/${base}`;
    },
    async getOfficialFirmwareCacheStatus() {
      await ctx.beforeRpcCall('getOfficialFirmwareCacheStatus');
      return {
        hasCachedBaseline: cachedOfficialBaselinePath !== null,
        baselineVersion: '1.2.5',
        cachedBaselinePath: cachedOfficialBaselinePath,
        cachedBaselineSizeBytes:
          cachedOfficialBaselinePath !== null ? FOT_CONSTANTS.EXPECTED_SIZE : null,
        cachedBaselineSha256: cachedOfficialSha256,
        latestOfficialVersion,
        latestOfficialDesc,
        hasNewerOfficialVersion,
      };
    },
    async prepareOfficialFirmware(req) {
      await ctx.beforeRpcCall('prepareOfficialFirmware');
      const wantLatestStock = req.targetProfile === 'stock-1.2.5' && Boolean(req.preferLatestStock);
      const fromCache =
        cachedOfficialBaselinePath !== null && !req.forceRedownload && !wantLatestStock;
      const baselineVersion =
        wantLatestStock && hasNewerOfficialVersion && latestOfficialVersion
          ? latestOfficialVersion
          : '1.2.5';
      const baselinePath = `/mock/firmware/official/MM3A-${baselineVersion}.fot`;
      const baselineSha256 = '4b9c88c4260e7cf21a97f35742c2a21b9d72b5e63f69f55a7e3a8268f1e12500';
      if (!fromCache && baselineVersion === '1.2.5') {
        cachedOfficialBaselinePath = baselinePath;
        cachedOfficialSha256 = baselineSha256;
        if (latestOfficialVersion === null) {
          latestOfficialVersion = '1.2.5';
          latestOfficialDesc = 'MOONDROP MM3A Official Firmware 1.2.5';
        }
      }
      const xresSilentPack = req.targetProfile !== 'stock-1.2.5' && Boolean(req.xresSilentPack);
      const fileName =
        req.targetProfile === 'stock-1.2.5'
          ? `MM3A-${baselineVersion}.fot`
          : `MM3A-${req.targetProfile}${xresSilentPack ? '-silent' : ''}.fot`;
      const path =
        req.targetProfile === 'stock-1.2.5' ? baselinePath : `/mock/firmware/patched/${fileName}`;
      return {
        inspect: {
          path,
          fileName,
          sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
          magicValid: true,
          bootTag: FOT_CONSTANTS.BOOT_TAG,
          romProductId: '0xC6A3A868',
          crcValid: true,
          sha256:
            req.targetProfile === 'stock-1.2.5'
              ? baselineSha256
              : 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
          detectedProfile: req.targetProfile,
          xresSilentPack,
          valid: true,
          rejectionReason: null,
        },
        fromCache,
        baselinePath,
        baselineVersion,
        latestOfficialVersion,
        latestOfficialDesc,
        hasNewerOfficialVersion,
      };
    },
    async runOtaPreflight(fotPath) {
      await ctx.beforeRpcCall('runOtaPreflight');
      const fotVerified = Boolean(fotPath.trim()) && !fotPath.toLowerCase().includes('1.2.2');
      const usbDisconnected = !ctx.state.transportMode.toLowerCase().includes('usb');
      const bleConnected = ctx.state.connected;
      const ready = fotVerified && usbDisconnected && bleConnected;
      return {
        ready,
        fotPath,
        bleConnected,
        usbDisconnected,
        gaiaCoreVerified: bleConnected,
        batteryOrAcStable: bleConnected,
        fotVerified,
        checks: [
          {
            id: 'ble_link',
            passed: bleConnected,
            detail: bleConnected
              ? 'Wireless Bluetooth upgrade link ready'
              : 'Bluetooth upgrade link not connected',
          },
          {
            id: 'usb_unplugged',
            passed: usbDisconnected,
            detail: usbDisconnected
              ? 'USB-C data cable physically disconnected'
              : 'USB-C cable still connected; unplug USB-C before wireless upgrade',
          },
          {
            id: 'gaia_core',
            passed: bleConnected,
            detail: bleConnected
              ? 'Speaker identity verified over Bluetooth (MOONDROP MM3A)'
              : 'Speaker identity not yet verified over Bluetooth',
          },
          {
            id: 'ac_power',
            passed: bleConnected,
            detail: bleConnected
              ? 'AC mains supply confirmed stable'
              : 'Connect MM3A over Bluetooth and confirm stable AC mains supply',
          },
          {
            id: 'fot_gate',
            passed: fotVerified,
            detail: fotVerified ? '857,088 B · verified' : 'Missing or invalid .fot image',
          },
        ],
        blockingReason: !fotVerified
          ? 'fot_not_verified'
          : !bleConnected
            ? 'ble_not_connected'
            : !usbDisconnected
              ? 'usb_still_connected'
              : null,
        warnings: [],
      };
    },
    async startBleFf15Ota(req) {
      await ctx.beforeRpcCall('startBleFf15Ota');
      if (req.safetyChecklist.length !== 5 || !req.safetyChecklist.every(Boolean))
        throw makeError(
          'OTA_PREFLIGHT_FAILED',
          'All 5 BLE FF15 OTA safety checks must be confirmed',
          { reason: 'ota_preflight_failed' },
        );
      const lower = req.fotPath.trim().toLowerCase();
      if (!lower || lower.includes('1.2.2')) rejectQualcommE10();
      if (ctx.state.transportMode.toLowerCase().includes('usb'))
        throw makeError('OTA_PREFLIGHT_FAILED', 'Unplug USB-C before wireless Bluetooth OTA', {
          reason: 'usb_still_connected',
        });
      const detected = detectProfile(lower);
      if (detected !== null && detected !== req.targetProfile)
        throw makeError(
          'FOT_VALIDATION_FAILED',
          `Target profile (${req.targetProfile}) mismatches (${detected})`,
          {
            reason: 'ota_target_profile_mismatch',
            targetProfile: req.targetProfile,
            detectedProfile: detected,
          },
        );
      const nextTrack = TRACK_BY_PROFILE[req.targetProfile];
      const status: OtaStatusDto = {
        phase: 'post_commit_hold',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        lastError: null,
      };
      ctx.commit((snap) => {
        const prevMax = resolveMasterVolumeMax(snap.masterVolumeMax);
        const nextMax =
          nextTrack === 'Stock125' ? PEQ_LIMITS.MASTER_VOL_MAX : PEQ_LIMITS.MASTER_VOL_MAX_FINE;
        snap.ota = { ...status };
        snap.firmwareTrack = nextTrack;
        snap.firmwareVersion = VERSION_BY_TRACK[nextTrack];
        snap.capabilities = {
          ...capabilitiesForTrack(nextTrack),
          master_vol_max: nextMax,
        };
        if (prevMax !== nextMax) {
          snap.masterVolumeMax = nextMax;
          snap.masterVolume = Math.max(
            0,
            Math.min(nextMax, Math.round((snap.masterVolume / prevMax) * nextMax)),
          );
          snap.volumeDb = volumeStepToDb(snap.masterVolume, nextMax);
        }
      });
      return status;
    },
  };
}
