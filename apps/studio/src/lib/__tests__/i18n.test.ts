import { beforeEach, describe, expect, it } from 'vitest';
import { enUS, formatCommandError, I18nStore, LOCALE_STORAGE_KEY, zhCN } from '../i18n';
import type { CommandError, ErrorCode } from '../types';

const CJK_REGEX = /[\u4e00-\u9fff]/;

type LeafEntry =
  | { kind: 'string'; value: string }
  | { kind: 'function'; fn: (...args: unknown[]) => string; arity: number }
  | { kind: 'array'; length: number };

function collectLeaves(
  node: unknown,
  prefix = '',
  out = new Map<string, LeafEntry>(),
): Map<string, LeafEntry> {
  if (typeof node === 'string') {
    out.set(prefix, { kind: 'string', value: node });
    return out;
  }
  if (typeof node === 'function') {
    const fn = node as (...args: unknown[]) => string;
    out.set(prefix, { kind: 'function', fn, arity: fn.length });
    return out;
  }
  if (Array.isArray(node)) {
    out.set(prefix, { kind: 'array', length: node.length });
    node.forEach((item, idx) => {
      collectLeaves(item, `${prefix}[${idx}]`, out);
    });
    return out;
  }
  if (typeof node === 'object' && node !== null) {
    for (const [key, val] of Object.entries(node)) {
      const nextPath = prefix ? `${prefix}.${key}` : key;
      collectLeaves(val, nextPath, out);
    }
  }
  return out;
}

const ALL_ERROR_CODES: readonly ErrorCode[] = [
  'INVALID_ARGS',
  'DEVICE_NOT_FOUND',
  'IDENTITY_REJECTED',
  'FLASH_PROTECTION_BLOCKED',
  'UNSUPPORTED_CAPABILITY',
  'PROTOCOL_ERROR',
  'FOT_VALIDATION_FAILED',
  'OTA_PREFLIGHT_FAILED',
  'TRANSPORT_IO',
  'DAEMON_UNAVAILABLE',
  'INTERNAL_ERROR',
];

