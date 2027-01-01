import { FOT_CONSTANTS } from '../constants';
import type {
  DEV_FESTIVAL_CLOCK_PRESETS,
  DEV_TIME_OF_DAY_PRESETS,
  DevAiSimulationOutcome,
  DevCommunityBoundaryState,
  DevHardwareFaultId,
  DevLabEngine,
  DevOtaDryRunPhase,
  DevSecretReplayId,
  DevTransportModeOverride,
  DevVuWaveformMode,
} from '../dev/dev-lab-engine.svelte';
import type { MascotDepartureReason, MascotReturnReason } from '../mascot-pet-machine';
import type {
  AiRemoteProviderKind,
  AmbientEffectIntensity,
  AmbientVisualEffect,
  AppearanceMode,
  LinuxUsbPermissionStatusDto,
  NotificationCategory,
  PlatformCapabilities,
  StudioThemeId,
} from '../types';

export type DevLabTabId =
  'device' | 'time_eggs' | 'mascot' | 'ota' | 'platform' | 'comms' | 'storage' | 'visual';

export type DevLabTrackPreset =
  'stock' | 'v2-lite' | 'v2-full-8' | 'v2-full-18' | 'v2-debug' | 'offline' | 'linux-udev';

export type DevLabClockPresetId =
  | (typeof DEV_FESTIVAL_CLOCK_PRESETS)[number]['id']
  | (typeof DEV_TIME_OF_DAY_PRESETS)[number]['id'];

export const DEV_LAB_TABS: ReadonlyArray<{ id: DevLabTabId; label: string }> = [
  { id: 'device', label: '设备与信号' },
  { id: 'time_eggs', label: '时间与彩蛋' },
  { id: 'mascot', label: '米娅编排' },
  { id: 'ota', label: 'OTA 演练' },
  { id: 'platform', label: '5 端平台' },
  { id: 'comms', label: '通知/AI/社区' },
  { id: 'storage', label: '存储维护' },
  { id: 'visual', label: '视觉与体检' },
];

export const DEV_LAB_DEPARTURE_LABELS: Readonly<Record<MascotDepartureReason, string>> = {
  user_summon: '主动呼唤离位',
  music_groove: '音乐律动离位',
  popover_visit: '拜访托盘浮窗',
  weather_wonder: '观赏氛围天气',
  curious_patrol: '好奇巡逻桌宠',
};

export const DEV_LAB_RETURN_LABELS: Readonly<Record<MascotReturnReason, string>> = {
  user_recall: '主动召回归位',
  focus_tuning: '专注调音归位',
  sleepy_rest: '深夜困倦休息',
  pure_monitor: '纯净监听收起',
  drag_home: '拖拽送回侧栏',
};

export const DEV_LAB_AMBIENT_LABELS: Readonly<Record<AmbientVisualEffect, string>> = {
  off: '关闭',
  snowfall: '冬日初雪',
  'sakura-petals': '樱瓣飘落',
  'starlight-aurora': '星月极光',
  'soundwave-fireflies': '声波流萤',
  'festive-seasonal': '节日限定',
};

export const DEV_LAB_NOTIFICATION_LABELS: Readonly<Record<NotificationCategory, string>> = {
  deviceEvents: '设备事件',
  otaEvents: 'OTA 升级',
  automationAndPower: '自动化/电源',
  careGreetings: '时段问候',
  trayHints: '托盘提示',
  test: '通用测试',
};

export const DEV_LAB_AI_PROTOCOL_LABELS: Readonly<Record<AiRemoteProviderKind, string>> = {
  openai_responses: 'OpenAI Responses',
  openai_chat_completions: 'OpenAI Chat',
  anthropic_messages: 'Anthropic Claude',
  google_gemini: 'Google Gemini',
};

export const DEV_LAB_OTA_PHASE_BUTTONS: ReadonlyArray<{ id: DevOtaDryRunPhase; label: string }> = [
  { id: 'idle', label: '空闲' },
  { id: 'preflight_failed', label: '预检阻断' },
  { id: 'handshaking', label: '握手阶段' },
  { id: 'streaming_50', label: '进度 50%' },
  { id: 'streaming_99', label: '进度 99%' },
  { id: 'final_ack_90_8b_ff', label: '90 8B FF 终块' },
  { id: 'post_commit_hold', label: '≥5s 保连倒计时' },
  { id: 'rollback_failed', label: '断连回滚失败' },
  { id: 'completed', label: '演练完成' },
];

