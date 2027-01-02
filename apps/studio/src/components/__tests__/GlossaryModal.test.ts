import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  filterGlossaryTerms,
  GLOSSARY_CATEGORY_COUNTS,
  GLOSSARY_TERMS,
} from '../../lib/glossary/terms';
import { i18nStore } from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import GlossaryModal from '../GlossaryModal.svelte';
import SettingsView from '../SettingsView.svelte';

const CJK_REGEX = /[\u4e00-\u9fff]/;

const FORBIDDEN_GLOSSARY_PATTERNS: ReadonlyArray<{ label: string; pattern: RegExp }> = [
  { label: '内部勘误编号', pattern: /(?:勘误|Erratum)?\s*\bE-(?:17|20|\d+)\b/i },
  { label: '底层 HID 协议号', pattern: /HID\s*0x[0-9A-Fa-f]+/i },
  { label: '底层 GAIA 协议', pattern: /\bGAIA\b/i },
  { label: '固件分区名 XCOD', pattern: /\bXCOD\b/i },
  { label: '功放芯片型号', pattern: /ACM8625S/i },
  { label: '蓝牙芯片型号', pattern: /BT8961B/i },
  { label: '内部波次编号', pattern: /\bW12\d[A-Z]?\b/ },
  { label: '内部架构词 Fail-Closed', pattern: /fail-closed/i },
  { label: '内部存储代号 SPI NOR', pattern: /SPI\s*NOR/i },
  { label: '内部仿真器 Unicorn', pattern: /\bUnicorn\b/i },
  { label: '恐吓黑话 蓝灯死机', pattern: /蓝灯死机|blue-LED\s+lockup/i },
  { label: '恐吓黑话 必变砖', pattern: /必变砖|\bbrick(?:ed|ing|s)?\b/i },
  { label: '网络黑话 护盘', pattern: /护盘/ },
  { label: '防御性自证口号', pattern: /绝不乱写|绝不会|绝不落盘|稳稳拦截|零\s*Flash\s*写入/i },
  { label: '情绪化感叹号', pattern: /[!！]/ },
  { label: '错别字 挡位', pattern: /挡位/ },
];

