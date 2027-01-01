<script lang="ts">
import { Check, ChevronDown, ExternalLink, FlaskConical, Minus, ShieldCheck } from '@lucide/svelte';
import type { Attachment } from 'svelte/attachments';
import {
  DOCS_SPEC_URL,
  FIRMWARE_MATRIX,
  FIRMWARE_TRACKS,
  type FirmwareTrackId,
  OTA_SAFETY_STEPS,
  pickText,
} from '../lib/site-data';
import {
  prefersReducedMotion,
  SPRING_PILL,
  SPRING_SIZE,
  type SpringState1D,
  scheduleFastDom,
  scrollReveal,
  spotlightCard,
  stepSpring1D,
} from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';

let selectedTrack = $state<FirmwareTrackId>('v2-full');
let isZh = $derived(siteState.locale === 'zh-CN');

let trackOptions = $derived<readonly SpringSegmentOption<FirmwareTrackId>[]>(
  FIRMWARE_TRACKS.map((track) => ({
    value: track.id,
    label: pickText(track.name, siteState.locale),
  })),
);

// 桌面端对比矩阵选中列光学高亮扫移层（纯 GPU transform，rAF 零布局写入）
let matrixWrapEl = $state<HTMLElement | null>(null);
let columnSweepEl = $state<HTMLElement | null>(null);
const headerCellMap = new Map<FirmwareTrackId, HTMLElement>();

interface ColMetrics {
  x: number;
  w: number;
  h: number;
}
let colMetrics = new Map<FirmwareTrackId, ColMetrics>();
let colInitialized = false;
let colBaseW = 1;
let colBaseH = 1;
let colRafId = 0;
let colLastTime = 0;
const colX: SpringState1D = { value: 0, velocity: 0 };
const colW: SpringState1D = { value: 0, velocity: 0 };
let colTargetX = 0;
let colTargetW = 0;

function registerHeaderCell(id: FirmwareTrackId): Attachment<HTMLElement> {
  return (node) => {
    headerCellMap.set(id, node);
    return () => {
      if (headerCellMap.get(id) === node) {
        headerCellMap.delete(id);
      }
    };
  };
}

function getTrackMeta(id: FirmwareTrackId) {
  return FIRMWARE_TRACKS.find((t) => t.id === id) ?? FIRMWARE_TRACKS[0];
}

function measureMatrixColumns() {
  if (!matrixWrapEl) {
    return;
  }
  const wrapW = matrixWrapEl.offsetWidth;
  const wrapH = matrixWrapEl.offsetHeight;
  if (wrapW <= 0 || wrapH <= 0) {
    return;
  }
  const next = new Map<FirmwareTrackId, ColMetrics>();
  for (const track of FIRMWARE_TRACKS) {
    const th = headerCellMap.get(track.id);
    if (!th || th.offsetWidth <= 0) continue;
    let x = 0;
    let cur: HTMLElement | null = th;
    let reached = false;
    while (cur) {
      if (cur === matrixWrapEl) {
        reached = true;
        break;
      }
      x += cur.offsetLeft;
      const parent = cur.offsetParent as HTMLElement | null;
      if (!parent) break;
      if (parent !== matrixWrapEl) {
        x += parent.clientLeft;
      }
      cur = parent;
    }
    if (reached) {
      next.set(track.id, { x, w: th.offsetWidth, h: wrapH });
    } else {
      const wrapRect = matrixWrapEl.getBoundingClientRect();
      const scaleX = wrapW > 0 ? wrapRect.width / wrapW : 1;
      const r = th.getBoundingClientRect();
      next.set(track.id, {
        x: (r.left - wrapRect.left) / (scaleX || 1),
        w: r.width / (scaleX || 1),
        h: wrapH,
      });
    }
  }
  colMetrics = next;
}

