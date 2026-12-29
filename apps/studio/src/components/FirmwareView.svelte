<script lang="ts">
import {
  AlertTriangle,
  CheckCircle2,
  Cpu,
  ShieldAlert,
  ShieldCheck,
  UploadCloud,
} from '@lucide/svelte';
import { studio } from '../lib/studio.svelte';

type TargetProfile = 'v2-full' | 'v2-lite' | 'stock-1.2.5';

let selectedTarget = $state<TargetProfile>('v2-full');
let checklist = $state([true, true, true, false, false]);

const TARGET_PROFILES: Array<{
  id: TargetProfile;
  title: string;
  badge: string;
  summary: string;
}> = [
  {
    id: 'v2-full',
    title: '自制固件 v2-full（推荐）',
    badge: '全功能解锁',
    summary: '完整解锁 24-bit WS2812B 调光、动态休眠、0.05 dB 微调与免拆 I2C/RAM 遥测接口。',
  },
  {
    id: 'v2-lite',
    title: '自制固件 v2-lite',
    badge: '轻量精简',
    summary: '保留最小化补丁，开启提示音静音、动态休眠与原厂安全回滚入口，适合追求极简稳定。',
  },
  {
    id: 'stock-1.2.5',
    title: '原厂固件 1.2.5（安全回滚）',
    badge: '官方基线',
    summary: '由用户本地提供的原厂 1.2.5 镜像还原（严禁降级刷入 1.2.2，刷写引擎自动校验拦截）。',
  },
];

const SAFETY_STEPS = [
  '确认音箱已接入稳定交流电源，且 USB-C 数据线直连主机主板接口（避免无源 Hub）',
  '已校验固件 SHA-256 与型号标识，刷写引擎已拦截已知带缺陷的原厂 1.2.2 镜像',
  '关闭可能占用 HID/UAC 独占模式的音频宿主软件（如 ASIO / Exclusive WASAPI）',
  '刷写提交（Commit）后保持通电静置 ≥ 5 秒，等待 Flash 状态寄存器落盘并自动重启',
  '已备份当前 PEQ 预设与 NVRAM 配置快照，支持随时回滚至原厂 1.2.5',
];

let allChecked = $derived(checklist.every(Boolean));

function toggleStep(index: number): void {
  checklist = checklist.map((val, i) => (i === index ? !val : val));
}
</script>

<div class="space-y-4">
  <!-- Current Device Firmware Banner -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <div class="flex h-11 w-11 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
          <Cpu class="h-5 w-5" />
        </div>
        <div>
          <p class="text-xs text-studio-muted">当前设备运行版本</p>
          <h2 class="text-base font-bold text-studio-ink">{studio.snapshot.firmware.displayLabel}</h2>
          <p class="font-mono text-[11px] text-studio-subtle">
            Version {studio.snapshot.firmware.version} · {studio.snapshot.firmware.btChip} · {studio.snapshot.firmware.ampChip}
          </p>
        </div>
      </div>

      <div class="inline-flex items-center gap-2 rounded-xl border border-accent-rose/40 bg-accent-rose/10 px-3 py-2 text-xs text-accent-rose">
        <ShieldAlert class="h-4 w-4 shrink-0" />
        <span>安全拦截已启用：自动拒绝 1.2.2 镜像 · Commit 后强保 ≥ 5 秒</span>
      </div>
    </div>
  </section>

  <!-- Target Profile Selector -->
  <section class="grid grid-cols-1 gap-3 md:grid-cols-3">
    {#each TARGET_PROFILES as profile (profile.id)}
      <button
        type="button"
        onclick={() => (selectedTarget = profile.id)}
        class={`flex flex-col items-start rounded-2xl border p-4 text-left transition-all ${
          selectedTarget === profile.id
            ? 'border-accent-amber/75 bg-accent-amber/10'
            : 'border-studio-border bg-studio-panel hover:bg-studio-elevated/50'
        }`}
      >
        <div class="mb-2 flex w-full items-center justify-between gap-2">
          <span class="rounded-md border border-studio-border bg-studio-bg px-2 py-0.5 text-[10px] font-medium text-accent-cyan">
            {profile.badge}
          </span>
          {#if selectedTarget === profile.id}
            <CheckCircle2 class="h-4 w-4 text-accent-amber" />
          {/if}
        </div>
        <h3 class="text-sm font-semibold text-studio-ink">{profile.title}</h3>
        <p class="mt-1.5 text-xs leading-relaxed text-studio-muted">{profile.summary}</p>
      </button>
    {/each}
  </section>

  <!-- 5-Step Safety Checklist -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <ShieldCheck class="h-4 w-4 text-accent-emerald" />
        <h3 class="text-sm font-semibold text-studio-ink">5 步刷写安全核对清单</h3>
      </div>
      <span class="font-mono text-xs text-studio-muted tabular-nums">
        已完成 {checklist.filter(Boolean).length} / 5
      </span>
    </div>

    <div class="space-y-2">
      {#each SAFETY_STEPS as step, idx (step)}
        <label class="flex cursor-pointer items-start gap-3 rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5 hover:border-studio-border">
          <input
            type="checkbox"
            checked={checklist[idx]}
            onchange={() => toggleStep(idx)}
            class="mt-0.5 h-4 w-4 accent-amber-500"
          />
          <span class="text-xs leading-relaxed text-studio-ink">
            <strong class="mr-1.5 font-mono text-accent-amber">0{idx + 1}.</strong>
            {step}
          </span>
        </label>
      {/each}
    </div>

    <div class="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-studio-border-soft pt-3.5">
      <div class="flex items-center gap-2 text-xs text-studio-muted">
        <AlertTriangle class="h-4 w-4 text-accent-amber" />
        <span>当前处于安全骨架预览模式，不会向真实 Flash 发起写入</span>
      </div>

      <button
        type="button"
        disabled={!allChecked}
        onclick={() =>
          studio.switchFirmwareTrack(selectedTarget === 'stock-1.2.5' ? 'stock_1_2_5' : 'custom_v2_full')}
        class="inline-flex items-center gap-2 rounded-xl bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-bg transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
      >
        <UploadCloud class="h-4 w-4" />
        <span>模拟刷写并切换至 {selectedTarget}</span>
      </button>
    </div>
  </section>
</div>
