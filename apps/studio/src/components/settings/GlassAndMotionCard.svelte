<script lang="ts">
import { Sparkles, Waves } from '@lucide/svelte';
import {
  BUILTIN_MOTION_STYLE_IDS,
  type BuiltinMotionStyleId,
  glassStore,
  motionStore,
} from '../../lib/stores';
import { GLASS_INTENSITIES, GLASS_MODES } from '../../lib/stores/glass.svelte';
import type { GlassIntensity, GlassSurfaceMode } from '../../lib/types';
import { useViewI18n } from '../../lib/view-active-context';
import { isBuiltinMotionStyleId } from '../../lib/visual/motion-registry';
import InfoTip from '../ui/InfoTip.svelte';
import LiquidGlassSegment from '../ui/LiquidGlassSegment.svelte';

interface Props {
  embedded?: boolean;
}

let { embedded = false }: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let copy = $derived(m.common.glassSurface);
let motionCopy = $derived(m.common.motionKinetics);

const modeItems = GLASS_MODES.map((id) => ({ id }));
const intensityItems = GLASS_INTENSITIES.map((id) => ({ id }));
const motionItems = BUILTIN_MOTION_STYLE_IDS.map((id) => ({ id }));

const INTENSITY_LEVEL_BARS: Record<GlassIntensity, number> = {
  subtle: 1,
  balanced: 2,
  vivid: 3,
};

let engineLabel = $derived.by(() => {
  if (glassStore.mode === 'off') {
    return copy.engines.off;
  }
  const caps = glassStore.capabilities;
  if (caps.nativeSupported && caps.backend === 'macos-ns-glass-effect') {
    return copy.engines.macosNative;
  }
  if (caps.nativeSupported && caps.backend === 'macos-visual-effect-fallback') {
    return copy.engines.macosFallback;
  }
  return copy.engines.webOptical;
});

function motionStyleCopy(id: BuiltinMotionStyleId) {
  if (id === 'elastic-wrap') return motionCopy.styles.elasticWrap;
  if (id === 'smooth') return motionCopy.styles.smooth;
  return motionCopy.styles.minimal;
}

let effectiveMotionBadge = $derived.by(() => {
  const id = motionStore.effectiveStyleId;
  return isBuiltinMotionStyleId(id)
    ? motionStyleCopy(id).label
    : motionCopy.styles.elasticWrap.label;
});

function handleModeChange(next: GlassSurfaceMode): void {
  glassStore.setMode(next);
}

function handleIntensityChange(next: GlassIntensity): void {
  glassStore.setIntensity(next);
}

function handleMotionStyleChange(next: BuiltinMotionStyleId): void {
  motionStore.setStyle(next);
}
</script>

<section
  class={embedded
    ? 'space-y-4 border-t border-studio-border-soft pt-4'
    : 'studio-section-card space-y-4 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border)] bg-studio-panel p-4 sm:p-5'}
  aria-label={copy.title}
