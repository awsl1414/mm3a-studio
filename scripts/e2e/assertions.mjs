/**
 * MM3A Studio E2E 通用常量、CDP 交互原语、截图捕获与几何/对比度断言工具。
 */

import fs from 'node:fs';
import path from 'node:path';
import {
  delay,
  navigateAndReady as harnessNavigateAndReady,
  setViewport as harnessSetViewport,
  waitForSelector as harnessWaitForSelector,
  waitFrames as harnessWaitFrames,
} from '../lib/cdp-harness.mjs';

export const NAV_PAGES = [
  'console',
  'eq_community',
  'light_sleep',
  'firmware',
  'automation',
  'settings',
  'debug',
];

export const DESKTOP_VIEWPORT = { width: 1220, height: 780 };
export const FULLSCREEN_VIEWPORT = { width: 1920, height: 1080 };
export const TRAY_VIEWPORT = { width: 360, height: 520 };
export const MASCOT_VIEWPORT = { width: 260, height: 280 };

export const waitForSelector = (cdp, selector, timeoutMs = 10_000) =>
  harnessWaitForSelector(cdp, selector, timeoutMs, 80);

export const waitFrames = (cdp, count = 4) => harnessWaitFrames(cdp, count, 45);

export const setViewport = (cdp, width, height, dpr, mobile = false) =>
  harnessSetViewport(cdp, width, height, { dpr, mobile, frames: 4 });

export const navigateAndReady = (cdp, url, readySelector) =>
  harnessNavigateAndReady(cdp, url, readySelector, {
    timeoutMs: 15_000,
    waitDevReady: true,
    frames: 5,
  });

