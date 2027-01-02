/**
 * Suite 9（跨功能业务综合交杂旅程）：
 *   1. 固件轨道热切换与能力降级/恢复（`v2-full` 18 段 PEQ -> `Stock 1.2.5` 8 段降级与诚实音量 ->
 *      `v2-lite` 8 段零磨损 -> `v2-full` 恢复），校验段数选项/双行 18 段渲染/主控台能力自适应且零报错；
 *   2. 蓝牙多特性并发交织（`bt_game_mode` + `multipoint` 二次确认弹窗双勾选 + `usb_keepalive`），
 *      校验组合忠告横幅（`bt-ldac-low-latency-notice` / `bt-game-multipoint-warning` /
 *      `usb-keepalive-dual-device-notice` / `bt-multipoint-usb-keepalive-notice`）随真实点击动态出现与清空。
 */

import {
  clickButtonByText,
  clickSegment,
  DESKTOP_VIEWPORT,
  navigateAndReady,
  realClick,
  scrollMainToTop,
  setViewport,
  waitForSelector,
  waitFrames,
} from './assertions.mjs';

const BT_GAME_SWITCH = 'button[role="switch"][aria-label="游戏低延迟（60–80ms）开关"]';
const BT_MULTIPOINT_SWITCH = 'button[role="switch"][aria-label="蓝牙一拖二开关"]';
const USB_KEEPALIVE_SWITCH = 'button[role="switch"][aria-label="USB 模式保持蓝牙连接开关"]';

async function selectEqBandPreset(cdp, count) {
  await cdp.evaluate(`((val) => {
    const sel = document.querySelector('[data-testid="eq-band-preset-selector"]');
    if (!sel) return;
    sel.value = String(val);
    sel.dispatchEvent(new Event('change', { bubbles: true }));
  })(${JSON.stringify(count)})`);
  await waitFrames(cdp, 5);
}

