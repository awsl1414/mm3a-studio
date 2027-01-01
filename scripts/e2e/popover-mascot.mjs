/**
 * Suite 5、Suite 6 与 Suite 6.5：托盘浮窗（360×520）、透明桌宠（260×280）与移动端底栏（390×844）实操。
 */

import { delay } from '../lib/cdp-harness.mjs';
import {
  auditNoLowOpacityControls,
  captureImmediateScreenshot,
  clickSegment,
  getActiveSegmentId,
  MASCOT_VIEWPORT,
  navigateAndReady,
  realClick,
  setViewport,
  TRAY_VIEWPORT,
  waitForSelector,
  waitFrames,
} from './assertions.mjs';

export async function runPopoverMascotSuites({
  cdp,
  baseUrl,
  options,
  record,
  saveShot,
  screenshots,
}) {
  // Suite 5: 托盘浮窗 /tray.html（360×520）暗色 + 浅色双主题实操
  await setViewport(cdp, TRAY_VIEWPORT.width, TRAY_VIEWPORT.height, options.dpr);

  for (const trayCase of [
    { theme: 'starlight-monitor', shot: '10-tray-dark-360x520.png', label: 'Dark' },
    { theme: 'sakura-sky', shot: '11-tray-light-360x520.png', label: 'Light' },
  ]) {
    await navigateAndReady(
      cdp,
      `${baseUrl}/tray.html?theme=${trayCase.theme}&locale=zh-CN`,
      '[data-testid="tray-popover-card"]',
    );

    const inputSwitches = [];
    for (const src of ['Bluetooth', 'Usb', 'Aux', 'Optical', 'Coax', 'Usb']) {
      await clickSegment(cdp, 'tray-input-matrix', src, { waitMs: 85 });
      inputSwitches.push((await getActiveSegmentId(cdp, 'tray-input-matrix')) === src);
    }

    const eqBtns = await cdp.evaluate(`(() =>
      Array.from(document.querySelectorAll('[data-liquid-segment-slot="tray-eq-presets"] button[data-segment-id]')).map(
        (b) => b.dataset.segmentId,
      )
    )()`);
    let eqClickOk = eqBtns.length >= 4;
    for (const eqId of eqBtns.slice(0, 3)) {
      await clickSegment(cdp, 'tray-eq-presets', eqId, { waitMs: 85 });
      if ((await getActiveSegmentId(cdp, 'tray-eq-presets')) !== eqId) eqClickOk = false;
    }

    const modeInitial = await cdp.evaluate(`(() => {
      const range = document.querySelector('input[type="range"]');
      const relBar = document.querySelector('[data-testid="tray-relative-volume-bar"]');
      const toggle = document.querySelector('[data-testid="tray-volume-mode-toggle"]');
      return {
        hasSlider: Boolean(range),
        hasRelBar: Boolean(relBar),
        hasToggle: Boolean(toggle),
        volBefore: Number(range?.value ?? -1),
        maxVol: Number(range?.max ?? 0),
      };
    })()`);
    const volBefore = modeInitial.volBefore;

    // 切换至相对音量模式，校验滑块切换为进度条 + 步进按钮，并校验 +1 精确步进
    await cdp.evaluate(
      `document.querySelector('[data-testid="tray-volume-mode-toggle"]')?.click()`,
    );
    await waitFrames(cdp, 3);
    const modeRelative = await cdp.evaluate(`(() => {
      const range = document.querySelector('input[type="range"]');
      const relBar = document.querySelector('[data-testid="tray-relative-volume-bar"]');
      const stepUp = Array.from(document.querySelectorAll('button')).find(
        (b) => (b.textContent || '').trim() === '+1',
      );
      return {
        sliderHidden: !range,
        hasRelBar: Boolean(relBar),
        hasStepUp: Boolean(stepUp),
      };
    })()`);
    await cdp.evaluate(`(() => {
      const stepUp = Array.from(document.querySelectorAll('button')).find(
        (b) => (b.textContent || '').trim() === '+1',
      );
      stepUp?.click();
    })()`);
    await waitFrames(cdp, 3);
    const volAfter = await cdp.evaluate(
      `Number(document.querySelector('[data-testid="tray-relative-volume-bar"]')?.getAttribute('aria-valuenow') ?? -1)`,
    );

    // 切回绝对音量模式，校验滑块恢复且数值与相对步进一致
    await cdp.evaluate(
      `document.querySelector('[data-testid="tray-volume-mode-toggle"]')?.click()`,
    );
    await waitFrames(cdp, 3);
    const modeRestored = await cdp.evaluate(`(() => {
      const range = document.querySelector('input[type="range"]');
      const relBar = document.querySelector('[data-testid="tray-relative-volume-bar"]');
      return {
        hasSlider: Boolean(range),
        relBarHidden: !relBar,
        sliderVol: Number(range?.value ?? -1),
      };
    })()`);
    const expectedVolAfter = Math.min(modeInitial.maxVol || 100, volBefore + 1);
    const modeToggleOk =
      modeInitial.hasSlider &&
      !modeInitial.hasRelBar &&
      modeInitial.hasToggle &&
      modeRelative.sliderHidden &&
      modeRelative.hasRelBar &&
      modeRelative.hasStepUp &&
      modeRestored.hasSlider &&
      modeRestored.relBarHidden &&
      modeRestored.sliderVol === volAfter;

    // 在 100/100 满格极限字符串下校验读数保持单行不折行，随后恢复音量
    const readoutSingleLineAtMax = await (async () => {
      await cdp.evaluate(`(() => {
        const range = document.querySelector('input[type="range"]');
        if (!range) return;
        const maxVal = range.max || '100';
        range.value = maxVal;
        range.dispatchEvent(new Event('input', { bubbles: true }));
        range.dispatchEvent(new Event('change', { bubbles: true }));
      })()`);
      await waitFrames(cdp, 3);
      const check = await cdp.evaluate(`(() => {
        const readout = document.querySelector('[data-testid="tray-volume-readout"]');
        if (!readout) return { ok: false, text: '', height: -1 };
        const rect = readout.getBoundingClientRect();
        const text = (readout.textContent || '').replace(/\\s+/g, ' ').trim();
        return {
          ok: text.includes('100/100') && rect.height > 0 && rect.height <= 24,
          text,
          height: Math.round(rect.height * 100) / 100,
        };
      })()`);
      await cdp.evaluate(`((restoreVal) => {
        const range = document.querySelector('input[type="range"]');
        if (!range) return;
        range.value = String(restoreVal);
        range.dispatchEvent(new Event('input', { bubbles: true }));
        range.dispatchEvent(new Event('change', { bubbles: true }));
      })(${JSON.stringify(volAfter)})`);
      await waitFrames(cdp, 3);
      return check;
    })();

    const muteToggleOk = await (async () => {
      const clicked1 = await cdp.evaluate(`(() => {
        const btn =
          document.querySelector('[data-testid="tray-mute-btn"]') ||
          Array.from(document.querySelectorAll('button')).find(
            (b) =>
              (b.textContent || '').includes('主音量') ||
              (b.textContent || '').includes('Volume') ||
              (b.textContent || '').includes('Master') ||
              (b.textContent || '').includes('静音') ||
              (b.textContent || '').includes('Muted'),
          );
        if (!btn) return false;
        btn.click();
        return true;
      })()`);
      await waitFrames(cdp, 3);
      const isMuted = await cdp.evaluate(`(() => {
        const btn = document.querySelector('[data-testid="tray-mute-btn"]');
        const label = btn ? btn.textContent || '' : document.body.textContent || '';
        return label.includes('已静音') || label.includes('Muted');
      })()`);
      await cdp.evaluate(`(() => {
        const btn =
          document.querySelector('[data-testid="tray-mute-btn"]') ||
          Array.from(document.querySelectorAll('button')).find(
            (b) => (b.textContent || '').includes('已静音') || (b.textContent || '').includes('Muted'),
          );
        btn?.click();
      })()`);
      await waitFrames(cdp, 3);
      return clicked1 && isMuted;
    })();

    const trayAudit = await cdp.evaluate(`(() => {
      const card = document.querySelector('[data-testid="tray-popover-card"]');
      const r = card.getBoundingClientRect();
      const text = document.body.textContent || '';
      return {
        left: Math.round(r.left * 100) / 100,
        top: Math.round(r.top * 100) / 100,
        width: Math.round(r.width * 100) / 100,
        height: Math.round(r.height * 100) / 100,
        docScrollWidth: document.documentElement.scrollWidth,
        docClientWidth: document.documentElement.clientWidth,
        docScrollHeight: document.documentElement.scrollHeight,
        docClientHeight: document.documentElement.clientHeight,
        cardScrollWidth: card.scrollWidth,
        cardClientWidth: card.clientWidth,
        cardScrollHeight: card.scrollHeight,
        cardClientHeight: card.clientHeight,
        hasLateNightRow: text.includes('深夜伴听'),
        theme: document.documentElement.dataset.theme,
      };
    })()`);

    const trayLowOpacity = await auditNoLowOpacityControls(cdp);
    await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('offline')`);
    await waitFrames(cdp, 4);
    const trayOfflineLowOpacity = await auditNoLowOpacityControls(cdp);
    const trayOfflineControls = await cdp.evaluate(`(() => {
      const vol = document.querySelector('input[type="range"]');
      const inputs = Array.from(
        document.querySelectorAll('[data-liquid-segment-slot="tray-input-matrix"] button[role="radio"]'),
      );
      const eqRadios = Array.from(
        document.querySelectorAll('[data-liquid-segment-slot="tray-eq-presets"] button[role="radio"]'),
      );
      return {
        volAbsentOrDisabled: !vol || Boolean(vol.disabled),
        inputCount: inputs.length,
        allInputsDisabled: inputs.every((b) => Boolean(b.disabled)),
        allEqDisabled: eqRadios.length === 0 || eqRadios.every((b) => Boolean(b.disabled)),
      };
    })()`);
    await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
    await waitFrames(cdp, 4);

    const zeroGapFlush =
      trayAudit.left === 0 &&
      trayAudit.top === 0 &&
      trayAudit.width === TRAY_VIEWPORT.width &&
      trayAudit.height === TRAY_VIEWPORT.height;
    const zeroOverflow =
      trayAudit.docScrollWidth <= trayAudit.docClientWidth &&
      trayAudit.docScrollHeight <= trayAudit.docClientHeight &&
      trayAudit.cardScrollWidth <= trayAudit.cardClientWidth &&
      trayAudit.cardScrollHeight <= trayAudit.cardClientHeight;

    record(
      `Tray-${trayCase.label}`,
      '360x520 flush fit, zero overflow, mode toggle, exact +1 delta, 100/100 single-line readout, offline gate & contrast OK',
      zeroGapFlush &&
        zeroOverflow &&
        !trayAudit.hasLateNightRow &&
        inputSwitches.every(Boolean) &&
        eqClickOk &&
        modeToggleOk &&
        volAfter === expectedVolAfter &&
        readoutSingleLineAtMax.ok &&
        muteToggleOk &&
        trayOfflineControls.volAbsentOrDisabled &&
        trayOfflineControls.inputCount >= 5 &&
        trayOfflineControls.allInputsDisabled &&
        trayOfflineControls.allEqDisabled &&
        trayLowOpacity.length === 0 &&
        trayOfflineLowOpacity.length === 0,
      `rect=${trayAudit.left},${trayAudit.top} ${trayAudit.width}x${trayAudit.height}, overflow=${!zeroOverflow}, lateNight=${trayAudit.hasLateNightRow}, modeToggle=${modeToggleOk}, vol=${volBefore}->${volAfter} (expect ${expectedVolAfter}), readout100=${readoutSingleLineAtMax.ok}(${readoutSingleLineAtMax.height}px "${readoutSingleLineAtMax.text}"), mute=${muteToggleOk}, offlineGate=${trayOfflineControls.volAbsentOrDisabled}/${trayOfflineControls.allInputsDisabled}/${trayOfflineControls.allEqDisabled}, lowOpacity=${trayLowOpacity.length + trayOfflineLowOpacity.length}`,
    );

    await delay(320);
    await saveShot(trayCase.shot);
  }

  // Suite 6: 独立透明桌宠 /mascot.html（260×280）实操
  await setViewport(cdp, MASCOT_VIEWPORT.width, MASCOT_VIEWPORT.height, options.dpr);
  await navigateAndReady(
    cdp,
    `${baseUrl}/mascot.html?theme=starlight-monitor&locale=zh-CN`,
    '[data-testid="desktop-mascot-stage"]',
  );

  const mascotInit = await cdp.evaluate(`(() => {
    const stage = document.querySelector('[data-testid="desktop-mascot-stage"]');
    const r = stage.getBoundingClientRect();
    return {
      bodyBg: getComputedStyle(document.body).backgroundColor,
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
      docScrollHeight: document.documentElement.scrollHeight,
      docClientHeight: document.documentElement.clientHeight,
      stageWidth: Math.round(r.width),
      stageHeight: Math.round(r.height),
      hasCharHit: Boolean(document.querySelector('[data-mascot-hit="character"]')),
    };
  })()`);

  const mascotTransparentOk =
    mascotInit.bodyBg === 'rgba(0, 0, 0, 0)' || mascotInit.bodyBg === 'transparent';
  const mascotNoOverflow =
    mascotInit.docScrollWidth <= mascotInit.docClientWidth &&
    mascotInit.docScrollHeight <= mascotInit.docClientHeight;

  record(
    'Mascot-260x280',
    'Transparent background & zero overflow',
    mascotTransparentOk && mascotNoOverflow && mascotInit.hasCharHit,
    `bg=${mascotInit.bodyBg}, stage=${mascotInit.stageWidth}x${mascotInit.stageHeight}, doc=${mascotInit.docScrollWidth}/${mascotInit.docClientWidth}x${mascotInit.docScrollHeight}/${mascotInit.docClientHeight}`,
  );
  await saveShot('12-mascot-idle-260x280.png', { transparent: true });

  await realClick(cdp, '[data-mascot-hit="character"]', { button: 'left', waitMs: 360 });
  await waitForSelector(cdp, '[data-mascot-hit="bubble"]', 4_000);
  const bubbleInfo = await cdp.evaluate(`(() => {
    const el = document.querySelector('[data-mascot-hit="bubble"]');
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return {
      text: (el.textContent || '').trim(),
      insideViewport:
        r.left >= 0 && r.top >= 0 && r.right <= window.innerWidth && r.bottom <= window.innerHeight,
    };
  })()`);
  record(
    'Mascot-260x280',
    'Single click displays anime dialogue bubble cleanly inside stage',
    Boolean(bubbleInfo && bubbleInfo.text.length > 0 && bubbleInfo.insideViewport),
    bubbleInfo ? `text="${bubbleInfo.text.slice(0, 42)}"` : 'missing bubble',
  );
  await saveShot('12b-mascot-bubble-260x280.png', { transparent: true });

  await realClick(cdp, '[data-mascot-hit="character"]', { button: 'right', waitMs: 180 });
  await waitForSelector(cdp, '[data-mascot-hit="menu"]', 4_000);
  const menuInfo = await cdp.evaluate(`(() => {
    const menu = document.querySelector('[data-mascot-hit="menu"]');
    if (!menu) return null;
    const items = menu.querySelectorAll('[role="menuitem"]');
    const r = menu.getBoundingClientRect();
    return {
      itemCount: items.length,
      insideViewport:
        r.left >= 0 && r.top >= 0 && r.right <= window.innerWidth && r.bottom <= window.innerHeight,
    };
  })()`);
  const mascotMenuLowOpacity = await auditNoLowOpacityControls(cdp);
  record(
    'Mascot-260x280',
    'Right-click opens glass context menu inside stage with high contrast',
    Boolean(
      menuInfo &&
        menuInfo.itemCount >= 5 &&
        menuInfo.insideViewport &&
        mascotMenuLowOpacity.length === 0,
    ),
    menuInfo
      ? `items=${menuInfo.itemCount}, inBounds=${menuInfo.insideViewport}, lowOpacity=${mascotMenuLowOpacity.length}`
      : 'missing menu',
  );
  await saveShot('13-mascot-bubble-menu-260x280.png', { transparent: true });

  // Suite 6.5: 移动端 390×844 底栏拖拉中段 WebGL2 tabLens 折射、轨道内界钳位与越界整栏橡胶拉伸实拍
  await setViewport(cdp, 390, 844, 3, true);
  await navigateAndReady(
    cdp,
    `${baseUrl}/?mm3a_platform=ios_mobile&theme=sakura-sky&locale=zh-CN`,
    '[data-testid="mobile-shell"]',
  );
  await waitForSelector(
    cdp,
    '[data-liquid-segment-slot="mobile-bottom-dock"] button[data-segment-id="console"]',
    10_000,
  );
  await waitFrames(cdp, 4);

  const mobileDockBoxes = await cdp.evaluate(`(() => {
    const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
    const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
    const startBtn = track?.querySelector('button[data-segment-id="console"]');
    const endBtn = track?.querySelector('button[data-segment-id="device_hub"]');
    if (!nav || !track || !startBtn || !endBtn) return null;
    const nr = nav.getBoundingClientRect();
    const tr = track.getBoundingClientRect();
    const sr = startBtn.getBoundingClientRect();
    const er = endBtn.getBoundingClientRect();
    return {
      navLeft: nr.left,
      navRight: nr.right,
      navHeight: nr.height,
      trackHeight: tr.height,
      btnHeight: sr.height,
      startX: Math.round(sr.left + sr.width * 0.5),
      startY: Math.round(sr.top + sr.height * 0.5),
      endX: Math.round(er.left + er.width * 0.5),
      endY: Math.round(er.top + er.height * 0.5),
    };
  })()`);
  if (!mobileDockBoxes) {
    throw new Error('未找到移动端底栏 mobile-bottom-dock 按钮');
  }

  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: mobileDockBoxes.startX,
    y: mobileDockBoxes.startY,
    button: 'none',
    buttons: 0,
  });
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x: mobileDockBoxes.startX,
    y: mobileDockBoxes.startY,
    button: 'left',
    buttons: 1,
    clickCount: 1,
  });
  await delay(90);

  const mobileDragSamples = [];
  let mobileDockMidShotPath = null;
  const mobileDragSteps = 10;
  for (let s = 1; s <= mobileDragSteps; s += 1) {
    const t = s / mobileDragSteps;
    const x = Math.round(
      mobileDockBoxes.startX + (mobileDockBoxes.endX - mobileDockBoxes.startX) * t,
    );
    const y = Math.round(
      mobileDockBoxes.startY + (mobileDockBoxes.endY - mobileDockBoxes.startY) * t,
    );
    await cdp.send('Input.dispatchMouseEvent', {
      type: 'mouseMoved',
      x,
      y,
      button: 'left',
      buttons: 1,
    });
    await delay(20);
    const snap = await cdp.evaluate(`(() => {
      const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
      const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
      const canvas = document.querySelector('canvas[data-liquid-droplet-canvas="1"]');
      if (!track) return null;
      return {
        opticalEngine: track.dataset.opticalEngine || '',
        glActive: track.dataset.glActive || '0',
        dragging: track.dataset.dragging || '0',
        deformed: nav?.dataset.deformed || '0',
        dropletAlpha: Number(track.dataset.dropletAlpha || '0'),
        scaleX: Number(track.dataset.dropletScaleX || '1'),
        scaleY: Number(track.dataset.dropletScaleY || '1'),
        dispersionGain: Number(track.dataset.dispersionGain || '0'),
        jellyEnergy: Number(track.dataset.jellyEnergy || '0'),
        glErrors: Number(canvas?.dataset.glErrors || '0'),
      };
    })()`);
    if (snap) {
      mobileDragSamples.push({ step: s, ...snap });
      if (
        !mobileDockMidShotPath &&
        s >= 5 &&
        snap.opticalEngine === 'webgl2' &&
        snap.glActive === '1' &&
        snap.dropletAlpha > 0.5 &&
        snap.dispersionGain > 0.04 &&
        snap.dispersionGain <= 0.35
      ) {
        mobileDockMidShotPath = await captureImmediateScreenshot(
          cdp,
          options,
          '17-midflight-mobile-dock-drag.png',
        );
        if (mobileDockMidShotPath) screenshots.push('17-midflight-mobile-dock-drag.png');
      }
    }
  }

  // 先松手落位至 device_hub，再通过一次独立的越界橡胶过拉验证整栏 Apple 拉伸与回弹归零
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: mobileDockBoxes.endX,
    y: mobileDockBoxes.endY,
    button: 'left',
    buttons: 1,
  });
  await delay(60);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x: mobileDockBoxes.endX,
    y: mobileDockBoxes.endY,
    button: 'left',
    buttons: 0,
    clickCount: 1,
  });
  await delay(640);
  await waitFrames(cdp, 3);

  // 从当前激活项 device_hub 按住向右越界过拉，验证整栏橡胶形变并松手取消回弹归零
  const overDragX = Math.round(mobileDockBoxes.navRight + 72);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    x: mobileDockBoxes.endX,
    y: mobileDockBoxes.endY,
    button: 'left',
    buttons: 1,
    clickCount: 1,
  });
  await delay(60);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: overDragX,
    y: mobileDockBoxes.endY,
    button: 'left',
    buttons: 1,
  });
  await delay(100);
  const mobileOverDragDeformed = await cdp.evaluate(
    `document.querySelector('[data-testid="mobile-bottom-nav"]')?.dataset.deformed || '0'`,
  );
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: mobileDockBoxes.endX,
    y: mobileDockBoxes.endY,
    button: 'left',
    buttons: 1,
  });
  await delay(80);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseMoved',
    x: mobileDockBoxes.endX,
    y: mobileDockBoxes.endY,
    button: 'left',
    buttons: 1,
  });
  await delay(40);
  await cdp.send('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    x: mobileDockBoxes.endX,
    y: mobileDockBoxes.endY,
    button: 'left',
    buttons: 0,
    clickCount: 1,
  });
  await delay(640);
  await waitFrames(cdp, 3);

  const mobileDockSettled = await cdp.evaluate(`(() => {
    const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
    const track = document.querySelector('[data-liquid-segment-slot="mobile-bottom-dock"]');
    const canvas = document.querySelector('canvas[data-liquid-droplet-canvas="1"]');
    const activeBtn = track?.querySelector('button[data-active="1"]');
    return {
      opticalEngine: track?.dataset.opticalEngine || '',
      glActive: track?.dataset.glActive || '0',
      deformed: nav?.dataset.deformed || '0',
      dropletAlpha: Number(track?.dataset.dropletAlpha || '0'),
      glErrors: Number(canvas?.dataset.glErrors || '0'),
      activeId: activeBtn?.dataset.segmentId || '',
      docScrollWidth: document.documentElement.scrollWidth,
      docClientWidth: document.documentElement.clientWidth,
    };
  })()`);

  const mobileActiveSamples = mobileDragSamples.filter(
    (s) =>
      s.opticalEngine === 'webgl2' &&
      s.glActive === '1' &&
      s.dropletAlpha > 0.5 &&
      s.dispersionGain > 0.04 &&
      s.dispersionGain <= 0.35,
  );
  const mobileMaxScaleY = mobileDragSamples.reduce((acc, s) => Math.max(acc, s.scaleY), 1);
  const mobileMaxScaleX = mobileDragSamples.reduce((acc, s) => Math.max(acc, s.scaleX), 1);
  const mobileMaxDisp = mobileDragSamples.reduce((acc, s) => Math.max(acc, s.dispersionGain), 0);
  const mobileMaxAlpha = mobileDragSamples.reduce((acc, s) => Math.max(acc, s.dropletAlpha), 0);
  const mobileGlErrors = Math.max(
    mobileDockSettled.glErrors,
    mobileDragSamples.reduce((acc, s) => Math.max(acc, s.glErrors), 0),
  );
  const maxContainedScaleY =
    mobileDockBoxes.btnHeight > 0
      ? mobileDockBoxes.trackHeight / mobileDockBoxes.btnHeight + 0.02
      : 1.18;
  const mobileDockPassed =
    mobileActiveSamples.length >= 1 &&
    mobileMaxScaleY >= 1.04 &&
    mobileMaxScaleY <= maxContainedScaleY &&
    mobileMaxScaleX >= 1.04 &&
    mobileMaxDisp > 0.04 &&
    mobileMaxDisp <= 0.35 &&
    mobileOverDragDeformed === '1' &&
    mobileDockSettled.opticalEngine === 'webgl2' &&
    mobileDockSettled.glActive === '0' &&
    mobileDockSettled.deformed === '0' &&
    mobileDockSettled.dropletAlpha === 0 &&
    mobileDockSettled.activeId === 'device_hub' &&
    mobileDockSettled.docScrollWidth <= mobileDockSettled.docClientWidth &&
    mobileGlErrors === 0 &&
    (!options.saveScreenshots || Boolean(mobileDockMidShotPath));

  record(
    'Mobile-390x844',
    'Mobile bottom dock tabLens WebGL2 containment, rubber-band stretch & seamless settle',
    mobileDockPassed,
    `activeFrames=${mobileActiveSamples.length}, maxScale=${mobileMaxScaleX.toFixed(3)}x${mobileMaxScaleY.toFixed(3)} (cap<=${maxContainedScaleY.toFixed(2)}), maxDisp=${mobileMaxDisp.toFixed(3)}, maxAlpha=${mobileMaxAlpha.toFixed(3)}, overDrag=${mobileOverDragDeformed}, active=${mobileDockSettled.activeId}, settled=${mobileDockSettled.glActive}/${mobileDockSettled.deformed}/${mobileDockSettled.dropletAlpha}, overflow=${mobileDockSettled.docScrollWidth}/${mobileDockSettled.docClientWidth}, err=${mobileGlErrors}`,
  );
}
