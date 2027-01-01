<script lang="ts">
import {
  BadgeCheck,
  Download,
  Heart,
  Loader2,
  MessageSquare,
  Pin,
  Sliders,
  Sparkles,
  Star,
  Trash2,
} from '@lucide/svelte';
import { deviceStore, quickPeqStore } from '../../lib/stores';
import type { CommunityPresetRemoteDto } from '../../lib/types';
import { useViewI18n } from '../../lib/view-active-context';
import DefaultAvatar from './DefaultAvatar.svelte';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

interface Props {
  preset: CommunityPresetRemoteDto;
  busy?: boolean;
  writing?: boolean;
  writeDisabled?: boolean;
  canDelete?: boolean;
  inFavoritesView?: boolean;
  onPreview: (preset: CommunityPresetRemoteDto) => void;
  onWrite: (preset: CommunityPresetRemoteDto) => void;
  onToggleLike: (presetId: string) => void;
  onToggleFavorite: (presetId: string) => void;
  onOpenComments?: (preset: CommunityPresetRemoteDto) => void;
  onDelete?: (presetId: string) => void;
}

let {
  preset,
  busy = false,
  writing = false,
  writeDisabled = false,
  canDelete = false,
  inFavoritesView = false,
  onPreview,
  onWrite,
  onToggleLike,
  onToggleFavorite,
  onOpenComments,
  onDelete,
}: Props = $props();

let likePopping = $state(false);
let favPopping = $state(false);
let confirmingDelete = $state(false);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let canWriteHardware = $derived(deviceStore.canWritePeqHardware);
let favorited = $derived(deviceStore.isPresetFavorited(preset.id));
let pinnedToConsole = $derived(quickPeqStore.isCommunityPresetPinned(preset.id));
let isLocalFavOnly = $derived(!deviceStore.communitySession.signedIn && favorited);
let effectiveFavoritesCount = $derived(Math.max(preset.favoritesCount, favorited ? 1 : 0));
let formattedLikes = $derived(viewI18n.formatNumber(preset.likes));
let formattedFavorites = $derived(viewI18n.formatNumber(effectiveFavoritesCount));
let formattedDownloadsLabel = $derived(
  m.eq.community
    .downloadsLabel(preset.downloads)
    .replace(String(preset.downloads), viewI18n.formatNumber(preset.downloads)),
);
let formattedCommentsCount = $derived(viewI18n.formatNumber(preset.commentsCount));
let hasLongContent = $derived(preset.title.length > 26 || preset.summary.length > 52);

let allTags = $derived.by(() => {
  if (preset.tags && preset.tags.length > 0) {
    return preset.tags;
  }
  return preset.tag ? [preset.tag] : [];
});
let displayTags = $derived(allTags.slice(0, 3));
let extraTagCount = $derived(Math.max(0, allTags.length - 3));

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

function handleTogglePinToConsole(): void {
  if (pinnedToConsole) {
    if (quickPeqStore.unpinBySource('community', preset.id)) {
      deviceStore.notify({ kind: 'quick_peq_unpinned', title: preset.title });
    }
    return;
  }
  const result = quickPeqStore.pinFromCommunityPreset(
    preset,
    deviceStore.snapshot.stream.sampleRateHz,
  );
  if (result.ok && !result.alreadyPinned) {
    deviceStore.notify({ kind: 'quick_peq_pinned', title: result.profile.name });
  }
}
</script>

