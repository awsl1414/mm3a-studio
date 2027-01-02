/**
 * Suite 7（真实 CDP 触摸手势）：使用 `Input.dispatchTouchEvent`（非鼠标合成事件）
 * 在 `412×915` 与 `360×800`（DPR 2.75x，Android 移动端）验证：
 *   1. 从非激活底栏槽位 press-hold-scrub（含真实 ±9px 纵向拇指抖动）：
 *      WebGL2 / 透镜激活、零意外 pointercancel / 纵向滚动劫持、松手单次切换目标标签、
 *      零水平溢出，且底栏安全避让 `--android-safe-bottom` 底部手势区；
 *   2. 移动端 `StudioSlider`（44px 触控热区）真实触摸拖拽更新主音量数值与读数。
 */

import { delay } from '../lib/cdp-harness.mjs';
import { navigateAndReady, setViewport, waitForSelector, waitFrames } from './assertions.mjs';

const MOBILE_TOUCH_CASES = [
  {
    label: 'Android-412x915',
    width: 412,
    height: 915,
    dpr: 2.75,
    theme: 'sakura-sky',
    safeTopPx: 36,
    safeBottomPx: 24,
  },
  {
    label: 'Android-360x800',
    width: 360,
    height: 800,
    dpr: 2.75,
    theme: 'starlight-monitor',
    safeTopPx: 32,
    safeBottomPx: 24,
  },
];

async function dispatchTouch(cdp, type, points) {
  await cdp.send('Input.dispatchTouchEvent', {
    type,
    touchPoints: points.map((p, idx) => ({
      x: Math.round(p.x),
      y: Math.round(p.y),
      radiusX: p.radiusX ?? 14,
      radiusY: p.radiusY ?? 14,
      force: p.force ?? 0.72,
      id: p.id ?? idx + 1,
    })),
  });
}

async function touchTapPoint(cdp, x, y, waitMs = 140) {
  await dispatchTouch(cdp, 'touchStart', [{ x, y, id: 1 }]);
  await delay(35);
  await dispatchTouch(cdp, 'touchEnd', []);
  if (waitMs > 0) await delay(waitMs);
  await waitFrames(cdp, 4);
}

