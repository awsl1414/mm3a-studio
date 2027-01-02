/**
 * Suite 4.2（固件升级向导）：三步严格门禁、CUJ-2 负向门禁（断链回退 / 轨道不匹配）
 * 以及完成一轮模拟升级后回滚 stock-1.2.5 的跨轮终态归零与步骤 04. 文案断言。
 */

import { realClick, scrollMainToTop, waitForSelector, waitFrames } from './assertions.mjs';

export async function runFirmwareCuj2Suite({ cdp, record, saveShot }) {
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
  const fwStep1BeforePrepare = await cdp.evaluate(`({
    primaryCtaCount: document.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary').length,
  })`);
  await realClick(cdp, '[data-testid="firmware-auto-prepare-btn"]', { waitMs: 180 });
  await waitForSelector(cdp, '[data-testid="firmware-step-2"]', 5_000);
  await waitForSelector(cdp, '[data-testid="firmware-next-step3-btn"]:not([disabled])', 5_000);

  // 通过折叠 Step 1 条回改，确认绿卡、单主 CTA 与「下一步：连接预检」放行
  await realClick(cdp, '[data-testid="firmware-collapsed-step-1"]', { waitMs: 120 });
  await waitForSelector(cdp, '[data-testid="firmware-auto-ready-card"]', 5_000);
  const fwStep1AfterReturn = await cdp.evaluate(`({
    hasReadyCard: Boolean(document.querySelector('[data-testid="firmware-auto-ready-card"]')),
    hasNextStep2Btn: Boolean(document.querySelector('[data-testid="firmware-next-step2-btn"]:not([disabled])')),
    primaryCtaCount: document.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary').length,
  })`);
  await realClick(cdp, '[data-testid="firmware-next-step2-btn"]', { waitMs: 120 });
  await waitForSelector(cdp, '[data-testid="firmware-step-2"]', 5_000);
  await waitForSelector(cdp, '[data-testid="firmware-next-step3-btn"]:not([disabled])', 5_000);
  const fwStep2AfterAutoPreflight = await cdp.evaluate(`({
    rerunLabel: (document.querySelector('[data-testid="firmware-run-preflight-btn"]')?.textContent || '').trim(),
    nextStep3Disabled: Boolean(document.querySelector('[data-testid="firmware-next-step3-btn"]')?.disabled),
    primaryCtaCount: document.querySelectorAll('[data-testid="firmware-step-2"] .studio-btn-primary').length,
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
    'Strict 3-step gating, 1-click prepare & auto precheck on Step 2',
    fwInitialGating.step2Disabled &&
      fwInitialGating.step3Disabled &&
      fwInitialGating.nextStep2Disabled &&
      fwStep1BeforePrepare.primaryCtaCount === 1 &&
      fwStep1AfterReturn.hasReadyCard &&
      fwStep1AfterReturn.hasNextStep2Btn &&
      fwStep1AfterReturn.primaryCtaCount === 1 &&
      fwStep2AfterAutoPreflight.rerunLabel === '重新预检' &&
      !fwStep2AfterAutoPreflight.nextStep3Disabled &&
      fwStep2AfterAutoPreflight.primaryCtaCount === 1,
    `init=${JSON.stringify(fwInitialGating)}; step1=${JSON.stringify(fwStep1AfterReturn)}; step2=${JSON.stringify(fwStep2AfterAutoPreflight)}`,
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

  // CUJ-2 负向门禁 1：断链扰动使 Step 3 门禁自动失效回退
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('offline')`);
  await waitFrames(cdp, 5);
  const fwOfflineFallback = await cdp.evaluate(`({
    step3Disabled: Boolean(document.querySelector('[data-testid="firmware-wizard-stepper"] button[data-wizard-step="3"]')?.disabled),
    hasStep3Panel: Boolean(document.querySelector('[data-testid="firmware-step-3"]')),
  })`);
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
  await waitFrames(cdp, 4);

  // CUJ-2 负向门禁 2：目标与已准备镜像不一致时锁定 Step 2/3 入口并提示不匹配
  await realClick(cdp, '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="1"]', {
    waitMs: 120,
  });
  await cdp.evaluate(`(() => {
    const hit = Array.from(
      document.querySelectorAll('[data-liquid-segment-slot="firmware-target-tracks"] button[role="radio"]'),
    ).find((b) => (b.textContent || '').includes('1.2.5'));
    hit?.click();
  })()`);
  await waitFrames(cdp, 4);
  const fwMismatchGate = await cdp.evaluate(`({
    hasMismatchBanner: Boolean(document.querySelector('[data-testid="firmware-profile-mismatch-banner"]')),
    step2Disabled: Boolean(document.querySelector('[data-testid="firmware-wizard-stepper"] button[data-wizard-step="2"]')?.disabled),
    step3Disabled: Boolean(document.querySelector('[data-testid="firmware-wizard-stepper"] button[data-wizard-step="3"]')?.disabled),
    hasNextStep2Btn: Boolean(document.querySelector('[data-testid="firmware-next-step2-btn"]')),
    primaryCtaCount: document.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary').length,
  })`);
  record(
    'Firmware',
    'CUJ-2 negative gates: offline invalidates Step 3 & profile mismatch locks wizard',
    fwOfflineFallback.step3Disabled &&
      !fwOfflineFallback.hasStep3Panel &&
      fwMismatchGate.hasMismatchBanner &&
      fwMismatchGate.step2Disabled &&
      fwMismatchGate.step3Disabled &&
      !fwMismatchGate.hasNextStep2Btn &&
      fwMismatchGate.primaryCtaCount === 1,
    `offlineFallback=${JSON.stringify(fwOfflineFallback)}; mismatch=${JSON.stringify(fwMismatchGate)}`,
  );

  // CUJ-2 跨轮终态归零 + 回滚 stock-1.2.5 步骤 04. 文案断言
  await cdp.evaluate(`(() => {
    const hit = Array.from(
      document.querySelectorAll('[data-liquid-segment-slot="firmware-target-tracks"] button[role="radio"]'),
    ).find((b) => (b.textContent || '').toLowerCase().includes('v2-debug'));
    hit?.click();
  })()`);
  await waitForSelector(cdp, '[data-testid="firmware-next-step2-btn"]:not([disabled])', 5_000);
  await realClick(cdp, '[data-testid="firmware-next-step2-btn"]', { waitMs: 120 });
  await waitForSelector(cdp, '[data-testid="firmware-next-step3-btn"]:not([disabled])', 5_000);
  await realClick(cdp, '[data-testid="firmware-next-step3-btn"]', { waitMs: 140 });
  await waitForSelector(cdp, '[data-testid="firmware-step-3"]', 5_000);

  for (let i = 0; i < 4; i += 1) {
    await cdp.evaluate(
      `document.querySelector('[data-testid="firmware-safety-step-${i}"] input[type="checkbox"]')?.click()`,
    );
  }
  await waitFrames(cdp, 2);
  const startDisabledAt4 = await cdp.evaluate(`(() => {
    const btn = Array.from(document.querySelectorAll('[data-testid="firmware-step-3"] button')).find(
      (b) => (b.textContent || '').includes('开始无线升级'),
    );
    return btn ? Boolean(btn.disabled) : null;
  })()`);
  await cdp.evaluate(
    `document.querySelector('[data-testid="firmware-safety-step-4"] input[type="checkbox"]')?.click()`,
  );
  await waitFrames(cdp, 2);
  const startClicked = await cdp.evaluate(`(() => {
    const btn = Array.from(document.querySelectorAll('[data-testid="firmware-step-3"] button')).find(
      (b) => (b.textContent || '').includes('开始无线升级'),
    );
    if (!btn || btn.disabled) return false;
    btn.click();
    return true;
  })()`);
  await waitFrames(cdp, 6);
  const holdLocked = await cdp.evaluate(`(() => {
    const step3 = document.querySelector('[data-testid="firmware-step-3"]');
    const progressTrack = step3?.querySelector('.h-2\\\\.5.overflow-hidden.rounded-full');
    const progressCard = progressTrack?.closest('.mt-4');
    const progressHeaderText = progressCard?.querySelector('.font-mono')?.textContent || '';
    const progressBarStyle = progressTrack?.firstElementChild?.getAttribute('style') || '';
    const step3Text = step3?.textContent || '';
    const checkboxes = Array.from(step3?.querySelectorAll('input[type="checkbox"]') || []);
    const startBtn = Array.from(step3?.querySelectorAll('button') || []).find((b) =>
      (b.textContent || '').includes('开始无线升级'),
    );
    return {
      has100Percent: progressHeaderText.includes('100%') && /width:\\s*100%/.test(progressBarStyle),
      hasHoldTitle: step3Text.includes('保持连接等待重启'),
      allCheckboxesDisabled: checkboxes.length === 5 && checkboxes.every((c) => c.disabled),
      startBtnDisabled: Boolean(startBtn?.disabled),
    };
  })()`);

  // 推进至终态（Mock 下不允许前端定时器伪造 completed，使用宿主终态快照 ota-failed）；
  // 切换场景同时变更了链路指纹，会立即回退 Step 2 并自动重跑 preflight（runPreflight 会调用 resetTerminalProgressIfIdle 清零）
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('ota-failed')`);
  await waitFrames(cdp, 3);
  const hostTerminal = await cdp.evaluate(`(() => {
    const ota = window.__MM3A_DEV__?.getState?.()?.device?.snapshot?.ota;
    return ota ? { phase: ota.phase, blocksSent: ota.blocksSent } : null;
  })()`);
  const terminalSeen = Boolean(
    hostTerminal && hostTerminal.phase === 'failed' && hostTerminal.blocksSent === 412,
  );

  // 完成第一轮终态后回到 Step 1 切换至原厂 1.2.5 回滚并重走流程
  await realClick(cdp, '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="1"]', {
    waitMs: 120,
  });
  await cdp.evaluate(`(() => {
    const hit = Array.from(
      document.querySelectorAll('[data-liquid-segment-slot="firmware-target-tracks"] button[role="radio"]'),
    ).find((b) => (b.textContent || '').includes('1.2.5'));
    hit?.click();
  })()`);
  await waitFrames(cdp, 3);
  await realClick(cdp, '[data-testid="firmware-auto-prepare-btn"]', { waitMs: 180 });
  await waitForSelector(cdp, '[data-testid="firmware-step-2"]', 5_000);
  await waitForSelector(cdp, '[data-testid="firmware-next-step3-btn"]:not([disabled])', 5_000);
  await realClick(cdp, '[data-testid="firmware-next-step3-btn"]', { waitMs: 140 });
  await waitForSelector(cdp, '[data-testid="firmware-step-3"]', 5_000);
  const fwRound2Rollback = await cdp.evaluate(`(() => {
    const step3 = document.querySelector('[data-testid="firmware-step-3"]');
    const clone = step3?.cloneNode(true);
    clone?.querySelectorAll('[data-testid="firmware-post-flash-recovery-card"]').forEach((el) => el.remove());
    const nonRecoveryText = clone?.textContent || '';
    const progressTrack = step3?.querySelector('.h-2\\\\.5.overflow-hidden.rounded-full');
    const progressCard = progressTrack?.closest('.mt-4');
    const progressHeaderText = progressCard?.querySelector('.font-mono')?.textContent || '';
    const progressBarStyle = progressTrack?.firstElementChild?.getAttribute('style') || '';
    const step4Text = (document.querySelector('[data-testid="firmware-safety-step-3"]')?.textContent || '').trim();
    return {
      hasCompletedBanner: Boolean(document.querySelector('[data-testid="firmware-ota-completed-banner"]')),
      hasStale100Percent:
        progressHeaderText.includes('100%') ||
        /width:\\s*100%/.test(progressBarStyle) ||
        /\\b1674\\s*\\/\\s*1674\\b/.test(nonRecoveryText),
      hasStaleFailedBlock: nonRecoveryText.includes('412') || nonRecoveryText.includes('升级中断'),
      step4Text,
    };
  })()`);
  record(
    'Firmware',
    'CUJ-2 post-commit hold lock, cross-round reset & stock-1.2.5 step 04 copy',
    startDisabledAt4 === true &&
      startClicked &&
      holdLocked.has100Percent &&
      holdLocked.hasHoldTitle &&
      holdLocked.allCheckboxesDisabled &&
      holdLocked.startBtnDisabled &&
      terminalSeen &&
      !fwRound2Rollback.hasCompletedBanner &&
      !fwRound2Rollback.hasStale100Percent &&
      !fwRound2Rollback.hasStaleFailedBlock &&
      fwRound2Rollback.step4Text.includes('官方 1.2.5') &&
      !fwRound2Rollback.step4Text.includes('目标固件'),
    `hold=${JSON.stringify(holdLocked)}, terminalSeen=${terminalSeen}, round2=${JSON.stringify(fwRound2Rollback)}`,
  );

  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
  await waitFrames(cdp, 3);
  await realClick(cdp, '[data-testid="firmware-wizard-stepper"] button[data-wizard-step="1"]', {
    waitMs: 100,
  });
  await scrollMainToTop(cdp);
  await saveShot('07-firmware-1220.png');
}