function applyColumnSweep(x: number, w: number) {
  if (!columnSweepEl) {
    return;
  }
  const scaleX = w / Math.max(1, colBaseW);
  columnSweepEl.style.transform = `translate3d(${x.toFixed(2)}px, 0, 0) scaleX(${scaleX.toFixed(4)})`;
  columnSweepEl.style.opacity = w > 0 ? '1' : '0';
}

function setColumnBaseOnce(w: number, h: number) {
  if (!columnSweepEl) {
    return;
  }
  const safeW = Math.max(1, w);
  const safeH = Math.max(1, h);
  if (Math.abs(safeW - colBaseW) > 0.25 || Math.abs(safeH - colBaseH) > 0.25) {
    colBaseW = safeW;
    colBaseH = safeH;
    columnSweepEl.style.width = `${safeW.toFixed(2)}px`;
    columnSweepEl.style.height = `${safeH.toFixed(2)}px`;
  }
}

function snapColumnSweep(m: ColMetrics) {
  setColumnBaseOnce(m.w, m.h);
  colX.value = m.x;
  colW.value = m.w;
  colX.velocity = 0;
  colW.velocity = 0;
  colTargetX = m.x;
  colTargetW = m.w;
  applyColumnSweep(m.x, m.w);
}

function tickColumnSweep(now: number) {
  const dt = colLastTime === 0 ? 1 / 60 : (now - colLastTime) / 1000;
  colLastTime = now;
  const doneX = stepSpring1D(colX, colTargetX, dt, SPRING_PILL);
  const doneW = stepSpring1D(colW, colTargetW, dt, SPRING_SIZE);
  applyColumnSweep(colX.value, colW.value);
  if (doneX && doneW) {
    colX.value = colTargetX;
    colW.value = colTargetW;
    colX.velocity = 0;
    colW.velocity = 0;
    applyColumnSweep(colTargetX, colTargetW);
    colRafId = 0;
    colLastTime = 0;
    return;
  }
  colRafId = window.requestAnimationFrame(tickColumnSweep);
}

$effect(() => {
  const active = selectedTrack;
  if (!matrixWrapEl) {
    return;
  }
  if (!colInitialized) {
    return scheduleFastDom(
      () => {
        measureMatrixColumns();
      },
      () => {
        const m = colMetrics.get(active);
        if (!m) return;
        colInitialized = true;
        snapColumnSweep(m);
      },
    );
  }
  if (colMetrics.size === 0) {
    measureMatrixColumns();
  }
  const m = colMetrics.get(active);
  if (!m) {
    return;
  }
  if (prefersReducedMotion()) {
    snapColumnSweep(m);
    return;
  }
  setColumnBaseOnce(m.w, m.h);
  colTargetX = m.x;
  colTargetW = m.w;
  applyColumnSweep(colX.value, colW.value);
  if (colRafId === 0) {
    colLastTime = 0;
    colRafId = window.requestAnimationFrame(tickColumnSweep);
  }
});

$effect(() => {
  if (!matrixWrapEl || typeof ResizeObserver === 'undefined') {
    return;
  }
  const ro = new ResizeObserver(() => {
    measureMatrixColumns();
    const m = colMetrics.get(selectedTrack);
    if (!m) return;
    if (colRafId === 0) {
      snapColumnSweep(m);
    } else {
      setColumnBaseOnce(m.w, m.h);
      colTargetX = m.x;
      colTargetW = m.w;
    }
  });
  ro.observe(matrixWrapEl);
  return () => {
    ro.disconnect();
    if (colRafId !== 0) {
      window.cancelAnimationFrame(colRafId);
      colRafId = 0;
    }
  };
});
</script>