export async function runMobileTouchSuite({ cdp, baseUrl, record }) {
  try {
    await cdp.send('Emulation.setTouchEmulationEnabled', {
      enabled: true,
      maxTouchPoints: 5,
    });

    for (const tc of MOBILE_TOUCH_CASES) {
      await setViewport(cdp, tc.width, tc.height, tc.dpr, true);
      await navigateAndReady(
        cdp,
        `${baseUrl}/?mm3a_platform=android_mobile&theme=${tc.theme}&locale=zh-CN`,
        '[data-testid="mobile-shell"]',
      );
      await waitForSelector(
        cdp,
        '[data-liquid-segment-slot="mobile-bottom-dock"] button[data-segment-id="console"]',
        10_000,
      );
      await waitFrames(cdp, 4);

      // 注入 Android 原生 WindowInsets 安全区变量并校验底栏避让
      await cdp.evaluate(`(() => {
        document.documentElement.style.setProperty('--android-safe-top', '${tc.safeTopPx}px');
        document.documentElement.style.setProperty('--android-safe-bottom', '${tc.safeBottomPx}px');
      })()`);
      await waitFrames(cdp, 3);

      const layoutAudit = await cdp.evaluate(`(() => {
        const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
        const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
        const main = document.querySelector('[data-testid="mobile-shell-main"]');
        const activeBtn = track?.querySelector('button[data-active="1"]');
        const startBtn = track?.querySelector('button[data-segment-id="eq_community"]');
        const endBtn = track?.querySelector('button[data-segment-id="settings"]');
        if (!nav || !track || !main || !activeBtn || !startBtn || !endBtn) return null;
        const nr = nav.getBoundingClientRect();
        const sr = startBtn.getBoundingClientRect();
        const er = endBtn.getBoundingClientRect();
        return {
          initialActive: activeBtn.dataset.segmentId || '',
          navBottomGapPx: Math.round((window.innerHeight - nr.bottom) * 100) / 100,
          navTop: Math.round(nr.top * 100) / 100,
          navLeft: Math.round(nr.left * 100) / 100,
          navRight: Math.round(nr.right * 100) / 100,
          touchAction: getComputedStyle(track).touchAction,
          docScrollWidth: document.documentElement.scrollWidth,
          docClientWidth: document.documentElement.clientWidth,
          mainScrollTop: main.scrollTop,
          startX: sr.left + sr.width * 0.5,
          startY: sr.top + sr.height * 0.5,
          endX: er.left + er.width * 0.5,
          endY: er.top + er.height * 0.5,
        };
      })()`);

      if (!layoutAudit) {
        record(
          tc.label,
          'MobileBottomDock real touch press-hold-scrub from inactive tab',
          false,
          '未找到移动端底栏或标签按钮',
        );
        continue;
      }

      // 挂接真实触摸事件遥测：捕获意外 pointercancel 与 contextmenu
      await cdp.evaluate(`(() => {
        const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
        const main = document.querySelector('[data-testid="mobile-shell-main"]');
        window.__mm3aTouchTelemetry = {
          pointerCancelCount: 0,
          unblockedContextMenuCount: 0,
          mainScrollDelta: 0,
          initialScrollTop: main ? main.scrollTop : 0,
        };
        const onCancel = () => {
          window.__mm3aTouchTelemetry.pointerCancelCount += 1;
        };
        const onCtx = (e) => {
          if (!e.defaultPrevented) {
            window.__mm3aTouchTelemetry.unblockedContextMenuCount += 1;
          }
        };
        const onScroll = () => {
          if (main) {
            window.__mm3aTouchTelemetry.mainScrollDelta = Math.max(
              window.__mm3aTouchTelemetry.mainScrollDelta,
              Math.abs(main.scrollTop - window.__mm3aTouchTelemetry.initialScrollTop),
            );
          }
        };
        nav?.addEventListener('pointercancel', onCancel);
        nav?.addEventListener('contextmenu', onCtx);
        main?.addEventListener('scroll', onScroll, { passive: true });
        window.__mm3aTouchCleanup = () => {
          nav?.removeEventListener('pointercancel', onCancel);
          nav?.removeEventListener('contextmenu', onCtx);
          main?.removeEventListener('scroll', onScroll);
        };
      })()`);

      // 从非激活项 eq_community 发起真实 touchStart 并按住 260ms，校验透镜激活
      await dispatchTouch(cdp, 'touchStart', [{ x: layoutAudit.startX, y: layoutAudit.startY }]);
      await delay(260);
      await waitFrames(cdp, 2);

      const holdState = await cdp.evaluate(`(() => {
        const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
        const thumb = track?.querySelector('.lg-seg-thumb');
        const canvas = track?.querySelector('canvas[data-liquid-droplet-canvas="1"]');
        const previewBtn = track?.querySelector('button[data-preview="1"]');
        return {
          opticalEngine: track?.dataset.opticalEngine || '',
          glActive: track?.dataset.glActive || '0',
          dropletAlpha: Number(track?.dataset.dropletAlpha || '0'),
          thumbActiveClass: Boolean(thumb?.classList.contains('lg-seg-thumb-active')),
          previewId: previewBtn?.dataset.segmentId || '',
          glErrors: Number(canvas?.dataset.glErrors || '0'),
          pointerCancelCount: window.__mm3aTouchTelemetry?.pointerCancelCount ?? 0,
        };
      })()`);

      // 叠加真实 ±9px 纵向拇指微抖，从 eq_community 水平滑移至 settings
      const scrubSamples = [];
      const steps = 12;
      for (let s = 1; s <= steps; s += 1) {
        const t = s / steps;
        const x = layoutAudit.startX + (layoutAudit.endX - layoutAudit.startX) * t;
        const wobbleY = Math.sin(t * Math.PI * 2) * 9;
        const y = layoutAudit.startY + wobbleY;
        await dispatchTouch(cdp, 'touchMove', [{ x, y }]);
        await delay(22);
        const snap = await cdp.evaluate(`(() => {
          const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
          const canvas = track?.querySelector('canvas[data-liquid-droplet-canvas="1"]');
          return {
            glActive: track?.dataset.glActive || '0',
            dragging: track?.dataset.dragging || '0',
            dropletAlpha: Number(track?.dataset.dropletAlpha || '0'),
            glErrors: Number(canvas?.dataset.glErrors || '0'),
          };
        })()`);
        if (snap) scrubSamples.push(snap);
      }

      await dispatchTouch(cdp, 'touchEnd', []);
      await delay(560);
      await waitFrames(cdp, 4);

      const postScrub = await cdp.evaluate(`(() => {
        window.__mm3aTouchCleanup?.();
        delete window.__mm3aTouchCleanup;
        const telemetry = window.__mm3aTouchTelemetry || {};
        delete window.__mm3aTouchTelemetry;
        const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
        const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
        const canvas = track?.querySelector('canvas[data-liquid-droplet-canvas="1"]');
        const activeBtn = track?.querySelector('button[data-active="1"]');
        return {
          activeId: activeBtn?.dataset.segmentId || '',
          glActive: track?.dataset.glActive || '0',
          deformed: nav?.dataset.deformed || '0',
          glErrors: Number(canvas?.dataset.glErrors || '0'),
          docScrollWidth: document.documentElement.scrollWidth,
          docClientWidth: document.documentElement.clientWidth,
          pointerCancelCount: telemetry.pointerCancelCount ?? 0,
          unblockedContextMenuCount: telemetry.unblockedContextMenuCount ?? 0,
          mainScrollDelta: telemetry.mainScrollDelta ?? 0,
        };
      })()`);

      const lensActivated =
        holdState.glActive === '1' ||
        holdState.dropletAlpha > 0.2 ||
        holdState.thumbActiveClass ||
        scrubSamples.some((s) => s.glActive === '1' || s.dragging === '1');
      const maxGlErrors = Math.max(
        holdState.glErrors,
        postScrub.glErrors,
        scrubSamples.reduce((acc, s) => Math.max(acc, s.glErrors), 0),
      );
      const safeBottomCleared = layoutAudit.navBottomGapPx >= tc.safeBottomPx + 6;
      const zeroOverflow =
        layoutAudit.docScrollWidth <= layoutAudit.docClientWidth &&
        postScrub.docScrollWidth <= postScrub.docClientWidth;

      record(
        tc.label,
        'Real CDP touch press-hold-scrub from inactive tab (lens active, no scroll cancel, safe-area clear)',
        layoutAudit.initialActive === 'console' &&
          layoutAudit.touchAction === 'none' &&
          safeBottomCleared &&
          zeroOverflow &&
          lensActivated &&
          postScrub.activeId === 'settings' &&
          postScrub.glActive === '0' &&
          postScrub.deformed === '0' &&
          postScrub.pointerCancelCount === 0 &&
          postScrub.unblockedContextMenuCount === 0 &&
          postScrub.mainScrollDelta <= 1 &&
          maxGlErrors === 0,
        `init=${layoutAudit.initialActive}->${postScrub.activeId}, holdGl=${holdState.glActive}/alpha=${holdState.dropletAlpha.toFixed(2)}/thumbActive=${holdState.thumbActiveClass}, bottomGap=${layoutAudit.navBottomGapPx}px (safe=${tc.safeBottomPx}px), cancel=${postScrub.pointerCancelCount}, ctx=${postScrub.unblockedContextMenuCount}, scrollDelta=${postScrub.mainScrollDelta}px, overflow=${postScrub.docScrollWidth}/${postScrub.docClientWidth}, glErr=${maxGlErrors}`,
      );

      // 通过真实触摸点按切回主控台，测试 StudioSlider（44px 触控热区）真实触摸拖拽
      const consoleTabCenter = await cdp.evaluate(`(() => {
        const btn = document.querySelector(
          '[data-liquid-segment-slot="mobile-bottom-dock"] button[data-segment-id="console"]',
        );
        if (!btn) return null;
        const r = btn.getBoundingClientRect();
        return { x: r.left + r.width * 0.5, y: r.top + r.height * 0.5 };
      })()`);
      if (consoleTabCenter) {
        await touchTapPoint(cdp, consoleTabCenter.x, consoleTabCenter.y, 260);
      }

      const sliderSetup = await cdp.evaluate(`(() => {
        const host = document.querySelector('[data-ui-primitive="studio-slider"]');
        const input = host?.querySelector('input[type="range"]');
        if (!host || !input) return null;
        input.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
        const r = input.getBoundingClientRect();
        const readout = document.querySelector('[data-testid="console-volume-primary"]');
        return {
          left: r.left,
          top: r.top,
          width: r.width,
          height: Math.round(r.height * 100) / 100,
          touchAction: getComputedStyle(input).touchAction,
          valueBefore: Number(input.value),
          min: Number(input.min || '0'),
          max: Number(input.max || '100'),
          readoutBefore: (readout?.textContent || '').trim(),
        };
      })()`);

      if (!sliderSetup) {
        record(
          tc.label,
          'Mobile StudioSlider (44px hit box) real CDP touch drag updates volume',
          false,
          '未找到主控台 StudioSlider',
        );
        continue;
      }

      // 故意偏移至 44px 热区上缘内侧（top + 10px）起手触摸拖拽，真实检验 44px 热区有效
      const currentRatio =
        sliderSetup.max > sliderSetup.min
          ? (sliderSetup.valueBefore - sliderSetup.min) / (sliderSetup.max - sliderSetup.min)
          : 0.5;
      const targetRatio = currentRatio > 0.55 ? 0.25 : 0.8;
      const startX =
        sliderSetup.left + sliderSetup.width * Math.max(0.08, Math.min(0.92, currentRatio));
      const endX = sliderSetup.left + sliderSetup.width * targetRatio;
      const touchY = sliderSetup.top + Math.min(12, sliderSetup.height * 0.3);

      await dispatchTouch(cdp, 'touchStart', [{ x: startX, y: touchY }]);
      await delay(40);
      for (let s = 1; s <= 8; s += 1) {
        const t = s / 8;
        await dispatchTouch(cdp, 'touchMove', [{ x: startX + (endX - startX) * t, y: touchY }]);
        await delay(20);
      }
      await dispatchTouch(cdp, 'touchEnd', []);
      await delay(180);
      await waitFrames(cdp, 4);

      const sliderAfter = await cdp.evaluate(`(() => {
        const host = document.querySelector('[data-ui-primitive="studio-slider"]');
        const input = host?.querySelector('input[type="range"]');
        const readout = document.querySelector('[data-testid="console-volume-primary"]');
        return {
          valueAfter: Number(input?.value ?? NaN),
          draggingAfter: host?.dataset.dragging || '',
          readoutAfter: (readout?.textContent || '').trim(),
          docScrollWidth: document.documentElement.scrollWidth,
          docClientWidth: document.documentElement.clientWidth,
        };
      })()`);

      const delta = Math.abs(sliderAfter.valueAfter - sliderSetup.valueBefore);
      record(
        tc.label,
        'Mobile StudioSlider (44px hit box) real CDP touch drag updates volume',
        sliderSetup.height >= 44 &&
          sliderSetup.touchAction === 'none' &&
          Number.isFinite(sliderAfter.valueAfter) &&
          delta >= 10 &&
          sliderAfter.readoutAfter !== sliderSetup.readoutBefore &&
          sliderAfter.draggingAfter === 'false' &&
          sliderAfter.docScrollWidth <= sliderAfter.docClientWidth,
        `hitBoxH=${sliderSetup.height}px, touchAction=${sliderSetup.touchAction}, vol=${sliderSetup.valueBefore}->${sliderAfter.valueAfter} (Δ=${delta}), readout="${sliderSetup.readoutBefore}"->"${sliderAfter.readoutAfter}", dragging=${sliderAfter.draggingAfter}`,
      );
    }
  } finally {
    await cdp
      .send('Emulation.setTouchEmulationEnabled', {
        enabled: false,
        maxTouchPoints: 1,
      })
      .catch(() => {});
  }
}
