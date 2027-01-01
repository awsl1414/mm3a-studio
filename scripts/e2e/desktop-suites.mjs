/**
 * Suite 1（主窗 7 页巡检）、Suite 3（设置/液态玻璃/主题/通知/AI）与 Suite 4（灯光/固件/自动化/调试台）。
 */

import {
  auditNoLateNightBanner,
  auditNoLowOpacityControls,
  clickButtonByText,
  clickPoint,
  clickSegment,
  DESKTOP_VIEWPORT,
  getActiveSegmentId,
  measureMainPageGeometry,
  NAV_PAGES,
  navigateAndReady,
  readThemeState,
  realClick,
  realDrag,
  scrollMainToTop,
  scrollToCenter,
  setViewport,
  verifySegmentMidflightSlide,
  waitForSelector,
  waitFrames,
} from './assertions.mjs';

export async function runMainWindowSuite({ cdp, baseUrl, options, record, saveShot, screenshots }) {
  await setViewport(cdp, DESKTOP_VIEWPORT.width, DESKTOP_VIEWPORT.height, options.dpr);
  await navigateAndReady(
    cdp,
    `${baseUrl}/?theme=starlight-monitor&locale=zh-CN`,
    '[data-testid="studio-sidebar"]',
  );
  await waitForSelector(cdp, '[data-testid="studio-assistant-slot"]', 10_000);

  const anchorKeys = [
    'headerHeight',
    'sidebarWidth',
    'assistantTop',
    'assistantHeight',
    'deviceCardTop',
    'deviceCardHeight',
    'mainWidth',
  ];
  const pageGeoms = [];
  const navThumbYs = [];
  const lateNightOffendersAll = [];
  const lowOpacityOffendersAll = [];

  for (const pageId of NAV_PAGES) {
    await realClick(cdp, `button[data-nav-id="${pageId}"]`, { waitMs: 180 });
    await scrollMainToTop(cdp);
    const geom = await measureMainPageGeometry(cdp);
    pageGeoms.push({ pageId, ...geom });
    navThumbYs.push(geom.thumbTranslateY);

    const overflow =
      geom.docScrollWidth > geom.docClientWidth || geom.mainScrollWidth > geom.mainClientWidth;
    record(
      'Main-1220',
      `Navigate & overflow (${pageId})`,
      !overflow && geom.heading.length > 0,
      `title="${geom.heading}", thumbY=${geom.thumbTranslateY}px, main=${geom.mainScrollWidth}/${geom.mainClientWidth}`,
    );

    const lateNight = await auditNoLateNightBanner(cdp);
    if (lateNight.length > 0) lateNightOffendersAll.push({ pageId, items: lateNight });
    const lowOpacity = await auditNoLowOpacityControls(cdp);
    if (lowOpacity.length > 0) lowOpacityOffendersAll.push({ pageId, items: lowOpacity });
  }

  const baseGeom = pageGeoms[0];
  let maxAnchorDelta = 0;
  let worstAnchorKey = 'none';
  for (const key of anchorKeys) {
    for (const g of pageGeoms) {
      const d = Math.round(Math.abs(g[key] - baseGeom[key]) * 100) / 100;
      if (d > maxAnchorDelta) {
        maxAnchorDelta = d;
        worstAnchorKey = `${g.pageId}.${key}`;
      }
    }
  }
  record(
    'Main-1220',
    '7-page zero layout shift (Δ === 0 px)',
    maxAnchorDelta === 0,
    `maxDelta=${maxAnchorDelta}px (${worstAnchorKey})`,
  );

  const thumbMovedMonotonic =
    navThumbYs.every((v) => typeof v === 'number') &&
    navThumbYs.every((v, idx) => idx === 0 || v > navThumbYs[idx - 1]);
  record(
    'Main-1220',
    'Nav LiquidGlassSegment capsule translates across all 7 tabs',
    thumbMovedMonotonic,
    `Y=[${navThumbYs.join(', ')}]`,
  );

  record(
    'Main-1220',
    'No persistent bottom-right late-night banner',
    lateNightOffendersAll.length === 0,
    lateNightOffendersAll.length === 0
      ? '0 persistent banners'
      : JSON.stringify(lateNightOffendersAll),
  );

  await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 420 });
  await scrollMainToTop(cdp);
  await saveShot('01-console-dark-1220.png');

  const sidebarMidflight = await verifySegmentMidflightSlide(cdp, options, {
    slotName: 'main-nav-listen',
    fromId: 'console',
    toId: 'light_sleep',
    axis: 'vertical',
    screenshotName: '16-midflight-sidebar-vertical.png',
    minMarginPx: 12,
  });
  if (sidebarMidflight.capturedShotPath) screenshots.push('16-midflight-sidebar-vertical.png');
  record(
    'Main-1220',
    'Sidebar vertical LiquidGlassSegment mid-flight slide & WebGL2 refraction (console -> light_sleep)',
    sidebarMidflight.passed,
    `startY=${sidebarMidflight.startCoord} -> mid=[${sidebarMidflight.midCoords.join(', ')}] -> endY=${sidebarMidflight.endCoord}, engine=${sidebarMidflight.opticalEngine}, alpha=${sidebarMidflight.maxDropletAlpha}, disp=${sidebarMidflight.maxDispersionGain}, scaleX=${sidebarMidflight.maxScaleX}, navBarH=${sidebarMidflight.maxNavHorizScrollbarH}px(overflowXHidden=${sidebarMidflight.navOverflowXHidden}), settled=${sidebarMidflight.settledGlActive}/${sidebarMidflight.settledDropletAlpha}, err=${sidebarMidflight.glErrors}`,
  );
  await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 260 });
  await scrollMainToTop(cdp);

  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('offline')`);
  await waitFrames(cdp, 4);
  const offlineLowOpacityConsole = await auditNoLowOpacityControls(cdp);
  await realClick(cdp, 'button[data-nav-id="light_sleep"]', { waitMs: 140 });
  const offlineLowOpacityLight = await auditNoLowOpacityControls(cdp);
  await realClick(cdp, 'button[data-nav-id="settings"]', { waitMs: 140 });
  const offlineLowOpacitySettings = await auditNoLowOpacityControls(cdp);
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
  await waitFrames(cdp, 4);

  const combinedLowOpacity = [
    ...lowOpacityOffendersAll,
    ...(offlineLowOpacityConsole.length > 0
      ? [{ pageId: 'offline/console', items: offlineLowOpacityConsole }]
      : []),
    ...(offlineLowOpacityLight.length > 0
      ? [{ pageId: 'offline/light_sleep', items: offlineLowOpacityLight }]
      : []),
    ...(offlineLowOpacitySettings.length > 0
      ? [{ pageId: 'offline/settings', items: offlineLowOpacitySettings }]
      : []),
  ];
  record(
    'Main-1220',
    'No low-contrast opacity < 0.6 in connected/offline/disabled states',
    combinedLowOpacity.length === 0,
    combinedLowOpacity.length === 0
      ? '0 low-opacity controls'
      : JSON.stringify(combinedLowOpacity.slice(0, 4)),
  );
}

export async function runSettingsSuite({ cdp, options, record, saveShot, screenshots }) {
  await setViewport(cdp, DESKTOP_VIEWPORT.width, DESKTOP_VIEWPORT.height, options.dpr);
  await realClick(cdp, 'button[data-nav-id="settings"]', { waitMs: 180 });
  await scrollMainToTop(cdp);

  const modeObserved = [];
  for (const mode of ['off', 'frosted', 'liquid']) {
    await clickSegment(cdp, 'glass-surface-mode', mode, { waitMs: 120 });
    modeObserved.push(`${mode}=>${await cdp.evaluate('document.documentElement.dataset.glass')}`);
  }
  record(
    'Settings-Glass',
    'Glass surface mode switches (off -> frosted -> liquid)',
    modeObserved.join(',') === 'off=>off,frosted=>frosted,liquid=>liquid',
    modeObserved.join(', '),
  );

  const intensityMetrics = [];
  for (const intensity of ['subtle', 'balanced', 'vivid']) {
    await clickSegment(cdp, 'glass-surface-intensity', intensity, { waitMs: 120 });
    const snap = await cdp.evaluate(`(() => {
      const s = getComputedStyle(document.documentElement);
      return {
        attr: document.documentElement.dataset.glassIntensity,
        surfaceMix: s.getPropertyValue('--lg-surface-mix').trim(),
        blur: s.getPropertyValue('--lg-blur').trim(),
        topRim: s.getPropertyValue('--lg-top-rim-alpha').trim(),
      };
    })()`);
    intensityMetrics.push({ expected: intensity, ...snap });
  }
  const intensityAllMatched =
    intensityMetrics.every((m) => m.attr === m.expected) &&
    new Set(intensityMetrics.map((m) => m.surfaceMix)).size === 3 &&
    new Set(intensityMetrics.map((m) => m.blur)).size === 3;
  record(
    'Settings-Glass',
    'Glass intensity levels differ in computed optics (subtle/balanced/vivid)',
    intensityAllMatched,
    intensityMetrics.map((m) => `${m.attr}(mix=${m.surfaceMix},blur=${m.blur})`).join(' | '),
  );

  const horizMidflight = await verifySegmentMidflightSlide(cdp, options, {
    slotName: 'glass-surface-intensity',
    fromId: 'subtle',
    toId: 'vivid',
    axis: 'horizontal',
    screenshotName: '15-midflight-segment-horizontal.png',
    scrollSelector: '[data-testid="glass-optical-lab"]',
    minMarginPx: 8,
  });
  if (horizMidflight.capturedShotPath) screenshots.push('15-midflight-segment-horizontal.png');
  record(
    'Settings-Glass',
    'Horizontal LiquidGlassSegment mid-flight slide & WebGL2 refraction (subtle -> vivid)',
    horizMidflight.passed,
    `startX=${horizMidflight.startCoord} -> mid=[${horizMidflight.midCoords.join(', ')}] -> endX=${horizMidflight.endCoord}, engine=${horizMidflight.opticalEngine}, alpha=${horizMidflight.maxDropletAlpha}, disp=${horizMidflight.maxDispersionGain}, scaleY=${horizMidflight.maxScaleY}, settled=${horizMidflight.settledGlActive}/${horizMidflight.settledDropletAlpha}, err=${horizMidflight.glErrors}`,
  );

  const loupeBefore = await cdp.evaluate(`(() => {
    const el = document.querySelector('[data-testid="glass-optical-loupe"]');
    if (!el) throw new Error('未找到 glass-optical-loupe');
    el.scrollIntoView({ block: 'center', behavior: 'instant' });
    const r = el.getBoundingClientRect();
    const stage = document.querySelector('[data-testid="glass-optical-lab"]').getBoundingClientRect();
    return {
      cx: r.left + r.width * 0.5,
      cy: r.top + r.height * 0.5,
      stageLeft: stage.left,
      stageTop: stage.top,
    };
  })()`);
  await waitFrames(cdp, 2);
  await realDrag(
    cdp,
    loupeBefore.cx,
    loupeBefore.cy,
    loupeBefore.stageLeft + 88,
    loupeBefore.stageTop + 56,
    { steps: 10, stepDelayMs: 18 },
  );
  const loupeAfter = await cdp.evaluate(`(() => {
    const el = document.querySelector('[data-testid="glass-optical-loupe"]');
    const glCanvas = document.querySelector('[data-testid="glass-optical-loupe-gl"]');
    const r = el.getBoundingClientRect();
    return {
      cx: r.left + r.width * 0.5,
      cy: r.top + r.height * 0.5,
      opticalEngine: glCanvas ? glCanvas.dataset.opticalEngine || '' : '',
      glReady: glCanvas ? glCanvas.dataset.glReady || '0' : '0',
      glErrors: glCanvas ? glCanvas.dataset.glErrors || '' : '',
    };
  })()`);
  const loupeMoveDist = Math.hypot(loupeAfter.cx - loupeBefore.cx, loupeAfter.cy - loupeBefore.cy);
  record(
    'Settings-Glass',
    'Optical loupe pointer drag updates transform & WebGL2 engine ready',
    loupeMoveDist >= 15 &&
      loupeAfter.opticalEngine === 'webgl2' &&
      loupeAfter.glReady === '1' &&
      loupeAfter.glErrors === '0',
    `delta=${Math.round(loupeMoveDist)}px, engine=${loupeAfter.opticalEngine}, glReady=${loupeAfter.glReady}, glErrors=${loupeAfter.glErrors}`,
  );

  const segDragBoxes = await cdp.evaluate(`(() => {
    const vividBtn = document.querySelector('[data-liquid-segment-slot="glass-surface-intensity"] button[data-segment-id="vivid"]');
    const balancedBtn = document.querySelector('[data-liquid-segment-slot="glass-surface-intensity"] button[data-segment-id="balanced"]');
    if (!vividBtn || !balancedBtn) throw new Error('未找到光感强度分段按钮');
    vividBtn.scrollIntoView({ block: 'center', behavior: 'instant' });
    const vr = vividBtn.getBoundingClientRect();
    const br = balancedBtn.getBoundingClientRect();
    return {
      startX: vr.left + vr.width * 0.5,
      startY: vr.top + vr.height * 0.5,
      endX: br.left + br.width * 0.5,
      endY: br.top + br.height * 0.5,
    };
  })()`);
  await waitFrames(cdp, 2);
  const segDragHook = await realDrag(
    cdp,
    segDragBoxes.startX,
    segDragBoxes.startY,
    segDragBoxes.endX,
    segDragBoxes.endY,
    { steps: 8, stepDelayMs: 18 },
  );
  const intensityAfterDrag = await cdp.evaluate('document.documentElement.dataset.glassIntensity');
  record(
    'Settings-Glass',
    'LiquidGlassSegment hold-and-drag switches active option smoothly',
    segDragHook.draggingSegments >= 1 && intensityAfterDrag === 'balanced',
    `midDragActive=${segDragHook.draggingSegments}, committed=${intensityAfterDrag}`,
  );

  const appearanceSeg = '[data-testid="appearance-mode-segment"]';
  await realClick(cdp, `${appearanceSeg} button[data-segment-id="system"]`, { waitMs: 120 });
  await realClick(cdp, 'button[data-theme-card-id="starlight-monitor"]', { waitMs: 120 });
  const systemKept = await cdp.evaluate(
    `document.querySelector('${appearanceSeg} button[data-segment-id="system"]')?.getAttribute('aria-checked')`,
  );
  record(
    'Settings-Theme',
    'Switching theme family preserves appearanceMode=system orthogonally',
    systemKept === 'true',
    `systemAriaChecked=${systemKept}`,
  );

  await realClick(cdp, `${appearanceSeg} button[data-segment-id="light"]`, { waitMs: 140 });
  const starlightLight = await readThemeState(cdp);
  record(
    'Settings-Theme',
    'starlight-monitor supports dedicated light palette (#f1f4f9) orthogonally',
    starlightLight.theme === 'starlight-monitor' &&
      starlightLight.scheme === 'light' &&
      starlightLight.bg === '#f1f4f9',
    JSON.stringify(starlightLight),
  );
  await realClick(cdp, `${appearanceSeg} button[data-segment-id="dark"]`, { waitMs: 140 });
  await realClick(cdp, 'button[data-theme-card-id="starlight-monitor"]', { waitMs: 140 });

  await realClick(cdp, '[data-testid="settings-subnav"] button[data-segment-id="general"]', {
    waitMs: 140,
  });
  const catSwitchSel =
    'button[role="switch"][aria-label*="设备连接"], button[role="switch"][aria-label*="Device"]';
  const catBefore = await cdp.evaluate(
    `document.querySelector(${JSON.stringify(catSwitchSel)})?.getAttribute('aria-checked')`,
  );
  await realClick(cdp, catSwitchSel, { waitMs: 90 });
  const catMid = await cdp.evaluate(
    `document.querySelector(${JSON.stringify(catSwitchSel)})?.getAttribute('aria-checked')`,
  );
  await realClick(cdp, catSwitchSel, { waitMs: 90 });
  const permBefore = await cdp.evaluate(
    `document.querySelector('[data-testid="notification-permission-badge"]')?.dataset.permission || ''`,
  );
  const clickAmberBtn = async () => {
    const pos = await cdp.evaluate(`(() => {
      const card = document.querySelector('[data-testid="notification-permission-badge"]')?.closest('section');
      const btn = card?.querySelector('button.bg-accent-amber');
      if (!btn) return null;
      btn.scrollIntoView({ block: 'center', behavior: 'instant' });
      const r = btn.getBoundingClientRect();
      return { x: r.left + r.width * 0.5, y: r.top + r.height * 0.5 };
    })()`);
    if (pos) await clickPoint(cdp, pos.x, pos.y, { waitMs: 160, frames: 3 });
  };
  await scrollToCenter(cdp, '[data-testid="notification-permission-badge"]');
  if (permBefore === 'prompt') await clickAmberBtn();
  await clickAmberBtn();
  await waitForSelector(cdp, '[data-testid="notification-feedback-banner"]', 5_000);
  const feedbackText = await cdp.evaluate(
    `(document.querySelector('[data-testid="notification-feedback-banner"]')?.textContent || '').trim()`,
  );
  const permAfter = await cdp.evaluate(
    `document.querySelector('[data-testid="notification-permission-badge"]')?.dataset.permission || ''`,
  );
  record(
    'Settings-Notify',
    'NotificationSettingsCard toggle & test notification structured feedback',
    catBefore !== catMid && permAfter === 'granted' && feedbackText.length > 0,
    `switch=${catBefore}->${catMid}, perm=${permBefore}->${permAfter}, feedback="${feedbackText.slice(0, 32)}"`,
  );

  await realClick(cdp, '[data-testid="settings-subnav"] button[data-segment-id="ai"]', {
    waitMs: 140,
  });
  const ollamaClicked = await clickButtonByText(cdp, 'section button', ['Ollama']);
  await waitFrames(cdp, 3);
  const hasUrlInput = await cdp.evaluate(`Boolean(document.querySelector('input[type="url"]'))`);
  const testClicked = await clickButtonByText(cdp, 'section button', [
    '测试连通性',
    '测试连接',
    'Test Connection',
  ]);
  await waitFrames(cdp, 8);
  const testBanner = await cdp.evaluate(`(() => {
    const hit = Array.from(document.querySelectorAll('[data-ui-primitive="status-banner"]')).find(
      (b) =>
        (b.textContent || '').includes('连通') ||
        (b.textContent || '').includes('连接') ||
        (b.textContent || '').includes('ms') ||
        (b.textContent || '').includes('Connected'),
    );
    return (hit?.textContent || '').trim();
  })()`);
  await clickButtonByText(cdp, 'section button', ['本地规则', 'Offline']);
  await waitFrames(cdp, 2);
  record(
    'Settings-AI',
    'AiSettingsCard preset switch & connectivity test pass cleanly',
    ollamaClicked && hasUrlInput && testClicked && testBanner.length > 0,
    `ollama=${ollamaClicked}, urlInput=${hasUrlInput}, banner="${testBanner.slice(0, 42)}"`,
  );

  await realClick(cdp, '[data-testid="settings-subnav"] button[data-segment-id="appearance"]', {
    waitMs: 160,
  });
  await scrollToCenter(cdp, '[data-testid="glass-optical-lab"]');
  const settingsDarkCheck = await readThemeState(cdp);
  record(
    'Settings-Theme',
    'Settings dark glass screenshot captured in starlight-monitor dark',
    settingsDarkCheck.theme === 'starlight-monitor' && settingsDarkCheck.scheme === 'dark',
    JSON.stringify({ theme: settingsDarkCheck.theme, scheme: settingsDarkCheck.scheme }),
  );
  await saveShot('04-settings-glass-dark-1220.png');

  await realClick(cdp, 'button[data-theme-card-id="sakura-sky"]', { waitMs: 160 });
  const sakuraDarkCheck = await readThemeState(cdp);
  record(
    'Settings-Theme',
    'sakura-sky dark variant renders deep twilight ink (#0e0c14)',
    sakuraDarkCheck.theme === 'sakura-sky' &&
      sakuraDarkCheck.scheme === 'dark' &&
      sakuraDarkCheck.bg === '#0e0c14',
    JSON.stringify(sakuraDarkCheck),
  );

  await realClick(cdp, `${appearanceSeg} button[data-segment-id="light"]`, { waitMs: 180 });
  const lightCheck = await readThemeState(cdp);
  record(
    'Settings-Theme',
    'Switch to sakura-sky light theme (#f2f2f7)',
    lightCheck.theme === 'sakura-sky' &&
      lightCheck.scheme === 'light' &&
      lightCheck.bg === '#f2f2f7',
    JSON.stringify(lightCheck),
  );
  await scrollToCenter(cdp, '[data-testid="glass-optical-lab"]');
  await saveShot('05-settings-glass-light-1220.png');

  await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 180 });
  await scrollMainToTop(cdp);
  await saveShot('02-console-light-1220.png');

  await realClick(cdp, 'button[data-nav-id="settings"]', { waitMs: 140 });
  await realClick(cdp, `${appearanceSeg} button[data-segment-id="dark"]`, { waitMs: 160 });
  await realClick(cdp, 'button[data-theme-card-id="starlight-monitor"]', { waitMs: 160 });
  const darkRestored = await readThemeState(cdp);
  record(
    'Settings-Theme',
    'Switch back to starlight-monitor dark theme (#0b0c10)',
    darkRestored.theme === 'starlight-monitor' &&
      darkRestored.scheme === 'dark' &&
      darkRestored.bg === '#0b0c10',
    JSON.stringify(darkRestored),
  );
}

export async function runFeaturePagesSuite({ cdp, record, saveShot }) {
  // 4.1 灯光与休眠
  await realClick(cdp, 'button[data-nav-id="light_sleep"]', { waitMs: 180 });
  await scrollMainToTop(cdp);
  const ledModesObserved = [];
  for (const ledMode of ['stock', 'custom_rgb', 'vu_rhythm']) {
    await clickSegment(cdp, 'led-mode-segment', ledMode, { waitMs: 120 });
    ledModesObserved.push(`${ledMode}=>${await getActiveSegmentId(cdp, 'led-mode-segment')}`);
  }
  await clickSegment(cdp, 'persistence-led_state', 'temporary', { waitMs: 100 });
  const persistTemp = await getActiveSegmentId(cdp, 'persistence-led_state');
  await clickSegment(cdp, 'persistence-led_state', 'persistent', { waitMs: 100 });
  const persistSaved = await getActiveSegmentId(cdp, 'persistence-led_state');
  record(
    'LightSleep',
    'LED mode (stock/custom_rgb/vu_rhythm) & PersistencePolicyControl toggle',
    ledModesObserved.join(',') === 'stock=>stock,custom_rgb=>custom_rgb,vu_rhythm=>vu_rhythm' &&
      persistTemp === 'temporary' &&
      persistSaved === 'persistent',
    `${ledModesObserved.join(', ')}; policy=${persistTemp}->${persistSaved}`,
  );
  await scrollMainToTop(cdp);
  await saveShot('06-lighting-vu-1220.png');

  // 4.2 固件升级
  await realClick(cdp, 'button[data-nav-id="firmware"]', { waitMs: 180 });
  await scrollMainToTop(cdp);
  const trackClicks = [];
  for (const track of ['v2-lite', 'v2-full', 'v2-debug']) {
    await cdp.evaluate(`(() => {
      const hit = Array.from(
        document.querySelectorAll('[data-liquid-segment-slot="firmware-target-tracks"] button[role="radio"]'),
      ).find((b) => (b.textContent || '').toLowerCase().includes(${JSON.stringify(track)}));
      hit?.click();
    })()`);
    await waitFrames(cdp, 3);
    const selectedTrack = await cdp.evaluate(
      `document.querySelector('[data-liquid-segment-slot="firmware-target-tracks"] button[aria-checked="true"]')?.textContent || ''`,
    );
    trackClicks.push(`${track}=>${selectedTrack.toLowerCase().includes(track) ? track : 'miss'}`);
  }
  await realClick(cdp, '[data-testid="firmware-source-mode"] button[data-segment-id="build"]', {
    waitMs: 120,
  });
  const hasOfflineBuilder = await cdp.evaluate(
    `Boolean(document.querySelector('[data-testid="firmware-offline-builder"]'))`,
  );
  await realClick(cdp, '[data-testid="firmware-source-mode"] button[data-segment-id="import"]', {
    waitMs: 100,
  });
  const fwInitialGating = await cdp.evaluate(`({
    step2Disabled: Boolean(document.querySelector('[data-testid="firmware-wizard-stepper"] button[data-wizard-step="2"]')?.disabled),
    step3Disabled: Boolean(document.querySelector('[data-testid="firmware-wizard-stepper"] button[data-wizard-step="3"]')?.disabled),
    nextStep2Disabled: Boolean(document.querySelector('[data-testid="firmware-next-step2-btn"]')?.disabled),
  })`);
  await realClick(cdp, '[data-testid="firmware-source-mode"] button[data-segment-id="auto"]', {
    waitMs: 100,
  });
  await realClick(cdp, '[data-testid="firmware-auto-prepare-btn"]', { waitMs: 180 });
  await waitForSelector(cdp, '[data-testid="firmware-auto-ready-card"]', 5_000);
  await realClick(cdp, '[data-testid="firmware-next-step2-btn"]', { waitMs: 120 });
  await waitForSelector(cdp, '[data-testid="firmware-step-2"]', 5_000);
  await waitForSelector(cdp, '[data-testid="firmware-next-step3-btn"]:not([disabled])', 5_000);
  const fwStep2AfterAutoPreflight = await cdp.evaluate(`({
    rerunLabel: (document.querySelector('[data-testid="firmware-run-preflight-btn"]')?.textContent || '').trim(),
    nextStep3Disabled: Boolean(document.querySelector('[data-testid="firmware-next-step3-btn"]')?.disabled),
  })`);
  await realClick(cdp, '[data-testid="firmware-next-step3-btn"]', { waitMs: 140 });
  const fwSafetyInitial = await cdp.evaluate(`(() => {
    const boxes = Array.from(document.querySelectorAll('section input[type="checkbox"]')).filter(
      (cb) => /^0[1-5]\\./.test((cb.closest('label')?.textContent || '').trim()),
    );
    return { count: boxes.length, checkedCount: boxes.filter((b) => b.checked).length };
  })()`);
  record(
    'Firmware',
    'Strict 3-step gating & auto precheck on entering Step 2',
    fwInitialGating.step2Disabled &&
      fwInitialGating.step3Disabled &&
      fwInitialGating.nextStep2Disabled &&
      fwStep2AfterAutoPreflight.rerunLabel === '重新预检' &&
      !fwStep2AfterAutoPreflight.nextStep3Disabled,
    `init=${JSON.stringify(fwInitialGating)}; step2=${JSON.stringify(fwStep2AfterAutoPreflight)}`,
  );
  record(
    'Firmware',
    'All 5 OTA safety checklist checkboxes default unchecked',
    fwSafetyInitial.count === 5 && fwSafetyInitial.checkedCount === 0,
    `count=${fwSafetyInitial.count}, checked=${fwSafetyInitial.checkedCount}`,
  );
  record(
    'Firmware',
    '3-step wizard track cards & offline build mode toggle',
    trackClicks.join(',') === 'v2-lite=>v2-lite,v2-full=>v2-full,v2-debug=>v2-debug' &&
      hasOfflineBuilder,
    `tracks=[${trackClicks.join(', ')}]; offlineBuilder=${hasOfflineBuilder}`,
  );
  await realClick(cdp, '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="1"]', {
    waitMs: 100,
  });
  await scrollMainToTop(cdp);
  await saveShot('07-firmware-1220.png');

  // 4.3 自动化与快捷键
  await realClick(cdp, 'button[data-nav-id="automation"]', { waitMs: 180 });
  await scrollMainToTop(cdp);
  const autoCheck = await cdp.evaluate(`(() => {
    const activePage =
      document.querySelector('[data-ui-primitive="page-container"]') ||
      document.querySelector('[data-testid="studio-main"]');
    const mainText = activePage?.textContent || '';
    return {
      hasDuplicateTrayMinimize: mainText.includes('关闭窗口最小化到托盘'),
      hasDuplicateLaunchAtLogin: mainText.includes('开机自动启动'),
      switchCount: Array.from(activePage?.querySelectorAll('button[role="switch"]') || []).length,
    };
  })()`);
  const triggerBtnOk = await cdp.evaluate(`(() => {
    const btn = document.querySelector('[data-testid="hotkey-trigger-btn"]');
    if (!btn) return false;
    btn.click();
    return true;
  })()`);
  await waitFrames(cdp, 3);
  await cdp.evaluate(`(() => {
    const activePage =
      document.querySelector('[data-ui-primitive="page-container"]') ||
      document.querySelector('[data-testid="studio-main"]');
    const input = activePage?.querySelector('input[type="text"]');
    if (input) {
      input.value = 'foobar2000';
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
  })()`);
  await waitFrames(cdp, 2);
  const simOk = await cdp.evaluate(`(() => {
    const btn = document.querySelector('[data-testid="scene-test-btn"]');
    if (!btn || btn.disabled) return false;
    btn.click();
    return true;
  })()`);
  await waitFrames(cdp, 4);
  record(
    'Automation',
    'No duplicate tray/autostart switches; hotkey & scene controls functional',
    !autoCheck.hasDuplicateTrayMinimize &&
      !autoCheck.hasDuplicateLaunchAtLogin &&
      autoCheck.switchCount >= 4 &&
      triggerBtnOk &&
      simOk,
    `dupTray=${autoCheck.hasDuplicateTrayMinimize}, dupAutostart=${autoCheck.hasDuplicateLaunchAtLogin}, switches=${autoCheck.switchCount}, trigger=${triggerBtnOk}, sim=${simOk}`,
  );
  await scrollMainToTop(cdp);
  await saveShot('08-automation-1220.png');

  // 4.4 工程调试台
  await realClick(cdp, 'button[data-nav-id="debug"]', { waitMs: 180 });
  await scrollMainToTop(cdp);
  const busFilters = [];
  for (const bus of ['0x58', '0x5C', 'all']) {
    await clickSegment(cdp, 'debug-bus-filter', bus, { waitMs: 100 });
    const rowCount = await cdp.evaluate(
      `document.querySelectorAll('[data-ui-primitive="page-container"] tbody tr').length`,
    );
    busFilters.push(`${bus}:${rowCount}`);
  }
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-debug')`);
  await waitFrames(cdp, 4);
  const targetBusSeq = [];
  for (const amp of ['0x5C', '0x58']) {
    await clickSegment(cdp, 'debug-i2c-target-bus', amp, { waitMs: 100 });
    targetBusSeq.push(`${amp}=>${await getActiveSegmentId(cdp, 'debug-i2c-target-bus')}`);
  }
  const logFilters = [];
  for (const lvl of ['INFO', 'I2C', 'USB', 'ALL']) {
    await clickSegment(cdp, 'debug-log-level-filter', lvl, { waitMs: 90 });
    logFilters.push(`${lvl}=>${await getActiveSegmentId(cdp, 'debug-log-level-filter')}`);
  }
  const kvRows = await cdp.evaluate(`(() => {
    const summary = document.querySelector('[data-testid="debug-kv-summary"]');
    if (!summary) throw new Error('未找到 debug-kv-summary');
    return Array.from(summary.querySelectorAll('[data-ui-primitive="key-value-row"]')).map((row) => {
      const valueEl = row.querySelector('[data-ui-kv-value]');
      const rects = valueEl ? valueEl.getClientRects() : [];
      const box = valueEl ? valueEl.getBoundingClientRect() : { height: 0 };
      return {
        value: (valueEl?.textContent || '').trim(),
        lineCount: rects.length,
        height: Math.round(box.height * 100) / 100,
      };
    });
  })()`);
  const kvSingleLineOk =
    kvRows.length >= 7 && kvRows.every((r) => r.lineCount === 1 && r.height <= 22);
  record(
    'Debug',
    'Bus filter, I2C amp target (0x58/0x5C), log tabs & single-line debug-kv-summary',
    targetBusSeq.join(',') === '0x5C=>0x5C,0x58=>0x58' &&
      logFilters.join(',') === 'INFO=>INFO,I2C=>I2C,USB=>USB,ALL=>ALL' &&
      kvSingleLineOk,
    `bus=[${busFilters.join(', ')}], amp=[${targetBusSeq.join(', ')}], kvRows=${kvRows.length} (singleLine=${kvSingleLineOk})`,
  );
  await scrollMainToTop(cdp);
  await saveShot('09-debug-1220.png');
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
  await waitFrames(cdp, 3);
}