<section id="firmware" class="border-t border-[var(--border)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="max-w-[700px]" {@attach scrollReveal({ delayMs: 0 })}>
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
        {isZh ? '我需要刷固件吗？按需选择最适合你的版本' : 'Do I need to flash firmware? Pick what fits you'}
      </h2>
      <p class="mt-3 text-base text-[var(--ink-secondary)]">
        {#if isZh}
          完全不强制刷机——连上音箱后软件会自动识别当前版本。不想折腾可以直接留在原厂 1.2.5 开箱即用；想解决爆音或解锁 18 段调音，全 5 端均可一键自动获取官方基线并安全升级（也支持官方新版安全兼容与随时恢复原厂）。
        {:else}
          Flashing is completely optional—MM3A Studio adapts automatically when your speaker connects. Stay on stock 1.2.5 with zero changes, or auto-fetch the verified official baseline on any of the 5 platforms to upgrade wirelessly (safe compatibility with newer stock firmware included).
        {/if}
      </p>
    </div>

    <!-- 弹性液态玻璃四轨选择器（2x2 移动端 / 4 列桌面端） -->
    <div class="mt-8" {@attach scrollReveal({ delayMs: 50 })}>
      <SiteSpringSegment
        options={trackOptions}
        value={selectedTrack}
        onchange={(id) => (selectedTrack = id)}
        role="tablist"
        variant="card"
        layout="grid"
        radius="var(--r-inner)"
        ariaLabel={isZh ? '固件轨道选择' : 'Firmware tracks'}
        containerClass="grid-cols-2 gap-3 rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--bg-subtle)] p-2 lg:grid-cols-4"
        itemClass="flex flex-col items-start rounded-[var(--r-inner)] p-4 text-left"
      >
        {#snippet item(opt, active)}
          <div class="relative z-10 flex w-full items-center justify-between gap-2">
            <span
              class={[
                'font-metrology text-sm font-semibold',
                active ? 'text-[var(--ink)]' : 'text-[var(--ink-secondary)]',
              ]}
            >
              {opt.label}
            </span>
            {#if getTrackMeta(opt.value).badge}
              <span
                class="rounded-full bg-[var(--accent)] px-2 py-0.5 text-[11px] font-semibold text-[var(--on-accent)]"
              >
                {pickText(getTrackMeta(opt.value).badge!, siteState.locale)}
              </span>
            {/if}
          </div>
          <span class="relative z-10 mt-1.5 text-xs text-[var(--ink-secondary)]">
            {pickText(getTrackMeta(opt.value).tagline, siteState.locale)}
          </span>
        {/snippet}
      </SiteSpringSegment>
    </div>

    <!-- 当前所选轨道详情与矩阵 -->
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 90 })}
      class="site-card site-card-spotlight mt-5 p-5 sm:p-6"
    >
      <div class="stable-stack">
        {#each FIRMWARE_TRACKS as track (track.id)}
          <div
            data-active={track.id === selectedTrack ? 'true' : 'false'}
            aria-hidden={track.id !== selectedTrack ? 'true' : undefined}
            class="stable-stack-item flex flex-col justify-between gap-4 lg:flex-row lg:items-center"
          >
            <div class="max-w-[760px]">
              <div class="flex items-center gap-2.5">
                <h3 class="font-metrology text-lg font-bold text-[var(--ink)]">
                  {pickText(track.name, siteState.locale)}
                </h3>
                {#if track.badge}
                  <span
                    class="rounded-full bg-[var(--accent-soft)] px-2.5 py-0.5 text-xs font-medium text-[var(--accent)]"
                  >
                    {pickText(track.badge, siteState.locale)}
                  </span>
                {/if}
              </div>
              <p class="mt-2 text-sm leading-relaxed text-[var(--ink-secondary)]">
                {pickText(track.description, siteState.locale)}
              </p>
            </div>

            <div
              class="flex shrink-0 items-start gap-2.5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-4 py-3 lg:max-w-[340px]"
            >
              <ShieldCheck size={18} aria-hidden="true" class="mt-0.5 shrink-0 text-[var(--safe)]" />
              <div class="text-xs leading-relaxed text-[var(--ink)]">
                <div class="font-semibold text-[var(--safe)]">
                  {isZh ? '内置存储保护策略' : 'Onboard Memory Protection'}
                </div>
                <div class="mt-0.5 text-[var(--ink-secondary)]">
                  {pickText(track.flashPolicy, siteState.locale)}
                </div>
              </div>
            </div>
          </div>
        {/each}
      </div>

      <!-- 桌面端四列完整能力矩阵（滑移光学列高光束） -->
      <div bind:this={matrixWrapEl} class="relative mt-6 hidden overflow-x-clip lg:block">
        <div
          bind:this={columnSweepEl}
          data-column-sweep
          class="column-sweep-highlight pointer-events-none absolute top-0 left-0 z-0 rounded-xl"
          aria-hidden="true"
        >
          <span class="column-sweep-beam absolute top-0 right-2 left-2 h-[2px] rounded-full"></span>
        </div>

        <table class="relative z-10 w-full border-collapse text-left text-sm">
          <thead>
            <tr class="border-b border-[var(--border)] text-xs text-[var(--ink-muted)]">
              <th class="py-3 pr-4 font-medium">{isZh ? '核心与扩展能力' : 'Capability'}</th>
              {#each FIRMWARE_TRACKS as track (track.id)}
                <th
                  {@attach registerHeaderCell(track.id)}
                  class={[
                    'font-metrology px-3 py-3 font-semibold transition-colors duration-200',
                    track.id === selectedTrack
                      ? 'text-[var(--ink)]'
                      : 'text-[var(--ink-secondary)]',
                  ]}
                >
                  {pickText(track.name, siteState.locale)}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each FIRMWARE_MATRIX as row, rowIdx (rowIdx)}
              <tr class="border-b border-[var(--border-subtle)] last:border-b-0">
                <td class="py-3.5 pr-4 font-medium text-[var(--ink)]">
                  {pickText(row.feature, siteState.locale)}
                </td>
                {#each FIRMWARE_TRACKS as track (track.id)}
                  <td class="px-3 py-3.5 text-xs">
                    <span class="inline-flex items-center gap-1.5">
                      {#if row.status[track.id].level === 'yes'}
                        <Check size={14} aria-hidden="true" class="shrink-0 text-[var(--safe)]" />
                        <span class="font-medium text-[var(--ink)]">
                          {pickText(row.status[track.id].label, siteState.locale)}
                        </span>
                      {:else if row.status[track.id].level === 'partial'}
                        <span
                          class="inline-block h-2 w-2 shrink-0 rounded-full bg-[var(--caution)]"
                          aria-hidden="true"
                        ></span>
                        <span class="text-[var(--ink-secondary)]">
                          {pickText(row.status[track.id].label, siteState.locale)}
                        </span>
                      {:else if row.status[track.id].level === 'labs'}
                        <FlaskConical
                          size={14}
                          aria-hidden="true"
                          class="shrink-0 text-[var(--warm)]"
                        />
                        <span class="font-medium text-[var(--ink)]">
                          {pickText(row.status[track.id].label, siteState.locale)}
                        </span>
                      {:else}
                        <Minus size={14} aria-hidden="true" class="shrink-0 text-[var(--ink-muted)]" />
                        <span class="text-[var(--ink-muted)]">
                          {pickText(row.status[track.id].label, siteState.locale)}
                        </span>
                      {/if}
                    </span>
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      <!-- 移动端紧凑视图：CSS Grid 叠层锁定四档状态列宽与行高，切轨零折行跳变 -->
      <div class="mt-5 divide-y divide-[var(--border-subtle)] lg:hidden">
        {#each FIRMWARE_MATRIX as row, rowIdx (rowIdx)}
          <div class="flex items-start justify-between gap-3 py-3 text-xs">
            <span class="min-w-0 font-medium text-[var(--ink)]">
              {pickText(row.feature, siteState.locale)}
            </span>
            <span class="stable-inline-stack shrink-0 justify-items-end text-right">
              {#each FIRMWARE_TRACKS as track (track.id)}
                <span
                  data-active={track.id === selectedTrack ? 'true' : 'false'}
                  aria-hidden={track.id !== selectedTrack ? 'true' : undefined}
                  class="stable-stack-item inline-flex items-center justify-end gap-1 text-right"
                >
                  {#if row.status[track.id].level === 'yes'}
                    <Check size={13} aria-hidden="true" class="shrink-0 text-[var(--safe)]" />
                    <span class="font-medium text-[var(--ink)]">
                      {pickText(row.status[track.id].label, siteState.locale)}
                    </span>
                  {:else if row.status[track.id].level === 'labs'}
                    <FlaskConical size={13} aria-hidden="true" class="shrink-0 text-[var(--warm)]" />
                    <span class="font-medium text-[var(--ink)]">
                      {pickText(row.status[track.id].label, siteState.locale)}
                    </span>
                  {:else if row.status[track.id].level === 'partial'}
                    <span class="text-[var(--ink-secondary)]">
                      {pickText(row.status[track.id].label, siteState.locale)}
                    </span>
                  {:else}
                    <span class="text-[var(--ink-muted)]">
                      {pickText(row.status[track.id].label, siteState.locale)}
                    </span>
                  {/if}
                </span>
              {/each}
            </span>
          </div>
        {/each}
      </div>
    </div>

    <!-- 纯蓝牙安全无线升级 3 条用户级安全保障 -->
    <div
      class="mt-8 rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--bg-subtle)] p-6 sm:p-7"
      {@attach scrollReveal({ delayMs: 60 })}
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h3 class="text-base font-semibold text-[var(--ink)] sm:text-lg">
          {isZh ? '无线升级安心吗？3 重用户级安全保障' : 'Safe Wireless Updates — 3 Built-In Safeguards'}
        </h3>
        <span class="text-xs font-medium text-[var(--safe)]">
          {isZh ? '全 5 端一键取包 · 随时可恢复原厂' : '1-Click Fetch on All 5 Platforms · Restorable Anytime'}
        </span>
      </div>

      <ol class="mt-5 grid grid-cols-1 gap-4 md:grid-cols-3">
        {#each OTA_SAFETY_STEPS as item, idx (item.step)}
          <li
            {@attach spotlightCard}
            {@attach scrollReveal({ delayMs: 80 + idx * 65 })}
            class="site-card site-card-spotlight rounded-[var(--r-inner)] p-4"
          >
            <div class="font-metrology text-xs font-semibold text-[var(--accent)]">
              {item.step}
            </div>
            <h4 class="mt-1.5 text-sm font-semibold text-[var(--ink)]">
              {pickText(item.title, siteState.locale)}
            </h4>
            <p class="mt-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
              {pickText(item.detail, siteState.locale)}
            </p>
          </li>
        {/each}
      </ol>

      <!-- 默认收起的折叠区：仅面向开发者按需展开硬件与协议校验细节 -->
      <details class="tech-details mt-4 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface)]">
        <summary
          class="pressable flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-3 text-xs font-medium text-[var(--ink-muted)] hover:text-[var(--ink-secondary)]"
        >
          <span>
            {isZh
              ? '开发者技术校验细节'
              : 'Developer verification & hardware specs'}
          </span>
          <span class="spec-chevron inline-flex shrink-0" aria-hidden="true">
            <ChevronDown size={15} />
          </span>
        </summary>

        <div class="border-t border-[var(--border-subtle)] px-4 py-3 text-xs leading-relaxed text-[var(--ink-secondary)]">
          <p class="m-0 font-metrology text-[11px]">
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
            class="mt-2 inline-flex items-center gap-1 font-medium text-[var(--accent)] no-underline hover:underline"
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
  .column-sweep-highlight {
    opacity: 0;
    transform-origin: 0 0;
    will-change: transform;
    contain: layout style;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--accent) 13%, transparent) 0%,
      color-mix(in srgb, var(--accent) 7%, transparent) 100%
    );
    border: 1px solid color-mix(in srgb, var(--accent) 24%, transparent);
  }

  .column-sweep-beam {
    background: linear-gradient(90deg, transparent, var(--accent), transparent);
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
