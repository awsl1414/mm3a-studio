<script lang="ts">
import {
  BadgeCheck,
  Download,
  Heart,
  MessageSquare,
  Sliders,
  Sparkles,
  Star,
  Trash2,
} from '@lucide/svelte';
import { deviceStore, i18nStore } from '../../lib/stores';
import type { CommunityPresetRemoteDto } from '../../lib/types';
import DefaultAvatar from './DefaultAvatar.svelte';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

interface Props {
  preset: CommunityPresetRemoteDto;
  busy?: boolean;
  canDelete?: boolean;
  onPreview: (preset: CommunityPresetRemoteDto) => void;
  onWrite: (preset: CommunityPresetRemoteDto) => void;
  onToggleLike: (presetId: string) => void;
  onToggleFavorite: (presetId: string) => void;
  onDelete?: (presetId: string) => void;
}

let {
  preset,
  busy = false,
  canDelete = false,
  onPreview,
  onWrite,
  onToggleLike,
  onToggleFavorite,
  onDelete,
}: Props = $props();

let likePopping = $state(false);
let favPopping = $state(false);

let m = $derived(i18nStore.m);
let favorited = $derived(deviceStore.isPresetFavorited(preset.id));
let isLocalFavOnly = $derived(!deviceStore.communitySession.signedIn && favorited);
let numberFormatter = $derived(new Intl.NumberFormat(i18nStore.locale));
let formattedLikes = $derived(numberFormatter.format(preset.likes));
let formattedFavorites = $derived(numberFormatter.format(preset.favoritesCount));
let formattedDownloadsLabel = $derived(
  m.eq.community
    .downloadsLabel(preset.downloads)
    .replace(String(preset.downloads), numberFormatter.format(preset.downloads)),
);
let formattedCommentsLabel = $derived(
  m.eq.community
    .commentsLabel(preset.commentsCount)
    .replace(String(preset.commentsCount), numberFormatter.format(preset.commentsCount)),
);

let displayTags = $derived.by(() => {
  if (preset.tags && preset.tags.length > 0) {
    return preset.tags.slice(0, 3);
  }
  return preset.tag ? [preset.tag] : [];
});

function triggerLike(): void {
  likePopping = false;
  requestAnimationFrame(() => {
    likePopping = true;
  });
  onToggleLike(preset.id);
}

function triggerFavorite(): void {
  favPopping = false;
  requestAnimationFrame(() => {
    favPopping = true;
  });
  onToggleFavorite(preset.id);
}
</script>

<article
  data-testid="community-preset-card"
  class="flex min-w-0 flex-col justify-between gap-3 rounded-2xl border border-studio-border bg-studio-surface/95 p-3.5 transition-colors hover:border-accent-cyan/45"
