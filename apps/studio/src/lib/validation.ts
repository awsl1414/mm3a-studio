import { COMMUNITY_REGISTER_LIMITS, I2C_LIMITS, PEQ_LIMITS } from './constants';

const STRICT_HEX_BYTE_PATTERN = /^(?:0[xX])?[0-9a-fA-F]{1,2}$/;
const MAINLAND_CN_PHONE_PATTERN = /^1[3-9]\d{9}$/;

/** 与后端 `mm3a_community::is_email_address` 对齐的邮箱格式校验（含 ≤180 字符上限）。 */
export function isValidCommunityEmail(raw: string): boolean {
  const trimmed = raw.trim();
  if (
    trimmed.length === 0 ||
    trimmed.length > COMMUNITY_REGISTER_LIMITS.EMAIL_MAX ||
    trimmed.startsWith('.') ||
    trimmed.includes('..') ||
    /\s/.test(trimmed)
  ) {
    return false;
  }
  const atIdx = trimmed.indexOf('@');
  if (atIdx <= 0 || atIdx !== trimmed.lastIndexOf('@')) {
    return false;
  }
  const domain = trimmed.slice(atIdx + 1);
  const dotIdx = domain.lastIndexOf('.');
  if (dotIdx <= 0 || dotIdx === domain.length - 1) {
    return false;
  }
  const tld = domain.slice(dotIdx + 1);
  return tld.length >= 2 && /^[A-Za-z]+$/.test(tld);
}

/** 与后端 `mm3a_community::is_mainland_cn_phone` 对齐的中国大陆 11 位手机号识别。 */
export function isMainlandCnPhone(raw: string): boolean {
  return MAINLAND_CN_PHONE_PATTERN.test(raw.trim());
}

/**
 * 严格解析单字节十六进制输入（允许可选 `0x` 前缀与 1–2 位十六进制字符）。
 * 禁止使用 `parseInt` 的宽松前缀截断行为，防止把非法字符误写入真实功放寄存器。
 */
export function parseStrictHexByte(raw: string): number | null {
  const trimmed = raw.trim();
  if (!STRICT_HEX_BYTE_PATTERN.test(trimmed)) {
    return null;
  }
  const normalized = trimmed.replace(/^0x/i, '');
  const parsed = Number.parseInt(normalized, 16);
  if (!Number.isInteger(parsed) || parsed < I2C_LIMITS.BYTE_MIN || parsed > I2C_LIMITS.BYTE_MAX) {
    return null;
  }
  return parsed;
}

export type FrequencyParseResult =
  { ok: true; value: number } | { ok: false; reason: 'empty' | 'not_a_number' | 'out_of_range' };

/**
 * 严格校验 PEQ 中心频率输入：拦截空字符串、非数字与越界值，避免 `Number('') === 0` 静默钳位成 20 Hz。
 */
export function parseStrictPeqFrequency(raw: string): FrequencyParseResult {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return { ok: false, reason: 'empty' };
  }
  const numeric = Number(trimmed);
  if (!Number.isFinite(numeric)) {
    return { ok: false, reason: 'not_a_number' };
  }
  const rounded = Math.round(numeric);
  if (rounded < PEQ_LIMITS.FREQ_MIN || rounded > PEQ_LIMITS.FREQ_MAX) {
    return { ok: false, reason: 'out_of_range' };
  }
  return { ok: true, value: rounded };
}
