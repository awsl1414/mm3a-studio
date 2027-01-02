// @vitest-environment node
import { describe, expect, it } from 'vitest';
import fixture from '../__fixtures__/studio-contract.fixture.json';
import { capabilitiesForTrack, FOT_CONSTANTS, PEQ_LIMITS } from '../constants';
import { PLATFORM_CAPABILITY_MATRIX } from '../platform-registry';
import { switchPolicyTableForTrack } from '../switch-policy';
import {
  isAiStatusDto,
  isCommandError,
  isCommunityRegisterResultDto,
  isDebugRamSnapshotDto,
  isDeviceCapabilities,
  isMaintenanceReportDto,
  isNotificationPreferencesDto,
  isPlatformCapabilities,
  isStudioSnapshotDto,
  isVisualPreferencesDto,
} from '../types';

describe('Rust ↔ TypeScript IPC 契约夹具防漂移校验', () => {
  it('权威夹具版本号与核心协议常量完全一致', () => {
    expect(fixture.schemaVersion).toBe('1.0.0');
    expect(fixture.sampleSnapshot.masterVolumeMax).toBe(PEQ_LIMITS.MASTER_VOL_MAX_FINE);
    expect(fixture.sampleSnapshot.masterVolume).toBe(75);
    expect(fixture.sampleSnapshot.volumeDb).toBe(-12.5);
    expect(fixture.sampleSnapshot.peqBands).toHaveLength(PEQ_LIMITS.BAND_COUNT);
    expect(fixture.sampleSnapshot.ota.totalBlocks).toBe(FOT_CONSTANTS.BLOCKS);
    expect(fixture.sampleSnapshot.ota.minPostCommitHoldMs).toBe(
      FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
    );
    expect(fixture.sampleSnapshot.diagnostics.fotExpectedSize).toBe(FOT_CONSTANTS.EXPECTED_SIZE);
    expect(fixture.sampleSnapshot.diagnostics.ampRightMasterAddr).toBe('0x58');
    expect(fixture.sampleSnapshot.diagnostics.ampLeftSlaveAddr).toBe('0x5C');
  });

  it('sampleSnapshot 与 samplePreferences 通过严格 TS 类型守卫校验（含 locale、自定义主题与浮窗偏好）', () => {
    expect(isStudioSnapshotDto(fixture.sampleSnapshot)).toBe(true);
    expect(isVisualPreferencesDto(fixture.samplePreferences)).toBe(true);
    expect(fixture.sampleSnapshot.preferences.locale).toBe('zh-CN');
    expect(fixture.samplePreferences.locale).toBe('zh-CN');
    expect(fixture.sampleSnapshot.preferences.theme).toBe('sakura-sky');
    expect(fixture.samplePreferences.theme).toBe('sakura-sky');
    expect(fixture.sampleSnapshot.preferences.appearanceMode).toBe('system');
    expect(fixture.samplePreferences.appearanceMode).toBe('system');
    expect(fixture.samplePreferences.activeThemeId).toBeNull();
    expect(fixture.samplePreferences.customThemes).toEqual([]);
    expect(fixture.samplePreferences.popoverPinned).toBe(false);
    expect(fixture.samplePreferences.popoverAutoHideOnBlur).toBe(false);
    expect(isNotificationPreferencesDto(fixture.samplePreferences.notifications)).toBe(true);
    expect(fixture.samplePreferences.notifications.enabled).toBe(true);
    expect(fixture.samplePreferences.notifications.categories.careGreetings).toBe(true);
    expect(fixture.samplePreferences.notifications.trayMinimizeHintShown).toBe(false);
    expect(fixture.samplePreferences.ambientEffect).toBe('off');
    expect(fixture.samplePreferences.ambientEffectIntensity).toBe('balanced');
    expect(fixture.samplePreferences.festiveEasterEggsEnabled).toBe(true);
    expect(fixture.samplePreferences.glassMode).toBe('liquid');
    expect(fixture.samplePreferences.glassIntensity).toBe('balanced');
  });

  it('四种固件轨道能力矩阵与 Rust mm3a-protocol 导出完全一致', () => {
    expect(isDeviceCapabilities(fixture.stockCapabilities)).toBe(true);
    expect(isDeviceCapabilities(fixture.v2LiteCapabilities)).toBe(true);
    expect(isDeviceCapabilities(fixture.v2FullCapabilities)).toBe(true);
    expect(isDeviceCapabilities(fixture.v2DebugCapabilities)).toBe(true);

    expect(capabilitiesForTrack('Stock125')).toEqual(fixture.stockCapabilities);
    expect(capabilitiesForTrack('V2Lite')).toEqual(fixture.v2LiteCapabilities);
    expect(capabilitiesForTrack('V2Full')).toEqual(fixture.v2FullCapabilities);
    expect(capabilitiesForTrack('V2Debug')).toEqual(fixture.v2DebugCapabilities);

    expect(fixture.stockCapabilities.max_peq_bands).toBe(8);
    expect(fixture.v2LiteCapabilities.max_peq_bands).toBe(8);
    expect(fixture.v2FullCapabilities.max_peq_bands).toBe(18);
    expect(fixture.v2DebugCapabilities.max_peq_bands).toBe(18);
    expect(fixture.sampleSnapshot.capabilities.max_peq_bands).toBe(18);
  });

  it('四种固件轨道 switch_policy_table_for_track 策略表与 Rust 导出 100% 双向锁死', () => {
    expect(switchPolicyTableForTrack('Stock125')).toEqual(fixture.stockSwitchPolicies);
    expect(switchPolicyTableForTrack('V2Lite')).toEqual(fixture.v2LiteSwitchPolicies);
    expect(switchPolicyTableForTrack('V2Full')).toEqual(fixture.v2FullSwitchPolicies);
    expect(switchPolicyTableForTrack('V2Debug')).toEqual(fixture.v2DebugSwitchPolicies);
  });

  it('sampleErrors 全部符合结构化 CommandError 契约并携带 details.reason', () => {
    expect(fixture.sampleErrors.length).toBeGreaterThanOrEqual(4);
    for (const err of fixture.sampleErrors) {
      expect(isCommandError(err)).toBe(true);
      expect(typeof err.details?.reason).toBe('string');
    }
    const codes = fixture.sampleErrors.map((e) => e.code);
    expect(codes).toContain('FLASH_PROTECTION_BLOCKED');
    expect(codes).toContain('UNSUPPORTED_CAPABILITY');
    expect(codes).toContain('INVALID_ARGS');
    const reasons = fixture.sampleErrors.map((e) => e.details?.reason);
    expect(reasons).toContain('community_phone_password_unsupported');
  });

  it('社区邮箱注册与官方网页跳转新增 Command 与 DTO 夹具双向一致', () => {
    expect(fixture.communityAuthCommands).toEqual([
      'community_send_email_code',
      'community_register',
      'open_community_web',
    ]);
    expect(isCommunityRegisterResultDto(fixture.sampleCommunityRegisterResult)).toBe(true);
    expect(fixture.sampleCommunityRegisterResult.username).toBe('demo_listener');
  });

  it('sampleDebugRamSnapshot 通过严格 TS 类型守卫（含可选 ringLogHead / ringLogHex / regionsRawHex）', () => {
    expect(isDebugRamSnapshotDto(fixture.sampleDebugRamSnapshot)).toBe(true);
    expect(fixture.sampleDebugRamSnapshot.ringLogHead).toBe(2);
    expect(fixture.sampleDebugRamSnapshot.ringLogHex).toBe('02 E1 D1 00 00 00');
    expect(fixture.sampleDebugRamSnapshot.regionsRawHex?.v2_cfg_ram).toBe(
      fixture.sampleDebugRamSnapshot.nvramPage0Hex,
    );
  });

  it('sampleAiStatus 通过严格 TS 类型守卫且含 9 大服务商模板与脱敏密钥掩码', () => {
    expect(isAiStatusDto(fixture.sampleAiStatus)).toBe(true);
    expect(fixture.sampleAiStatus.schemaVersion).toBe(2);
    expect(fixture.sampleAiStatus.activeProviderKind).toBe('openai_responses');
    expect(fixture.sampleAiStatus.providerPresets).toHaveLength(9);
    expect(fixture.sampleAiStatus.profiles).toHaveLength(1);
    expect(fixture.sampleAiStatus.profiles[0].apiKeyMask).toBe('****9876');
    expect(JSON.stringify(fixture.sampleAiStatus)).not.toContain('sk-contract-sample');
  });

  it('13 字段 PlatformCapabilities 夹具（桌面 Linux + 移动 iOS/Android）与真值矩阵完全一致', () => {
    expect(isPlatformCapabilities(fixture.sampleSnapshot.platform)).toBe(true);
    expect(isPlatformCapabilities(fixture.mobileIosPlatform)).toBe(true);
    expect(isPlatformCapabilities(fixture.mobileAndroidPlatform)).toBe(true);

    expect(fixture.sampleSnapshot.platform).toEqual(PLATFORM_CAPABILITY_MATRIX.linux);
    expect(fixture.mobileIosPlatform).toEqual(PLATFORM_CAPABILITY_MATRIX.ios);
    expect(fixture.mobileAndroidPlatform).toEqual(PLATFORM_CAPABILITY_MATRIX.android);
  });

  it('sampleMaintenanceReport 通过严格 TS 类型守卫且字段与 Rust MaintenanceReport 一致', () => {
    expect(isMaintenanceReportDto(fixture.sampleMaintenanceReport)).toBe(true);
    expect(fixture.sampleMaintenanceReport.dbIntegrityOk).toBe(true);
    expect(fixture.sampleMaintenanceReport.corruptDbRecovered).toBe(false);
    expect(fixture.sampleMaintenanceReport.walCheckpointed).toBe(true);
    expect(fixture.sampleMaintenanceReport.bytesFreed).toBe(16_384);
    expect(fixture.sampleMaintenanceReport.storageStats.peqProfiles).toBe(4);
    expect(fixture.sampleMaintenanceReport.storageStats.dbBytes).toBe(98_304);
  });
});
