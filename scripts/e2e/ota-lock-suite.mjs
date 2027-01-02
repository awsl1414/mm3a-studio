/**
 * Suite 8（跨功能 OTA 升级锁定与裸分段几何防回归）：
 * 在桌面端（1220×780）与移动端（360×800 Android）的浅色 / 暗色双主题下进入活跃 OTA `streaming` 态，
 * 校验：
 *   1. 侧边栏与 MobileBottomDock 裸分段（`lg-seg-bare`）计算样式保持透明无外框畸变，
 *      且激活指示丸（`.lg-seg-thumb`）真实包围盒与圆角保持药丸几何（无椭圆/方框挤压）；
 *   2. OTA 期间点击侧边栏各标签与移动端底栏各标签均无法逃离固件视图，且零硬件写入 IPC 泄漏；
 *   3. 触发受阻导航 / 托盘浮窗（`/tray.html`）时呈现明确用户反馈（锁定横幅 / Toast），
 *      且不误闪 `需 v2-lite` / `需 v2-full` 假能力徽章。
 */

import { delay } from '../lib/cdp-harness.mjs';
import {
  DESKTOP_VIEWPORT,
  navigateAndReady,
  realClick,
  setViewport,
  TRAY_VIEWPORT,
  waitForSelector,
  waitFrames,
} from './assertions.mjs';

const OTA_THEMES = [
  { id: 'starlight-monitor', label: 'Dark' },
  { id: 'sakura-sky', label: 'Light' },
];

const WRITE_IPC_METHODS = new Set([
  'setMasterVolume',
  'setMuted',
  'toggleMute',
  'setInputSource',
  'applyPeqBands',
  'setLedState',
  'updateSleep',
  'setBtGameMode',
  'setLdacEnabled',
  'setMultipointLabs',
  'setUsbKeepalive',
  'btEnterPairing',
  'btClearPdl',
]);

async function auditBareSegmentGeometry(cdp, slotNames) {
  return cdp.evaluate(`((slots) => {
    const reports = [];
    for (const slot of slots) {
      const track = document.querySelector('[data-liquid-segment-slot="' + slot + '"]');
      if (!track) {
        reports.push({ slot, missing: true });
        continue;
      }
      const ts = getComputedStyle(track);
      const isBare = track.classList.contains('lg-seg-bare');
      const isDisabled = track.classList.contains('lg-seg-disabled');
      const bgTransparent =
        ts.backgroundColor === 'rgba(0, 0, 0, 0)' || ts.backgroundColor === 'transparent';
      const borderTransparent =
        ts.borderTopColor === 'rgba(0, 0, 0, 0)' ||
        ts.borderTopColor === 'transparent' ||
        Number.parseFloat(ts.borderTopWidth) === 0;
      const noShadow = ts.boxShadow === 'none';

      const activeBtn = track.querySelector('button[data-active="1"]');
      const thumb = track.querySelector('.lg-seg-thumb');
      let thumbGeomOk = true;
      let thumbInfo = null;
      if (activeBtn && thumb) {
        const ar = activeBtn.getBoundingClientRect();
        const tr = thumb.getBoundingClientRect();
        const ths = getComputedStyle(thumb);
        const radiusPx = Number.parseFloat(ths.borderTopLeftRadius) || 0;
        const widthDelta = Math.round(Math.abs(tr.width - ar.width) * 100) / 100;
        const heightDelta = Math.round(Math.abs(tr.height - ar.height) * 100) / 100;
        const minPillRadius = Math.max(12, tr.height * 0.5 - 1.5);
        const aspectBtn = ar.height > 0 ? ar.width / ar.height : 0;
        const aspectThumb = tr.height > 0 ? tr.width / tr.height : 0;
        const aspectDelta = Math.round(Math.abs(aspectThumb - aspectBtn) * 1000) / 1000;
        thumbGeomOk =
          tr.width > 20 &&
          tr.height > 20 &&
          widthDelta <= 1.5 &&
          heightDelta <= 1.5 &&
          aspectDelta <= 0.12 &&
          radiusPx >= minPillRadius;
        thumbInfo = {
          width: Math.round(tr.width * 10) / 10,
          height: Math.round(tr.height * 10) / 10,
          widthDelta,
          heightDelta,
          aspectDelta,
          radiusPx: Math.round(radiusPx * 10) / 10,
          minPillRadius: Math.round(minPillRadius * 10) / 10,
        };
      }

      reports.push({
        slot,
        missing: false,
        isBare,
        isDisabled,
        bgTransparent,
        borderTransparent,
        noShadow,
        bg: ts.backgroundColor,
        borderColor: ts.borderTopColor,
        boxShadow: ts.boxShadow,
        thumbGeomOk,
        thumbInfo,
      });
    }
    return reports;
  })(${JSON.stringify(slotNames)})`);
}