export async function getElementCenter(cdp, selector, scrollIntoView = true) {
  const box = await cdp.evaluate(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) return null;
    if (${scrollIntoView}) {
      el.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
    }
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return null;
    return {
      x: r.left + r.width * 0.5,
      y: r.top + r.height * 0.5,
      left: r.left,
      top: r.top,
      width: r.width,
      height: r.height,
      disabled: Boolean(el.disabled || el.getAttribute('aria-disabled') === 'true'),
    };
  })()`);
  if (!box) {
    throw new Error(`未找到可见元素: ${selector}`);
  }
  return box;
}

export async function clickPoint(cdp, x, y, { button = 'left', waitMs = 90, frames = 3 } = {}) {
  const rx = Math.round(x);
  const ry = Math.round(y);
  const buttonsMask = button === 'right' ? 2 : 1;
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: rx,
    y: ry,
    button: 'none',
    buttons: 0,
  });
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x: rx,
    y: ry,
    button,
    buttons: buttonsMask,
    clickCount: 1,
  });
  await delay(25);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x: rx,
    y: ry,
    button,
    buttons: 0,
    clickCount: 1,
  });
  if (waitMs > 0) await delay(waitMs);
  if (frames > 0) await waitFrames(cdp, frames);
}

export async function realClick(cdp, selector, { button = 'left', waitMs = 90 } = {}) {
  const box = await getElementCenter(cdp, selector, true);
  await waitFrames(cdp, 2);
  const settledBox = await getElementCenter(cdp, selector, false);
  await clickPoint(cdp, settledBox.x, settledBox.y, { button, waitMs, frames: 3 });
  return box;
}

export const clickSegment = (cdp, slotName, segmentId, opts) =>
  realClick(
    cdp,
    `[data-liquid-segment-slot="${slotName}"] button[data-segment-id="${segmentId}"]`,
    opts,
  );

export const getActiveSegmentId = (cdp, slotName) =>
  cdp.evaluate(
    `document.querySelector('[data-liquid-segment-slot="${slotName}"] button[data-active="1"]')?.dataset.segmentId || ''`,
  );

export const readThemeState = (cdp) =>
  cdp.evaluate(`(() => ({
    theme: document.documentElement.dataset.theme,
    scheme: document.documentElement.dataset.scheme,
    bg: getComputedStyle(document.documentElement).getPropertyValue('--color-studio-bg').trim().toLowerCase(),
  }))()`);

export async function scrollToCenter(cdp, selector) {
  await cdp.evaluate(`(() => {
    document.querySelector(${JSON.stringify(selector)})?.scrollIntoView({
      block: 'center',
      inline: 'nearest',
      behavior: 'instant',
    });
  })()`);
  await waitFrames(cdp, 3);
}

export const clickButtonByText = (cdp, selector, patterns) =>
  cdp.evaluate(`(() => {
    const terms = ${JSON.stringify(patterns)};
    const target = Array.from(document.querySelectorAll(${JSON.stringify(selector)})).find((b) =>
      terms.some((t) => (b.textContent || '').includes(t)),
    );
    if (!target) return false;
    target.scrollIntoView({ block: 'center', behavior: 'instant' });
    target.click();
    return true;
  })()`);

export async function realDrag(
  cdp,
  startX,
  startY,
  endX,
  endY,
  { steps = 10, stepDelayMs = 18 } = {},
) {
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: Math.round(startX),
    y: Math.round(startY),
    button: 'none',
    buttons: 0,
  });
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x: Math.round(startX),
    y: Math.round(startY),
    button: 'left',
    buttons: 1,
    clickCount: 1,
  });
  await delay(20);
  for (let s = 1; s <= steps; s += 1) {
    const t = s / steps;
    await cdp.send('Input.dispatchMouseEvent', {
      type: 'mouseMoved',
      x: Math.round(startX + (endX - startX) * t),
      y: Math.round(startY + (endY - startY) * t),
      button: 'left',
      buttons: 1,
    });
    await delay(stepDelayMs);
  }
  const midDragHook = await cdp.evaluate(`(() => ({
    draggingSegments: document.querySelectorAll('[data-dragging="1"]').length,
  }))()`);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x: Math.round(endX),
    y: Math.round(endY),
    button: 'left',
    buttons: 0,
    clickCount: 1,
  });
  await delay(140);
  await waitFrames(cdp, 5);
  return midDragHook;
}

export async function captureScreenshot(cdp, options, filename, { transparent = false } = {}) {
  if (!options.saveScreenshots) return null;
  fs.mkdirSync(options.screenshotDir, { recursive: true });
  let data;
  if (transparent) {
    await cdp.send('Emulation.setDefaultBackgroundColorOverride', {
      color: { r: 0, g: 0, b: 0, a: 0 },
    });
  }
  try {
    await waitFrames(cdp, 3);
    ({ data } = await cdp.send('Page.captureScreenshot', {
      format: 'png',
      fromSurface: true,
    }));
  } finally {
    if (transparent) {
      await cdp.send('Emulation.setDefaultBackgroundColorOverride');
    }
  }
  const outPath = path.join(options.screenshotDir, filename);
  fs.writeFileSync(outPath, Buffer.from(data, 'base64'));
  return outPath;
}

export async function captureImmediateScreenshot(cdp, options, filename) {
  if (!options.saveScreenshots) return null;
  fs.mkdirSync(options.screenshotDir, { recursive: true });
  const { data } = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    fromSurface: true,
  });
  const outPath = path.join(options.screenshotDir, filename);
  fs.writeFileSync(outPath, Buffer.from(data, 'base64'));
  return outPath;
}

const READ_NAV_OVERFLOW_JS = `
  const readNavOverflow = (track) => {
    const navContainer = track?.closest('nav') ?? null;
    if (!navContainer) return { navHorizScrollbarH: 0, navOverflowXHidden: true };
    const navStyle = getComputedStyle(navContainer);
    const navOverflowXHidden = navStyle.overflowX === 'hidden' || navStyle.overflowX === 'clip';
    const borderY =
      (Number.parseFloat(navStyle.borderTopWidth) || 0) +
      (Number.parseFloat(navStyle.borderBottomWidth) || 0);
    const navHorizScrollbarH = Math.max(
      0,
      Math.round(navContainer.offsetHeight - navContainer.clientHeight - borderY),
    );
    return { navHorizScrollbarH, navOverflowXHidden };
  };
