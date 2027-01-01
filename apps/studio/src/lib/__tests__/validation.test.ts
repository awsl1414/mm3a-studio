// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  isMainlandCnPhone,
  isValidCommunityEmail,
  parseStrictHexByte,
  parseStrictPeqFrequency,
} from '../validation';

describe('严格硬件输入校验（I2C Hex 字节与 PEQ 中心频率）', () => {
  it('parseStrictHexByte 仅接受合法 1–2 位十六进制字节并拒绝前缀截断与非法字符', () => {
    expect(parseStrictHexByte('0x00')).toBe(0x00);
    expect(parseStrictHexByte('0x04')).toBe(0x04);
    expect(parseStrictHexByte('0Xff')).toBe(0xff);
    expect(parseStrictHexByte('7')).toBe(0x07);
    expect(parseStrictHexByte('aB')).toBe(0xab);
    expect(parseStrictHexByte('  0x58  ')).toBe(0x58);

    // 严禁 parseInt 式静默截断把 "0x04zz" 解析成 0x04
    expect(parseStrictHexByte('0x04zz')).toBeNull();
    expect(parseStrictHexByte('4g')).toBeNull();
    expect(parseStrictHexByte('0x100')).toBeNull();
    expect(parseStrictHexByte('123')).toBeNull();
    expect(parseStrictHexByte('-0x01')).toBeNull();
    expect(parseStrictHexByte('0x')).toBeNull();
    expect(parseStrictHexByte('')).toBeNull();
    expect(parseStrictHexByte('   ')).toBeNull();
  });

  it('parseStrictPeqFrequency 拦截空字符串、NaN 与越界频率，杜绝空输入静默下发 20 Hz', () => {
    expect(parseStrictPeqFrequency('20')).toEqual({ ok: true, value: 20 });
    expect(parseStrictPeqFrequency('1000')).toEqual({ ok: true, value: 1000 });
    expect(parseStrictPeqFrequency('20000')).toEqual({ ok: true, value: 20000 });
    expect(parseStrictPeqFrequency('125.6')).toEqual({ ok: true, value: 126 });

    expect(parseStrictPeqFrequency('')).toEqual({ ok: false, reason: 'empty' });
    expect(parseStrictPeqFrequency('   ')).toEqual({ ok: false, reason: 'empty' });
    expect(parseStrictPeqFrequency('abc')).toEqual({ ok: false, reason: 'not_a_number' });
    expect(parseStrictPeqFrequency('NaN')).toEqual({ ok: false, reason: 'not_a_number' });
    expect(parseStrictPeqFrequency('19')).toEqual({ ok: false, reason: 'out_of_range' });
    expect(parseStrictPeqFrequency('0')).toEqual({ ok: false, reason: 'out_of_range' });
    expect(parseStrictPeqFrequency('20001')).toEqual({ ok: false, reason: 'out_of_range' });
    expect(parseStrictPeqFrequency('-100')).toEqual({ ok: false, reason: 'out_of_range' });
  });

  it('社区邮箱与大陆手机号校验与后端规则严格一致', () => {
    expect(isValidCommunityEmail('user@example.invalid')).toBe(true);
    expect(isValidCommunityEmail('  demo.user@sub.example.org  ')).toBe(true);
    expect(isValidCommunityEmail('')).toBe(false);
    expect(isValidCommunityEmail('demo_listener')).toBe(false);
    expect(isValidCommunityEmail('user@localhost')).toBe(false);
    expect(isValidCommunityEmail('.user@example.invalid')).toBe(false);
    expect(isValidCommunityEmail('user..name@example.invalid')).toBe(false);
    expect(isValidCommunityEmail(`${'a'.repeat(170)}@example.invalid`)).toBe(false);

    expect(isMainlandCnPhone('13800138000')).toBe(true);
    expect(isMainlandCnPhone('19912345678')).toBe(true);
    expect(isMainlandCnPhone('12800138000')).toBe(false);
    expect(isMainlandCnPhone('1380013800')).toBe(false);
    expect(isMainlandCnPhone('demo_listener')).toBe(false);
  });
});
