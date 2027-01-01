import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeEach, describe, expect, it } from 'vitest';
import { readBootHint } from '../boot-hint';
import { enUS, formatCommandError, I18nStore, zhCN } from '../i18n';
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
  'OTA_IN_PROGRESS_BLOCKED',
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

    // 显式核验关键定长数组：5 步 BLE OTA 清单 + 12 条实验室冷知识
    expect(zhCN.firmware.step2.safetySteps).toHaveLength(5);
    expect(enUS.firmware.step2.safetySteps).toHaveLength(5);
    expect(zhCN.easterEggs.secretQuotes).toHaveLength(12);
    expect(enUS.easterEggs.secretQuotes).toHaveLength(12);
    expect(zhCN.easterEggs.giftDrop.surprises.length).toBeGreaterThanOrEqual(8);
    expect(enUS.easterEggs.giftDrop.surprises).toHaveLength(
      zhCN.easterEggs.giftDrop.surprises.length,
    );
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

  it('中英双语无线蓝牙升级 5 步安全清单均准确包含关键红线且无有线刷机误导', () => {
    const zhJoined = zhCN.firmware.step2.safetySteps.join(' ');
    expect(zhJoined).toContain('无线蓝牙');
    expect(zhJoined).toContain('USB-C');
    expect(zhJoined).toContain('拔除');
    expect(zhJoined).toMatch(/至少\s*5\s*秒/);
    expect(zhJoined).not.toContain('USB-C 数据线直连');

    const enJoined = enUS.firmware.step2.safetySteps.join(' ');
    expect(enJoined.toLowerCase()).toContain('wireless bluetooth');
    expect(enJoined).toContain('USB-C');
    expect(enJoined.toLowerCase()).toContain('unplugged');
    expect(enJoined).toMatch(/>=\s*5\s*seconds/);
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
      if (code !== 'FLASH_PROTECTION_BLOCKED' && code !== 'OTA_IN_PROGRESS_BLOCKED') {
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
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'ble_guard_non_bt_rejected', attErrorCode: '0x08' },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'acm8625s_i2c_nack' },
      },
      {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'lr_reverse_temporary_requires_usb',
          feature: 'lr_reverse_temporary',
          currentTrack: 'V2Full',
          requiredTrack: 'V2Full',
        },
      },
      {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'hid_debug_requires_usb',
          feature: 'debug_ram_snapshot',
          currentTrack: 'V2Debug',
          requiredTrack: 'V2Debug',
        },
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
      {
        code: 'OTA_PREFLIGHT_FAILED',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'ota_target_profile_mismatch',
          selectedProfile: 'v2-full',
          detectedProfile: 'v2-lite',
        },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'ota_target_profile_mismatch',
          targetProfile: 'stock-1.2.5',
          detectedProfile: 'v2-lite',
        },
      },
      {
        code: 'OTA_PREFLIGHT_FAILED',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'not_in_bluetooth_mode',
          actualSource: 'Aux',
        },
      },
      {
        code: 'OTA_PREFLIGHT_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'usb_still_connected' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_code_login_unsupported' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'acm_i2c_debug_guard' },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'baseline_version_mismatch' },
      },
      {
        code: 'DAEMON_UNAVAILABLE',
        message: 'raw',
        recoverable: true,
        details: { reason: 'daemon_unavailable' },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'fot_io_error' },
      },
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: { reason: 'fot_validation_failed' },
      },
      {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'unsupported_capability',
          feature: 'master_volume',
          currentTrack: 'V2Lite',
          requiredTrack: 'V2Full',
        },
      },
      {
        code: 'UNSUPPORTED_CAPABILITY',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'unsupported_capability',
          feature: 'bt_game_mode',
          currentTrack: 'V2Lite',
          requiredTrack: 'V2Full',
        },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'linux_pkexec_unavailable' },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'linux_udev_install_failed' },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'invalid_custom_theme' },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_rate_limited', status: 429, retryAfterSecs: 30 },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_rate_limited', status: 429 },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_server_error', status: 503 },
      },
      {
        code: 'PROTOCOL_ERROR',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_not_found', status: 404 },
      },
      {
        code: 'PROTOCOL_ERROR',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_forbidden', status: 403 },
      },
      {
        code: 'PROTOCOL_ERROR',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_http_status', status: 418 },
      },
      {
        code: 'PROTOCOL_ERROR',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_decode_error' },
      },
      {
        code: 'PROTOCOL_ERROR',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_api_error', apiCode: 10042 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_invalid_credentials', apiCode: 1001 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_username_exists', apiCode: 1002 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_email_exists', apiCode: 1003 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_account_disabled', apiCode: 1005 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_code_expired', apiCode: 1007 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_code_invalid', apiCode: 1008 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_account_not_found', apiCode: 6001 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_phone_not_bound', apiCode: 6002 },
      },
      {
        code: 'INVALID_ARGS',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_phone_password_unsupported' },
      },
      {
        code: 'TRANSPORT_IO',
        message: 'raw',
        recoverable: true,
        details: { reason: 'community_open_web_failed' },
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

    // 显式断言 7 类水月雨社区细化错误原因码不会混淆为网络超时，且正确包含上下文数值
    const rateLimitedRetryZh = formatCommandError(
      {
        code: 'TRANSPORT_IO',
        message: '429',
        recoverable: true,
        details: { reason: 'community_rate_limited', retryAfterSecs: 45 },
      },
      zhCN,
      'zh-CN',
    );
    expect(rateLimitedRetryZh).toContain('45');
    expect(rateLimitedRetryZh).not.toContain('超时');

    const serverErrEn = formatCommandError(
      {
        code: 'TRANSPORT_IO',
        message: '502',
        recoverable: true,
        details: { reason: 'community_server_error', status: 502 },
      },
      enUS,
      'en-US',
    );
    expect(serverErrEn).toContain('502');
    expect(serverErrEn.toLowerCase()).not.toContain('timed out');

    const notFoundZh = formatCommandError(
      {
        code: 'PROTOCOL_ERROR',
        message: '404',
        recoverable: true,
        details: { reason: 'community_not_found', status: 404 },
      },
      zhCN,
      'zh-CN',
    );
    expect(notFoundZh).not.toContain('超时');

    // Rust Tauri 端固定发出 targetProfile 字段，确保格式化不退化为 "?"
    const mismatchZh = formatCommandError(
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'ota_target_profile_mismatch',
          targetProfile: 'stock-1.2.5',
          detectedProfile: 'v2-lite',
        },
      },
      zhCN,
      'zh-CN',
    );
    expect(mismatchZh).toContain('stock-1.2.5');
    expect(mismatchZh).toContain('v2-lite');
    expect(mismatchZh).not.toContain('?');

    const mismatchEn = formatCommandError(
      {
        code: 'FOT_VALIDATION_FAILED',
        message: 'raw',
        recoverable: true,
        details: {
          reason: 'ota_target_profile_mismatch',
          targetProfile: 'stock-1.2.5',
          detectedProfile: 'v2-lite',
        },
      },
      enUS,
      'en-US',
    );
    expect(mismatchEn).toContain('stock-1.2.5');
    expect(mismatchEn).toContain('v2-lite');
    expect(mismatchEn).not.toContain('?');

    const apiErrEn = formatCommandError(
      {
        code: 'PROTOCOL_ERROR',
        message: 'api err',
        recoverable: true,
        details: { reason: 'community_api_error', apiCode: 4001 },
      },
      enUS,
      'en-US',
    );
    expect(apiErrEn).toContain('4,001');
  });

  it('I18nStore 正确同步 <html lang>、双窗口 document.title、boot-hint 与数字格式化', () => {
    const store = new I18nStore();
    store.hydrateFromStorage('main');
    expect(store.locale).toBe('zh-CN');
    expect(document.documentElement.lang).toBe('zh-CN');
    expect(document.title).toBe(zhCN.common.mainWindowTitle);

    store.toggleLocale();
    expect(store.locale).toBe('en-US');
    expect(readBootHint()?.locale).toBe('en-US');
    expect(document.documentElement.lang).toBe('en-US');
    expect(document.title).toBe(enUS.common.mainWindowTitle);
    expect(store.formatNumber(857_088)).toBe('857,088');

    store.applyDocumentLocale('popover');
    expect(document.title).toBe(enUS.common.popoverWindowTitle);
  });

  it('离线待机助教文案在双语下均不含误导性原厂 1.2.5 Flash 护盘提示', () => {
    expect(zhCN.easterEggs.moods.calm.badge).not.toContain('GUARD');
    expect(zhCN.easterEggs.assistantSlot.offlineStandbyLine).toContain('MM3A');
    expect(zhCN.easterEggs.assistantSlot.offlineStandbyLine).not.toContain('Flash');
    expect(zhCN.easterEggs.assistantSlot.offlineStandbyLine).not.toContain('护盘');

    expect(enUS.easterEggs.moods.calm.badge).not.toContain('GUARD');
    expect(enUS.easterEggs.assistantSlot.offlineStandbyLine).toContain('MM3A');
    expect(enUS.easterEggs.assistantSlot.offlineStandbyLine).not.toContain('Flash');
    expect(enUS.easterEggs.assistantSlot.offlineStandbyLine).not.toMatch(CJK_REGEX);
  });
});

