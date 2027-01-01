import { describe, expect, it } from 'vitest';
import { enUS, formatActionNotice, zhCN } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import { AutomationStore } from '../stores/automation.svelte';
import { DeviceStore } from '../stores/device.svelte';
import { LogsStore } from '../stores/logs.svelte';
import {
  canUsePersistenceMode,
  isDualModeSwitch,
  isTemporaryOnlySwitch,
  policyEntryForTrack,
  resolveSwitchPersistenceMode,
  SWITCH_POLICY_LIST,
} from '../switch-policy';

describe('开关持久化策略元数据表、桌面快捷键与自动化调度单测', () => {
  it('单一策略元数据表与 mm3a-protocol 1:1 对齐，并按固件轨道如实透出 v2-lite 边界', () => {
    expect(SWITCH_POLICY_LIST).toHaveLength(13);

    // 强制仅临时开关：单声道、倒计时关机、调试代理
    for (const id of ['mono_downmix', 'off_timer', 'debug_proxy'] as const) {
      expect(isTemporaryOnlySwitch(id)).toBe(true);
      expect(isDualModeSwitch(id)).toBe(false);
      expect(canUsePersistenceMode(id, 'temporary')).toBe(true);
      expect(canUsePersistenceMode(id, 'persistent')).toBe(false);
      expect(resolveSwitchPersistenceMode(id, 'persistent')).toBe('temporary');
    }

    // V2Full 下双模式开关（含开机默认输入源与蓝牙一拖二 Labs）
    for (const id of [
      'lr_reverse',
      'auto_sleep',
      'led_state',
      'lr_balance',
      'prompt_tone_muted',
      'peq_profile',
      'bt_game_mode',
      'boot_default_input',
      'multipoint_labs',
      'master_volume',
    ] as const) {
      expect(isDualModeSwitch(id, 'V2Full')).toBe(true);
      expect(canUsePersistenceMode(id, 'temporary', 'V2Full')).toBe(true);
      expect(canUsePersistenceMode(id, 'persistent', 'V2Full')).toBe(true);
    }
    expect(policyEntryForTrack('master_volume', 'V2Full').defaultMode).toBe('temporary');

    // Stock125 下 lr_reverse（BLE GAIA F30 仅写 RAM）无论是否 pureBle 均为 temporary_only
    for (const pureBle of [false, true]) {
      const entry = policyEntryForTrack('lr_reverse', 'Stock125', { pureBle });
      expect(entry).toEqual({
        id: 'lr_reverse',
        policy: 'temporary_only',
        defaultMode: 'temporary',
      });
      expect(canUsePersistenceMode('lr_reverse', 'temporary', 'Stock125', { pureBle })).toBe(true);
      expect(canUsePersistenceMode('lr_reverse', 'persistent', 'Stock125', { pureBle })).toBe(
        false,
      );
      expect(
        resolveSwitchPersistenceMode('lr_reverse', 'persistent', 'Stock125', { pureBle }),
      ).toBe('temporary');
    }

    // V2Full / V2Debug 纯 BLE 下 lr_reverse 走固件 F30 hook，仍为 persistent_only
    for (const track of ['V2Full', 'V2Debug'] as const) {
      expect(policyEntryForTrack('lr_reverse', track, { pureBle: true })).toEqual({
        id: 'lr_reverse',
        policy: 'persistent_only',
        defaultMode: 'persistent',
      });
      expect(policyEntryForTrack('lr_reverse', track, { pureBle: false })).toEqual({
        id: 'lr_reverse',
        policy: 'dual_mode',
        defaultMode: 'persistent',
      });
    }

    // Stock125 下 prompt_tone_muted 仍为 persistent_only
    expect(policyEntryForTrack('prompt_tone_muted', 'Stock125').policy).toBe('persistent_only');

    // V2Lite 下 lr_reverse 与 prompt_tone_muted 必须如实透出 persistent_only（绝不伪装支持临时模式）
    for (const id of ['lr_reverse', 'prompt_tone_muted'] as const) {
      expect(policyEntryForTrack(id, 'V2Lite').policy).toBe('persistent_only');
      expect(canUsePersistenceMode(id, 'temporary', 'V2Lite')).toBe(false);
      expect(canUsePersistenceMode(id, 'persistent', 'V2Lite')).toBe(true);
      expect(resolveSwitchPersistenceMode(id, 'temporary', 'V2Lite')).toBe('persistent');
    }
  });

  it('AutomationStore 支持相对音量步进快捷键、前台进程匹配与冲突拦截', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const device = new DeviceStore({ transport, logs });
    const automation = new AutomationStore({
      onError: (err) => {
        device.lastError = err;
      },
    });
    await device.init();
    await automation.attachTransport(transport);

    expect(automation.hotkeys.some((h) => h.actionKey === 'volumeStepUp1')).toBe(true);
    expect(automation.hotkeys.some((h) => h.actionKey === 'volumeStepDown2')).toBe(true);

    // 触发快捷键动作：100 档精细模式下大步音量 +5 与静音翻转
    const startVol = device.snapshot.masterVolume;
    const maxVol = device.snapshot.masterVolumeMax;
    expect(maxVol).toBe(100);
    expect(await automation.triggerHotkey('volumeStepUp2')).toBe(true);
    expect(device.snapshot.masterVolume).toBe(Math.min(maxVol, startVol + 5));

    expect(await automation.triggerHotkey('toggleMute')).toBe(true);
    expect(device.snapshot.muted).toBe(true);

    // 100 档精细模式下推荐 CLI 命令应同步生成 --delta -5 / +5
    expect(
      automation.runtimeStatus.recommendedCliCommands.find((c) => c.actionKey === 'volumeStepUp2')
        ?.cliCommand,
    ).toBe('mm3a-cli device set-volume --delta +5');
    expect(
      automation.runtimeStatus.recommendedCliCommands.find((c) => c.actionKey === 'volumeStepDown2')
        ?.cliCommand,
    ).toBe('mm3a-cli device set-volume --delta -5');

    // 关闭 volumeUnmuteOnUp 后，静音态触发音量 +5 快捷键应保持静音
    device.setVolumeUnmuteOnUp(false);
    await new Promise((r) => setTimeout(r, 10));
    const volWhileMuted = device.snapshot.masterVolume;
    expect(await automation.triggerHotkey('volumeStepUp2')).toBe(true);
    expect(device.snapshot.masterVolume).toBe(Math.min(maxVol, volWhileMuted + 5));
    expect(device.snapshot.muted).toBe(true);

    // volume_stepped 与 hotkey_triggered 提示文案应显式附带上限与动态步幅
    expect(
      formatActionNotice({ kind: 'volume_stepped', delta: 5, volume: 75, maxVolume: 100 }, zhCN),
    ).toBe('音量 +5，当前 75/100');
    expect(
      formatActionNotice({ kind: 'volume_stepped', delta: -1, volume: 12, maxVolume: 16 }, enUS),
    ).toBe('Volume -1 (12/16)');
    expect(
      formatActionNotice(
        { kind: 'hotkey_triggered', action: 'volumeStepUp2', maxVolume: 100 },
        zhCN,
      ),
    ).toBe('已执行：音量 +5');
    expect(
      formatActionNotice(
        { kind: 'hotkey_triggered', action: 'volumeStepDown2', maxVolume: 16 },
        enUS,
      ),
    ).toBe('Triggered: Volume -2');

    // 窗口键盘拦截：非输入框焦点下响应 Ctrl+Alt+Down，输入框焦点下不拦截
    const inputEl = document.createElement('input');
    const ignoredEvent = new KeyboardEvent('keydown', {
      key: 'ArrowDown',
      ctrlKey: true,
      altKey: true,
      cancelable: true,
    });
    Object.defineProperty(ignoredEvent, 'target', { value: inputEl });
    expect(automation.handleWindowKeydown(ignoredEvent)).toBe(false);

    const activeEvent = new KeyboardEvent('keydown', {
      key: 'ArrowDown',
      ctrlKey: true,
      altKey: true,
      cancelable: true,
    });
    expect(automation.handleWindowKeydown(activeEvent)).toBe(true);
    expect(activeEvent.defaultPrevented).toBe(true);

    // 前台应用规则匹配自动切换 EQ 与蓝牙游戏模式
    expect(await automation.evaluateForegroundApp('cs2.exe')).toBe(true);
    expect(automation.runtimeStatus.activeSceneRuleId).toBe('rule-fps');
    expect(device.snapshot.eqPreset).toBe('Game');
    expect(device.snapshot.btGameMode).toBe(true);

    // 冲突快捷键保存被后端拒绝
    const duplicateHotkeys = automation.hotkeys.map((item, idx) =>
      idx === 1 ? { ...item, shortcut: automation.hotkeys[0].shortcut, enabled: true } : item,
    );
    expect(await automation.syncToHost(duplicateHotkeys, automation.sceneRules)).toBe(false);
    expect(device.lastError?.details?.reason).toBe('hotkey_shortcut_conflict');
  });

  it('新增双语文案符合终端产品专业度规范（无情绪感叹号、无防御口号、无底层芯片/协议泄漏）', () => {
    const rawSamples = [
      ...Object.values(zhCN.common.persistence),
      ...Object.values(enUS.common.persistence),
      ...Object.values(zhCN.common.volumeSteps),
      ...Object.values(enUS.common.volumeSteps),
      zhCN.automation.status.waylandBannerTitle,
      zhCN.automation.status.waylandBannerBody,
      enUS.automation.status.waylandBannerTitle,
      enUS.automation.status.waylandBannerBody,
      zhCN.eq.autoeq.roomSweep.title,
      zhCN.eq.autoeq.roomSweep.subtitle,
      enUS.eq.autoeq.roomSweep.title,
      enUS.eq.autoeq.roomSweep.subtitle,
    ];
    const newCopySamples = rawSamples.map((entry) =>
      typeof entry === 'function' ? entry(5) : entry,
    );

    const forbiddenPattern = /[!！]|诚实提示|BT8961B|ACM8625S|HID 0x|NVRAM|E-07|ADR-002|cm_sync/;
    for (const line of newCopySamples) {
      expect(line, `文案违规：${line}`).not.toMatch(forbiddenPattern);
    }
  });
});