export const DEV_LAB_SECRET_REPLAY_BUTTONS: ReadonlyArray<{
  id: DevSecretReplayId;
  label: string;
}> = [
  { id: 'konami', label: 'Konami' },
  { id: 'snow', label: 'snow' },
  { id: 'xmas', label: 'xmas' },
  { id: 'sakura', label: 'sakura' },
  { id: 'gift', label: 'gift' },
];

export function formatDevLabBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  return `${(kb / 1024).toFixed(2)} MB`;
}

export interface DevLabControllerOptions {
  readonly getEngine: () => DevLabEngine;
  readonly getPlatformSnapshot: () => PlatformCapabilities;
  readonly setLinuxUsbPermission: (status: LinuxUsbPermissionStatusDto) => void;
  readonly setAppearanceMode: (mode: AppearanceMode) => void;
  readonly clearToasts: () => void;
  readonly bindDefaultStores?: () => void;
  readonly onClose?: () => void;
  readonly scheduleFrame?: (cb: FrameRequestCallback) => number;
  readonly cancelFrame?: (id: number) => void;
  readonly nowMs?: () => number;
}

/**
 * 非生产 DevLab 调试抽屉控制器（Svelte 5 Runes）：
 * 仅由 `DevLabDrawer.svelte` 动态按需引入，确保默认生产构建经 `MM3A_DEV_BUNDLE` 完整 Tree-Shake 零残留；
 * 统一托管视觉页 FPS 采样循环、场景预设切换、时钟旅行、故障注入与不变量体检。
 */