<article
  data-testid="community-preset-card"
  class="community-preset-card flex min-w-0 flex-col justify-between gap-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface/95 p-3.5 transition-colors hover:border-accent-cyan/45"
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
            <span class="truncate text-xs font-medium text-studio-ink" title={preset.author}>
              {preset.author}
            </span>
            {#if preset.verified}
              <BadgeCheck class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
            {/if}
          </div>
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-1">
        {#if preset.isFeatured}
          <span
            class="inline-flex items-center gap-0.5 rounded-full border border-accent-amber/40 bg-accent-amber/12 px-2 py-0.5 text-[10px] font-semibold text-accent-amber"
          >
            <Sparkles class="h-2.5 w-2.5" />
            {m.eq.community.scopeFeatured}
          </span>
        {/if}

        <span
          class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg px-2 py-0.5 font-mono text-[9.5px] uppercase text-studio-subtle"
        >
          {preset.region}
        </span>

        {#if canDelete && onDelete}
          {#if confirmingDelete}
            <div class="inline-flex items-center gap-1" data-testid="community-delete-confirm-group">
              <button
                type="button"
                disabled={busy}
                data-testid="community-delete-confirm-btn"
                onclick={() => {
                  confirmingDelete = false;
                  onDelete(preset.id);
                }}
                class="studio-focus-ring rounded-full border border-accent-rose/55 bg-accent-rose/18 px-2 py-0.5 text-[10px] font-semibold text-accent-rose transition-colors hover:bg-accent-rose/28 disabled:cursor-not-allowed disabled:text-studio-disabled"
              >
                {m.eq.community.confirmDeletePreset}
              </button>
              <button
                type="button"
                disabled={busy}
                data-testid="community-delete-cancel-btn"
                onclick={() => (confirmingDelete = false)}
                class="studio-focus-ring rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg px-2 py-0.5 text-[10px] text-studio-muted transition-colors hover:text-studio-ink disabled:cursor-not-allowed disabled:text-studio-disabled"
              >
                {m.eq.community.cancelDeletePreset}
              </button>
            </div>
          {:else}
            <button
              type="button"
              disabled={busy}
              data-testid="community-delete-trigger-btn"
              aria-label={`${m.eq.community.deletePreset} ${preset.title}`}
              title={m.eq.community.deletePreset}
              onclick={() => (confirmingDelete = true)}
              class="studio-focus-ring rounded-full p-1 text-studio-subtle transition-colors hover:bg-accent-rose/15 hover:text-accent-rose disabled:cursor-not-allowed disabled:text-studio-disabled"
            >
              <Trash2 class="h-3.5 w-3.5" />
            </button>
          {/if}
        {/if}
      </div>
    </div>

    <!-- 标题与简介（支持 2 行完整展示与详情弹窗查看全文） -->
    <div class="min-w-0 space-y-1">
      {#if onOpenComments}
        <button
          type="button"
          onclick={() => onOpenComments(preset)}
          title={preset.title}
          class="studio-focus-ring block w-full rounded-[6px] text-left transition-colors hover:text-accent-cyan"
        >
          <h4 class="line-clamp-2 break-words text-sm font-semibold leading-snug text-studio-ink">
            {preset.title}
          </h4>
        </button>
      {:else}
        <h4
          class="line-clamp-2 break-words text-sm font-semibold leading-snug text-studio-ink"
          title={preset.title}
        >
          {preset.title}
        </h4>
      {/if}
      <p
        class="line-clamp-2 min-h-[2.25rem] break-words text-xs leading-relaxed text-studio-muted"
        title={preset.summary}
      >
        {preset.summary}
      </p>
      {#if hasLongContent && onOpenComments}
        <button
          type="button"
          data-testid="community-preset-detail-btn"
          onclick={() => onOpenComments(preset)}
          class="studio-focus-ring inline-flex items-center text-[11px] font-medium text-accent-cyan transition-colors hover:underline"
        >
          {m.eq.community.viewDetails}
        </button>
      {/if}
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
            title={tag}
            class="max-w-full truncate rounded-full border border-accent-cyan/30 bg-accent-cyan/10 px-2.5 py-0.5 text-[10px] font-medium text-accent-cyan"
          >
            {tag}
          </span>
        {/each}
        {#if extraTagCount > 0}
          <span
            title={allTags.slice(3).join(' · ')}
            class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg px-2 py-0.5 font-mono text-[10px] text-studio-subtle tabular-nums"
          >
            +{extraTagCount}
          </span>
        {/if}
        {#if isLocalFavOnly}
          <span
            class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 text-[10px] font-medium text-accent-amber"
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
          class={`studio-focus-ring inline-flex items-center gap-1 rounded-full px-2.5 py-1 transition-colors disabled:cursor-not-allowed disabled:text-studio-disabled ${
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
          class={`studio-focus-ring inline-flex items-center gap-1 rounded-full px-2.5 py-1 transition-colors disabled:cursor-not-allowed disabled:text-studio-disabled ${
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

        <button
          type="button"
          data-testid="community-preset-comments-btn"
          aria-label={m.eq.community.comments.openAriaLabel(preset.title, preset.commentsCount)}
          title={m.eq.community.comments.openTitle}
          onclick={() => onOpenComments?.(preset)}
          class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg/80 px-2.5 py-1 text-studio-muted transition-colors hover:border-accent-cyan/45 hover:bg-accent-cyan/10 hover:text-accent-cyan"
        >
          <MessageSquare class="h-3.5 w-3.5" />
          <span>{formattedCommentsCount}</span>
        </button>
      </div>

      <div class="flex items-center gap-2 font-mono text-[10.5px] tabular-nums">
        <span class="inline-flex items-center gap-1">
          <Download class="h-3 w-3" />
          {formattedDownloadsLabel}
        </span>
      </div>
    </div>

    <div class="grid grid-cols-[1.35fr_1fr] gap-2">
      <button
        type="button"
        data-testid="community-preset-preview-btn"
        onclick={() => onPreview(preset)}
        title={m.eq.community.previewInWorkbench}
        class="studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-full border border-accent-cyan/55 bg-accent-cyan/16 px-3 py-1.5 text-xs font-semibold text-accent-cyan transition-colors hover:bg-accent-cyan/26"
      >
        <Sliders class="h-3.5 w-3.5 shrink-0" />
        <span class="truncate">{m.eq.community.previewInWorkbench}</span>
      </button>

      <button
        type="button"
        data-testid="community-preset-write-btn"
        disabled={!canWriteHardware || busy || writing || writeDisabled}
        title={canWriteHardware ? m.eq.community.writeToDevice : m.eq.community.writeUnavailableHint}
        onclick={() => onWrite(preset)}
        class={`studio-focus-ring studio-disabled-surface inline-flex items-center justify-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-medium transition-colors ${
          canWriteHardware
            ? 'border-accent-amber/40 bg-accent-amber/12 text-accent-amber hover:bg-accent-amber/22'
            : 'border-[var(--studio-card-border)] bg-studio-bg text-studio-muted'
        }`}
      >
        {#if writing}
          <Loader2 class="h-3.5 w-3.5 shrink-0 animate-spin" />
          <span class="truncate">{m.eq.community.writingToDevice}</span>
        {:else}
          <Download class="h-3.5 w-3.5 shrink-0" />
          <span class="truncate">{m.eq.community.writeToDevice}</span>
        {/if}
      </button>
    </div>

    <div class={`grid gap-2 ${inFavoritesView && favorited ? 'grid-cols-2' : 'grid-cols-1'}`}>
      <button
        type="button"
        data-testid="community-preset-pin-btn"
        disabled={!pinnedToConsole && !quickPeqStore.canAddMore}
        aria-pressed={pinnedToConsole}
        title={pinnedToConsole
          ? m.eq.community.pinnedToConsoleTooltip
          : m.eq.community.pinToConsoleTooltip}
        onclick={handleTogglePinToConsole}
        class={`studio-focus-ring studio-disabled-surface inline-flex items-center justify-center gap-1.5 rounded-full border px-3 py-1 text-[11px] font-medium transition-colors ${
          pinnedToConsole
            ? 'border-accent-cyan/45 bg-accent-cyan/12 text-accent-cyan hover:bg-accent-cyan/20'
            : 'border-studio-border bg-studio-surface/80 text-studio-muted hover:border-studio-muted/60 hover:text-studio-ink'
        }`}
      >
        <Pin class="h-3 w-3 shrink-0" />
        <span class="truncate whitespace-nowrap">
          {pinnedToConsole ? m.eq.community.pinnedToConsole : m.eq.community.pinToConsole}
        </span>
      </button>

      {#if inFavoritesView && favorited}
        <button
          type="button"
          data-testid="community-preset-unfavorite-btn"
          disabled={busy}
          onclick={triggerFavorite}
          class="studio-focus-ring studio-disabled-surface inline-flex items-center justify-center gap-1.5 rounded-full border border-accent-rose/35 bg-accent-rose/8 px-3 py-1 text-[11px] font-medium text-accent-rose transition-colors hover:bg-accent-rose/18"
        >
          <Star class="h-3 w-3 shrink-0" />
          <span class="truncate">{m.eq.community.unfavoriteAction}</span>
        </button>
      {/if}
    </div>
  </div>
</article>

<style>
  .community-preset-card {
    content-visibility: auto;
    contain-intrinsic-size: auto 210px;
    contain: layout style paint;
  }

  /* Android WebView（Skia/GL）长滚动隔离：与外层社区容器配合，单卡建立独立合成边界防止瓦片撕裂。 */
  :global(:root[data-os='android']) .community-preset-card {
    isolation: isolate;
    transform: translateZ(0);
    backface-visibility: hidden;
  }
</style>
