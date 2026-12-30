<script lang="ts">
import { Check, FlaskConical, Minus, ShieldCheck } from '@lucide/svelte';
import {
  FIRMWARE_MATRIX,
  FIRMWARE_TRACKS,
  type FirmwareTrackId,
  OTA_SAFETY_STEPS,
  pickText,
} from '../lib/site-data';
import { siteState } from '../lib/site-state.svelte';

let selectedTrack = $state<FirmwareTrackId>('v2-full');
let isZh = $derived(siteState.locale === 'zh-CN');
let trackMeta = $derived(
  FIRMWARE_TRACKS.find((track) => track.id === selectedTrack) ?? FIRMWARE_TRACKS[2],
);
</script>

<section id="firmware" class="border-t border-[var(--border)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="max-w-[700px]">
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
        {isZh ? '双轨自适应与四档固件能力对照' : 'Four firmware tracks, one adaptive workspace'}
      </h2>
      <p class="mt-3 text-base text-[var(--ink-secondary)]">
        {#if isZh}
          软件连接时自动读取真实硬件能力位图。你可以停留在原厂 1.2.5 开箱即用，也可以随时通过本地基线构建并无线升级至 v2 系列，或一键回滚原厂。
        {:else}
          MM3A Studio probes real hardware capabilities on connect. Stay on stock 1.2.5 with zero flashing, or build and wirelessly install v2 from your local baseline with full rollback support.
        {/if}
      </p>
    </div>

    <!-- 四轨选择器 -->
    <div
      role="tablist"
      aria-label={isZh ? '固件轨道选择' : 'Firmware tracks'}
      class="mt-8 grid grid-cols-2 gap-3 lg:grid-cols-4"
    >
      {#each FIRMWARE_TRACKS as track (track.id)}
        <button
          type="button"
          role="tab"
          aria-selected={track.id === selectedTrack}
          onclick={() => (selectedTrack = track.id)}
          class={[
            'pressable flex flex-col items-start rounded-[var(--r-inner)] border p-4 text-left',
            track.id === selectedTrack
              ? 'border-[var(--accent)] bg-[var(--surface)] shadow-sm'
              : 'border-[var(--border)] bg-[var(--bg-subtle)] hover:bg-[var(--surface)]',
          ]}
        >
          <div class="flex w-full items-center justify-between gap-2">
            <span class="font-metrology text-sm font-semibold text-[var(--ink)]">
              {pickText(track.name, siteState.locale)}
            </span>
            {#if track.badge}
              <span
                class="rounded-full bg-[var(--accent)] px-2 py-0.5 text-[11px] font-semibold text-[var(--on-accent)]"
              >
                {pickText(track.badge, siteState.locale)}
              </span>
            {/if}
          </div>
          <span class="mt-1.5 text-xs text-[var(--ink-secondary)]">
            {pickText(track.tagline, siteState.locale)}
          </span>
        </button>
      {/each}
    </div>

    <!-- 当前所选轨道详情条 -->
    <div class="site-card mt-5 p-5 sm:p-6">
      <div class="flex flex-col justify-between gap-4 lg:flex-row lg:items-center">
        <div class="max-w-[760px]">
          <div class="flex items-center gap-2.5">
            <h3 class="font-metrology text-lg font-bold text-[var(--ink)]">
              {pickText(trackMeta.name, siteState.locale)}
            </h3>
            {#if trackMeta.badge}
              <span
                class="rounded-full bg-[var(--accent-soft)] px-2.5 py-0.5 text-xs font-medium text-[var(--accent)]"
              >
                {pickText(trackMeta.badge, siteState.locale)}
              </span>
            {/if}
          </div>
          <p class="mt-2 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {pickText(trackMeta.description, siteState.locale)}
          </p>
        </div>

        <div
          class="flex shrink-0 items-start gap-2.5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-4 py-3 lg:max-w-[340px]"
        >
          <ShieldCheck size={18} aria-hidden="true" class="mt-0.5 shrink-0 text-[var(--safe)]" />
          <div class="text-xs leading-relaxed text-[var(--ink)]">
            <div class="font-semibold text-[var(--safe)]">
              {isZh ? 'SPI NOR Flash 寿命策略' : 'SPI NOR Flash Policy'}
            </div>
            <div class="mt-0.5 text-[var(--ink-secondary)]">
              {pickText(trackMeta.flashPolicy, siteState.locale)}
            </div>
          </div>
        </div>
      </div>

      <!-- 桌面端四列完整能力矩阵（高亮选中列） -->
      <div class="mt-6 hidden overflow-x-auto lg:block">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr class="border-b border-[var(--border)] text-xs text-[var(--ink-muted)]">
              <th class="py-3 pr-4 font-medium">{isZh ? '核心与扩展能力' : 'Capability'}</th>
              {#each FIRMWARE_TRACKS as track (track.id)}
                <th
                  class={[
                    'font-metrology px-3 py-3 font-semibold',
                    track.id === selectedTrack
                      ? 'rounded-t-xl bg-[var(--accent-soft)] text-[var(--ink)]'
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
                  <td
                    class={[
                      'px-3 py-3.5 text-xs',
                      track.id === selectedTrack ? 'bg-[var(--accent-soft)]' : '',
                    ]}
                  >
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

      <!-- 移动端紧凑视图：展示当前选中轨道的全部能力，零横向滚动 -->
      <div class="mt-5 divide-y divide-[var(--border-subtle)] lg:hidden">
        {#each FIRMWARE_MATRIX as row, rowIdx (rowIdx)}
          <div class="flex items-start justify-between gap-3 py-3 text-xs">
            <span class="font-medium text-[var(--ink)]">
              {pickText(row.feature, siteState.locale)}
            </span>
            <span class="inline-flex shrink-0 items-center gap-1 text-right">
              {#if row.status[selectedTrack].level === 'yes'}
                <Check size={13} aria-hidden="true" class="text-[var(--safe)]" />
                <span class="font-medium text-[var(--ink)]">
                  {pickText(row.status[selectedTrack].label, siteState.locale)}
                </span>
              {:else if row.status[selectedTrack].level === 'labs'}
                <FlaskConical size={13} aria-hidden="true" class="text-[var(--warm)]" />
                <span class="font-medium text-[var(--ink)]">
                  {pickText(row.status[selectedTrack].label, siteState.locale)}
                </span>
              {:else if row.status[selectedTrack].level === 'partial'}
                <span class="text-[var(--ink-secondary)]">
                  {pickText(row.status[selectedTrack].label, siteState.locale)}
                </span>
              {:else}
                <span class="text-[var(--ink-muted)]">
                  {pickText(row.status[selectedTrack].label, siteState.locale)}
                </span>
              {/if}
            </span>
          </div>
        {/each}
      </div>
    </div>

    <!-- BLE FF15 安全无线升级三步顺序流程 -->
    <div class="mt-8 rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--bg-subtle)] p-6 sm:p-7">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h3 class="text-base font-semibold text-[var(--ink)] sm:text-lg">
          {isZh ? 'BLE FF15 安全无线升级三步守则' : 'Three-Step BLE FF15 Safe Wireless OTA Flow'}
        </h3>
        <span class="font-metrology text-xs text-[var(--ink-muted)]">
          Unicorn RV32IMC 7/7 · 857,088 B · 0xC6A3A868
        </span>
      </div>

      <ol class="mt-5 grid grid-cols-1 gap-4 md:grid-cols-3">
        {#each OTA_SAFETY_STEPS as item (item.step)}
          <li class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface)] p-4">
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
    </div>
  </div>
</section>
