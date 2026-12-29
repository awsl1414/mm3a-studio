import { describe, expect, it } from 'vitest';
import fixture from '../__fixtures__/studio-contract.fixture.json';
import { capabilitiesForTrack, FOT_CONSTANTS, PEQ_LIMITS } from '../constants';
import {
  isCommandError,
  isDeviceCapabilities,
  isStudioSnapshotDto,
  isVisualPreferencesDto,
} from '../types';

describe('Rust ↔ TypeScript IPC 契约夹具防漂移校验', () => {
  it('权威夹具版本号与核心协议常量完全一致', () => {
    expect(fixture.schemaVersion).toBe('1.0.0');
    expect(fixture.sampleSnapshot.masterVolumeMax).toBe(PEQ_LIMITS.MASTER_VOL_MAX);
    expect(fixture.sampleSnapshot.peqBands).toHaveLength(PEQ_LIMITS.BAND_COUNT);
    expect(fixture.sampleSnapshot.ota.totalBlocks).toBe(FOT_CONSTANTS.BLOCKS);
    expect(fixture.sampleSnapshot.ota.minPostCommitHoldMs).toBe(
      FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
    );
    expect(fixture.sampleSnapshot.diagnostics.fotExpectedSize).toBe(FOT_CONSTANTS.EXPECTED_SIZE);
    expect(fixture.sampleSnapshot.diagnostics.ampRightMasterAddr).toBe('0x58');
    expect(fixture.sampleSnapshot.diagnostics.ampLeftSlaveAddr).toBe('0x5C');
  });

  it('sampleSnapshot 与 samplePreferences 通过严格 TS 类型守卫校验（含 preferences.locale）', () => {
    expect(isStudioSnapshotDto(fixture.sampleSnapshot)).toBe(true);
    expect(isVisualPreferencesDto(fixture.samplePreferences)).toBe(true);
    expect(fixture.sampleSnapshot.preferences.locale).toBe('zh-CN');
    expect(fixture.samplePreferences.locale).toBe('zh-CN');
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
  });

  it('sampleErrors 全部符合结构化 CommandError 契约并携带 details.reason', () => {
    expect(fixture.sampleErrors.length).toBeGreaterThanOrEqual(3);
    for (const err of fixture.sampleErrors) {
      expect(isCommandError(err)).toBe(true);
      expect(typeof err.details?.reason).toBe('string');
    }
    const codes = fixture.sampleErrors.map((e) => e.code);
    expect(codes).toContain('FLASH_PROTECTION_BLOCKED');
    expect(codes).toContain('UNSUPPORTED_CAPABILITY');
    expect(codes).toContain('INVALID_ARGS');
  });
});