/**
 * 面向普通终端用户的非调试命名空间列表（排除显式开发者硬件调试页 `debug`）。
 */
const CONSUMER_NAMESPACES = [
  'common',
  'console',
  'eq',
  'lightSleep',
  'firmware',
  'automation',
  'ai',
  'settings',
  'errors',
  'easterEggs',
] as const;

/**
 * 依据 `.rulesync/rules/ui-copy-standards.md` 建立的禁用文案模式表，
 * 防止防御性自证口号、恐吓黑话、感叹号情绪文案与底层工程/逆向代号回流到普通界面。
 */
const FORBIDDEN_CONSUMER_COPY_PATTERNS: ReadonlyArray<{
  label: string;
  pattern: RegExp;
}> = [
  // 1. 防御性「自证清白 / 立军令状」式文案
  { label: '防御性自证（绝不乱写）', pattern: /绝不乱写/ },
  { label: '防御性自证（绝不会）', pattern: /绝不会/ },
  { label: '防御性自证（绝不落盘）', pattern: /绝不落盘/ },
  { label: '防御性自证（稳稳拦截）', pattern: /稳稳拦截/ },
  { label: '防御性自证（零 Flash 写入）', pattern: /零\s*Flash\s*写入/i },
  { label: '防御性自证（zero reckless）', pattern: /zero\s+reckless/i },
  { label: '防御性自证（never recklessly）', pattern: /never\s+recklessly/i },
  { label: '防御性自证（保护单元第一名）', pattern: /保护单元第一名/ },

  // 2. 恐吓性 / 网络黑话 / 情绪化感叹号
  { label: '网络黑话（护盘）', pattern: /护盘/ },
  { label: '恐吓黑话（蓝灯死机）', pattern: /蓝灯死机/ },
  { label: '恐吓黑话（必变砖）', pattern: /必变砖/ },
  { label: '工程硬词（硬锁止）', pattern: /硬锁止/ },
  { label: '恐吓黑话（blue-LED lockup）', pattern: /blue-LED\s+lockup/i },
  { label: '恐吓黑话（brick）', pattern: /\bbrick(?:ed|ing|s)?\b/i },
  { label: '情绪化感叹号', pattern: /[!！]/ },

  // 3. 内部工程与逆向代号泄漏
  { label: '内部存储代号（SPI NOR）', pattern: /SPI\s*NOR/i },
  { label: '内部文档编号（ADR-xxx）', pattern: /ADR-\d+/i },
  { label: '内部勘误编号（勘误 E-xx）', pattern: /勘误\s*E-\d+/ },
  { label: '内部勘误编号（Erratum E-xx）', pattern: /Erratum\s*E-\d+/i },
  { label: '内部架构术语（Fail-Closed）', pattern: /fail-closed/i },
  { label: '底层协议号（HID 0x..）', pattern: /HID\s*0x[0-9A-Fa-f]+/i },
  { label: '底层协议号（GAIA F..）', pattern: /GAIA\s*F\d+/i },
  { label: '底层通道号（BLE FF15）', pattern: /BLE\s*FF15/i },
  { label: '固件魔数（0xC6A3A868）', pattern: /0xC6A3A868/i },
  { label: '会话令牌（0xFFFFFFFF）', pattern: /0xFFFFFFFF/i },
  { label: '协议确认帧（90 8B FF）', pattern: /90\s*8B\s*FF/i },
  { label: '灯珠芯片型号（WS2812B）', pattern: /WS2812B/i },
  { label: '蓝牙芯片型号（BT8961B）', pattern: /BT8961B/i },
  { label: '功放芯片型号（ACM8625S）', pattern: /ACM8625S/i },
  { label: '高通容器头（APPUHDR5）', pattern: /APPUHDR5/i },
  { label: '固件分区段名（XCOD）', pattern: /\bXCOD\b/i },
  { label: '底层音频单元（UAC1 FU2）', pattern: /UAC\s*1(?:\.0)?\s*FU2/i },
  { label: '原始 USB ID（35D8:012E）', pattern: /35D8:012E/i },
  { label: '内部 Crate 名（mm3a-core）', pattern: /mm3a-core/i },
  { label: '内部进程名（mm3a-daemon）', pattern: /mm3a-daemon/i },
];