>
  <div class="min-w-0 space-y-2.5">
    <!-- 顶部作者与官方精选标识 -->
    <div class="flex items-center justify-between gap-2">
      <div class="flex min-w-0 items-center gap-2">
        <DefaultAvatar
          src={preset.authorAvatarDataUrl}
          name={preset.author}
          size={28}
        />
        <div class="min-w-0">
          <div class="flex items-center gap-1">
            <span class="truncate text-xs font-medium text-studio-ink">{preset.author}</span>
            {#if preset.verified}
              <BadgeCheck class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
            {/if}
          </div>
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-1">
        {#if preset.isFeatured}
          <span
            class="inline-flex items-center gap-0.5 rounded-md border border-accent-amber/40 bg-accent-amber/12 px-1.5 py-0.5 text-[10px] font-semibold text-accent-amber"
          >
            <Sparkles class="h-2.5 w-2.5" />
            {m.eq.community.scopeFeatured}
          </span>
        {/if}

        <span
          class="rounded border border-studio-border-soft bg-studio-bg px-1.5 py-0.5 font-mono text-[9.5px] uppercase text-studio-subtle"
        >
          {preset.region}
        </span>

        {#if canDelete && onDelete}
          <button
            type="button"
            disabled={busy}
            aria-label={`${m.eq.community.deletePreset} ${preset.title}`}
            title={m.eq.community.deletePreset}
            onclick={() => onDelete(preset.id)}
            class="studio-focus-ring rounded-md p-1 text-studio-subtle transition-colors hover:bg-accent-rose/15 hover:text-accent-rose disabled:cursor-not-allowed disabled:text-studio-disabled"
          >
            <Trash2 class="h-3.5 w-3.5" />
          </button>
        {/if}
      </div>
    </div>

    <!-- 标题与简介 -->
    <div class="min-w-0 space-y-1">
      <h4 class="line-clamp-1 text-sm font-semibold text-studio-ink" title={preset.title}>
        {preset.title}
      </h4>
      <p class="line-clamp-2 min-h-[2.25rem] text-xs leading-relaxed text-studio-muted">
        {preset.summary}
      </p>
    </div>

    <!-- 整行微缩 RBJ 频响曲线预览 -->
    <MiniCurveSparkline
      bands={preset.bands}
      preGainDb={preset.preGainDb}
      sampleRateHz={deviceStore.snapshot.stream.sampleRateHz}
      height={66}
      accent={preset.isFeatured ? 'amber' : 'cyan'}
    />

    <!-- 标签胶囊 -->
    {#if displayTags.length > 0 || isLocalFavOnly}
      <div class="flex flex-wrap items-center gap-1.5">
        {#each displayTags as tag (tag)}
          <span
            class="max-w-full truncate rounded-md border border-accent-cyan/30 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan"
          >
            {tag}
          </span>
        {/each}
        {#if isLocalFavOnly}
          <span
            class="rounded-md border border-accent-amber/35 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] font-medium text-accent-amber"
          >
            {m.eq.community.localFavoriteBadge}
          </span>
        {/if}
      </div>
    {/if}
  </div>

  <!-- 底部互动统计 + 双动作按钮 -->
  <div class="space-y-2.5 border-t border-studio-border-soft pt-2.5">
    <div class="flex flex-wrap items-center justify-between gap-2 text-[11px] text-studio-subtle">
      <div class="flex items-center gap-1.5 font-mono tabular-nums">
        <button
          type="button"
          disabled={busy}
          aria-label={m.eq.community.likeAriaLabel(preset.title)}
          onclick={triggerLike}
          onanimationend={() => (likePopping = false)}
          class={`studio-focus-ring inline-flex items-center gap-1 rounded-lg px-2 py-1 transition-colors disabled:cursor-not-allowed disabled:text-studio-disabled ${
            preset.liked
              ? 'bg-accent-rose/14 text-accent-rose'
              : 'hover:bg-studio-elevated hover:text-studio-ink'
          }`}
        >
          <Heart
            class={`h-3.5 w-3.5 ${likePopping ? 'eq-pop-active' : ''}`}
            fill={preset.liked ? 'currentColor' : 'none'}
          />
          <span>{formattedLikes}</span>
        </button>

        <button
          type="button"
          disabled={busy}
          aria-label={favorited ? m.eq.community.favoritedAction : m.eq.community.favoriteAction}
          title={favorited ? m.eq.community.favoritedAction : m.eq.community.favoriteAction}
          onclick={triggerFavorite}
          onanimationend={() => (favPopping = false)}
          class={`studio-focus-ring inline-flex items-center gap-1 rounded-lg px-2 py-1 transition-colors disabled:cursor-not-allowed disabled:text-studio-disabled ${
            favorited
              ? 'bg-accent-amber/14 text-accent-amber'
              : 'hover:bg-studio-elevated hover:text-studio-ink'
          }`}
        >
          <Star
            class={`h-3.5 w-3.5 ${favPopping ? 'eq-pop-active' : ''}`}
            fill={favorited ? 'currentColor' : 'none'}
          />
          <span>{formattedFavorites}</span>
        </button>
      </div>

      <div class="flex items-center gap-2.5 font-mono text-[10.5px] tabular-nums">
        <span class="inline-flex items-center gap-1">
          <Download class="h-3 w-3" />
          {formattedDownloadsLabel}
        </span>
        {#if preset.commentsCount > 0}
          <span class="inline-flex items-center gap-1">
            <MessageSquare class="h-3 w-3" />
            {formattedCommentsLabel}
          </span>
        {/if}
      </div>
    </div>

    <div class="grid grid-cols-2 gap-2">
      <button
        type="button"
        onclick={() => onPreview(preset)}
        class="inline-flex items-center justify-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-2.5 py-1.5 text-xs font-medium text-studio-ink transition-colors hover:border-accent-cyan/60 hover:text-accent-cyan"
      >
        <Sliders class="h-3.5 w-3.5 shrink-0" />
        <span class="truncate">{m.eq.community.previewInWorkbench}</span>
      </button>

      <button
        type="button"
        disabled={!deviceStore.canEditPeq || busy}
        onclick={() => onWrite(preset)}
        class="studio-focus-ring studio-disabled-surface inline-flex items-center justify-center gap-1.5 rounded-xl border border-accent-amber/35 bg-accent-amber/16 px-2.5 py-1.5 text-xs font-semibold text-accent-amber transition-colors hover:bg-accent-amber/26"
      >
        <Download class="h-3.5 w-3.5 shrink-0" />
        <span class="truncate">{m.eq.community.writeToDevice}</span>
      </button>
    </div>
  </div>
</article>
