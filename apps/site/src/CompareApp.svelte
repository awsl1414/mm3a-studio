<script lang="ts">
import {
  ArrowDownToLine,
  ArrowLeft,
  ArrowUpRight,
  Gauge,
  Layers,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
} from '@lucide/svelte';
import CompareFooter from './components/CompareFooter.svelte';
import CompareHeader from './components/CompareHeader.svelte';
import CompareMatrixSection from './components/CompareMatrixSection.svelte';
import SiteTactileButton from './components/ui/SiteTactileButton.svelte';
import { type CompareCategoryId, FULL_COMPARE_CATEGORIES, FULL_TRACKS } from './lib/compare-data';
import { DOCS_FEATURE_URL, pickText } from './lib/site-data';
import { spotlightCard } from './lib/site-motion';
import { siteState } from './lib/site-state.svelte';

let isZh = $derived(siteState.locale === 'zh-CN');

const CATEGORY_ICONS: Record<CompareCategoryId, typeof Layers> = {
  platforms: Layers,
  acoustics: SlidersHorizontal,
  hardware: Gauge,
  community: Sparkles,
  safety: ShieldCheck,
};

const CATEGORY_SECTIONS = FULL_COMPARE_CATEGORIES.map((cat) => ({
  cat,
  Icon: CATEGORY_ICONS[cat.id],
}));
</script>

<div class="min-h-screen bg-[var(--bg)] text-[var(--ink)]">
  <CompareHeader />

  <main>
    <!-- 页面标题与 5 轨道定位总览 -->
    <section class="acoustic-backdrop border-b border-[var(--border)] pt-12 pb-12 sm:pt-16 sm:pb-16">
      <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
        <div class="max-w-[780px] hero-stagger" style:--hero-delay="0ms">
          <div
            class="mb-3 inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1 text-xs font-medium text-[var(--accent)]"
          >
            <Sparkles size={13} aria-hidden="true" />
            <span>
              {isZh
                ? 'MOONDROP MM3A · 5 大日常场景完整对照'
                : 'MOONDROP MM3A · Complete Feature Matrix'}
            </span>
          </div>
          <h1 class="m-0 text-3xl font-bold tracking-tight text-[var(--ink)] sm:text-4xl">
            {isZh ? '完整功能与固件升级对照表' : 'Full Feature & Firmware Comparison'}
          </h1>
          <p class="mt-3.5 mb-0 text-base text-[var(--ink-secondary)]">
            {#if isZh}
              按日常使用场景分组对比原厂 App / 网页版、免刷机直接使用、轻量防爆音版（v2-lite）、全能旗舰版（v2-full）与进阶调试版（v2-debug）的每一项区别；软件连接后自动识别音箱当前版本。
            {:else}
              Compare the Official App / Web, Zero-Flash Studio, v2-lite, v2-full, and Advanced Debug across five everyday categories—MM3A Studio adapts automatically when your speaker connects.
            {/if}
          </p>
        </div>

        <!-- 5 条轨道定位卡片 -->
        <div
          class="mt-8 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5 hero-stagger"
          style:--hero-delay="70ms"
        >
          {#each FULL_TRACKS as track (track.id)}
            <div
              class={[
                'relative overflow-hidden rounded-[var(--r-inner)] border p-4',
                track.highlighted
                  ? 'track-card-flagship'
                  : 'border-[var(--border)] bg-[var(--surface)]',
              ]}
            >
              {#if track.highlighted}
                <span class="compare-flagship-beam" aria-hidden="true"></span>
              {/if}
              <div class="flex items-center justify-between gap-2">
                <span class="text-sm font-bold text-[var(--ink)]">
                  {pickText(track.title, siteState.locale)}
                </span>
                {#if track.badge}
                  <span
                    class="inline-flex shrink-0 items-center rounded-full bg-[var(--accent)] px-2 py-0.5 text-[10px] font-semibold text-[var(--on-accent)]"
                  >
                    {pickText(track.badge, siteState.locale)}
                  </span>
                {/if}
              </div>
              <p class="mt-1 mb-0 text-xs text-[var(--ink-secondary)]">
                {pickText(track.subtitle, siteState.locale)}
              </p>
              <div class="mt-2.5 border-t border-[var(--border-subtle)] pt-2 text-[11px] text-[var(--ink-muted)]">
                {pickText(track.flashNote, siteState.locale)}
              </div>
            </div>
          {/each}
        </div>
      </div>
    </section>

    <!-- 按 5 大模块独立卡片分组展示，留白充裕，杜绝超长文字墙 -->
    <div class="mx-auto max-w-[1200px] space-y-10 px-4 py-12 sm:space-y-12 sm:px-6 sm:py-16 lg:px-8">
      {#each CATEGORY_SECTIONS as { cat, Icon }, catIdx (cat.id)}
        <CompareMatrixSection category={cat} icon={Icon} delayMs={catIdx === 0 ? 0 : 20} />
      {/each}

      <!-- 底部行动号召卡片 -->
      <section class="pt-2">
        <div
          {@attach spotlightCard}
          class="site-card site-card-spotlight overflow-hidden px-6 py-10 text-center sm:px-10 sm:py-12"
        >
          <div class="mx-auto max-w-[600px]">
            <h2 class="m-0 text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[1.85rem]">
              {isZh ? '准备好释放你的 MM3A 全部潜力了吗？' : 'Ready to unlock your MM3A monitors?'}
            </h2>
            <p class="mt-3 mb-0 text-sm text-[var(--ink-secondary)] sm:text-base">
              {#if isZh}
                从免刷机直接上手，到纯蓝牙无线升级解锁 18 段专业调音，全 5 端（含 Linux ARM64 / Pacman）原生安装包、稳定与预览双通道及 Homebrew 一键获取。
              {:else}
                Start zero-flash today or unlock full 18-band hardware PEQ wirelessly anytime—native installers across all 5 platforms (including Linux ARM64 & Pacman), dual stable/preview channels, and Homebrew.
              {/if}
            </p>

            <div class="mt-7 flex flex-wrap items-center justify-center gap-3">
              <SiteTactileButton
                href="./#download"
                variant="primary"
                size="lg"
                iconMotion="download"
              >
                <ArrowDownToLine size={16} aria-hidden="true" />
                <span>{isZh ? '免费下载' : 'Download Free'}</span>
              </SiteTactileButton>

              <SiteTactileButton href="./" variant="secondary" size="lg">
                <ArrowLeft size={15} aria-hidden="true" />
                <span>{isZh ? '返回首页' : 'Back to Home'}</span>
              </SiteTactileButton>

              <SiteTactileButton
                href={DOCS_FEATURE_URL}
                target="_blank"
                rel="noopener noreferrer"
                variant="outline"
                size="lg"
                iconMotion="external"
              >
                <span>{isZh ? '开源功能清单 (GitHub)' : 'Open Feature List (GitHub)'}</span>
                <ArrowUpRight size={15} aria-hidden="true" />
              </SiteTactileButton>
            </div>
          </div>
        </div>
      </section>
    </div>
  </main>

  <CompareFooter />
</div>

<style>
  .track-card-flagship {
    border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
    background-color: color-mix(in srgb, var(--accent) 6%, var(--surface));
    box-shadow: var(--shadow-card);
  }

  .compare-flagship-beam {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    height: 3px;
    background: linear-gradient(90deg, var(--accent), var(--warm));
  }
</style>