async function waitForSegmentSpringSettled(cdp, slotName, timeoutMs = 1_500) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const settled = await cdp.evaluate(`(() => {
      const track = document.querySelector('[data-liquid-segment-slot=${JSON.stringify(slotName)}]');
      if (!track) return false;
      const thumb = track.querySelector('.lg-seg-thumb');
      if (!thumb) return true;
      const glActive = track.getAttribute('data-gl-active') === '1';
      const glCovering = track.getAttribute('data-gl-covering') === '1';
      const transform = thumb.style.transform || '';
      const scaling = transform.includes('scale(');
      return !glActive && !glCovering && !scaling;
    })()`);
    if (settled) {
      await waitFrames(cdp, 2);
      return;
    }
    await delay(50);
  }
}

export async function runOtaLockGeometrySuite({ cdp, baseUrl, options, record }) {
  // 1) 桌面端 Light / Dark 双主题 OTA 锁定、裸分段几何与导航防逃逸
  await setViewport(cdp, DESKTOP_VIEWPORT.width, DESKTOP_VIEWPORT.height, options.dpr, false);

  for (const theme of OTA_THEMES) {
    await navigateAndReady(
      cdp,
      `${baseUrl}/?theme=${theme.id}&locale=zh-CN&view=firmware&scenario=ota-streaming`,
      '[data-testid="studio-sidebar"]',
    );
    await waitFrames(cdp, 6);

    const bareReports = await auditBareSegmentGeometry(cdp, [
      'main-nav-listen',
      'main-nav-system',
      'main-nav-debug',
    ]);
    const bareGeometryOk =
      bareReports.length === 3 &&
      bareReports.every(
        (r) =>
          !r.missing &&
          r.isBare &&
          r.isDisabled &&
          r.bgTransparent &&
          r.borderTransparent &&
          r.noShadow &&
          r.thumbGeomOk,
      );

    record(
      `OTA-Desktop-${theme.label}`,
      'Sidebar bare-segment geometry has zero disabled box distortion during active OTA',
      bareGeometryOk,
      bareReports
        .map(
          (r) =>
            `${r.slot}:bg=${r.bgTransparent}/bd=${r.borderTransparent}/sh=${r.noShadow}/thumb=${r.thumbGeomOk}${r.thumbInfo ? `(${r.thumbInfo.width}x${r.thumbInfo.height},r=${r.thumbInfo.radiusPx})` : ''}`,
        )
        .join(' | '),
    );

    // 清空 trace 后尝试点击其它侧边栏页面，验证不可逃离 firmware 且零硬件写入
    await cdp.evaluate(`window.__MM3A_DEV__.clearTrace()`);
    const escapedTargets = [];
    for (const targetNav of [
      'console',
      'eq_community',
      'light_sleep',
      'automation',
      'settings',
      'debug',
    ]) {
      await realClick(cdp, `button[data-nav-id="${targetNav}"]`, { waitMs: 70 });
      const activeSection = await cdp.evaluate(
        `window.__MM3A_DEV__?.getState?.()?.device?.activeSection || ''`,
      );
      if (activeSection !== 'firmware') {
        escapedTargets.push(`${targetNav}->${activeSection}`);
      }
    }

    // 尝试通过快捷键触发受阻动作，检验不泄漏写入 IPC
    await cdp.evaluate(`(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', ctrlKey: true, altKey: true, bubbles: true }));
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'm', ctrlKey: true, altKey: true, bubbles: true }));
    })()`);
    await waitFrames(cdp, 3);

    const desktopLockAudit = await cdp.evaluate(`(() => {
      const state = window.__MM3A_DEV__?.getState?.();
      const trace = window.__MM3A_DEV__?.getTrace?.() || [];
      const activeNav = document.querySelector(
        '[data-testid="studio-sidebar"] button[data-nav-id][data-active="1"]',
      );
      const sidebarBtns = Array.from(
        document.querySelectorAll('[data-testid="studio-sidebar"] button[data-nav-id]'),
      );
      const otaText = (document.querySelector('[data-testid="studio-main"]')?.textContent || '').trim();
      return {
        activeSection: state?.device?.activeSection || '',
        otaPhase: state?.device?.snapshot?.ota?.phase || '',
        activeNavId: activeNav?.dataset.navId || '',
        allSidebarDisabled: sidebarBtns.length >= 6 && sidebarBtns.every((b) => Boolean(b.disabled)),
        hasOtaProgressVisible: otaText.includes('837') || otaText.includes('升级') || otaText.includes('OTA'),
        traceMethods: trace.map((t) => t.method),
      };
    })()`);

    const leakedWrites = desktopLockAudit.traceMethods.filter((m) => WRITE_IPC_METHODS.has(m));
    record(
      `OTA-Desktop-${theme.label}`,
      'Clicking sidebar tabs during active OTA cannot escape firmware view (0 leaked writes)',
      escapedTargets.length === 0 &&
        desktopLockAudit.activeSection === 'firmware' &&
        desktopLockAudit.activeNavId === 'firmware' &&
        desktopLockAudit.otaPhase === 'streaming' &&
        desktopLockAudit.allSidebarDisabled &&
        desktopLockAudit.hasOtaProgressVisible &&
        leakedWrites.length === 0,
      `section=${desktopLockAudit.activeSection}, phase=${desktopLockAudit.otaPhase}, allDisabled=${desktopLockAudit.allSidebarDisabled}, escaped=[${escapedTargets.join(',')}], leakedWrites=[${leakedWrites.join(',')}]`,
    );
  }

  // 2) 移动端（360×800 Android）Light / Dark 双主题 OTA 锁定、底栏几何、防逃逸与明确反馈
  await setViewport(cdp, 360, 800, 2.75, true);

  for (const theme of OTA_THEMES) {
    await navigateAndReady(
      cdp,
      `${baseUrl}/?mm3a_platform=android_mobile&theme=${theme.id}&locale=zh-CN&view=firmware&scenario=ota-streaming`,
      '[data-testid="mobile-shell"]',
    );
    await waitForSelector(cdp, '[data-testid="mobile-bottom-nav-lock-banner"]', 8_000);
    await waitForSegmentSpringSettled(cdp, 'mobile-bottom-dock', 1_500);
    await waitFrames(cdp, 3);

    const mobileBare = await auditBareSegmentGeometry(cdp, ['mobile-bottom-dock']);
    const mobileShellAudit = await cdp.evaluate(`(() => {
      const shell = document.querySelector('[data-testid="mobile-shell"]');
      const nav = document.querySelector('[data-testid="mobile-bottom-nav"]');
      const banner = document.querySelector('[data-testid="mobile-bottom-nav-lock-banner"]');
      const content = document.querySelector('.mobile-shell-content');
      const br = banner?.getBoundingClientRect();
      return {
        dockLockedAttr: shell?.dataset.dockLocked || '0',
        navLockedAttr: nav?.dataset.locked || '0',
        bannerText: (banner?.textContent || '').trim(),
        bannerVisible: Boolean(br && br.width > 40 && br.height > 14 && br.left >= 0 && br.right <= window.innerWidth),
        contentPaddingBottom: content ? Math.round(Number.parseFloat(getComputedStyle(content).paddingBottom) || 0) : 0,
        docScrollWidth: document.documentElement.scrollWidth,
        docClientWidth: document.documentElement.clientWidth,
      };
    })()`);

    const dockReport = mobileBare[0];
    const mobileGeomOk =
      Boolean(dockReport) &&
      !dockReport.missing &&
      dockReport.isBare &&
      dockReport.isDisabled &&
      dockReport.bgTransparent &&
      dockReport.borderTransparent &&
      dockReport.noShadow &&
      dockReport.thumbGeomOk &&
      mobileShellAudit.dockLockedAttr === '1' &&
      mobileShellAudit.navLockedAttr === '1' &&
      mobileShellAudit.bannerVisible &&
      mobileShellAudit.bannerText.length > 0 &&
      mobileShellAudit.contentPaddingBottom >= 140 &&
      mobileShellAudit.docScrollWidth <= mobileShellAudit.docClientWidth;

    record(
      `OTA-Mobile-${theme.label}`,
      'MobileBottomDock bare-segment geometry, lock banner & bottom clearance during OTA',
      mobileGeomOk,
      `bare=${dockReport?.bgTransparent}/${dockReport?.borderTransparent}/${dockReport?.noShadow}, thumb=${dockReport?.thumbGeomOk}${dockReport?.thumbInfo ? `(${dockReport.thumbInfo.width}x${dockReport.thumbInfo.height},r=${dockReport.thumbInfo.radiusPx})` : ''}, banner="${mobileShellAudit.bannerText.slice(0, 28)}", padB=${mobileShellAudit.contentPaddingBottom}px, overflow=${mobileShellAudit.docScrollWidth}/${mobileShellAudit.docClientWidth}`,
    );

    // 点击底栏非当前标签（console / eq_community / settings），验证不逃逸且弹出锁定 Toast 反馈
    await cdp.evaluate(`window.__MM3A_DEV__.clearTrace()`);
    const escapedMobile = [];
    for (const tabId of ['console', 'eq_community', 'settings']) {
      await realClick(
        cdp,
        `[data-liquid-segment-slot="mobile-bottom-dock"] button[data-segment-id="${tabId}"]`,
        { waitMs: 90 },
      );
      const sec = await cdp.evaluate(
        `window.__MM3A_DEV__?.getState?.()?.device?.activeSection || ''`,
      );
      if (sec !== 'firmware') escapedMobile.push(`${tabId}->${sec}`);
    }
    await delay(120);
    await waitFrames(cdp, 3);

    const mobileFeedback = await cdp.evaluate(`(() => {
      const toastStack = document.querySelector('[data-testid="studio-toast-stack"]');
      const activeDock = document.querySelector(
        '[data-liquid-segment-slot="mobile-bottom-dock"] button[data-active="1"]',
      );
      const trace = window.__MM3A_DEV__?.getTrace?.() || [];
      return {
        toastText: (toastStack?.textContent || '').trim(),
        activeDockTab: activeDock?.dataset.segmentId || '',
        activeSection: window.__MM3A_DEV__?.getState?.()?.device?.activeSection || '',
        traceMethods: trace.map((t) => t.method),
      };
    })()`);
    const mobileLeakedWrites = mobileFeedback.traceMethods.filter((m) => WRITE_IPC_METHODS.has(m));

    record(
      `OTA-Mobile-${theme.label}`,
      'Tapping mobile dock tabs during OTA stays on firmware and shows lock feedback toast',
      escapedMobile.length === 0 &&
        mobileFeedback.activeSection === 'firmware' &&
        mobileFeedback.activeDockTab === 'device_hub' &&
        mobileFeedback.toastText.length > 0 &&
        mobileLeakedWrites.length === 0,
      `section=${mobileFeedback.activeSection}, dock=${mobileFeedback.activeDockTab}, toast="${mobileFeedback.toastText.slice(0, 36)}", escaped=[${escapedMobile.join(',')}], leakedWrites=[${mobileLeakedWrites.join(',')}]`,
    );
  }

  // 3) 托盘浮窗（/tray.html）在活跃 OTA 下的跨窗锁定反馈与零假能力徽章校验
  await setViewport(cdp, TRAY_VIEWPORT.width, TRAY_VIEWPORT.height, options.dpr, false);
  await navigateAndReady(
    cdp,
    `${baseUrl}/tray.html?theme=starlight-monitor&locale=zh-CN&scenario=ota-streaming`,
    '[data-testid="tray-popover-card"]',
  );
  await waitForSelector(cdp, '[data-testid="tray-ota-locked-banner"]', 6_000);
  await waitFrames(cdp, 4);

  const trayOtaAudit = await cdp.evaluate(`(() => {
    const banner = document.querySelector('[data-testid="tray-ota-locked-banner"]');
    const vol = document.querySelector('input[type="range"]');
    const inputs = Array.from(
      document.querySelectorAll('[data-liquid-segment-slot="tray-input-matrix"] button[role="radio"]'),
    );
    const bodyText = document.body.textContent || '';
    return {
      bannerText: (banner?.textContent || '').trim(),
      volDisabled: !vol || Boolean(vol.disabled),
      allInputsDisabled: inputs.length >= 5 && inputs.every((b) => Boolean(b.disabled)),
      hasFalseTrackBadge: bodyText.includes('需 v2-lite') || bodyText.includes('需 v2-full'),
    };
  })()`);

  record(
    'OTA-Tray-360x520',
    'Tray popover shows OTA lock banner, disables hardware controls & hides false track badges',
    trayOtaAudit.bannerText.length > 0 &&
      trayOtaAudit.volDisabled &&
      trayOtaAudit.allInputsDisabled &&
      !trayOtaAudit.hasFalseTrackBadge,
    `banner="${trayOtaAudit.bannerText.slice(0, 34)}", volDisabled=${trayOtaAudit.volDisabled}, inputsDisabled=${trayOtaAudit.allInputsDisabled}, falseTrackBadge=${trayOtaAudit.hasFalseTrackBadge}`,
  );
}