describe('强类型 i18n 双语字典防漏翻、零中文残留与安全红线门禁', () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.lang = 'zh-CN';
    document.title = '';
  });

  it('zhCN 与 enUS 全部叶节点键集合、定长数组长度、插值函数 arity 100% 严格一致且非空', () => {
    const zhLeaves = collectLeaves(zhCN);
    const enLeaves = collectLeaves(enUS);

    const zhKeys = [...zhLeaves.keys()].sort();
    const enKeys = [...enLeaves.keys()].sort();
    expect(enKeys).toEqual(zhKeys);
    expect(zhKeys.length).toBeGreaterThan(100);

    for (const key of zhKeys) {
      const zhEntry = zhLeaves.get(key);
      const enEntry = enLeaves.get(key);
      expect(zhEntry).toBeDefined();
      expect(enEntry).toBeDefined();
      if (!zhEntry || !enEntry) continue;

      expect(enEntry.kind, `键 ${key} 类型不匹配`).toBe(zhEntry.kind);

      if (zhEntry.kind === 'array' && enEntry.kind === 'array') {
        expect(enEntry.length, `定长数组 ${key} 长度不一致`).toBe(zhEntry.length);
      } else if (zhEntry.kind === 'string' && enEntry.kind === 'string') {
        expect(zhEntry.value.trim().length, `zhCN.${key} 不能为空`).toBeGreaterThan(0);
        expect(enEntry.value.trim().length, `enUS.${key} 不能为空`).toBeGreaterThan(0);
      } else if (zhEntry.kind === 'function' && enEntry.kind === 'function') {
        expect(enEntry.arity, `函数 ${key} 参数个数不一致`).toBe(zhEntry.arity);
        const sampleArgs = Array.from({ length: zhEntry.arity }, (_, idx) => `arg${idx + 1}`);
        const zhRendered = zhEntry.fn(...sampleArgs);
        const enRendered = enEntry.fn(...sampleArgs);
        expect(zhRendered.trim().length, `zhCN.${key}() 输出为空`).toBeGreaterThan(0);
        expect(enRendered.trim().length, `enUS.${key}() 输出为空`).toBeGreaterThan(0);
      }
    }

    // 显式核验关键定长数组：5 步 BLE OTA 清单 + 6 条实验室冷知识
    expect(zhCN.firmware.step2.safetySteps).toHaveLength(5);
    expect(enUS.firmware.step2.safetySteps).toHaveLength(5);
    expect(zhCN.easterEggs.secretQuotes).toHaveLength(6);
    expect(enUS.easterEggs.secretQuotes).toHaveLength(6);
  });

  it('enUS 全树字符串及全部插值函数试运行结果零意外残留中文字符', () => {
    const enLeaves = collectLeaves(enUS);
    for (const [key, entry] of enLeaves.entries()) {
      if (entry.kind === 'string') {
        expect(entry.value, `enUS.${key} 残留汉字`).not.toMatch(CJK_REGEX);
      } else if (entry.kind === 'function') {
        const sampleArgs = Array.from({ length: entry.arity }, (_, idx) => `val${idx + 1}`);
        const rendered = entry.fn(...sampleArgs);
        expect(rendered, `enUS.${key}() 渲染结果残留汉字`).not.toMatch(CJK_REGEX);
      }
    }
  });

  it('中英双语 BLE FF15 OTA 5 步安全清单均准确包含关键红线且无有线刷机误导', () => {
    const zhJoined = zhCN.firmware.step2.safetySteps.join(' ');
    expect(zhJoined).toContain('BLE FF15');
    expect(zhJoined).toContain('USB-C');
    expect(zhJoined).toContain('拔除');
    expect(zhJoined).toContain('90 8B FF');
    expect(zhJoined).toMatch(/≥\s*5/);
    expect(zhJoined).not.toContain('USB-C 数据线直连');

    const enJoined = enUS.firmware.step2.safetySteps.join(' ');
    expect(enJoined).toContain('BLE FF15');
    expect(enJoined).toContain('USB-C');
    expect(enJoined.toLowerCase()).toContain('unplugged');
    expect(enJoined).toContain('90 8B FF');
    expect(enJoined).toMatch(/>=\s*5/);
    expect(enJoined.toLowerCase()).not.toContain('connect usb-c to flash');
  });

  it('formatCommandError 覆盖全部 11 个 ErrorCode 及典型 details.reason 且不吞技术原文', () => {
    for (const code of ALL_ERROR_CODES) {
      const err: CommandError = {
        code,
        message: `raw-${code.toLowerCase()}`,
        recoverable: code !== 'INTERNAL_ERROR',
      };
      const zhText = formatCommandError(err, zhCN, 'zh-CN');
      const enText = formatCommandError(err, enUS, 'en-US');

      expect(zhText.trim().length).toBeGreaterThan(0);
      expect(enText.trim().length).toBeGreaterThan(0);
      expect(enText).not.toMatch(CJK_REGEX);
      // 未覆盖分支必须保留底层技术原文兜底
      if (code !== 'FLASH_PROTECTION_BLOCKED') {
        expect(zhText).toContain(`raw-${code.toLowerCase()}`);
        expect(enText).toContain(`raw-${code.toLowerCase()}`);
      }
    }

    const structuredCases: readonly CommandError[] = [
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'peq_band_index_out_of_range', index: 9, bandCount: 8 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'peq_freq_out_of_range', freqHz: 5, minHz: 20, maxHz: 20_000 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'peq_q_out_of_range', q: 99, minQ: 0.1, maxQ: 10 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'peq_gain_out_of_range', gainDb: 30, minDb: -18, maxDb: 12 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'pre_gain_out_of_range', preGainDb: 3, minDb: -128, maxDb: 0 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'master_volume_out_of_range', volume: 99, max: 16 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'auto_sleep_timeout_out_of_range',
          timeoutSec: 10,
          minSec: 60,
          maxSec: 65534,
        },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'peq_band_count_invalid', actualCount: 7, expectedCount: 8 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'peq_band_index_duplicate', duplicateIndex: 2 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'lr_balance_out_of_range', balanceDb: 12, minDb: -6, maxDb: 6 },
      },
      {
        code: 'FLASH_PROTECTION_BLOCKED',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'flash_wear_guard',
          action: 'set_master_volume',
          requiredTrack: 'V2Lite',
        },
      },
      {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'unsupported_capability',
          feature: 'auto_sleep',
          currentTrack: 'V2Lite',
          requiredTrack: 'V2Full',
        },
      },
      {
        code: 'DEVICE_NOT_FOUND',
        message: 'raw',
        recoverable: true,
        details: { reason: 'hid_not_connected' },
      },
      {
        code: 'DEVICE_NOT_FOUND',
        message: 'raw',
        recoverable: true,
        details: { reason: 'ble_not_connected' },
      },
      {
        code: 'DEVICE_NOT_FOUND',
        message: 'raw',
        recoverable: true,
        details: { reason: 'no_transport' },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'mislabeled_qualcomm_e10', sizeBytes: 1_701_412 },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'invalid_size', actualBytes: 128, expectedBytes: 857_088 },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'invalid_magic' },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'invalid_product_id',
          actualProductId: '0xDEADBEEF',
          expectedProductId: '0xC6A3A868',
        },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'crc_mismatch' },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'manifest_rejected', version: '1.2.2' },
      },
      {
        code: 'IDENTITY_REJECTED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'identity_rejected' },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'stale_generation', expected: 1, current: 2 },
      },
      {
        code: 'PROTOCOL_ERROR',
        message: 'raw',
        recoverable: true,
        details: { reason: 'hid_command_collision', expectedCmd: '0x09', actualCmd: '0x23' },
      },
      {
        code: 'PROTOCOL_ERROR',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'readback_mismatch',
          field: 'pre_gain',
          expected: '-3.0',
          actual: '0.0',
        },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'ble_timeout', operation: 'F5_READ', timeoutMs: 3_000 },
      },
      {
        code: 'OTA_PREFLIGHT_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'ota_preflight_failed' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'multipoint_ldac_mutex' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'dangerous_confirm_required', cmd: '0x05' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'autoeq_insufficient_points', pointCount: 1 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'apo_empty_document' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_credentials_required' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_auth_required' },
      },
    ];

    for (const err of structuredCases) {
      const zhText = formatCommandError(err, zhCN, 'zh-CN');
      const enText = formatCommandError(err, enUS, 'en-US');
      expect(zhText.trim().length).toBeGreaterThan(0);
      expect(enText.trim().length).toBeGreaterThan(0);
      expect(enText).not.toMatch(CJK_REGEX);
      expect(zhText).not.toBe(enText);
    }
  });

  it('I18nStore 正确同步 <html lang>、双窗口 document.title、localStorage 与数字格式化', () => {
    const store = new I18nStore();
    store.hydrateFromStorage('main');
    expect(store.locale).toBe('zh-CN');
    expect(document.documentElement.lang).toBe('zh-CN');
    expect(document.title).toBe(zhCN.common.mainWindowTitle);

    store.toggleLocale();
    expect(store.locale).toBe('en-US');
    expect(window.localStorage.getItem(LOCALE_STORAGE_KEY)).toBe('en-US');
    expect(document.documentElement.lang).toBe('en-US');
    expect(document.title).toBe(enUS.common.mainWindowTitle);
    expect(store.formatNumber(857_088)).toBe('857,088');

    store.applyDocumentLocale('popover');
    expect(document.title).toBe(enUS.common.popoverWindowTitle);
  });
});