`;

export async function verifySegmentMidflightSlide(
  cdp,
  options,
  { slotName, fromId, toId, axis, screenshotName, scrollSelector = null, minMarginPx = 8 },
) {
  const trackSel = `[data-liquid-segment-slot="${slotName}"]`;
  const fromSel = `${trackSel} button[data-segment-id="${fromId}"]`;
  const toSel = `${trackSel} button[data-segment-id="${toId}"]`;
  const thumbSel = `${trackSel} .lg-seg-thumb`;
  const coordExpr = axis === 'horizontal' ? 'r.left' : 'r.top';

  await realClick(cdp, fromSel, { waitMs: 520 });
  if (scrollSelector) await scrollToCenter(cdp, scrollSelector);

  const setup = await cdp.evaluate(`(() => {
    const track = document.querySelector(${JSON.stringify(trackSel)});
    const thumb = document.querySelector(${JSON.stringify(thumbSel)});
    const targetBtn = document.querySelector(${JSON.stringify(toSel)});
    if (!track || !thumb || !targetBtn) return null;
    const tr = thumb.getBoundingClientRect();
    const br = targetBtn.getBoundingClientRect();
    return {
      startCoord: ${axis === 'horizontal' ? 'tr.left' : 'tr.top'},
      endCoord: ${axis === 'horizontal' ? 'br.left' : 'br.top'},
      clickX: Math.round(br.left + br.width * 0.5),
      clickY: Math.round(br.top + br.height * 0.5),
      initialEngine: track.dataset.opticalEngine || '',
    };
  })()`);
  if (!setup) {
    throw new Error(`未找到滑移验证目标: ${slotName} (${fromId} -> ${toId})`);
  }

  const lowBound = Math.min(setup.startCoord, setup.endCoord) + minMarginPx;
  const highBound = Math.max(setup.startCoord, setup.endCoord) - minMarginPx;
  const span = Math.abs(setup.endCoord - setup.startCoord);

  await cdp.evaluate(`(() => {
    ${READ_NAV_OVERFLOW_JS}
    const track = document.querySelector(${JSON.stringify(trackSel)});
    const thumb = document.querySelector(${JSON.stringify(thumbSel)});
    if (!track || !thumb) return;
    if (window.__mm3aMidflightObs) window.__mm3aMidflightObs.disconnect();
    const frames = [];
    const tStart = performance.now();
    const obs = new MutationObserver(() => {
      const canvas = track.querySelector('canvas[data-liquid-droplet-canvas="1"]');
      const r = thumb.getBoundingClientRect();
      const nav = readNavOverflow(track);
      frames.push({
        elapsedMs: Math.round(performance.now() - tStart),
        coord: Math.round((${coordExpr}) * 100) / 100,
        opticalEngine: track.dataset.opticalEngine || '',
        glActive: track.dataset.glActive || '0',
        dropletAlpha: Number(track.dataset.dropletAlpha || '0'),
        scaleX: Number(track.dataset.dropletScaleX || '1'),
        scaleY: Number(track.dataset.dropletScaleY || '1'),
        dispersionGain: Number(track.dataset.dispersionGain || '0'),
        jellyEnergy: Number(track.dataset.jellyEnergy || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
        ...nav,
      });
    });
    obs.observe(track, {
      attributes: true,
      attributeFilter: [
        'data-gl-active',
        'data-droplet-alpha',
        'data-droplet-scale-x',
        'data-droplet-scale-y',
        'data-dispersion-gain',
      ],
    });
    window.__mm3aMidflightObs = obs;
    window.__mm3aMidflightFrames = frames;
  })()`);

  await clickPoint(cdp, setup.clickX, setup.clickY, { waitMs: 0, frames: 0 });

  const t0 = Date.now();
  const samples = [];
  let capturedShotPath = null;
  while (Date.now() - t0 < 400) {
    await delay(8);
    const snap = await cdp.evaluate(`(() => {
      ${READ_NAV_OVERFLOW_JS}
      const track = document.querySelector(${JSON.stringify(trackSel)});
      const thumb = document.querySelector(${JSON.stringify(thumbSel)});
      if (!track || !thumb) return null;
      const canvas = track.querySelector('canvas[data-liquid-droplet-canvas="1"]');
      const r = thumb.getBoundingClientRect();
      return {
        coord: Math.round((${coordExpr}) * 100) / 100,
        animating: thumb.dataset.animating === '1',
        opticalEngine: track.dataset.opticalEngine || '',
        glActive: track.dataset.glActive || '0',
        dropletAlpha: Number(track.dataset.dropletAlpha || '0'),
        scaleX: Number(track.dataset.dropletScaleX || '1'),
        scaleY: Number(track.dataset.dropletScaleY || '1'),
        dispersionGain: Number(track.dataset.dispersionGain || '0'),
        jellyEnergy: Number(track.dataset.jellyEnergy || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
        ...readNavOverflow(track),
      };
    })()`);
    if (!snap) break;
    const elapsedMs = Date.now() - t0;
    const progress = span > 0 ? Math.abs(snap.coord - setup.startCoord) / span : 1;
    samples.push({ elapsedMs, progress: Math.round(progress * 100) / 100, ...snap });

    const isMidRange = snap.coord > lowBound && snap.coord < highBound;
    if (
      !capturedShotPath &&
      screenshotName &&
      isMidRange &&
      progress >= 0.14 &&
      progress <= 0.72 &&
      snap.opticalEngine === 'webgl2' &&
      snap.glActive === '1' &&
      snap.dropletAlpha > 0.5 &&
      snap.dispersionGain > 0.04 &&
      snap.dispersionGain <= 0.35
    ) {
      capturedShotPath = await captureImmediateScreenshot(cdp, options, screenshotName);
    }

    if (elapsedMs > 200 && !snap.animating && snap.glActive === '0' && capturedShotPath) break;
  }

  await delay(520);
  await waitFrames(cdp, 3);
  const { settled, observedFrames } = await cdp.evaluate(`(() => {
    ${READ_NAV_OVERFLOW_JS}
    if (window.__mm3aMidflightObs) {
      window.__mm3aMidflightObs.disconnect();
      delete window.__mm3aMidflightObs;
    }
    const observedFrames = Array.isArray(window.__mm3aMidflightFrames)
      ? window.__mm3aMidflightFrames
      : [];
    delete window.__mm3aMidflightFrames;
    const track = document.querySelector(${JSON.stringify(trackSel)});
    const thumb = document.querySelector(${JSON.stringify(thumbSel)});
    const activeBtn = track?.querySelector('button[data-active="1"]');
    const canvas = track?.querySelector('canvas[data-liquid-droplet-canvas="1"]');
    const tr = thumb?.getBoundingClientRect();
    const ar = activeBtn?.getBoundingClientRect();
    const settleRectDeltaPx =
      tr && ar
        ? Math.max(
            Math.abs(tr.left - ar.left),
            Math.abs(tr.top - ar.top),
            Math.abs(tr.width - ar.width),
            Math.abs(tr.height - ar.height),
          )
        : 999;
    return {
      observedFrames,
      settled: {
        opticalEngine: track?.dataset.opticalEngine || '',
        glActive: track?.dataset.glActive || '0',
        dropletAlpha: Number(track?.dataset.dropletAlpha || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
        settleRectDeltaPx: Math.round(settleRectDeltaPx * 100) / 100,
        ...readNavOverflow(track),
      },
    };
  })()`);

  const allSamples = observedFrames.length > 0 ? observedFrames : samples;
  const midRefractSamples = allSamples.filter(
    (s) =>
      s.coord > lowBound &&
      s.coord < highBound &&
      s.opticalEngine === 'webgl2' &&
      s.glActive === '1' &&
      s.dropletAlpha > 0.5 &&
      s.dispersionGain > 0.04 &&
      s.dispersionGain <= 0.35,
  );
  const activeSamples = allSamples.filter(
    (s) => s.opticalEngine === 'webgl2' && s.glActive === '1',
  );
  const maxDropletAlpha = activeSamples.reduce((acc, s) => Math.max(acc, s.dropletAlpha), 0);
  const maxDispersionGain = activeSamples.reduce((acc, s) => Math.max(acc, s.dispersionGain), 0);
  const maxScaleX = activeSamples.reduce((acc, s) => Math.max(acc, s.scaleX), 1);
  const maxScaleY = activeSamples.reduce((acc, s) => Math.max(acc, s.scaleY), 1);
  const maxGlErrors = Math.max(
    settled.glErrors,
    allSamples.reduce((acc, s) => Math.max(acc, s.glErrors), 0),
  );
  const maxNavHorizScrollbarH = Math.max(
    settled.navHorizScrollbarH ?? 0,
    allSamples.reduce((acc, s) => Math.max(acc, s.navHorizScrollbarH ?? 0), 0),
  );
  const navOverflowXHidden =
    (settled.navOverflowXHidden ?? true) && allSamples.every((s) => s.navOverflowXHidden !== false);
  const scalePassed =
    axis === 'horizontal'
      ? maxScaleY > 1.08 && maxScaleY <= 1.24
      : maxScaleX > 1.03 && maxScaleX <= 1.14;
  const dispersionBounded = maxDispersionGain > 0.04 && maxDispersionGain <= 0.35;
  const settledPassed =
    settled.opticalEngine === 'webgl2' &&
    settled.glActive === '0' &&
    settled.dropletAlpha === 0 &&
    settled.settleRectDeltaPx <= 1.0 &&
    maxGlErrors === 0;

  return {
    passed:
      midRefractSamples.length >= 1 &&
      scalePassed &&
      dispersionBounded &&
      settledPassed &&
      navOverflowXHidden &&
      maxNavHorizScrollbarH === 0 &&
      (!options.saveScreenshots || !screenshotName || Boolean(capturedShotPath)),
    startCoord: Math.round(setup.startCoord * 100) / 100,
    endCoord: Math.round(setup.endCoord * 100) / 100,
    midCount: midRefractSamples.length,
    midCoords: midRefractSamples.slice(0, 4).map((s) => `${s.coord}@${s.elapsedMs}ms`),
    opticalEngine: settled.opticalEngine || setup.initialEngine,
    maxDropletAlpha: Math.round(maxDropletAlpha * 1000) / 1000,
    maxDispersionGain: Math.round(maxDispersionGain * 1000) / 1000,
    maxScaleX: Math.round(maxScaleX * 1000) / 1000,
    maxScaleY: Math.round(maxScaleY * 1000) / 1000,
    settledGlActive: settled.glActive,
    settledDropletAlpha: settled.dropletAlpha,
    glErrors: maxGlErrors,
    maxNavHorizScrollbarH,
    navOverflowXHidden,
    capturedShotPath,
  };
}

export async function scrollMainToTop(cdp) {
  await cdp.evaluate(`(() => {
    const main = document.querySelector('[data-testid="studio-main"]');
    if (main) main.scrollTop = 0;
  })()`);
  await waitFrames(cdp, 2);
}

export async function measureMainPageGeometry(cdp) {
  return cdp.evaluate(`(() => {
    const round2 = (v) => Math.round(v * 100) / 100;
    const header = document.querySelector('[data-testid="studio-header"]');
    const sidebar = document.querySelector('[data-testid="studio-sidebar"]');
    const assistant = document.querySelector('[data-testid="studio-assistant-slot"]');
    const deviceCard = document.querySelector('[data-testid="studio-device-status"]');
    const main = document.querySelector('[data-testid="studio-main"]');
    const pageContainer = document.querySelector('[data-ui-primitive="page-container"]');
    const activeNavBtn = document.querySelector(
      '[data-testid="studio-sidebar"] button[data-nav-id][data-active="1"]',
    );
    const navThumb = activeNavBtn?.closest('[data-liquid-segment-slot]')?.querySelector('.lg-seg-thumb');
    const heading = header ? header.querySelector('h2') : null;
    if (!header || !sidebar || !assistant || !deviceCard || !main) {
      throw new Error('缺少关键布局锚点元素');
    }
    const hr = header.getBoundingClientRect();
    const sr = sidebar.getBoundingClientRect();
    const ar = assistant.getBoundingClientRect();
    const dr = deviceCard.getBoundingClientRect();
    const mr = main.getBoundingClientRect();
    const pcr = pageContainer ? pageContainer.getBoundingClientRect() : null;
    const thumbTransform = navThumb ? getComputedStyle(navThumb).transform : '';
    const thumbTranslateY = navThumb ? round2(navThumb.getBoundingClientRect().top - sr.top) : null;
    return {
      heading: (heading?.textContent || '').trim(),
      theme: document.documentElement.dataset.theme || '',
      glass: document.documentElement.dataset.glass || '',
      glassIntensity: document.documentElement.dataset.glassIntensity || '',
      headerHeight: round2(hr.height),
      sidebarWidth: round2(sr.width),
      assistantTop: round2(ar.top),
      assistantHeight: round2(ar.height),
      deviceCardTop: round2(dr.top),
      deviceCardHeight: round2(dr.height),
      mainWidth: round2(mr.width),
      pageContainerWidth: pcr ? round2(pcr.width) : 0,
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
      mainScrollWidth: main.scrollWidth,
      mainClientWidth: main.clientWidth,
      thumbTransform,
      thumbTranslateY: thumbTranslateY !== null ? round2(thumbTranslateY) : null,
    };
  })()`);
}

export async function auditNoLateNightBanner(cdp) {
  return cdp.evaluate(`(() => {
    const offending = [];
    for (const el of Array.from(document.querySelectorAll('body *'))) {
      const style = getComputedStyle(el);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      const text = (el.textContent || '').trim();
      if (!text.includes('深夜伴听')) continue;
      const pos = style.position;
      const isToastOrBanner =
        pos === 'fixed' ||
        pos === 'sticky' ||
        el.getAttribute('role') === 'status' ||
        el.getAttribute('role') === 'alert' ||
        el.dataset.uiPrimitive === 'status-banner';
      if (isToastOrBanner) {
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0) {
          offending.push({
            tag: el.tagName.toLowerCase(),
            role: el.getAttribute('role') || '',
            position: pos,
            text: text.slice(0, 60),
          });
        }
      }
    }
    return offending;
  })()`);
}

export async function auditNoLowOpacityControls(cdp) {
  return cdp.evaluate(`(() => {
    const offenders = [];
    const candidates = Array.from(
      document.querySelectorAll(
        'button, input, select, textarea, a, [role="radio"], [role="switch"], [role="menuitem"], [data-ui-primitive]',
      ),
    );
    for (const el of candidates) {
      if (el.getAttribute('aria-hidden') === 'true') continue;
      if (el.classList.contains('eq-v-fader-input')) continue;
      if (el.classList.contains('invisible')) continue;
      if (el.tagName === 'INPUT' && el.type === 'file') continue;
      if (el.closest('svg[aria-hidden="true"]')) continue;
      const style = getComputedStyle(el);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      const r = el.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) continue;
      const opacity = Number(style.opacity);
      if (Number.isFinite(opacity) && opacity < 0.6) {
        const text = (el.textContent || el.getAttribute('aria-label') || '').trim().slice(0, 50);
        offenders.push({
          tag: el.tagName.toLowerCase(),
          text,
          opacity: Math.round(opacity * 100) / 100,
          disabled: Boolean(el.disabled || el.getAttribute('aria-disabled') === 'true'),
          className: String(el.className || '').slice(0, 90),
        });
      }
    }
    return offenders;
  })()`);
}
