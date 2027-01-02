/**
 * Suite 2：全屏 1920×1080 排布均衡专项 + 8 段 PEQ 完整同屏 + AI 听感调音助手实操。
 */

import {
  FULLSCREEN_VIEWPORT,
  measureMainPageGeometry,
  realClick,
  scrollMainToTop,
  waitForSelector,
  waitFrames,
} from './assertions.mjs';
import { ensureDesktopReady } from './desktop-suites.mjs';

export async function runPeqCommunitySuite({ cdp, baseUrl, options, record, saveShot }) {
  await ensureDesktopReady(cdp, baseUrl, options, FULLSCREEN_VIEWPORT);
  await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 180 });
  await waitForSelector(cdp, '[data-testid="vu-meter-left-db"]', 10_000);
  await scrollMainToTop(cdp);
  const consoleFs = await measureMainPageGeometry(cdp);
  const vuDbCheck = await cdp.evaluate(`(() => {
    const left = document.querySelector('[data-testid="vu-meter-left-db"]');
    const right = document.querySelector('[data-testid="vu-meter-right-db"]');
    return {
      leftLines: left ? left.getClientRects().length : 0,
      rightLines: right ? right.getClientRects().length : 0,
      leftText: (left?.textContent || '').trim(),
      rightText: (right?.textContent || '').trim(),
    };
  })()`);
  const consoleFsRatio =
    consoleFs.mainWidth > 0 ? consoleFs.pageContainerWidth / consoleFs.mainWidth : 0;
  record(
    'Fullscreen-1920',
    'Console balanced expansion, single-line VU dB & zero overflow',
    consoleFs.docScrollWidth <= consoleFs.docClientWidth &&
      consoleFs.mainScrollWidth <= consoleFs.mainClientWidth &&
      consoleFs.pageContainerWidth >= 1400 &&
      consoleFsRatio >= 0.82 &&
      vuDbCheck.leftLines === 1 &&
      vuDbCheck.rightLines === 1,
    `container=${consoleFs.pageContainerWidth}px / main=${consoleFs.mainWidth}px (${Math.round(consoleFsRatio * 100)}%), vuLines=${vuDbCheck.leftLines}/${vuDbCheck.rightLines} (${vuDbCheck.leftText} / ${vuDbCheck.rightText})`,
  );
  await saveShot('14-console-fullscreen-1920.png');

  await realClick(cdp, 'button[data-nav-id="eq_community"]', { waitMs: 220 });
  await waitForSelector(cdp, '[data-testid="eq-channel-strip"]', 10_000);
  await scrollMainToTop(cdp);

  const eqFsMetrics = await cdp.evaluate(`(() => {
    const strip = document.querySelector('[data-testid="eq-channel-strip"]');
    const scrollBox = strip ? strip.querySelector('.eq-strip-scroll') : null;
    const container = document.querySelector('[data-ui-primitive="page-container"]');
    const main = document.querySelector('[data-testid="studio-main"]');
    if (!strip || !scrollBox || !container || !main) {
      throw new Error('EQ 页面缺少关键容器');
    }
    const stripRect = strip.getBoundingClientRect();
    const bands = [];
    for (let i = 0; i < 8; i += 1) {
      const el = document.querySelector('[data-testid="eq-channel-band-' + i + '"]');
      if (!el) continue;
      const r = el.getBoundingClientRect();
      bands.push({
        index: i,
        left: Math.round(r.left * 10) / 10,
        right: Math.round(r.right * 10) / 10,
        width: Math.round(r.width * 10) / 10,
        clipped:
          r.left < stripRect.left - 1 ||
          r.right > stripRect.right + 1 ||
          r.right > window.innerWidth + 1,
      });
    }
    return {
      bandCount: bands.length,
      clippedBands: bands.filter((b) => b.clipped),
      stripScrollWidth: scrollBox.scrollWidth,
      stripClientWidth: scrollBox.clientWidth,
      containerWidth: Math.round(container.getBoundingClientRect().width),
      mainWidth: Math.round(main.getBoundingClientRect().width),
      gridCols: getComputedStyle(scrollBox).display,
    };
  })()`);

  const eqFsOk =
    eqFsMetrics.bandCount === 8 &&
    eqFsMetrics.clippedBands.length === 0 &&
    eqFsMetrics.stripScrollWidth <= eqFsMetrics.stripClientWidth + 1 &&
    eqFsMetrics.containerWidth >= 1400;
  record(
    'Fullscreen-1920',
    'EQ all 8 PEQ faders visible without clipping or dead whitespace',
    eqFsOk,
    `bands=${eqFsMetrics.bandCount}, clipped=${eqFsMetrics.clippedBands.length}, strip=${eqFsMetrics.stripScrollWidth}/${eqFsMetrics.stripClientWidth}, container=${eqFsMetrics.containerWidth}/${eqFsMetrics.mainWidth}px, display=${eqFsMetrics.gridCols}`,
  );

  // 真实交互 AI 听感调音助手：展开 -> 输入自然语言 -> 生成 -> 校验 8 段 & preGain <= 0 -> 载入调音台预览
  const beforePreviewGains = await cdp.evaluate(`(() => {
    return Array.from({ length: 8 }, (_, i) => {
      const inp = document.querySelector('[data-testid="eq-channel-band-' + i + '"] input[type="range"]');
      return inp ? Number(inp.value) : null;
    });
  })()`);

  await realClick(cdp, '[data-ui-primitive="ai-peq-assistant"] button[aria-expanded]', {
    waitMs: 140,
  });
  await waitForSelector(cdp, '#ai-peq-prompt-input', 5_000);

  const promptValue = '低频收紧一点，人声靠前，高频柔和耐听';
  await cdp.evaluate(`(() => {
    const input = document.querySelector('#ai-peq-prompt-input');
    if (!input) throw new Error('未找到 AI 提示词输入框');
    input.focus();
    input.value = ${JSON.stringify(promptValue)};
    input.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await waitFrames(cdp, 2);

  await realClick(cdp, '[data-ui-primitive="ai-peq-assistant"] #ai-peq-prompt-input + button', {
    waitMs: 220,
  });
  await waitForSelector(cdp, '[data-ui-primitive="ai-peq-assistant"] tbody tr', 6_000);

  const aiProposal = await cdp.evaluate(`(() => {
    const panel = document.querySelector('[data-ui-primitive="ai-peq-assistant"]');
    const rows = Array.from(panel.querySelectorAll('tbody tr'));
    const text = panel.textContent || '';
    const preGainMatch = text.match(/([-+]?\\d+(?:\\.\\d+)?)\\s*dB/);
    const preGainDb = preGainMatch ? Number(preGainMatch[1]) : NaN;
    const gains = rows.map((tr) => {
      const cells = tr.querySelectorAll('td');
      return Number((cells[3]?.textContent || '').replace('dB', '').trim());
    });
    const clampedOk = gains.every((g) => Number.isFinite(g) && g >= -18 && g <= 12);
    return { bandCount: rows.length, preGainDb, clampedOk, gains };
  })()`);

  record(
    'Fullscreen-1920',
    'AI PEQ assistant generates safe 8-band proposal (preGain <= 0 dB)',
    aiProposal.bandCount === 8 &&
      aiProposal.clampedOk &&
      Number.isFinite(aiProposal.preGainDb) &&
      aiProposal.preGainDb <= 0,
    `bands=${aiProposal.bandCount}, preGain=${aiProposal.preGainDb}dB, gains=[${aiProposal.gains.join(', ')}]`,
  );

  await realClick(cdp, '[data-ui-primitive="ai-peq-assistant"] button.bg-accent-cyan', {
    waitMs: 240,
  });
  await waitFrames(cdp, 5);

  const afterPreview = await cdp.evaluate(`(() => {
    const gains = Array.from({ length: 8 }, (_, i) => {
      const inp = document.querySelector('[data-testid="eq-channel-band-' + i + '"] input[type="range"]');
      return inp ? Number(inp.value) : null;
    });
    const hasDirtyDot = Boolean(document.querySelector('.eq-dirty-dot'));
    const previewNotice = Boolean(
      document.querySelector('[data-ui-primitive="ai-peq-assistant"] [data-ui-primitive="status-banner"]'),
    );
    return { gains, hasDirtyDot, previewNotice };
  })()`);

  const gainsChanged =
    JSON.stringify(beforePreviewGains) !== JSON.stringify(afterPreview.gains) &&
    afterPreview.gains.some((g) => g !== 0);
  record(
    'Fullscreen-1920',
    'AI PEQ load into workbench updates curve & faders without errors',
    gainsChanged && afterPreview.hasDirtyDot && afterPreview.previewNotice,
    `dirty=${afterPreview.hasDirtyDot}, notice=${afterPreview.previewNotice}, gains=[${afterPreview.gains.join(', ')}]`,
  );

  await cdp.evaluate(`(() => {
    const main = document.querySelector('[data-testid="studio-main"]');
    if (main) main.scrollTop = 92;
  })()`);
  await waitFrames(cdp, 4);
  await saveShot('03-eq-fullscreen-1920.png');

  // CUJ-3 负向门禁：退出预览必须清除来源横幅并还原进入预览前的 8 段曲线
  const hasPreviewBannerBeforeExit = await cdp.evaluate(
    `Boolean(document.querySelector('[data-testid="eq-preview-source-banner"]'))`,
  );
  await realClick(cdp, '[data-testid="eq-preview-exit-btn"]', { waitMs: 180 });
  await waitFrames(cdp, 3);
  const afterExitPreview = await cdp.evaluate(`(() => ({
    hasBanner: Boolean(document.querySelector('[data-testid="eq-preview-source-banner"]')),
    gains: Array.from({ length: 8 }, (_, i) => {
      const inp = document.querySelector('[data-testid="eq-channel-band-' + i + '"] input[type="range"]');
      return inp ? Number(inp.value) : null;
    }),
  }))()`);
  record(
    'Fullscreen-1920',
    'CUJ-3 exit preview clears banner and restores pre-preview 8-band curve',
    hasPreviewBannerBeforeExit &&
      !afterExitPreview.hasBanner &&
      JSON.stringify(afterExitPreview.gains) === JSON.stringify(beforePreviewGains),
    `bannerBefore=${hasPreviewBannerBeforeExit}, bannerAfter=${afterExitPreview.hasBanner}, restored=${JSON.stringify(afterExitPreview.gains) === JSON.stringify(beforePreviewGains)}`,
  );

  // CUJ-4 / CUJ-1 负向门禁：断连态禁用 PEQ 硬件写入按钮
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('offline')`);
  await waitFrames(cdp, 4);
  const eqWriteDisabledOffline = await cdp.evaluate(
    `Boolean(document.querySelector('[data-testid="eq-write-button"]')?.disabled)`,
  );
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
  await waitFrames(cdp, 3);
  record(
    'Fullscreen-1920',
    'CUJ-3/4 offline fail-closed disables PEQ hardware write button',
    eqWriteDisabledOffline,
    `writeDisabledOffline=${eqWriteDisabledOffline}`,
  );

  for (const fsPage of ['light_sleep', 'settings']) {
    await realClick(cdp, `button[data-nav-id="${fsPage}"]`, { waitMs: 160 });
    await waitForSelector(
      cdp,
      fsPage === 'light_sleep'
        ? '[data-liquid-segment-slot="led-mode-segment"]'
        : '[data-liquid-segment-slot="glass-surface-mode"]',
      10_000,
    );
    await scrollMainToTop(cdp);
    const g = await measureMainPageGeometry(cdp);
    const ratio = g.mainWidth > 0 ? g.pageContainerWidth / g.mainWidth : 0;
    record(
      'Fullscreen-1920',
      `Layout balance & zero overflow (${fsPage})`,
      g.docScrollWidth <= g.docClientWidth &&
        g.mainScrollWidth <= g.mainClientWidth &&
        g.pageContainerWidth >= 1400 &&
        ratio >= 0.82,
      `container=${g.pageContainerWidth}/${g.mainWidth}px (${Math.round(ratio * 100)}%)`,
    );
  }
}