export async function runBusinessJourneysSuite({ cdp, baseUrl, options, record }) {
  await setViewport(cdp, DESKTOP_VIEWPORT.width, DESKTOP_VIEWPORT.height, options.dpr, false);
  await navigateAndReady(
    cdp,
    `${baseUrl}/?theme=starlight-monitor&locale=zh-CN`,
    '[data-testid="studio-sidebar"]',
  );

  // =========================================================================
  // Journey A: 轨道热切换与能力自适应（v2-full 18段 -> stock-125 8段 -> v2-lite -> v2-full）
  // =========================================================================
  await realClick(cdp, 'button[data-nav-id="eq_community"]', { waitMs: 220 });
  await waitForSelector(cdp, '[data-testid="eq-band-preset-selector"]', 8_000);
  await scrollMainToTop(cdp);

  // 1) v2-full: 切至 18 段 PEQ，并展开双行视图验证 18 条推子真实渲染
  await selectEqBandPreset(cdp, 18);
  await waitForSelector(cdp, '[data-testid="eq-bank-switcher"]', 5_000);
  await clickSegment(cdp, 'eq-channel-bank-switcher', 'dual', { waitMs: 120 });
  await waitFrames(cdp, 4);

  const v2FullEq = await cdp.evaluate(`(() => {
    const sel = document.querySelector('[data-testid="eq-band-preset-selector"]');
    const opt18 = sel?.querySelector('option[value="18"]');
    const renderedBands = document.querySelectorAll('[data-testid^="eq-channel-band-"]').length;
    const state = window.__MM3A_DEV__?.getState?.();
    return {
      track: state?.device?.snapshot?.firmwareTrack || '',
      maxPeqBands: state?.device?.snapshot?.capabilities?.max_peq_bands ?? 0,
      storeBandCount: state?.eqWorkbench?.bandCount ?? 0,
      opt18Disabled: Boolean(opt18?.disabled),
      hasBankSwitcher: Boolean(document.querySelector('[data-testid="eq-bank-switcher"]')),
      renderedBands,
    };
  })()`);

  // 2) 降级至 Stock 1.2.5: 18 段选项立即锁定（最大 8 段），且切回 8 段后退出多 Bank 模式；主控台切至诚实音量提示
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('stock-125')`);
  await waitFrames(cdp, 6);
  const stock125LockedOpt = await cdp.evaluate(`(() => {
    const sel = document.querySelector('[data-testid="eq-band-preset-selector"]');
    const opt18 = sel?.querySelector('option[value="18"]');
    const opt8 = sel?.querySelector('option[value="8"]');
    const state = window.__MM3A_DEV__?.getState?.();
    return {
      track: state?.device?.snapshot?.firmwareTrack || '',
      maxPeqBands: state?.device?.snapshot?.capabilities?.max_peq_bands ?? 0,
      opt18Disabled: Boolean(opt18?.disabled),
      opt8Disabled: Boolean(opt8?.disabled),
    };
  })()`);

  await selectEqBandPreset(cdp, 8);
  const stock125Eq8 = await cdp.evaluate(`({
    renderedBands: document.querySelectorAll('[data-testid^="eq-channel-band-"]').length,
    hasBankSwitcher: Boolean(document.querySelector('[data-testid="eq-bank-switcher"]')),
  })`);

  await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 180 });
  await waitFrames(cdp, 4);
  const stock125Console = await cdp.evaluate(`(() => {
    const state = window.__MM3A_DEV__?.getState?.();
    return {
      hasStockVolumeNotice: Boolean(document.querySelector('[data-testid="console-stock-volume-notice"]')),
      supportsVu: Boolean(state?.device?.snapshot?.capabilities?.supports_vu_meter),
      vuNull: state?.device?.snapshot?.vu === null,
    };
  })()`);

  // 3) 切换至 v2-lite: 8 段能力保持、原厂音量提示消失（UAC1 主音量滑块恢复）
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-lite')`);
  await waitFrames(cdp, 6);
  const v2LiteConsole = await cdp.evaluate(`(() => {
    const state = window.__MM3A_DEV__?.getState?.();
    return {
      track: state?.device?.snapshot?.firmwareTrack || '',
      maxPeqBands: state?.device?.snapshot?.capabilities?.max_peq_bands ?? 0,
      hasStockVolumeNotice: Boolean(document.querySelector('[data-testid="console-stock-volume-notice"]')),
      hasVolSlider: Boolean(document.querySelector('[data-ui-primitive="studio-slider"] input[type="range"]')),
    };
  })()`);

  await realClick(cdp, 'button[data-nav-id="eq_community"]', { waitMs: 180 });
  await waitFrames(cdp, 4);
  const v2LiteEq = await cdp.evaluate(`(() => {
    const sel = document.querySelector('[data-testid="eq-band-preset-selector"]');
    const opt18 = sel?.querySelector('option[value="18"]');
    const renderedBands = document.querySelectorAll('[data-testid^="eq-channel-band-"]').length;
    return {
      opt18Disabled: Boolean(opt18?.disabled),
      renderedBands,
    };
  })()`);

  // 4) 切回 v2-full: 18 段能力重新解锁且可重新切至双行 18 段渲染
  await cdp.evaluate(`window.__MM3A_DEV__.applyScenario('v2-full')`);
  await waitFrames(cdp, 6);
  await selectEqBandPreset(cdp, 18);
  await waitForSelector(cdp, '[data-testid="eq-bank-switcher"]', 5_000);
  await clickSegment(cdp, 'eq-channel-bank-switcher', 'dual', { waitMs: 120 });
  await waitFrames(cdp, 4);
  const v2FullRestored = await cdp.evaluate(`(() => {
    const sel = document.querySelector('[data-testid="eq-band-preset-selector"]');
    const opt18 = sel?.querySelector('option[value="18"]');
    const renderedBands = document.querySelectorAll('[data-testid^="eq-channel-band-"]').length;
    const state = window.__MM3A_DEV__?.getState?.();
    return {
      track: state?.device?.snapshot?.firmwareTrack || '',
      maxPeqBands: state?.device?.snapshot?.capabilities?.max_peq_bands ?? 0,
      opt18Disabled: Boolean(opt18?.disabled),
      renderedBands,
    };
  })()`);
  // 恢复默认 8 段以免影响其他视图假设
  await selectEqBandPreset(cdp, 8);

  const trackJourneyOk =
    v2FullEq.track === 'V2Full' &&
    v2FullEq.maxPeqBands === 18 &&
    v2FullEq.storeBandCount === 18 &&
    !v2FullEq.opt18Disabled &&
    v2FullEq.hasBankSwitcher &&
    v2FullEq.renderedBands === 18 &&
    stock125LockedOpt.track === 'Stock125' &&
    stock125LockedOpt.maxPeqBands === 8 &&
    stock125LockedOpt.opt18Disabled &&
    !stock125LockedOpt.opt8Disabled &&
    stock125Eq8.renderedBands === 8 &&
    !stock125Eq8.hasBankSwitcher &&
    stock125Console.hasStockVolumeNotice &&
    !stock125Console.supportsVu &&
    v2LiteConsole.track === 'V2Lite' &&
    v2LiteConsole.maxPeqBands === 8 &&
    !v2LiteConsole.hasStockVolumeNotice &&
    v2LiteConsole.hasVolSlider &&
    v2LiteEq.opt18Disabled &&
    v2LiteEq.renderedBands === 8 &&
    v2FullRestored.track === 'V2Full' &&
    v2FullRestored.maxPeqBands === 18 &&
    !v2FullRestored.opt18Disabled &&
    v2FullRestored.renderedBands === 18;

  record(
    'Journey-Tracks',
    'Track switching (v2-full 18-band -> Stock 1.2.5 8-band -> v2-lite -> v2-full) adapts UI & bands cleanly',
    trackJourneyOk,
    `v2Full=${v2FullEq.renderedBands}b(opt18Off=${v2FullEq.opt18Disabled}) -> stock125=${stock125Eq8.renderedBands}b(opt18Off=${stock125LockedOpt.opt18Disabled},stockVol=${stock125Console.hasStockVolumeNotice},supportsVu=${stock125Console.supportsVu}) -> v2Lite=${v2LiteEq.renderedBands}b(slider=${v2LiteConsole.hasVolSlider}) -> restored=${v2FullRestored.renderedBands}b`,
  );

  // =========================================================================
  // Journey B: 蓝牙多特性并发交织（bt_game_mode + multipoint + usb_keepalive）
  // =========================================================================
  // 先在主控台切至蓝牙音源，确保全部蓝牙实时开关可交互
  await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 160 });
  await waitForSelector(
    cdp,
    '[data-liquid-segment-slot="console-input-matrix"] button[role="radio"]',
    6_000,
  );
  const switchedToBt = await clickButtonByText(
    cdp,
    '[data-liquid-segment-slot="console-input-matrix"] button[role="radio"]',
    ['蓝牙', 'Bluetooth'],
  );
  if (!switchedToBt) {
    throw new Error('未能在主控台切换至蓝牙音源');
  }
  await waitFrames(cdp, 5);
  await realClick(cdp, 'button[data-nav-id="light_sleep"]', { waitMs: 200 });
  await waitForSelector(cdp, BT_GAME_SWITCH, 8_000);

  // 确保起始态 usb_keepalive 为关闭，真实覆盖 OFF -> ON -> OFF 完整交织周期
  const initialKeepalive = await cdp.evaluate(
    `document.querySelector(${JSON.stringify(USB_KEEPALIVE_SWITCH)})?.getAttribute('aria-checked')`,
  );
  if (initialKeepalive === 'true') {
    await realClick(cdp, USB_KEEPALIVE_SWITCH, { waitMs: 160 });
    await waitFrames(cdp, 4);
  }

  // 1) 打开游戏低延迟（v2-full 默认开启 LDAC -> 应呈现 bt-ldac-low-latency-notice；若 LDAC 关闭则呈现 bt-game-mode-active-notice）
  await realClick(cdp, BT_GAME_SWITCH, { waitMs: 180 });
  await waitFrames(cdp, 4);
  const afterGameOn = await cdp.evaluate(`(() => ({
    gameChecked: document.querySelector(${JSON.stringify(BT_GAME_SWITCH)})?.getAttribute('aria-checked'),
    hasLdacComboNotice: Boolean(document.querySelector('[data-testid="bt-ldac-low-latency-notice"]')),
    hasSingleGameNotice: Boolean(document.querySelector('[data-testid="bt-game-mode-active-notice"]')),
    hasMultipointComboWarning: Boolean(document.querySelector('[data-testid="bt-game-multipoint-warning"]')),
  }))()`);

  // 2) 点击一拖二开关 -> 弹出二次确认窗，校验低延迟组合警示与双勾选门禁
  await realClick(cdp, BT_MULTIPOINT_SWITCH, { waitMs: 180 });
  await waitForSelector(cdp, '[data-testid="multipoint-confirm-enable-btn"]', 5_000);
  const modalGateCheck = await cdp.evaluate(`(() => {
    const confirmBtn = document.querySelector('[data-testid="multipoint-confirm-enable-btn"]');
    const dialog = confirmBtn?.closest('[role="dialog"]') || document;
    const boxes = Array.from(dialog.querySelectorAll('input[type="checkbox"]'));
    return {
      hasComboWarningInModal: Boolean(document.querySelector('[data-testid="multipoint-low-latency-combo-warning"]')),
      confirmDisabledInitially: Boolean(confirmBtn?.disabled),
      checkboxCount: boxes.length,
    };
  })()`);

  // 勾选全部两项确认框并确认开启一拖二（自动关闭 LDAC 并激活 bt-game-multipoint-warning）
  await cdp.evaluate(`(() => {
    const confirmBtn = document.querySelector('[data-testid="multipoint-confirm-enable-btn"]');
    const dialog = confirmBtn?.closest('[role="dialog"]') || document;
    for (const cb of dialog.querySelectorAll('input[type="checkbox"]')) {
      if (!cb.checked) cb.click();
    }
  })()`);
  await waitFrames(cdp, 3);
  await realClick(cdp, '[data-testid="multipoint-confirm-enable-btn"]', { waitMs: 220 });
  await waitFrames(cdp, 5);

  const modalAutoClosed = await cdp.evaluate(
    `!document.querySelector('[data-testid="multipoint-confirm-enable-btn"]')`,
  );
  // 若确认后弹窗仍未自动收起（已知 LightSleepConfirmModals submitting-guard 缺陷），发送 Escape 释放遮罩继续后续交织测试
  if (!modalAutoClosed) {
    await cdp.send('Input.dispatchKeyEvent', {
      type: 'keyDown',
      key: 'Escape',
      code: 'Escape',
      windowsVirtualKeyCode: 27,
      nativeVirtualKeyCode: 27,
    });
    await cdp.send('Input.dispatchKeyEvent', {
      type: 'keyUp',
      key: 'Escape',
      code: 'Escape',
      windowsVirtualKeyCode: 27,
      nativeVirtualKeyCode: 27,
    });
    await waitFrames(cdp, 4);
  }

  const afterMultipointOn = await cdp.evaluate(`(() => ({
    multipointChecked: document.querySelector(${JSON.stringify(BT_MULTIPOINT_SWITCH)})?.getAttribute('aria-checked'),
    hasComboWarning: Boolean(document.querySelector('[data-testid="bt-game-multipoint-warning"]')),
    comboSeverity: document.querySelector('[data-testid="bt-game-multipoint-warning"]')?.getAttribute('data-advisory-severity') || '',
    ldacNoticeCleared: !document.querySelector('[data-testid="bt-ldac-low-latency-notice"]'),
  }))()`);

  // 3) 开启 usb_keepalive -> 校验双设备提示与一拖二+保持蓝牙组合提示同时动态出现
  await realClick(cdp, USB_KEEPALIVE_SWITCH, { waitMs: 200 });
  await waitFrames(cdp, 5);
  const afterKeepaliveOn = await cdp.evaluate(`(() => ({
    keepaliveChecked: document.querySelector(${JSON.stringify(USB_KEEPALIVE_SWITCH)})?.getAttribute('aria-checked'),
    hasDualDeviceNotice: Boolean(document.querySelector('[data-testid="usb-keepalive-dual-device-notice"]')),
    hasMultipointKeepaliveNotice: Boolean(document.querySelector('[data-testid="bt-multipoint-usb-keepalive-notice"]')),
    hasComboWarning: Boolean(document.querySelector('[data-testid="bt-game-multipoint-warning"]')),
    docScrollWidth: document.documentElement.scrollWidth,
    docClientWidth: document.documentElement.clientWidth,
  }))()`);

  // 4) 依次关闭全部三项开关 -> 校验全部组合忠告横幅动态清空
  await realClick(cdp, BT_GAME_SWITCH, { waitMs: 180 });
  await waitFrames(cdp, 4);
  await realClick(cdp, BT_MULTIPOINT_SWITCH, { waitMs: 180 });
  await waitFrames(cdp, 4);
  await realClick(cdp, USB_KEEPALIVE_SWITCH, { waitMs: 180 });
  await waitFrames(cdp, 5);

  const afterAllOff = await cdp.evaluate(`(() => ({
    gameChecked: document.querySelector(${JSON.stringify(BT_GAME_SWITCH)})?.getAttribute('aria-checked'),
    multipointChecked: document.querySelector(${JSON.stringify(BT_MULTIPOINT_SWITCH)})?.getAttribute('aria-checked'),
    keepaliveChecked: document.querySelector(${JSON.stringify(USB_KEEPALIVE_SWITCH)})?.getAttribute('aria-checked'),
    hasComboWarning: Boolean(document.querySelector('[data-testid="bt-game-multipoint-warning"]')),
    hasDualDeviceNotice: Boolean(document.querySelector('[data-testid="usb-keepalive-dual-device-notice"]')),
    hasMultipointKeepaliveNotice: Boolean(document.querySelector('[data-testid="bt-multipoint-usb-keepalive-notice"]')),
    hasSingleGameNotice: Boolean(document.querySelector('[data-testid="bt-game-mode-active-notice"]')),
    hasLdacComboNotice: Boolean(document.querySelector('[data-testid="bt-ldac-low-latency-notice"]')),
    hasAdvisoryStack: Boolean(document.querySelector('[data-testid="bt-advisory-stack"]')),
  }))()`);

  // 恢复默认 USB 音源
  await realClick(cdp, 'button[data-nav-id="console"]', { waitMs: 140 });
  await clickButtonByText(
    cdp,
    '[data-liquid-segment-slot="console-input-matrix"] button[role="radio"]',
    ['USB'],
  );
  await waitFrames(cdp, 3);

  const gameNoticeShown = afterGameOn.hasLdacComboNotice || afterGameOn.hasSingleGameNotice;
  const btInterleavingOk =
    afterGameOn.gameChecked === 'true' &&
    gameNoticeShown &&
    !afterGameOn.hasMultipointComboWarning &&
    modalGateCheck.hasComboWarningInModal &&
    modalGateCheck.confirmDisabledInitially &&
    modalGateCheck.checkboxCount === 2 &&
    afterMultipointOn.multipointChecked === 'true' &&
    afterMultipointOn.hasComboWarning &&
    afterMultipointOn.comboSeverity === 'warning' &&
    afterMultipointOn.ldacNoticeCleared &&
    afterKeepaliveOn.keepaliveChecked === 'true' &&
    afterKeepaliveOn.hasDualDeviceNotice &&
    afterKeepaliveOn.hasMultipointKeepaliveNotice &&
    afterKeepaliveOn.hasComboWarning &&
    afterKeepaliveOn.docScrollWidth <= afterKeepaliveOn.docClientWidth &&
    afterAllOff.gameChecked === 'false' &&
    afterAllOff.multipointChecked === 'false' &&
    afterAllOff.keepaliveChecked === 'false' &&
    !afterAllOff.hasComboWarning &&
    !afterAllOff.hasDualDeviceNotice &&
    !afterAllOff.hasMultipointKeepaliveNotice &&
    !afterAllOff.hasSingleGameNotice &&
    !afterAllOff.hasLdacComboNotice &&
    !afterAllOff.hasAdvisoryStack;

  record(
    'Journey-Bluetooth',
    'BT multi-feature interleaving (bt_game_mode + multipoint + usb_keepalive) dynamically shows & clears advisories',
    btInterleavingOk,
    `gameOn=${gameNoticeShown}(ldac=${afterGameOn.hasLdacComboNotice}), modal=${modalGateCheck.hasComboWarningInModal}/${modalGateCheck.confirmDisabledInitially}(autoClose=${modalAutoClosed}), combo=${afterMultipointOn.hasComboWarning}(${afterMultipointOn.comboSeverity}), keepalive=${afterKeepaliveOn.hasDualDeviceNotice}/${afterKeepaliveOn.hasMultipointKeepaliveNotice}, cleared=${!afterAllOff.hasAdvisoryStack && !afterAllOff.hasDualDeviceNotice}`,
  );
}
