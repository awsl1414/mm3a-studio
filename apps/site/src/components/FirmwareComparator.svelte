<script lang="ts">
import {
  AlertTriangle,
  ArrowRight,
  Check,
  ChevronDown,
  ExternalLink,
  ShieldCheck,
} from '@lucide/svelte';
import type { Attachment } from 'svelte/attachments';
import { resolveRovingKeyIndex } from '../lib/roving-focus';
import {
  DOCS_SPEC_URL,
  FIRMWARE_TRACKS,
  type FirmwareTrackId,
  OTA_RISK_NOTICE,
  OTA_SAFETY_STEPS,
  pickText,
} from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';

let selectedTrack = $state<FirmwareTrackId>('v2-full');
let isZh = $derived(siteState.locale === 'zh-CN');

const tabElements = new Map<number, HTMLButtonElement>();

function registerTab(index: number): Attachment<HTMLButtonElement> {
  return (node) => {
    tabElements.set(index, node);
    return () => {
      if (tabElements.get(index) === node) {
        tabElements.delete(index);
      }
    };
  };
}

function handleTabKeydown(index: number, event: KeyboardEvent) {
  const nextIndex = resolveRovingKeyIndex(index, event.key, FIRMWARE_TRACKS.length);
  if (nextIndex === null) {
    return;
  }
  event.preventDefault();
  const nextTrack = FIRMWARE_TRACKS[nextIndex];
  if (nextTrack) {
    selectedTrack = nextTrack.id;
    tabElements.get(nextIndex)?.focus();
  }
}

let currentTrack = $derived(
  FIRMWARE_TRACKS.find((t) => t.id === selectedTrack) ?? FIRMWARE_TRACKS[2],
);
</script>