describe('终端用户 UI 文案专业度与防内部工程泄漏门禁', () => {
  it('zhCN 与 enUS 全部非 debug 命名空间零命中禁用模式', () => {
    const locales = [
      { name: 'zhCN', dict: zhCN },
      { name: 'enUS', dict: enUS },
    ] as const;

    const violations: string[] = [];

    for (const { name, dict } of locales) {
      for (const ns of CONSUMER_NAMESPACES) {
        const leaves = collectLeaves(dict[ns], `${name}.${ns}`);
        for (const [key, entry] of leaves.entries()) {
          let text: string;
          if (entry.kind === 'string') {
            text = entry.value;
          } else if (entry.kind === 'function') {
            const sampleArgs = Array.from({ length: entry.arity }, (_, idx) => `sample${idx + 1}`);
            text = entry.fn(...sampleArgs);
          } else {
            continue;
          }

          for (const rule of FORBIDDEN_CONSUMER_COPY_PATTERNS) {
            if (rule.pattern.test(text)) {
              violations.push(`${key} 命中 [${rule.label}]: ${text}`);
            }
          }
        }
      }
    }

    expect(violations).toEqual([]);
  });

  it('eq 命名空间移除硬编码 8 段局限并完整覆盖新版工作台与社区画廊键及渲染门禁', () => {
    const dynamicEqStrings = [
      zhCN.eq.workbench.title,
      zhCN.eq.rail.write,
      zhCN.eq.curve.svgAriaLabel,
      zhCN.eq.autoeq.title,
      zhCN.eq.autoeq.subtitle,
      zhCN.eq.autoeq.solveButton,
      zhCN.eq.apo.subtitle,
      zhCN.eq.apo.exportButton,
      zhCN.eq.apo.textareaPlaceholder,
      zhCN.eq.community.publishToggleButton,
      enUS.eq.workbench.title,
      enUS.eq.rail.write,
      enUS.eq.curve.svgAriaLabel,
      enUS.eq.autoeq.title,
      enUS.eq.autoeq.subtitle,
      enUS.eq.autoeq.solveButton,
      enUS.eq.apo.subtitle,
      enUS.eq.apo.exportButton,
      enUS.eq.apo.textareaPlaceholder,
      enUS.eq.community.publishToggleButton,
    ];
    for (const text of dynamicEqStrings) {
      expect(text).not.toMatch(/8\s*段|8-band/i);
    }

    expect(Object.keys(zhCN.eq.workbench.zones).sort()).toEqual([
      'air',
      'bass',
      'lowMid',
      'mid',
      'subBass',
      'treble',
      'upperMid',
    ]);
    expect(Object.keys(zhCN.eq.community.sortOptions).sort()).toEqual([
      'comments',
      'downloads',
      'favorites',
      'likes',
      'recommended',
    ]);

    const renderedPairs = [
      {
        zh: zhCN.eq.workbench.autoHeadroom('-3.5'),
        en: enUS.eq.workbench.autoHeadroom('-3.5'),
        expectToken: '-3.5',
      },
      {
        zh: zhCN.eq.workbench.bandCounter(8, 10, 8),
        en: enUS.eq.workbench.bandCounter(8, 10, 8),
        expectToken: '10',
      },
      {
        zh: zhCN.eq.workbench.overflowHint(12, 8),
        en: enUS.eq.workbench.overflowHint(12, 8),
        expectToken: '12',
      },
      {
        zh: zhCN.eq.workbench.previewingSource('VDSF'),
        en: enUS.eq.workbench.previewingSource('VDSF'),
        expectToken: 'VDSF',
      },
      {
        zh: zhCN.eq.channel.enabledAria(10),
        en: enUS.eq.channel.enabledAria(10),
        expectToken: '10',
      },
      {
        zh: zhCN.eq.rail.stashDefaultName(3),
        en: enUS.eq.rail.stashDefaultName(3),
        expectToken: '3',
      },
      {
        zh: zhCN.eq.community.accountStatPublished(14),
        en: enUS.eq.community.accountStatPublished(14),
        expectToken: '14',
      },
      {
        zh: zhCN.eq.community.accountStatFavorites(6),
        en: enUS.eq.community.accountStatFavorites(6),
        expectToken: '6',
      },
      {
        zh: zhCN.eq.community.bandCountTag(10),
        en: enUS.eq.community.bandCountTag(10),
        expectToken: '10',
      },
      {
        zh: zhCN.eq.community.preGainTag('-4.0'),
        en: enUS.eq.community.preGainTag('-4.0'),
        expectToken: '-4.0',
      },
      {
        zh: zhCN.eq.community.downloadsLabel(128),
        en: enUS.eq.community.downloadsLabel(128),
        expectToken: '128',
      },
      {
        zh: zhCN.eq.community.commentsLabel(9),
        en: enUS.eq.community.commentsLabel(9),
        expectToken: '9',
      },
      {
        zh: zhCN.eq.community.comments.openAriaLabel('VDSF', 12),
        en: enUS.eq.community.comments.openAriaLabel('VDSF', 12),
        expectToken: '12',
      },
      {
        zh: zhCN.eq.community.comments.countBadge(7),
        en: enUS.eq.community.comments.countBadge(7),
        expectToken: '7',
      },
      {
        zh: zhCN.eq.community.comments.charCount(120, 500),
        en: enUS.eq.community.comments.charCount(120, 500),
        expectToken: '120 / 500',
      },
    ];

    for (const pair of renderedPairs) {
      expect(pair.zh).toContain(pair.expectToken);
      expect(pair.en).toContain(pair.expectToken);
      expect(pair.en).not.toMatch(CJK_REGEX);
      for (const rule of FORBIDDEN_CONSUMER_COPY_PATTERNS) {
        expect(pair.zh, `zh 命中 [${rule.label}]: ${pair.zh}`).not.toMatch(rule.pattern);
        expect(pair.en, `en 命中 [${rule.label}]: ${pair.en}`).not.toMatch(rule.pattern);
      }
    }

    const eqNewSections = [
      zhCN.eq.workbench,
      zhCN.eq.targetLibrary,
      zhCN.eq.channel,
      zhCN.eq.rail,
      enUS.eq.workbench,
      enUS.eq.targetLibrary,
      enUS.eq.channel,
      enUS.eq.rail,
    ];
    for (const section of eqNewSections) {
      expect(Object.keys(section).length).toBeGreaterThan(0);
    }
  });

  it('氛围外观特效与 15 个经典节日彩蛋双语键集合、掉落惊喜与禁用词门禁全部合规', () => {
    const expectedAmbientModes = [
      'festive-seasonal',
      'off',
      'sakura-petals',
      'snowfall',
      'soundwave-fireflies',
      'starlight-aurora',
    ];
    expect(Object.keys(zhCN.settings.ambient.modes).sort()).toEqual(expectedAmbientModes);
    expect(Object.keys(enUS.settings.ambient.modes).sort()).toEqual(expectedAmbientModes);

    expect(Object.keys(zhCN.settings.ambient.intensities).sort()).toEqual([
      'balanced',
      'subtle',
      'vivid',
    ]);
    expect(Object.keys(enUS.settings.ambient.intensities).sort()).toEqual([
      'balanced',
      'subtle',
      'vivid',
    ]);

    expect(zhCN.settings.ambient.previewFestivalLabel.trim().length).toBeGreaterThan(0);
    expect(enUS.settings.ambient.previewFestivalLabel.trim().length).toBeGreaterThan(0);
    expect(zhCN.settings.ambient.previewFestivalDrop.trim().length).toBeGreaterThan(0);
    expect(enUS.settings.ambient.previewFestivalDrop.trim().length).toBeGreaterThan(0);
    expect(zhCN.settings.ambient.previewChristmasGifts.trim().length).toBeGreaterThan(0);
    expect(enUS.settings.ambient.previewChristmasGifts.trim().length).toBeGreaterThan(0);
    expect(zhCN.settings.ambient.previewFireworks.trim().length).toBeGreaterThan(0);
    expect(enUS.settings.ambient.previewFireworks.trim().length).toBeGreaterThan(0);

    const badgeZh = zhCN.settings.ambient.activeFestivalBadge('中秋节');
    const badgeEn = enUS.settings.ambient.activeFestivalBadge('Mid-Autumn Festival');
    expect(badgeZh).toContain('中秋节');
    expect(badgeEn).toContain('Mid-Autumn Festival');
    expect(badgeEn).not.toMatch(CJK_REGEX);

    const expectedFestivalIds = [
      '1024-day',
      '520-day',
      'april-fools',
      'childrens-day',
      'christmas',
      'dragon-boat',
      'halloween',
      'labor-day',
      'lantern-festival',
      'mid-autumn',
      'national-day',
      'new-year',
      'qixi',
      'spring-festival',
      'valentines',
    ] as const;

    expect(Object.keys(zhCN.easterEggs.festivals).sort()).toEqual([...expectedFestivalIds]);
    expect(Object.keys(enUS.easterEggs.festivals).sort()).toEqual([...expectedFestivalIds]);

    const expectedFestivalFields = ['dropName', 'dropSurprise', 'greeting', 'miaLine', 'name'];
    for (const id of expectedFestivalIds) {
      expect(Object.keys(zhCN.easterEggs.festivals[id]).sort()).toEqual(expectedFestivalFields);
      expect(Object.keys(enUS.easterEggs.festivals[id]).sort()).toEqual(expectedFestivalFields);
    }

    expect(Object.keys(zhCN.easterEggs.secretKeywords).sort()).toEqual(['sakura', 'snow', 'xmas']);
    expect(Object.keys(enUS.easterEggs.secretKeywords).sort()).toEqual(['sakura', 'snow', 'xmas']);

    expect(Object.keys(zhCN.easterEggs.ambientMiaLines).sort()).toEqual([
      'sakura-petals',
      'snowfall',
      'soundwave-fireflies',
      'starlight-aurora',
    ]);
    expect(Object.keys(enUS.easterEggs.ambientMiaLines).sort()).toEqual([
      'sakura-petals',
      'snowfall',
      'soundwave-fireflies',
      'starlight-aurora',
    ]);

    const allCheckedLeaves = [
      ...collectLeaves(zhCN.settings.ambient, 'zhCN.settings.ambient').entries(),
      ...collectLeaves(enUS.settings.ambient, 'enUS.settings.ambient').entries(),
      ...collectLeaves(zhCN.easterEggs.festivals, 'zhCN.easterEggs.festivals').entries(),
      ...collectLeaves(enUS.easterEggs.festivals, 'enUS.easterEggs.festivals').entries(),
      ...collectLeaves(zhCN.easterEggs.giftDrop, 'zhCN.easterEggs.giftDrop').entries(),
      ...collectLeaves(enUS.easterEggs.giftDrop, 'enUS.easterEggs.giftDrop').entries(),
      ...collectLeaves(zhCN.easterEggs.secretKeywords, 'zhCN.easterEggs.secretKeywords').entries(),
      ...collectLeaves(enUS.easterEggs.secretKeywords, 'enUS.easterEggs.secretKeywords').entries(),
      ...collectLeaves(
        zhCN.easterEggs.ambientMiaLines,
        'zhCN.easterEggs.ambientMiaLines',
      ).entries(),
      ...collectLeaves(
        enUS.easterEggs.ambientMiaLines,
        'enUS.easterEggs.ambientMiaLines',
      ).entries(),
    ];

    for (const [key, entry] of allCheckedLeaves) {
      const rendered =
        entry.kind === 'string'
          ? entry.value
          : entry.kind === 'function'
            ? entry.fn('Festival')
            : null;
      if (rendered === null) continue;
      if (key.startsWith('enUS.')) {
        expect(rendered, `${key} 残留汉字`).not.toMatch(CJK_REGEX);
      }
      for (const rule of FORBIDDEN_CONSUMER_COPY_PATTERNS) {
        expect(rendered, `${key} 命中 [${rule.label}]: ${rendered}`).not.toMatch(rule.pattern);
      }
    }
  });

  it('纯蓝牙平台离线摘要文案不含 USB-C 提示且与标准双通道文案区分', () => {
    expect(zhCN.common.firmwareBadge.offlineSummary).toContain('USB-C');
    expect(zhCN.common.firmwareBadge.offlineSummary).toContain('蓝牙');
    expect(zhCN.common.firmwareBadge.offlineSummaryBleOnly).toContain('蓝牙');
    expect(zhCN.common.firmwareBadge.offlineSummaryBleOnly).not.toContain('USB-C');

    expect(enUS.common.firmwareBadge.offlineSummary).toContain('USB-C');
    expect(enUS.common.firmwareBadge.offlineSummary).toContain('Bluetooth');
    expect(enUS.common.firmwareBadge.offlineSummaryBleOnly).toContain('Bluetooth');
    expect(enUS.common.firmwareBadge.offlineSummaryBleOnly).not.toContain('USB-C');
  });

  it('壳层导航、移动端 4-Tab 单一词源与高频槽位满足精炼字数预算', () => {
    // 移动端 4-Tab 与桌面导航命名一致
    expect(zhCN.common.nav.light_sleep.label).toBe('设备偏好');
    expect(enUS.common.nav.light_sleep.label).toBe('Device');
    expect(zhCN.common.mobileTabs).toEqual({
      console: '主控',
      eq_community: '调音',
      device_hub: '设备',
      settings: '设置',
    });
    expect(enUS.common.mobileTabs).toEqual({
      console: 'Console',
      eq_community: 'EQ',
      device_hub: 'Device',
      settings: 'Settings',
    });

    // 输入源卡片短描述严格防截断（中文 <= 8 字）
    for (const [id, entry] of Object.entries(zhCN.common.inputs)) {
      expect(
        Array.from(entry.description).length,
        `zhCN.common.inputs.${id}.description 过长: ${entry.description}`,
      ).toBeLessThanOrEqual(8);
    }

    // 导航 L0 槽位字数预算（桌面 <= 6 字，移动 <= 3 字）
    for (const [id, entry] of Object.entries(zhCN.common.nav)) {
      expect(
        Array.from(entry.label).length,
        `zhCN.common.nav.${id}.label 超过 6 字上限: ${entry.label}`,
      ).toBeLessThanOrEqual(6);
      expect(
        Array.from(entry.mobileLabel).length,
        `zhCN.common.nav.${id}.mobileLabel 超过 3 字上限: ${entry.mobileLabel}`,
      ).toBeLessThanOrEqual(3);
    }
    for (const [id, label] of Object.entries(zhCN.common.mobileTabs)) {
      expect(
        Array.from(label).length,
        `zhCN.common.mobileTabs.${id} 超过 3 字上限: ${label}`,
      ).toBeLessThanOrEqual(3);
    }

    // 移动端 PEQ 精调标签保持纯中文无中英混排
    expect(zhCN.eq.mobile.inspector.gainLabel).toBe('增益');
    expect(zhCN.eq.mobile.inspector.freqLabel).toBe('频率');
    expect(zhCN.eq.mobile.inspector.qLabel).toBe('Q 值');

    // 设置 4 分区子导航键完整
    expect(Object.keys(zhCN.settings.tabs).sort()).toEqual([
      'ai',
      'appearance',
      'ariaLabel',
      'companion',
      'general',
    ]);
    expect(Object.keys(enUS.settings.tabs).sort()).toEqual([
      'ai',
      'appearance',
      'ariaLabel',
      'companion',
      'general',
    ]);
  });

  it('全仓零错别字（「挡位」「星夜监听」）且生产 .svelte 零内联 en-US 业务文案分支', () => {
    // 1. zhCN 全字典零「挡位」错别字
    const zhLeaves = collectLeaves(zhCN, 'zhCN');
    const dangweiViolations: string[] = [];
    for (const [key, entry] of zhLeaves.entries()) {
      const rendered =
        entry.kind === 'string'
          ? entry.value
          : entry.kind === 'function'
            ? entry.fn(...Array.from({ length: entry.arity }, (_, idx) => `val${idx + 1}`))
            : null;
      if (rendered?.includes('挡位')) {
        dangweiViolations.push(`${key}: ${rendered}`);
      }
    }
    expect(dangweiViolations).toEqual([]);

    // 2. 扫描 apps/studio/src/ 全仓源码，禁止「星夜监听」错别字及生产 .svelte 内联 en-US 文案分支
    const srcRoot = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
    const allFiles: string[] = [];
    const stack = [srcRoot];
    while (stack.length > 0) {
      const dir = stack.pop();
      if (!dir) continue;
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const full = join(dir, entry.name);
        if (entry.isDirectory()) {
          stack.push(full);
        } else if (entry.isFile() && /\.(?:ts|svelte)$/.test(entry.name)) {
          allFiles.push(full);
        }
      }
    }

    const starlightTypoFiles: string[] = [];
    const inlineLocaleSvelteViolations: string[] = [];
    const inlineLocalePattern = /\b(?:resolvedLocale|locale)\s*===\s*['"]en-US['"]|\bisEn\s*\?/;

    for (const file of allFiles) {
      const rel = relative(srcRoot, file).replace(/\\/g, '/');
      if (rel === 'lib/__tests__/i18n.test.ts') continue;
      const content = readFileSync(file, 'utf8');

      if (content.includes('星夜监听')) {
        starlightTypoFiles.push(rel);
      }

      if (file.endsWith('.svelte') && rel !== 'components/dev/DevLabDrawer.svelte') {
        if (inlineLocalePattern.test(content)) {
          inlineLocaleSvelteViolations.push(rel);
        }
      }
    }

    expect(starlightTypoFiles).toEqual([]);
    expect(inlineLocaleSvelteViolations).toEqual([]);
  });

  it('peq_band_count_invalid 在 18 段设备上准确读取 maxBands/expectedCount 展示上限 18 而非写死 8', () => {
    const errWithMaxBands = {
      code: 'INVALID_ARGS' as const,
      message: 'APO document has 19 active filters',
      recoverable: true,
      details: { reason: 'peq_band_count_invalid', actualCount: 19, maxBands: 18 },
    };
    const zh = formatCommandError(errWithMaxBands, zhCN, 'zh-CN');
    const en = formatCommandError(errWithMaxBands, enUS, 'en-US');
    expect(zh).toContain('18');
    expect(zh).toContain('19');
    expect(zh).not.toContain('恰好 8');
    expect(en).toContain('18');
    expect(en).toContain('19');
    expect(en).not.toContain('exactly 8');
  });
});