>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-2">
      <Sparkles class="h-4 w-4 shrink-0 text-accent-cyan" />
      <h3 class="text-sm font-semibold text-studio-ink">{copy.title}</h3>
      <InfoTip text={copy.accessibilityTip} title={copy.title} />
    </div>

    <span
      class="studio-glass-pill inline-flex items-center gap-1.5 rounded-full border border-studio-border px-2.5 py-1 text-[11px] font-medium text-accent-cyan"
    >
      <span
        class={`h-1.5 w-1.5 rounded-full ${
          glassStore.mode === 'off' ? 'bg-studio-subtle' : 'bg-accent-cyan'
        }`}
      ></span>
      <span>{engineLabel}</span>
    </span>
  </div>

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12 lg:items-stretch">
    <div class="flex flex-col gap-1.5 lg:col-span-7">
      <div class="text-xs font-medium text-studio-muted">{copy.modeLabel}</div>
      <LiquidGlassSegment
        items={modeItems}
        value={glassStore.mode}
        role="radiogroup"
        ariaLabel={copy.modeLabel}
        slotName="glass-surface-mode"
        accent="cyan"
        class="flex-1 rounded-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        trackClass="gap-1 p-1"
        itemClass="flex h-full min-h-[54px] flex-col items-center justify-center rounded-full px-3.5 py-2 text-center"
        onChange={handleModeChange}
      >
        {#snippet item({ item: entry, active })}
          <span
            class={`text-xs font-semibold ${active ? 'text-studio-ink' : 'text-studio-muted'}`}
          >
            {copy.modes[entry.id].label}
          </span>
          <span class="mt-0.5 line-clamp-1 text-[10.5px] leading-[1.35] text-studio-subtle">
            {copy.modes[entry.id].desc}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>

    <div class="flex flex-col gap-1.5 lg:col-span-5">
      <div class="text-xs font-medium text-studio-muted">{copy.intensityLabel}</div>
      <LiquidGlassSegment
        items={intensityItems}
        value={glassStore.intensity}
        role="radiogroup"
        ariaLabel={copy.intensityLabel}
        slotName="glass-surface-intensity"
        accent="cyan"
        disabled={glassStore.mode === 'off'}
        class="flex-1 rounded-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        trackClass="gap-1 p-1"
        itemClass="flex h-full min-h-[54px] flex-col items-center justify-center gap-1.5 rounded-full px-3 py-2 text-center"
        onChange={handleIntensityChange}
      >
        {#snippet item({ item: entry, active })}
          <span
            class={`text-xs font-semibold ${
              glassStore.mode === 'off'
                ? 'text-studio-disabled'
                : active
                  ? 'text-studio-ink'
                  : 'text-studio-muted'
            }`}
          >
            {copy.intensities[entry.id].label}
          </span>
          <span class="inline-flex items-center gap-1" aria-hidden="true">
            {#each [1, 2, 3] as step (step)}
              <span
                class={`h-1 w-3 rounded-full transition-colors ${
                  step <= INTENSITY_LEVEL_BARS[entry.id]
                    ? glassStore.mode === 'off'
                      ? 'bg-studio-disabled/55'
                      : active
                        ? 'bg-accent-cyan'
                        : 'bg-studio-subtle/60'
                    : 'bg-studio-border/65'
                }`}
              ></span>
            {/each}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>
  </div>

  <!-- 正交独立模块：交互动效风格（关闭玻璃材质后仍完整保留弹性包裹与物理反馈） -->
  <div class="space-y-2.5 border-t border-studio-border-soft pt-3.5">
    <div class="flex flex-wrap items-start justify-between gap-2">
      <div class="flex items-start gap-2">
        <Waves class="mt-0.5 h-4 w-4 shrink-0 text-accent-cyan" />
        <div>
          <h4 class="text-xs font-semibold text-studio-ink">{motionCopy.title}</h4>
          <p class="mt-0.5 text-[11px] text-studio-muted">{motionCopy.subtitle}</p>
        </div>
      </div>

      <span
        data-testid="motion-kinetics-badge"
        class="inline-flex items-center gap-1.5 rounded-full border border-studio-border bg-studio-surface px-2.5 py-0.5 text-[10.5px] font-medium text-studio-muted"
      >
        <span class="h-1.5 w-1.5 rounded-full bg-accent-cyan"></span>
        <span>{motionStore.reducedMotion ? motionCopy.reducedMotionActive : effectiveMotionBadge}</span>
      </span>
    </div>

    <LiquidGlassSegment
      items={motionItems}
      value={motionStore.styleId as BuiltinMotionStyleId}
      role="radiogroup"
      ariaLabel={motionCopy.title}
      slotName="motion-kinetics-style"
      accent="cyan"
      class="rounded-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
      trackClass="gap-1 p-1"
      itemClass="flex min-h-[54px] flex-col items-center justify-center rounded-full px-4 py-2 text-center"
      onChange={handleMotionStyleChange}
    >
      {#snippet item({ item: entry, active })}
        <span
          class={`whitespace-nowrap text-xs font-semibold ${active ? 'text-studio-ink' : 'text-studio-muted'}`}
        >
          {motionStyleCopy(entry.id).label}
        </span>
        <span class="mt-0.5 hidden line-clamp-1 text-[10.5px] leading-[1.35] text-studio-subtle sm:block">
          {motionStyleCopy(entry.id).desc}
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </div>
</section>