<section id="firmware" class="border-t border-[var(--border)] bg-[var(--bg)] py-20 sm:py-28">
  <div class="mx-auto max-w-[1160px] px-4 sm:px-6 lg:px-8">
    <div
      class="flex flex-col justify-between gap-4 sm:flex-row sm:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div>
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.25rem]">
          {isZh ? '按需选择固件，不刷也能用' : 'Optional firmware, pick what fits'}
        </h2>
        <p class="mt-2.5 text-base text-[var(--ink-secondary)]">
          {isZh
            ? '装好软件自动识别当前固件；支持纯蓝牙无线升级，随时一键回滚原厂 1.2.5。'
            : 'Auto-detects your current firmware—stay on stock 1.2.5 or upgrade wirelessly with 1-click rollback.'}
        </p>
      </div>

      <a
        href="./compare.html"
        class="inline-flex shrink-0 items-center gap-1 text-sm font-medium text-[var(--accent)] no-underline hover:underline"
      >
        <span>{isZh ? '查看完整固件对比' : 'Full firmware matrix'}</span>
        <ArrowRight size={14} aria-hidden="true" />
      </a>
    </div>

    <!-- 4 档精简选择卡：名称 + 1 句定位（≤ 16 字）+ 3 条短要点（≤ 12 字） -->
    <div
      class="mt-10 grid grid-cols-1 gap-5 sm:grid-cols-2 lg:grid-cols-4"
      role="tablist"
      aria-label={isZh ? '固件轨道选择' : 'Firmware tracks'}
      {@attach scrollReveal({ delayMs: 50 })}
    >
      {#each FIRMWARE_TRACKS as track, index (track.id)}
        <button
          {@attach registerTab(index)}
          type="button"
          id={`firmware-tab-${track.id}`}
          role="tab"
          tabindex={track.id === selectedTrack ? 0 : -1}
          aria-controls="firmware-track-policy"
          aria-selected={track.id === selectedTrack}
          onkeydown={(e) => handleTabKeydown(index, e)}
          onclick={() => (selectedTrack = track.id)}
          {@attach spotlightCard}
          class={[
            'site-card site-card-spotlight pressable flex flex-col justify-between gap-5 p-6 text-left',
            track.id === selectedTrack
              ? 'firmware-card-active'
              : 'hover:border-[var(--border-strong)]',
          ]}
        >
          <div>
            <div class="flex items-center justify-between gap-2">
              <h3 class="m-0 text-base font-bold text-[var(--ink)]">
                {pickText(track.name, siteState.locale)}
              </h3>
              {#if track.badge}
                <span
                  class="shrink-0 rounded-full bg-[var(--accent)] px-2 py-0.5 text-[11px] font-semibold text-[var(--on-accent)]"
                >
                  {pickText(track.badge, siteState.locale)}
                </span>
              {/if}
            </div>

            <p class="mt-2 mb-0 text-xs text-[var(--ink-secondary)]">
              {pickText(track.tagline, siteState.locale)}
            </p>
          </div>

          <ul class="m-0 list-none space-y-2.5 border-t border-[var(--border-subtle)] p-0 pt-4">
            {#each track.points as point (point.zh)}
              <li class="flex items-center gap-2 text-xs text-[var(--ink)]">
                <Check
                  size={13}
                  strokeWidth={2.5}
                  aria-hidden="true"
                  class={track.id === selectedTrack ? 'shrink-0 text-[var(--accent)]' : 'shrink-0 text-[var(--safe)]'}
                />
                <span>{pickText(point, siteState.locale)}</span>
              </li>
            {/each}
          </ul>
        </button>
      {/each}
    </div>

    <!-- 当前所选固件的一行存储保护说明 -->
    <div
      id="firmware-track-policy"
      role="tabpanel"
      aria-labelledby={`firmware-tab-${selectedTrack}`}
      aria-live="polite"
      class="mt-5 flex items-center gap-2.5 px-1 text-xs text-[var(--ink-secondary)]"
      {@attach scrollReveal({ delayMs: 80 })}
    >
      <ShieldCheck size={15} aria-hidden="true" class="shrink-0 text-[var(--safe)]" />
      <span>
        <strong class="font-semibold text-[var(--ink)]">
          {pickText(currentTrack.name, siteState.locale)}{isZh ? '：' : ': '}
        </strong>
        {pickText(currentTrack.flashPolicy, siteState.locale)}
      </span>
    </div>

    <!-- 纯蓝牙安全无线升级 3 条保障（去框套框，采用清爽顶线分栏） -->
    <div
      class="mt-12 border-t border-[var(--border)] pt-10"
      {@attach scrollReveal({ delayMs: 90 })}
    >
      <div class="grid grid-cols-1 gap-8 md:grid-cols-3">
        {#each OTA_SAFETY_STEPS as item (item.step)}
          <div>
            <div class="font-metrology text-xs font-semibold text-[var(--accent)]">
              {item.step}
            </div>
            <h3 class="mt-1.5 text-sm font-semibold text-[var(--ink)]">
              {pickText(item.title, siteState.locale)}
            </h3>
            <p class="mt-1.5 mb-0 text-xs leading-relaxed text-[var(--ink-secondary)]">
              {pickText(item.detail, siteState.locale)}
            </p>
          </div>
        {/each}
      </div>

      <aside
        class="ota-risk-callout mt-8 rounded-[var(--r-inner)] px-5 py-4"
        aria-label={pickText(OTA_RISK_NOTICE.title, siteState.locale)}
      >
        <div class="flex items-start gap-3">
          <AlertTriangle size={16} aria-hidden="true" class="ota-risk-icon mt-0.5 shrink-0" />
          <div class="min-w-0 space-y-1.5">
            <p class="m-0 text-xs font-semibold text-[var(--ink)]">
              {pickText(OTA_RISK_NOTICE.title, siteState.locale)}
            </p>
            <p class="m-0 text-xs leading-relaxed text-[var(--ink)]">
              {pickText(OTA_RISK_NOTICE.body, siteState.locale)}
            </p>
            <p class="m-0 text-xs leading-relaxed text-[var(--ink-secondary)]">
              {pickText(OTA_RISK_NOTICE.precautions, siteState.locale)}
            </p>
          </div>
        </div>
      </aside>

      <!-- 默认收起：开发者技术校验细节 -->
      <details class="tech-details mt-8 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface)]">
        <summary
          class="pressable flex cursor-pointer list-none items-center justify-between gap-2 rounded-[calc(var(--r-inner)-1px)] px-4 py-3 text-xs font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
        >
          <span>{isZh ? '开发者技术校验与硬件参数' : 'Developer verification & hardware specs'}</span>
          <span class="spec-chevron inline-flex shrink-0" aria-hidden="true">
            <ChevronDown size={15} />
          </span>
        </summary>

        <div class="border-t border-[var(--border-subtle)] px-4 py-3.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
          <p class="font-metrology m-0 text-[11px]">
            {#if isZh}
              通道：BLE GATT FF15（单 Bank XCOD 原地写入，新会话 token 0xFFFFFFFF，提交确认帧 90 8B FF 后保连 ≥ 5 s）· 基线校验：857,088 B / FOT\0 / QUEN / ROM Product ID 0xC6A3A868 · 离线回归：Unicorn RV32IMC 仿真门禁 · 芯片：BT8961B + 16 Mbit SPI NOR Flash + 双 ACM8625S · 控制接口：USB HID 0x4B / UAC1 FU2 / BLE GAIA。
            {:else}
              Transport: BLE GATT FF15 (single-bank XCOD in-place write, fresh session token 0xFFFFFFFF, ≥ 5 s hold after 90 8B FF commit ack) · Baseline: 857,088 B / FOT\0 / QUEN / ROM Product ID 0xC6A3A868 · Offline suite: Unicorn RV32IMC simulation gate · Hardware: BT8961B + 16 Mbit SPI NOR Flash + dual ACM8625S · Control: USB HID 0x4B / UAC1 FU2 / BLE GAIA.
            {/if}
          </p>
          <a
            href={DOCS_SPEC_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="mt-2.5 inline-flex items-center gap-1 font-medium text-[var(--accent)] no-underline hover:underline"
          >
            <span>{isZh ? '阅读完整硬件协议文档' : 'Read full Hardware Protocol Spec'}</span>
            <ExternalLink size={12} aria-hidden="true" />
          </a>
        </div>
      </details>
    </div>
  </div>
</section>

<style>
  .firmware-card-active {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--accent) 30%, transparent),
      var(--shadow-card);
  }

  .ota-risk-callout {
    border: 1px solid color-mix(in srgb, var(--caution) 38%, var(--border));
    background: var(--caution-soft);
  }

  .ota-risk-callout :global(.ota-risk-icon) {
    color: var(--caution);
  }

  .tech-details summary::-webkit-details-marker {
    display: none;
  }

  .spec-chevron {
    transition: transform 240ms var(--ease-out);
  }

  .tech-details[open] .spec-chevron {
    transform: rotate(180deg);
  }

  @media (prefers-reduced-motion: reduce) {
    .spec-chevron {
      transition-duration: 0.01ms;
    }
  }
</style>