function setInputValue(input: HTMLInputElement, value: string): void {
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

describe('GlossaryModal 与声学/功能双分类词典', () => {
  let host: HTMLDivElement;
  let mountedInstances: Array<Record<string, unknown>> = [];

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    mountedInstances = [];
    glossaryStore.reset();
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    for (const inst of mountedInstances.splice(0)) {
      void unmount(inst);
    }
    glossaryStore.reset();
    host.remove();
  });

  it('27 条双语词条完整覆盖两大分类、零禁用工程黑话且英文无中文残留', () => {
    expect(GLOSSARY_TERMS).toHaveLength(27);
    expect(GLOSSARY_CATEGORY_COUNTS.audio_basics).toBe(14);
    expect(GLOSSARY_CATEGORY_COUNTS.app_features).toBe(13);

    const ids = new Set<string>();
    const violations: string[] = [];

    for (const entry of GLOSSARY_TERMS) {
      expect(ids.has(entry.id), `重复词条 id: ${entry.id}`).toBe(false);
      ids.add(entry.id);
      expect(entry.keywords.length).toBeGreaterThan(0);

      const zhFields = [
        entry.zh.term,
        entry.zh.badge ?? '',
        entry.zh.oneLiner,
        entry.zh.detail,
        entry.zh.tip ?? '',
      ];
      const enFields = [
        entry.en.term,
        entry.en.badge ?? '',
        entry.en.oneLiner,
        entry.en.detail,
        entry.en.tip ?? '',
      ];

      expect(entry.zh.term.trim().length).toBeGreaterThan(0);
      expect(entry.zh.oneLiner.trim().length).toBeGreaterThan(0);
      expect(entry.zh.detail.trim().length).toBeGreaterThan(0);
      expect(entry.en.term.trim().length).toBeGreaterThan(0);
      expect(entry.en.oneLiner.trim().length).toBeGreaterThan(0);
      expect(entry.en.detail.trim().length).toBeGreaterThan(0);

      for (const text of enFields) {
        expect(text, `英文词条 ${entry.id} 残留汉字`).not.toMatch(CJK_REGEX);
      }

      for (const text of [...zhFields, ...enFields]) {
        for (const rule of FORBIDDEN_GLOSSARY_PATTERNS) {
          if (rule.pattern.test(text)) {
            violations.push(`${entry.id} 命中 [${rule.label}]: ${text}`);
          }
        }
      }
    }

    expect(violations).toEqual([]);

    // 确认 5 端平台场景（macOS / Windows / Linux / Android / iOS）均有清晰说明
    const allZhJoined = GLOSSARY_TERMS.map((e) => `${e.zh.detail} ${e.zh.tip ?? ''}`).join(' ');
    for (const platform of ['macOS', 'Windows', 'Linux', 'Android', 'iOS']) {
      expect(allZhJoined).toContain(platform);
    }

    // 确认 usb-keepalive 明确提醒 macOS / Windows 双同名输出设备选 USB（选蓝牙无声）
    const usbKeepalive = GLOSSARY_TERMS.find((e) => e.id === 'usb-keepalive');
    expect(usbKeepalive?.zh.tip).toContain('同名');
    expect(usbKeepalive?.zh.tip).toContain('没有声音');
    expect(usbKeepalive?.en.tip?.toLowerCase()).toContain('two identically named');
    expect(usbKeepalive?.en.tip?.toLowerCase()).toContain('silent');

    expect(filterGlossaryTerms('audio_basics', 'Q 值').map((e) => e.id)).toContain('q-factor');
    expect(filterGlossaryTerms('app_features', '直通').map((e) => e.id)).toContain('bypass');
    expect(filterGlossaryTerms('app_features', '蓝灯').map((e) => e.id)).toContain(
      'blue-led-reboot',
    );
    expect(filterGlossaryTerms('app_features', '曲线').map((e) => e.id)).toContain(
      'abs-vs-rel-vol',
    );
    expect(filterGlossaryTerms('app_features', '0.5 dB').map((e) => e.id)).toContain(
      'abs-vs-rel-vol',
    );
  });

  it('支持双分类切换、关键词即时检索、跨分类匹配提示、空态清空与 Escape 关闭', () => {
    mountedInstances.push(mount(GlossaryModal, { target: host }));
    glossaryStore.openModal('audio_basics');
    flushSync();

    expect(document.querySelector('[data-testid="glossary-modal"]')).not.toBeNull();
    expect(document.querySelectorAll('[data-testid="glossary-term-card"]')).toHaveLength(14);

    // 切换到「软件与音箱功能」分类
    const appTabBtn = document.querySelector<HTMLButtonElement>(
      '[data-liquid-segment-slot="glossary-category-tabs"] button[data-segment-id="app_features"]',
    );
    expect(appTabBtn).not.toBeNull();
    appTabBtn?.click();
    flushSync();
    expect(document.querySelectorAll('[data-testid="glossary-term-card"]')).toHaveLength(13);

    // 切回「通用音响与声学」并搜索 Q 值
    const audioTabBtn = document.querySelector<HTMLButtonElement>(
      '[data-liquid-segment-slot="glossary-category-tabs"] button[data-segment-id="audio_basics"]',
    );
    audioTabBtn?.click();
    flushSync();

    const searchInput = document.querySelector<HTMLInputElement>(
      '[data-testid="glossary-search-input"]',
    );
    expect(searchInput).not.toBeNull();
    if (!searchInput) return;

    setInputValue(searchInput, 'Q 值');
    const qCards = Array.from(
      document.querySelectorAll<HTMLElement>('[data-testid="glossary-term-card"]'),
    );
    expect(qCards.map((c) => c.dataset.termId)).toContain('q-factor');

    // 搜索 LDAC：同时在两类计数徽章里给出命中数
    setInputValue(searchInput, 'LDAC');
    expect(
      document
        .querySelector('[data-testid="glossary-tab-count-audio_basics"]')
        ?.textContent?.trim(),
    ).toBe('1');
    expect(
      document
        .querySelector('[data-testid="glossary-tab-count-app_features"]')
        ?.textContent?.trim(),
    ).toBe('2');

    // 在 audio_basics 分类下搜索仅属于 app_features 的「蓝灯」，展示跨分类一键切换按钮
    setInputValue(searchInput, '蓝灯');
    expect(document.querySelector('[data-testid="glossary-empty-state"]')).not.toBeNull();
    const switchBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="glossary-switch-other-category"]',
    );
    expect(switchBtn).not.toBeNull();
    switchBtn?.click();
    flushSync();

    const blueCards = Array.from(
      document.querySelectorAll<HTMLElement>('[data-testid="glossary-term-card"]'),
    );
    expect(blueCards.map((c) => c.dataset.termId)).toEqual(['blue-led-reboot']);

    // 搜索「直通」命中 bypass
    setInputValue(searchInput, '直通');
    const bypassCards = Array.from(
      document.querySelectorAll<HTMLElement>('[data-testid="glossary-term-card"]'),
    );
    expect(bypassCards.map((c) => c.dataset.termId)).toContain('bypass');

    // 搜索无结果触发空态并可一键清空
    setInputValue(searchInput, 'zzzz-no-match-999');
    expect(document.querySelector('[data-testid="glossary-empty-state"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="glossary-switch-other-category"]')).toBeNull();
    document.querySelector<HTMLButtonElement>('[data-testid="glossary-empty-clear-btn"]')?.click();
    flushSync();
    expect(document.querySelectorAll('[data-testid="glossary-term-card"]')).toHaveLength(13);

    // 切换英文界面，确认无中文残留
    i18nStore.setLocale('en-US');
    flushSync();
    const modalTextEn = document.querySelector('[data-testid="glossary-modal"]')?.textContent ?? '';
    expect(modalTextEn).toContain('Audio & Feature Glossary');
    expect(modalTextEn).not.toMatch(CJK_REGEX);

    // 按 Escape 关闭弹窗
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();
    expect(glossaryStore.open).toBe(false);
    expect(document.querySelector('[data-testid="glossary-modal"]')).toBeNull();
  });

  it('SettingsView 渲染 GlossaryEntryCard 且点击两个分类入口直接打开对应分类弹窗', () => {
    mountedInstances.push(mount(SettingsView, { target: host }));
    mountedInstances.push(mount(GlossaryModal, { target: host }));
    flushSync();

    const entryCard = host.querySelector<HTMLElement>('[data-testid="glossary-entry-card"]');
    expect(entryCard).not.toBeNull();
    expect(entryCard?.textContent).toContain('查看音响与声学名词 (14)');
    expect(entryCard?.textContent).toContain('查看软件与功能名词 (13)');

    const openAppBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="glossary-open-app-features"]',
    );
    expect(openAppBtn).not.toBeNull();
    openAppBtn?.click();
    flushSync();

    expect(glossaryStore.open).toBe(true);
    expect(glossaryStore.activeCategory).toBe('app_features');
    expect(document.querySelectorAll('[data-testid="glossary-term-card"]')).toHaveLength(13);

    glossaryStore.close();
    flushSync();

    const openAudioBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="glossary-open-audio-basics"]',
    );
    openAudioBtn?.click();
    flushSync();

    expect(glossaryStore.open).toBe(true);
    expect(glossaryStore.activeCategory).toBe('audio_basics');
    expect(document.querySelectorAll('[data-testid="glossary-term-card"]')).toHaveLength(14);
  });
});
