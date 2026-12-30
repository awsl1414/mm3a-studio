<script lang="ts">
import {
  Activity,
  Bell,
  CalendarClock,
  Cpu,
  Database,
  Eye,
  FlaskConical,
  HardDriveDownload,
  MonitorSmartphone,
  RotateCcw,
  ShieldAlert,
  Sparkles,
  X,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { FOT_CONSTANTS } from '../../lib/constants';
import {
  DEV_AI_PROTOCOLS,
  DEV_AMBIENT_EFFECTS,
  DEV_FESTIVAL_CLOCK_PRESETS,
  DEV_MASCOT_EXPRESSIONS,
  DEV_MASCOT_POSES,
  DEV_NOTIFICATION_CATEGORIES,
  DEV_PLATFORM_PRESETS,
  DEV_TIME_OF_DAY_PRESETS,
  type DevAiSimulationOutcome,
  type DevCommunityBoundaryState,
  type DevHardwareFaultId,
  type DevLabEngine,
  type DevOtaDryRunPhase,
  type DevSecretReplayId,
  type DevTransportModeOverride,
  type DevVuWaveformMode,
  devLabEngine as defaultDevLabEngine,
} from '../../lib/dev/dev-lab-engine.svelte';
import {
  MASCOT_DEPARTURE_REASONS,
  MASCOT_RETURN_REASONS,
  type MascotDepartureReason,
  type MascotReturnReason,
} from '../../lib/mascot-pet-machine';
import {
  aiStore,
  ambientStore,
  deviceStore,
  logsStore,
  mascotStore,
  otaStore,
  themeStore,
  toastStore,
} from '../../lib/stores';
import type {
  AiRemoteProviderKind,
  AmbientEffectIntensity,
  AmbientVisualEffect,
  NotificationCategory,
  StudioThemeId,
} from '../../lib/types';
import { StudioSlider } from '../ui';

type DevLabTabId =
  'device' | 'time_eggs' | 'mascot' | 'ota' | 'platform' | 'comms' | 'storage' | 'visual';

interface Props {
  open?: boolean;
  onClose?: () => void;
  engine?: DevLabEngine;
  bindDefaultStores?: boolean;
}

let {
  open = true,
  onClose,
  engine = defaultDevLabEngine,
  bindDefaultStores = true,
}: Props = $props();

const TABS: ReadonlyArray<{ id: DevLabTabId; label: string }> = [
  { id: 'device', label: '设备与信号' },
  { id: 'time_eggs', label: '时间与彩蛋' },
  { id: 'mascot', label: '米娅编排' },
  { id: 'ota', label: 'OTA 演练' },
  { id: 'platform', label: '5 端平台' },
  { id: 'comms', label: '通知/AI/社区' },
  { id: 'storage', label: '存储维护' },
  { id: 'visual', label: '视觉与体检' },
];

const DEPARTURE_LABELS: Readonly<Record<MascotDepartureReason, string>> = {
  user_summon: '主动呼唤离位',
  music_groove: '音乐律动离位',
  popover_visit: '拜访托盘浮窗',
  weather_wonder: '观赏氛围天气',
  curious_patrol: '好奇巡逻桌宠',
};

const RETURN_LABELS: Readonly<Record<MascotReturnReason, string>> = {
  user_recall: '主动召回归位',
  focus_tuning: '专注调音归位',
  sleepy_rest: '深夜困倦休息',
  pure_monitor: '纯净监听收起',
  drag_home: '拖拽送回侧栏',
};

const AMBIENT_LABELS: Readonly<Record<AmbientVisualEffect, string>> = {
  off: '关闭',
  snowfall: '冬日初雪',
  'sakura-petals': '樱瓣飘落',
  'starlight-aurora': '星月极光',
  'soundwave-fireflies': '声波流萤',
  'festive-seasonal': '节日限定',
};

const NOTIFICATION_LABELS: Readonly<Record<NotificationCategory, string>> = {
  deviceEvents: '设备事件',
  otaEvents: 'OTA 升级',
  automationAndPower: '自动化/电源',
  careGreetings: '时段问候',
  trayHints: '托盘提示',
  test: '通用测试',
};

const AI_PROTOCOL_LABELS: Readonly<Record<AiRemoteProviderKind, string>> = {
  openai_responses: 'OpenAI Responses',
  openai_chat_completions: 'OpenAI Chat',
  anthropic_messages: 'Anthropic Claude',
  google_gemini: 'Google Gemini',
};

const OTA_PHASE_BUTTONS: ReadonlyArray<{ id: DevOtaDryRunPhase; label: string }> = [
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

const SECRET_REPLAY_BUTTONS: ReadonlyArray<{ id: DevSecretReplayId; label: string }> = [
  { id: 'konami', label: 'Konami' },
  { id: 'snow', label: 'snow' },
  { id: 'xmas', label: 'xmas' },
  { id: 'sakura', label: 'sakura' },
  { id: 'gift', label: 'gift' },
];

let activeTab = $state<DevLabTabId>('device');
let dateInput = $state<string>('2026-12-25');
let hourInput = $state<number>(20);
let minuteInput = $state<number>(0);
let selectedAiProtocol = $state<AiRemoteProviderKind>('openai_responses');
let statusLine = $state<string>('非正式环境调试引擎就绪');
let liveFps = $state<number>(0);
let viewportWidth = $state<number>(typeof window !== 'undefined' ? window.innerWidth : 0);
let viewportHeight = $state<number>(typeof window !== 'undefined' ? window.innerHeight : 0);

let vuPercent = $derived(
  engine.virtualVuLevel !== null ? Math.round(engine.virtualVuLevel * 100) : 0,
);
let otaPercent = $derived(
  Math.min(100, Math.round((engine.otaDryRunBlocksSent / Math.max(1, FOT_CONSTANTS.BLOCKS)) * 100)),
);
let effectivePlatform = $derived(engine.platformOverride ?? deviceStore.snapshot.platform);
let effectiveClockLabel = $derived.by(() => {
  const d = engine.effectiveNow;
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
});

onMount(() => {
  if (bindDefaultStores) {
    engine.bindStores({
      deviceStore,
      otaStore,
      themeStore,
      ambientStore,
      mascotStore,
      aiStore,
      toastStore,
      logsStore,
    });
  }
  engine.attachGlobalErrorCounters();
  void engine.triggerAction('storage_maintenance', { mode: 'refresh' });

  return () => {
    engine.stopVuGenerator();
  };
});

$effect(() => {
  if (!open || activeTab !== 'visual' || typeof requestAnimationFrame !== 'function') {
    liveFps = 0;
    return;
  }
  let rafId = 0;
  let frames = 0;
  let lastSample = performance.now();

  const tickFps = (now: number) => {
    frames += 1;
    const elapsed = now - lastSample;
    if (elapsed >= 500) {
      liveFps = Math.round((frames * 1000) / elapsed);
      frames = 0;
      lastSample = now;
    }
    rafId = requestAnimationFrame(tickFps);
  };
  rafId = requestAnimationFrame(tickFps);

  return () => {
    cancelAnimationFrame(rafId);
  };
});

function handleWindowKeydown(event: KeyboardEvent): void {
  if (!open) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    onClose?.();
  }
}

function handleWindowResize(): void {
  if (typeof window === 'undefined') return;
  viewportWidth = window.innerWidth;
  viewportHeight = window.innerHeight;
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  return `${(kb / 1024).toFixed(2)} MB`;
}

function handleResetAll(): void {
  engine.resetAll();
  statusLine = '已还原全部非生产调试覆写';
}

function handleTrackPreset(
  preset: 'stock' | 'v2-lite' | 'v2-full-8' | 'v2-full-18' | 'v2-debug' | 'offline' | 'linux-udev',
): void {
  if (preset === 'offline') {
    engine.applyScenario({ online: false, transportMode: 'disconnected' });
    statusLine = '已切换：离线 Fail-Closed 态';
    return;
  }
  if (preset === 'linux-udev') {
    engine.applyScenario({
      track: 'Stock125',
      online: false,
      transportMode: 'disconnected',
      platformOverride: 'linux',
    });
    deviceStore.linuxUsbPermission = {
      supported: true,
      state: 'permission_denied',
      ruleInstalled: false,
      rulePath: '/etc/udev/rules.d/70-mm3a-studio.rules',
      deviceDetected: true,
      hidrawNodes: ['/dev/hidraw3'],
      pkexecAvailable: true,
      manualCommand: 'sudo udevadm control --reload-rules && sudo udevadm trigger',
    };
    statusLine = '已注入：Linux hidraw 权限拒绝异常态';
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
    engine.applyScenario({ track: 'V2Debug', online: true, peqBandCount: 8 });
  }
  statusLine = `轨道已切换：${preset}`;
}

function handleTransportMode(mode: DevTransportModeOverride): void {
  engine.applyScenario({ transportMode: mode, online: mode !== 'disconnected' });
  statusLine = `链路已切换：${mode}`;
}

function handleVuWaveform(mode: DevVuWaveformMode): void {
  if (mode === 'off') {
    engine.setVirtualVuLevel(null);
    statusLine = '虚拟 VU 信号已停止';
    return;
  }
  if (mode === 'manual') {
    engine.setVirtualVuLevel(engine.virtualVuLevel ?? 0.55);
    statusLine = '虚拟 VU 切换为手动滑块';
    return;
  }
  engine.startVuGenerator(mode);
  statusLine = `虚拟 VU 波形发生器运行中：${mode}`;
}

async function runFault(fault: DevHardwareFaultId): Promise<void> {
  const res = await engine.triggerAction('hardware_fault', { fault });
  statusLine = res.summary;
}

function handleApplyCustomClock(): void {
  try {
    engine.setClockDateAndHour(dateInput, hourInput, minuteInput);
    statusLine = `虚拟时钟已设定：${dateInput} ${String(hourInput).padStart(2, '0')}:${String(minuteInput).padStart(2, '0')}`;
  } catch (err) {
    statusLine = err instanceof Error ? err.message : '日期格式无效';
  }
}

function handleApplyClockPreset(
  presetId:
    | (typeof DEV_FESTIVAL_CLOCK_PRESETS)[number]['id']
    | (typeof DEV_TIME_OF_DAY_PRESETS)[number]['id'],
): void {
  const d = engine.applyClockPreset(presetId);
  const pad = (n: number) => String(n).padStart(2, '0');
  dateInput = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  hourInput = d.getHours();
  minuteInput = d.getMinutes();
  statusLine = `时间旅行瞬移：${presetId}`;
}

async function runAction(
  action: Parameters<DevLabEngine['triggerAction']>[0],
  payload?: Record<string, unknown>,
): Promise<void> {
  const res = await engine.triggerAction(action, payload);
  statusLine = res.summary;
}

function handleAmbientEffect(effect: AmbientVisualEffect): void {
  engine.applyScenario({ ambientEffect: effect });
  statusLine = `氛围特效：${AMBIENT_LABELS[effect]}`;
}

function handleAmbientIntensity(intensity: AmbientEffectIntensity): void {
  engine.applyScenario({ ambientIntensity: intensity });
  statusLine = `氛围强度：${intensity}`;
}

function handleOtaSlider(blocks: number): void {
  const phase: DevOtaDryRunPhase =
    blocks <= 0
      ? 'idle'
      : blocks >= FOT_CONSTANTS.BLOCKS
        ? 'final_ack_90_8b_ff'
        : blocks >= FOT_CONSTANTS.BLOCKS - 25
          ? 'streaming_99'
          : 'streaming_50';
  void runAction('ota_dry_run', { phase, blocksSent: blocks });
}

function handleAiOutcome(outcome: DevAiSimulationOutcome): void {
  void runAction('ai_simulate', { outcome, providerKind: selectedAiProtocol });
}

function handleCommunityBoundary(state: DevCommunityBoundaryState): void {
  void runAction('community_boundary', { state });
}

function handleSystemScheme(scheme: 'auto' | 'light' | 'dark'): void {
  if (scheme === 'auto') {
    engine.applyScenario({ systemSchemeOverride: null });
    themeStore.setFollowSystem(true);
    statusLine = '系统明暗覆写已清除';
    return;
  }
  themeStore.setFollowSystem(true);
  engine.applyScenario({ systemSchemeOverride: scheme });
  statusLine = `已模拟系统外观：${scheme}`;
}

function handleThemeOverride(theme: StudioThemeId): void {
  engine.applyScenario({ themeOverride: theme });
  statusLine = `主题覆写：${theme}`;
}

function handleReducedMotion(mode: 'auto' | 'reduce' | 'full'): void {
  const next = mode === 'auto' ? null : mode === 'reduce';
  engine.applyScenario({ reducedMotionOverride: next });
  statusLine = `减弱动效覆写：${mode}`;
}

function handleRunInvariants(): void {
  const report = engine.runRuntimeInvariants();
  statusLine = `不变量体检完成：${report.status}（${report.passCount}/${report.checks.length}）`;
}
</script>

<svelte:window onkeydown={handleWindowKeydown} onresize={handleWindowResize} />

{#if engine.safeAreaGridEnabled}
  <div
    class="dev-safe-area-grid pointer-events-none fixed inset-0 z-[85]"
    aria-hidden="true"
    data-testid="dev-lab-safe-area-grid"
  >
    <div class="dev-safe-area-frame"></div>
  </div>
{/if}

{#if open}
  <aside
    class="dev-lab-drawer fixed top-0 right-0 bottom-0 z-[90] flex w-[min(468px,94vw)] flex-col border-l border-studio-border bg-studio-surface/95 text-studio-ink shadow-2xl"
    aria-label="MM3A Dev Lab Drawer"
    data-testid="dev-lab-drawer"
  >
    <!-- 顶部栏：标示 + 还原全部覆写 + 关闭 -->
    <header class="flex items-center justify-between gap-2 border-b border-studio-border-soft px-3.5 py-2.5">
      <div class="flex min-w-0 items-center gap-2">
        <span class="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-accent-amber/15 text-accent-amber">
          <FlaskConical class="h-4 w-4" />
        </span>
        <div class="min-w-0">
          <div class="flex items-center gap-1.5">
            <h2 class="truncate text-sm font-semibold tracking-tight text-studio-ink">Dev Lab</h2>
            <span class="rounded bg-accent-amber/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-accent-amber">
              NON-PROD
            </span>
            {#if engine.activeOverrideCount > 0}
              <span
                class="rounded bg-accent-cyan/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-accent-cyan"
                data-testid="dev-lab-override-count"
              >
                {engine.activeOverrideCount} 项覆写
              </span>
            {/if}
          </div>
          <p class="truncate font-mono text-[10px] text-studio-muted">{effectiveClockLabel}</p>
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-panel px-2 py-1 text-xs font-medium text-studio-ink transition-colors hover:bg-studio-elevated focus-visible:outline-2 focus-visible:outline-accent-cyan"
          onclick={handleResetAll}
          data-testid="dev-lab-reset-all"
        >
          <RotateCcw class="h-3.5 w-3.5" />
          <span>一键还原全部覆写</span>
        </button>
        <button
          type="button"
          class="inline-flex h-7 w-7 items-center justify-center rounded-lg border border-studio-border bg-studio-panel text-studio-muted transition-colors hover:bg-studio-elevated hover:text-studio-ink focus-visible:outline-2 focus-visible:outline-accent-cyan"
          aria-label="关闭调试抽屉 (Escape)"
          onclick={() => onClose?.()}
          data-testid="dev-lab-close"
        >
          <X class="h-4 w-4" />
        </button>
      </div>
    </header>

    <!-- 8 大模块标签条 -->
    <div
      class="grid grid-cols-4 gap-1 border-b border-studio-border-soft bg-studio-panel/60 p-2"
      role="tablist"
      aria-label="Dev Lab Modules"
    >
      {#each TABS as tab (tab.id)}
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === tab.id}
          data-testid={`dev-lab-tab-${tab.id}`}
          class={[
            'flex items-center justify-center gap-1 rounded-md px-1.5 py-1.5 text-[11px] font-medium transition-colors focus-visible:outline-2 focus-visible:outline-accent-cyan',
            activeTab === tab.id
              ? 'bg-accent-cyan text-studio-on-accent shadow-xs'
              : 'bg-studio-surface/75 text-studio-muted hover:bg-studio-elevated hover:text-studio-ink',
          ]}
          onclick={() => {
            activeTab = tab.id;
          }}
        >
          {#if tab.id === 'device'}
            <Cpu class="h-3 w-3 shrink-0" />
          {:else if tab.id === 'time_eggs'}
            <CalendarClock class="h-3 w-3 shrink-0" />
          {:else if tab.id === 'mascot'}
            <Sparkles class="h-3 w-3 shrink-0" />
          {:else if tab.id === 'ota'}
            <HardDriveDownload class="h-3 w-3 shrink-0" />
          {:else if tab.id === 'platform'}
            <MonitorSmartphone class="h-3 w-3 shrink-0" />
          {:else if tab.id === 'comms'}
            <Bell class="h-3 w-3 shrink-0" />
          {:else if tab.id === 'storage'}
            <Database class="h-3 w-3 shrink-0" />
          {:else}
            <Eye class="h-3 w-3 shrink-0" />
          {/if}
          <span class="truncate">{tab.label}</span>
        </button>
      {/each}
    </div>

    <!-- 抽屉主体 -->
    <div class="flex-1 space-y-3 overflow-y-auto px-3.5 py-3 text-xs">
      <!-- 1. 设备与信号 -->
      {#if activeTab === 'device'}
        <section class="dev-section">
          <h3 class="dev-section-title">固件轨道与设备态秒切</h3>
          <div class="grid grid-cols-2 gap-1.5">
            <button type="button" class="dev-chip" onclick={() => handleTrackPreset('stock')}>
              Stock 1.2.5
            </button>
            <button type="button" class="dev-chip" onclick={() => handleTrackPreset('v2-lite')}>
              v2-lite
            </button>
            <button type="button" class="dev-chip" onclick={() => handleTrackPreset('v2-full-8')}>
              v2-full (8段)
            </button>
            <button type="button" class="dev-chip" onclick={() => handleTrackPreset('v2-full-18')}>
              v2-full (18段)
            </button>
            <button type="button" class="dev-chip" onclick={() => handleTrackPreset('v2-debug')}>
              v2-debug
            </button>
            <button type="button" class="dev-chip" onclick={() => handleTrackPreset('offline')}>
              离线 Fail-Closed
            </button>
            <button
              type="button"
              class="dev-chip col-span-2"
              onclick={() => handleTrackPreset('linux-udev')}
            >
              异常：Linux hidraw 权限拒绝
            </button>
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">传输链路模式</h3>
          <div class="grid grid-cols-4 gap-1.5">
            {#each ['usb', 'ble', 'dual', 'disconnected'] as mode (mode)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': engine.transportMode === mode }]}
                onclick={() => handleTransportMode(mode as DevTransportModeOverride)}
              >
                {mode === 'dual' ? '双模' : mode === 'disconnected' ? '断开' : mode.toUpperCase()}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">虚拟 VU 电平与波形发生器</h3>
            <span class="font-mono text-[11px] text-accent-cyan">{vuPercent}%</span>
          </div>
          <StudioSlider
            value={vuPercent}
            min={0}
            max={100}
            step={1}
            ariaLabel="虚拟 VU 电平滑块"
            accentColor="var(--color-accent-cyan)"
            oninput={(val) => engine.setVirtualVuLevel(val / 100)}
          />
          <div class="h-2 w-full overflow-hidden rounded-full bg-studio-elevated">
            <div
              class="h-full rounded-full bg-accent-cyan transition-[width] duration-75"
              style:width={`${vuPercent}%`}
            ></div>
          </div>
          <div class="grid grid-cols-5 gap-1">
            {#each ['manual', 'sine', 'pulse', 'pink', 'off'] as wave (wave)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': engine.vuWaveformMode === wave }]}
                onclick={() => handleVuWaveform(wave as DevVuWaveformMode)}
              >
                {wave === 'manual'
                  ? '手动'
                  : wave === 'sine'
                    ? '正弦'
                    : wave === 'pulse'
                      ? '脉冲'
                      : wave === 'pink'
                        ? '粉噪'
                        : '停止'}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">硬件故障注入演练</h3>
          <div class="grid grid-cols-2 gap-1.5">
            <button type="button" class="dev-chip" onclick={() => void runFault('flash_protection')}>
              Flash 保护拦截
            </button>
            <button type="button" class="dev-chip" onclick={() => void runFault('hid_collision')}>
              HID 0x4B 冲突
            </button>
            <button type="button" class="dev-chip" onclick={() => void runFault('wake_reconnect')}>
              休眠唤醒重连
            </button>
            <button type="button" class="dev-chip" onclick={() => void runFault('clear')}>
              清除故障状态
            </button>
          </div>
        </section>

      <!-- 2. 时间旅行与彩蛋 -->
      {:else if activeTab === 'time_eggs'}
        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">虚拟时钟覆写</h3>
            <button
              type="button"
              class="text-[11px] font-medium text-accent-cyan underline-offset-2 hover:underline"
              onclick={() => {
                engine.resetClock();
                statusLine = '已恢复系统实时时钟';
              }}
            >
              恢复实时时钟
            </button>
          </div>
          <div class="grid grid-cols-[1fr_64px_64px] gap-1.5">
            <input
              type="date"
              bind:value={dateInput}
              aria-label="虚拟日期"
              class="dev-input"
            />
            <input
              type="number"
              min={0}
              max={23}
              bind:value={hourInput}
              aria-label="虚拟小时"
              class="dev-input font-mono"
            />
            <input
              type="number"
              min={0}
              max={59}
              bind:value={minuteInput}
              aria-label="虚拟分钟"
              class="dev-input font-mono"
            />
          </div>
          <button
            type="button"
            class="dev-chip dev-chip-active w-full"
            onclick={handleApplyCustomClock}
          >
            应用虚拟日期与时刻
          </button>
          <div class="grid grid-cols-3 gap-1.5">
            {#each DEV_TIME_OF_DAY_PRESETS as tod (tod.id)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': engine.clockPresetId === tod.id }]}
                onclick={() => handleApplyClockPreset(tod.id)}
              >
                {tod.labelZh}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">15 大国内与流行节日瞬移</h3>
            <button
              type="button"
              class="text-[11px] text-studio-muted hover:text-studio-ink"
              onclick={() => engine.applyScenario({ festivalId: null })}
            >
              清除节日预览
            </button>
          </div>
          <div class="grid grid-cols-3 gap-1">
            {#each DEV_FESTIVAL_CLOCK_PRESETS as fest (fest.id)}
              <button
                type="button"
                class={[
                  'dev-chip',
                  { 'dev-chip-active': engine.effectiveFestivalId === fest.id },
                ]}
                onclick={() => handleApplyClockPreset(fest.id)}
              >
                {fest.labelZh}
              </button>
            {/each}
          </div>
          <div class="grid grid-cols-3 gap-1.5 pt-1">
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('festival_drop', { count: 5 })}
            >
              礼盒空投
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('festival_drop', { count: 10, burst: true })}
            >
              礼盒连发
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('fireworks', { variant: 'celebration' })}
            >
              星尘烟花
            </button>
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">6 氛围特效与强度直切</h3>
          <div class="grid grid-cols-3 gap-1">
            {#each DEV_AMBIENT_EFFECTS as eff (eff)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': engine.ambientEffect === eff }]}
                onclick={() => handleAmbientEffect(eff)}
              >
                {AMBIENT_LABELS[eff]}
              </button>
            {/each}
          </div>
          <div class="grid grid-cols-3 gap-1">
            {#each ['subtle', 'balanced', 'vivid'] as level (level)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': engine.ambientIntensity === level }]}
                onclick={() => handleAmbientIntensity(level as AmbientEffectIntensity)}
              >
                {level}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">VDSF 超频与秘密口令回放</h3>
          <div class="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('vdsf_overdrive', { mode: 'unlock' })}
            >
              解锁 VDSF 超频
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('vdsf_overdrive', { mode: 'reset' })}
            >
              重置 VDSF 解锁态
            </button>
          </div>
          <div class="grid grid-cols-5 gap-1">
            {#each SECRET_REPLAY_BUTTONS as item (item.id)}
              <button
                type="button"
                class="dev-chip font-mono"
                onclick={() => void runAction('secret_keyword', { keyword: item.id })}
              >
                {item.label}
              </button>
            {/each}
          </div>
        </section>

      <!-- 3. 米娅桌宠编排 -->
      {:else if activeTab === 'mascot'}
        <section class="dev-section">
          <h3 class="dev-section-title">5 种离位剧情演出</h3>
          <div class="grid grid-cols-2 gap-1.5">
            {#each MASCOT_DEPARTURE_REASONS as reason (reason)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': mascotStore.departureReason === reason }]}
                onclick={() => void runAction('mascot_departure', { reason })}
              >
                {DEPARTURE_LABELS[reason]}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">5 种归位剧情演出</h3>
          <div class="grid grid-cols-2 gap-1.5">
            {#each MASCOT_RETURN_REASONS as reason (reason)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': mascotStore.returnReason === reason }]}
                onclick={() => void runAction('mascot_return', { reason })}
              >
                {RETURN_LABELS[reason]}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">表情与姿态直切</h3>
            <button
              type="button"
              class="text-[11px] text-accent-cyan hover:underline"
              onclick={() => void runAction('mascot_expression', { expression: null, pose: null })}
            >
              恢复自动派生
            </button>
          </div>
          <div class="grid grid-cols-3 gap-1">
            {#each DEV_MASCOT_EXPRESSIONS as expr (expr)}
              <button
                type="button"
                class={[
                  'dev-chip font-mono text-[10px]',
                  { 'dev-chip-active': engine.mascotExpressionOverride === expr },
                ]}
                onclick={() => void runAction('mascot_expression', { expression: expr })}
              >
                {expr}
              </button>
            {/each}
          </div>
          <div class="grid grid-cols-3 gap-1 pt-1">
            {#each DEV_MASCOT_POSES as pose (pose)}
              <button
                type="button"
                class={[
                  'dev-chip font-mono text-[10px]',
                  { 'dev-chip-active': engine.mascotPoseOverride === pose },
                ]}
                onclick={() => void runAction('mascot_expression', { pose })}
              >
                {pose}
              </button>
            {/each}
          </div>
          <button
            type="button"
            class="dev-chip w-full"
            onclick={() => void runAction('mascot_expression', { expression: 'happy_tap', tap: true })}
          >
            触发摸头开心互动
          </button>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">独立桌宠与托盘窗口联调</h3>
          <div class="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': mascotStore.desktopActive }]}
              onclick={() => void runAction('mascot_window_toggle', { target: 'pet' })}
            >
              桌宠窗：{mascotStore.desktopActive ? '显示中' : '已隐藏'}
            </button>
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': engine.popoverDebugVisible }]}
              onclick={() => void runAction('mascot_window_toggle', { target: 'popover' })}
            >
              托盘浮窗：{engine.popoverDebugVisible ? '模拟展开' : '模拟收起'}
            </button>
          </div>
        </section>

      <!-- 4. OTA 演练台 -->
      {:else if activeTab === 'ota'}
        <div
          class="flex items-start gap-2 rounded-lg border border-accent-amber/40 bg-accent-amber/10 p-2.5 text-accent-amber"
          role="status"
          data-testid="dev-lab-ota-dryrun-banner"
        >
          <ShieldAlert class="mt-0.5 h-4 w-4 shrink-0" />
          <div class="leading-relaxed">
            <p class="font-semibold">仅仿真演练，不触碰真机</p>
            <p class="text-[11px] text-studio-ink/90">
              所有阶段瞬移与 1,674 块进度滑块均运行于前端状态沙盒，绝不下发任何 BLE FF15 写入指令。
            </p>
          </div>
        </div>

        <section class="dev-section">
          <h3 class="dev-section-title">Dry-Run 阶段一键瞬移</h3>
          <div class="grid grid-cols-3 gap-1.5">
            {#each OTA_PHASE_BUTTONS as btn (btn.id)}
              <button
                type="button"
                class={['dev-chip', { 'dev-chip-active': engine.otaDryRunPhase === btn.id }]}
                onclick={() => void runAction('ota_dry_run', { phase: btn.id })}
              >
                {btn.label}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">1,674 块进度滑块</h3>
            <span class="font-mono text-[11px] text-accent-amber">
              {engine.otaDryRunBlocksSent} / {FOT_CONSTANTS.BLOCKS} ({otaPercent}%)
            </span>
          </div>
          <StudioSlider
            value={engine.otaDryRunBlocksSent}
            min={0}
            max={FOT_CONSTANTS.BLOCKS}
            step={1}
            ariaLabel="OTA 仿真块进度滑块"
            accentColor="var(--color-accent-amber)"
            oninput={(val) => handleOtaSlider(val)}
          />
          <div class="grid grid-cols-2 gap-2 rounded-lg bg-studio-panel p-2 font-mono text-[11px]">
            <div>
              <span class="text-studio-muted">phase:</span>
              <span class="ml-1 font-semibold">{otaStore.otaProgress.phase}</span>
            </div>
            <div>
              <span class="text-studio-muted">hold:</span>
              <span class="ml-1 font-semibold">{otaStore.holdRemainingSec}s</span>
            </div>
          </div>
        </section>

      <!-- 5. 5 端平台与视口 -->
      {:else if activeTab === 'platform'}
        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">5 端平台能力覆写</h3>
            <button
              type="button"
              class="text-[11px] text-accent-cyan hover:underline"
              onclick={() => {
                engine.applyScenario({ platformOverride: null });
                statusLine = '已恢复真实宿主平台能力';
              }}
            >
              恢复宿主平台
            </button>
          </div>
          <div class="grid grid-cols-2 gap-1.5">
            {#each DEV_PLATFORM_PRESETS as preset (preset.id)}
              <button
                type="button"
                class={[
                  'flex flex-col items-start rounded-lg border px-2.5 py-2 text-left transition-colors focus-visible:outline-2 focus-visible:outline-accent-cyan',
                  engine.platformPreset === preset.id
                    ? 'border-accent-cyan bg-accent-cyan/15 text-studio-ink'
                    : 'border-studio-border bg-studio-panel/75 text-studio-ink hover:bg-studio-elevated',
                ]}
                onclick={() => {
                  engine.applyScenario({ platformOverride: preset.id });
                  statusLine = `平台能力已覆写：${preset.label}`;
                }}
              >
                <span class="text-xs font-semibold">{preset.label}</span>
                <span class="text-[10px] text-studio-muted">{preset.subtitle}</span>
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">当前生效能力矩阵与视口</h3>
          <div class="grid grid-cols-2 gap-1.5 rounded-lg bg-studio-panel p-2.5 font-mono text-[11px]">
            <div>os: <strong>{effectivePlatform.os}</strong></div>
            <div>mobile: <strong>{effectivePlatform.isMobile ? 'yes' : 'no'}</strong></div>
            <div>usbHid: <strong>{effectivePlatform.supportsUsbHid ? 'yes' : 'no'}</strong></div>
            <div>ble: <strong>{effectivePlatform.supportsBle ? 'yes' : 'no'}</strong></div>
            <div>tray: <strong>{effectivePlatform.supportsTray ? 'yes' : 'no'}</strong></div>
            <div>hotkeys: <strong>{effectivePlatform.supportsGlobalShortcuts ? 'yes' : 'no'}</strong></div>
            <div class="col-span-2 border-t border-studio-border-soft pt-1 text-studio-muted">
              viewport: {viewportWidth} × {viewportHeight} px
            </div>
          </div>
        </section>

      <!-- 6. 通知 / AI / 社区 -->
      {:else if activeTab === 'comms'}
        <section class="dev-section">
          <h3 class="dev-section-title">系统原生通知各类别试发</h3>
          <div class="grid grid-cols-3 gap-1.5">
            {#each DEV_NOTIFICATION_CATEGORIES as category (category)}
              <button
                type="button"
                class="dev-chip"
                onclick={() => void runAction('system_notification', { category })}
              >
                {NOTIFICATION_LABELS[category]}
              </button>
            {/each}
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">Toast 队列连发压测</h3>
          <div class="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('toast_stress', { count: 4 })}
            >
              混合连发 4 条
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() =>
                void runAction('toast_stress', { count: 6, tones: ['warning', 'error'] })}
            >
              告警/错误连发 6 条
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('toast_stress', { count: 3, tones: ['quote'] })}
            >
              声学语录连发
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => {
                toastStore.clear();
                statusLine = '已清空 Toast 队列';
              }}
            >
              清空 Toast 队列
            </button>
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">AI 4 协议响应与降级模拟</h3>
          <div class="grid grid-cols-2 gap-1">
            {#each DEV_AI_PROTOCOLS as proto (proto)}
              <button
                type="button"
                class={['dev-chip text-[11px]', { 'dev-chip-active': selectedAiProtocol === proto }]}
                onclick={() => {
                  selectedAiProtocol = proto;
                }}
              >
                {AI_PROTOCOL_LABELS[proto]}
              </button>
            {/each}
          </div>
          <div class="grid grid-cols-3 gap-1.5 pt-1">
            <button type="button" class="dev-chip" onclick={() => handleAiOutcome('success')}>
              成功建议
            </button>
            <button type="button" class="dev-chip" onclick={() => handleAiOutcome('rate_limit_429')}>
              429 限流
            </button>
            <button type="button" class="dev-chip" onclick={() => handleAiOutcome('timeout')}>
              请求超时
            </button>
            <button type="button" class="dev-chip" onclick={() => handleAiOutcome('unauthorized_401')}>
              401 鉴权失败
            </button>
            <button
              type="button"
              class="dev-chip col-span-2"
              onclick={() => handleAiOutcome('offline_fallback')}
            >
              降级离线规则引擎
            </button>
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">社区边界态注入</h3>
          <div class="grid grid-cols-3 gap-1.5">
            <button type="button" class="dev-chip" onclick={() => handleCommunityBoundary('ok')}>
              正常态
            </button>
            <button type="button" class="dev-chip" onclick={() => handleCommunityBoundary('api_error')}>
              API 异常
            </button>
            <button type="button" class="dev-chip" onclick={() => handleCommunityBoundary('empty')}>
              空列表
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => handleCommunityBoundary('rate_limited')}
            >
              429 限流
            </button>
            <button
              type="button"
              class="dev-chip col-span-2"
              onclick={() => handleCommunityBoundary('auth_expired')}
            >
              登录会话过期
            </button>
          </div>
        </section>

      <!-- 7. 存储与维护 -->
      {:else if activeTab === 'storage'}
        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">维护操作</h3>
            {#if engine.maintenanceReport}
              <span
                class={[
                  'rounded px-1.5 py-0.5 font-mono text-[10px] font-semibold',
                  engine.maintenanceReport.dbIntegrityOk
                    ? 'bg-accent-emerald/15 text-accent-emerald'
                    : 'bg-accent-rose/15 text-accent-rose',
                ]}
              >
                {engine.maintenanceReport.dbIntegrityOk ? 'INTEGRITY OK' : 'INTEGRITY WARN'}
              </span>
            {/if}
          </div>
          <div class="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('storage_maintenance', { mode: 'refresh' })}
            >
              刷新维护报告
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('storage_maintenance', { mode: 'run_gc' })}
            >
              运行常规整理
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('storage_maintenance', { mode: 'aggressive_gc' })}
            >
              深度清理缓存 GC
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => void runAction('storage_maintenance', { mode: 'reset_prompts' })}
            >
              重置首次/每日提示
            </button>
          </div>
        </section>

        {#if engine.maintenanceReport}
          <section class="dev-section">
            <h3 class="dev-section-title">8 表统计与空间占用</h3>
            <div class="grid grid-cols-2 gap-1.5 rounded-lg bg-studio-panel p-2.5 font-mono text-[11px]">
              <div>peq_profiles: <strong>{engine.maintenanceReport.storageStats.peqProfiles}</strong></div>
              <div>custom_targets: <strong>{engine.maintenanceReport.storageStats.customTargetCurves}</strong></div>
              <div>room_measures: <strong>{engine.maintenanceReport.storageStats.roomMeasurements}</strong></div>
              <div>favorites_cache: <strong>{engine.maintenanceReport.storageStats.communityFavoritesCache}</strong></div>
              <div>ai_convs: <strong>{engine.maintenanceReport.storageStats.aiConversations}</strong></div>
              <div>ai_messages: <strong>{engine.maintenanceReport.storageStats.aiMessages}</strong></div>
              <div>app_kv_state: <strong>{engine.maintenanceReport.storageStats.appKvState}</strong></div>
              <div>asset_blobs: <strong>{engine.maintenanceReport.storageStats.assetBlobs}</strong></div>
              <div class="col-span-2 border-t border-studio-border-soft pt-1 text-studio-muted">
                DB {formatBytes(engine.maintenanceReport.storageStats.dbBytes)} · Blobs{' '}
                {formatBytes(engine.maintenanceReport.storageStats.blobsBytes)} · Cache{' '}
                {formatBytes(engine.maintenanceReport.storageStats.cacheBytes)}
              </div>
              <div class="col-span-2 text-studio-muted">
                schema v{engine.maintenanceReport.schemaVersion} · WAL{' '}
                {engine.maintenanceReport.walCheckpointed ? 'OK' : 'pending'} · freed{' '}
                {formatBytes(engine.maintenanceReport.bytesFreed)}
              </div>
            </div>
          </section>
        {/if}

      <!-- 8. 视觉与体检 -->
      {:else}
        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">系统明暗与主题模拟</h3>
            <span class="inline-flex items-center gap-1 rounded bg-studio-panel px-1.5 py-0.5 font-mono text-[11px] text-accent-emerald">
              <Activity class="h-3 w-3" />
              {liveFps} FPS
            </span>
          </div>
          <div class="grid grid-cols-3 gap-1.5">
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': engine.systemSchemeOverride === null }]}
              onclick={() => handleSystemScheme('auto')}
            >
              跟随系统
            </button>
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': engine.systemSchemeOverride === 'light' }]}
              onclick={() => handleSystemScheme('light')}
            >
              模拟浅色
            </button>
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': engine.systemSchemeOverride === 'dark' }]}
              onclick={() => handleSystemScheme('dark')}
            >
              模拟深色
            </button>
          </div>
          <div class="grid grid-cols-3 gap-1.5">
            <button
              type="button"
              class="dev-chip"
              onclick={() => handleThemeOverride('sakura-sky')}
            >
              樱羽晴空
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => handleThemeOverride('starlight-monitor')}
            >
              星夜监听
            </button>
            <button
              type="button"
              class="dev-chip"
              onclick={() => handleThemeOverride('vdsf-overdrive')}
            >
              VDSF 超频
            </button>
          </div>
        </section>

        <section class="dev-section">
          <h3 class="dev-section-title">无障碍与安全区辅助线</h3>
          <div class="grid grid-cols-3 gap-1.5">
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': engine.reducedMotionOverride === null }]}
              onclick={() => handleReducedMotion('auto')}
            >
              动效自动
            </button>
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': engine.reducedMotionOverride === true }]}
              onclick={() => handleReducedMotion('reduce')}
            >
              强制减弱动效
            </button>
            <button
              type="button"
              class={['dev-chip', { 'dev-chip-active': engine.reducedMotionOverride === false }]}
              onclick={() => handleReducedMotion('full')}
            >
              强制完整动效
            </button>
          </div>
          <button
            type="button"
            class={['dev-chip w-full', { 'dev-chip-active': engine.safeAreaGridEnabled }]}
            onclick={() => {
              engine.safeAreaGridEnabled = !engine.safeAreaGridEnabled;
              statusLine = engine.safeAreaGridEnabled ? '安全区网格辅助线已开启' : '安全区网格辅助线已关闭';
            }}
          >
            安全区网格辅助线：{engine.safeAreaGridEnabled ? '开启' : '关闭'}
          </button>
        </section>

        <section class="dev-section">
          <div class="flex items-center justify-between">
            <h3 class="dev-section-title">运行时不变量体检</h3>
            <button
              type="button"
              class="dev-chip dev-chip-active"
              onclick={handleRunInvariants}
              data-testid="dev-lab-run-invariants"
            >
              运行体检
            </button>
          </div>
          {#if engine.lastInvariantsReport}
            <div class="space-y-1.5" data-testid="dev-lab-invariants-report">
              <div
                class={[
                  'flex items-center justify-between rounded-lg px-2.5 py-1.5 font-mono text-[11px] font-semibold',
                  engine.lastInvariantsReport.ok
                    ? 'bg-accent-emerald/15 text-accent-emerald'
                    : 'bg-accent-rose/15 text-accent-rose',
                ]}
              >
                <span>STATUS: {engine.lastInvariantsReport.status}</span>
                <span>
                  {engine.lastInvariantsReport.passCount} PASS / {engine.lastInvariantsReport.failCount} FAIL
                </span>
              </div>
              {#each engine.lastInvariantsReport.checks as check (check.id)}
                <div class="rounded-lg border border-studio-border-soft bg-studio-panel/70 p-2">
                  <div class="flex items-center justify-between gap-2">
                    <span class="font-mono text-[11px] font-medium text-studio-ink">{check.id}</span>
                    <span
                      class={[
                        'rounded px-1.5 py-0.5 font-mono text-[10px] font-semibold',
                        check.status === 'PASS'
                          ? 'bg-accent-emerald/15 text-accent-emerald'
                          : 'bg-accent-rose/15 text-accent-rose',
                      ]}
                    >
                      {check.status}
                    </span>
                  </div>
                  <p class="mt-1 text-[11px] text-studio-muted">{check.message}</p>
                </div>
              {/each}
            </div>
          {:else}
            <p class="rounded-lg bg-studio-panel p-2.5 text-[11px] text-studio-muted">
              点击「运行体检」自动核验零未捕获报错、零水平溢出、localStorage 键白名单、零明文密钥泄漏与顶栏/主容器几何摘要。
            </p>
          {/if}
        </section>
      {/if}
    </div>

    <!-- 底部状态回执条 -->
    <footer class="border-t border-studio-border-soft bg-studio-panel/80 px-3.5 py-2">
      <p class="truncate font-mono text-[11px] text-studio-muted" data-testid="dev-lab-status-line">
        {statusLine}
      </p>
    </footer>
  </aside>
{/if}

<style>
  .dev-lab-drawer {
    backdrop-filter: blur(20px) saturate(140%);
  }

  .dev-section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    border-radius: 0.75rem;
    border: 1px solid var(--color-studio-border-soft);
    background: color-mix(in oklab, var(--color-studio-panel) 55%, transparent);
    padding: 0.625rem;
  }

  .dev-section-title {
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--color-studio-ink);
  }

  .dev-chip {
    border-radius: 0.5rem;
    border: 1px solid var(--color-studio-border);
    background: var(--color-studio-surface);
    padding: 0.375rem 0.5rem;
    font-size: 0.7rem;
    font-weight: 500;
    color: var(--color-studio-ink);
    transition:
      background-color 140ms ease-out,
      border-color 140ms ease-out,
      color 140ms ease-out;
  }

  .dev-chip:hover {
    background: var(--color-studio-elevated);
  }

  .dev-chip:focus-visible {
    outline: 2px solid var(--color-accent-cyan);
    outline-offset: 1px;
  }

  .dev-chip-active {
    border-color: var(--color-accent-cyan);
    background: color-mix(in oklab, var(--color-accent-cyan) 18%, var(--color-studio-surface));
    color: var(--color-accent-cyan);
    font-weight: 600;
  }

  .dev-input {
    width: 100%;
    border-radius: 0.5rem;
    border: 1px solid var(--color-studio-border);
    background: var(--color-studio-surface);
    padding: 0.35rem 0.5rem;
    font-size: 0.75rem;
    color: var(--color-studio-ink);
  }

  .dev-input:focus-visible {
    outline: 2px solid var(--color-accent-cyan);
    outline-offset: 1px;
  }

  .dev-safe-area-grid {
    background-image:
      linear-gradient(to right, color-mix(in oklab, var(--color-accent-cyan) 14%, transparent) 1px, transparent 1px),
      linear-gradient(to bottom, color-mix(in oklab, var(--color-accent-cyan) 14%, transparent) 1px, transparent 1px);
    background-size: 16px 16px;
  }

  .dev-safe-area-frame {
    position: absolute;
    inset: 16px;
    border: 1px dashed color-mix(in oklab, var(--color-accent-rose) 65%, transparent);
    border-radius: 0.75rem;
  }
</style>