export class DevLabController {
  activeTab = $state<DevLabTabId>('device');
  dateInput = $state('2026-12-25');
  hourInput = $state(20);
  minuteInput = $state(0);
  selectedAiProtocol = $state<AiRemoteProviderKind>('openai_responses');
  statusLine = $state('非正式环境调试引擎就绪');
  liveFps = $state(0);
  viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 0);
  viewportHeight = $state(typeof window !== 'undefined' ? window.innerHeight : 0);

  private readonly options: DevLabControllerOptions;
  private fpsRafId: number | null = null;
  private fpsFrames = 0;
  private fpsLastSample = 0;

  constructor(options: DevLabControllerOptions) {
    this.options = options;
  }

  vuPercent = $derived.by(() => {
    const level = this.options.getEngine().virtualVuLevel;
    return level !== null ? Math.round(level * 100) : 0;
  });

  otaPercent = $derived.by(() =>
    Math.min(
      100,
      Math.round(
        (this.options.getEngine().otaDryRunBlocksSent / Math.max(1, FOT_CONSTANTS.BLOCKS)) * 100,
      ),
    ),
  );

  effectivePlatform = $derived.by(
    () => this.options.getEngine().platformOverride ?? this.options.getPlatformSnapshot(),
  );

  effectiveClockLabel = $derived.by(() => {
    const d = this.options.getEngine().effectiveNow;
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  });

  mount(): () => void {
    this.options.bindDefaultStores?.();
    const engine = this.options.getEngine();
    engine.attachGlobalErrorCounters();
    void engine.triggerAction('storage_maintenance', { mode: 'refresh' });

    return () => {
      this.stopFpsMonitor();
      engine.stopVuGenerator();
    };
  }

  syncFpsMonitor(open: boolean): void {
    if (!open || this.activeTab !== 'visual') {
      this.stopFpsMonitor();
      return;
    }
    this.startFpsMonitor();
  }

  startFpsMonitor(): void {
    if (this.fpsRafId !== null) return;
    const schedule =
      this.options.scheduleFrame ??
      (typeof requestAnimationFrame === 'function' ? requestAnimationFrame : null);
    if (!schedule) {
      this.liveFps = 0;
      return;
    }
    const getNow =
      this.options.nowMs ??
      (typeof performance !== 'undefined' ? () => performance.now() : () => Date.now());
    this.fpsFrames = 0;
    this.fpsLastSample = getNow();

    const tick = (now: number) => {
      this.fpsFrames += 1;
      const elapsed = now - this.fpsLastSample;
      if (elapsed >= 500) {
        this.liveFps = Math.round((this.fpsFrames * 1000) / elapsed);
        this.fpsFrames = 0;
        this.fpsLastSample = now;
      }
      this.fpsRafId = schedule(tick);
    };
    this.fpsRafId = schedule(tick);
  }

  stopFpsMonitor(): void {
    if (this.fpsRafId !== null) {
      const cancel =
        this.options.cancelFrame ??
        (typeof cancelAnimationFrame === 'function' ? cancelAnimationFrame : null);
      cancel?.(this.fpsRafId);
      this.fpsRafId = null;
    }
    this.fpsFrames = 0;
    this.liveFps = 0;
  }

  handleWindowKeydown(event: KeyboardEvent, open: boolean): void {
    if (!open) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      this.options.onClose?.();
    }
  }

  handleWindowResize(): void {
    if (typeof window === 'undefined') return;
    this.viewportWidth = window.innerWidth;
    this.viewportHeight = window.innerHeight;
  }

  resetAll(): void {
    this.options.getEngine().resetAll();
    this.statusLine = '已还原全部非生产调试覆写';
  }

  applyTrackPreset(preset: DevLabTrackPreset): void {
    const engine = this.options.getEngine();
    if (preset === 'offline') {
      engine.applyScenario({ online: false, transportMode: 'disconnected' });
      this.statusLine = '已切换：离线 Fail-Closed 态';
      return;
    }
    if (preset === 'linux-udev') {
      engine.applyScenario({
        track: 'Stock125',
        online: false,
        transportMode: 'disconnected',
        platformOverride: 'linux',
      });
      this.options.setLinuxUsbPermission({
        supported: true,
        state: 'permission_denied',
        ruleInstalled: false,
        rulePath: '/etc/udev/rules.d/70-mm3a-studio.rules',
        deviceDetected: true,
        hidrawNodes: ['/dev/hidraw3'],
        pkexecAvailable: true,
        manualCommand: 'sudo udevadm control --reload-rules && sudo udevadm trigger',
      });
      this.statusLine = '已注入：Linux hidraw 权限拒绝异常态';
      return;
    }
    if (preset === 'stock') {
      engine.applyScenario({ track: 'Stock125', online: true, peqBandCount: 8 });
    } else if (preset === 'v2-lite') {
      engine.applyScenario({ track: 'V2Lite', online: true, peqBandCount: 8 });
    } else if (preset === 'v2-full-8') {
      engine.applyScenario({ track: 'V2Full', online: true, peqBandCount: 8 });
    } else if (preset === 'v2-full-18') {
      engine.applyScenario({ track: 'V2Full', online: true, peqBandCount: 18 });
    } else {
      engine.applyScenario({ track: 'V2Debug', online: true, peqBandCount: 18 });
    }
    this.statusLine = `轨道已切换：${preset}`;
  }

  applyTransportMode(mode: DevTransportModeOverride): void {
    this.options.getEngine().applyScenario({
      transportMode: mode,
      online: mode !== 'disconnected',
    });
    this.statusLine = `链路已切换：${mode}`;
  }

  applyVuWaveform(mode: DevVuWaveformMode): void {
    const engine = this.options.getEngine();
    if (mode === 'off') {
      engine.setVirtualVuLevel(null);
      this.statusLine = '虚拟 VU 信号已停止';
      return;
    }
    if (mode === 'manual') {
      engine.setVirtualVuLevel(engine.virtualVuLevel ?? 0.55);
      this.statusLine = '虚拟 VU 切换为手动滑块';
      return;
    }
    engine.startVuGenerator(mode);
    this.statusLine = `虚拟 VU 波形发生器运行中：${mode}`;
  }

  async runFault(fault: DevHardwareFaultId): Promise<void> {
    const res = await this.options.getEngine().triggerAction('hardware_fault', { fault });
    this.statusLine = res.summary;
  }

  resetClock(): void {
    this.options.getEngine().resetClock();
    this.statusLine = '已恢复系统实时时钟';
  }

  applyCustomClock(): void {
    try {
      this.options
        .getEngine()
        .setClockDateAndHour(this.dateInput, this.hourInput, this.minuteInput);
      this.statusLine = `虚拟时钟已设定：${this.dateInput} ${String(this.hourInput).padStart(2, '0')}:${String(this.minuteInput).padStart(2, '0')}`;
    } catch (err) {
      this.statusLine = err instanceof Error ? err.message : '日期格式无效';
    }
  }

  applyClockPreset(presetId: DevLabClockPresetId): void {
    const d = this.options.getEngine().applyClockPreset(presetId);
    const pad = (n: number) => String(n).padStart(2, '0');
    this.dateInput = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
    this.hourInput = d.getHours();
    this.minuteInput = d.getMinutes();
    this.statusLine = `时间旅行瞬移：${presetId}`;
  }

  async runAction(
    action: Parameters<DevLabEngine['triggerAction']>[0],
    payload?: Record<string, unknown>,
  ): Promise<void> {
    const res = await this.options.getEngine().triggerAction(action, payload);
    this.statusLine = res.summary;
  }

  applyAmbientEffect(effect: AmbientVisualEffect): void {
    this.options.getEngine().applyScenario({ ambientEffect: effect });
    this.statusLine = `氛围特效：${DEV_LAB_AMBIENT_LABELS[effect]}`;
  }

  applyAmbientIntensity(intensity: AmbientEffectIntensity): void {
    this.options.getEngine().applyScenario({ ambientIntensity: intensity });
    this.statusLine = `氛围强度：${intensity}`;
  }

  applyOtaSlider(blocks: number): void {
    const phase: DevOtaDryRunPhase =
      blocks <= 0
        ? 'idle'
        : blocks >= FOT_CONSTANTS.BLOCKS
          ? 'final_ack_90_8b_ff'
          : blocks >= FOT_CONSTANTS.BLOCKS - 25
            ? 'streaming_99'
            : 'streaming_50';
    void this.runAction('ota_dry_run', { phase, blocksSent: blocks });
  }

  applyPlatformPreset(
    presetId: Parameters<DevLabEngine['applyScenario']>[0]['platformOverride'],
    label?: string,
  ): void {
    this.options.getEngine().applyScenario({ platformOverride: presetId ?? null });
    this.statusLine = presetId ? `平台能力已覆写：${label ?? presetId}` : '已恢复真实宿主平台能力';
  }

  clearToasts(): void {
    this.options.clearToasts();
    this.statusLine = '已清空 Toast 队列';
  }

  applyAiOutcome(outcome: DevAiSimulationOutcome): void {
    void this.runAction('ai_simulate', { outcome, providerKind: this.selectedAiProtocol });
  }

  applyCommunityBoundary(state: DevCommunityBoundaryState): void {
    void this.runAction('community_boundary', { state });
  }

  applyAppearanceMode(mode: AppearanceMode): void {
    this.options.setAppearanceMode(mode);
    this.statusLine = `外观模式：${mode}`;
  }

  applySystemScheme(scheme: 'auto' | 'light' | 'dark'): void {
    if (scheme === 'auto') {
      this.options.getEngine().applyScenario({ systemSchemeOverride: null });
      this.options.setAppearanceMode('system');
      this.statusLine = '系统明暗覆写已清除';
      return;
    }
    this.options.setAppearanceMode('system');
    this.options.getEngine().applyScenario({ systemSchemeOverride: scheme });
    this.statusLine = `已模拟系统外观：${scheme}`;
  }

  applyThemeOverride(theme: StudioThemeId): void {
    this.options.getEngine().applyScenario({ themeOverride: theme });
    this.statusLine = `主题覆写：${theme}`;
  }

  applyReducedMotion(mode: 'auto' | 'reduce' | 'full'): void {
    const next = mode === 'auto' ? null : mode === 'reduce';
    this.options.getEngine().applyScenario({ reducedMotionOverride: next });
    this.statusLine = `减弱动效覆写：${mode}`;
  }

  toggleSafeAreaGrid(): void {
    const engine = this.options.getEngine();
    engine.safeAreaGridEnabled = !engine.safeAreaGridEnabled;
    this.statusLine = engine.safeAreaGridEnabled
      ? '安全区网格辅助线已开启'
      : '安全区网格辅助线已关闭';
  }

  runInvariants(): void {
    const report = this.options.getEngine().runRuntimeInvariants();
    this.statusLine = `不变量体检完成：${report.status}（${report.passCount}/${report.checks.length}）`;
  }
}
