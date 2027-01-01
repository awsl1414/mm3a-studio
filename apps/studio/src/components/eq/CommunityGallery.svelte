<script lang="ts">
import {
  AlertCircle,
  ArrowUpDown,
  ChevronDown,
  ChevronUp,
  Globe,
  Loader2,
  RefreshCw,
  Search,
  Star,
  Trash2,
  X,
} from '@lucide/svelte';
import { deviceStore } from '../../lib/stores';
import type { CommunityPresetRemoteDto, CommunityScope, CommunitySortMode } from '../../lib/types';
import { useViewI18n } from '../../lib/view-active-context';
import { LiquidGlassSegment, SectionCard, StatusBanner } from '../ui';
import CommunityAccountBanner from './CommunityAccountBanner.svelte';
import CommunityCommentsModal from './CommunityCommentsModal.svelte';
import CommunityPresetCard from './CommunityPresetCard.svelte';
import CommunityPublishModal from './CommunityPublishModal.svelte';

interface Props {
  publishModalOpen: boolean;
  onPublishModalChange: (open: boolean) => void;
  onPreviewPreset: (preset: CommunityPresetRemoteDto) => void;
  onWritePreset: (preset: CommunityPresetRemoteDto) => Promise<unknown> | unknown;
}

let { publishModalOpen, onPublishModalChange, onPreviewPreset, onWritePreset }: Props = $props();

const COLLAPSED_TAG_LIMIT = 9;

let authModalOpen = $state(false);
let commentsModalPreset = $state<CommunityPresetRemoteDto | null>(null);
let pendingPresetId = $state<string | null>(null);
let writingPresetId = $state<string | null>(null);
let tagsExpanded = $state(false);
let localSearch = $state(deviceStore.communitySearchQuery);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let busy = $derived(deviceStore.communityLoading);
let presets = $derived(deviceStore.sortedCommunityPresets);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');

const SCOPES: readonly CommunityScope[] = ['all', 'featured', 'favorites', 'mine'];
const SCOPE_ITEMS = SCOPES.map((scope) => ({ id: scope }));
const ALL_TAG_ID = '__all__';
let allTagSegmentItems = $derived([
  { id: ALL_TAG_ID, label: m.eq.community.allTags },
  ...deviceStore.communityTags.map((tag) => ({ id: tag.uuid, label: tag.title })),
]);
let selectedTagIndex = $derived(
  deviceStore.communitySelectedTag
    ? deviceStore.communityTags.findIndex((tag) => tag.uuid === deviceStore.communitySelectedTag)
    : -1,
);
let shouldExpandTags = $derived(tagsExpanded || selectedTagIndex >= COLLAPSED_TAG_LIMIT);
let hasCollapsibleTags = $derived(deviceStore.communityTags.length > COLLAPSED_TAG_LIMIT);
let visibleTagSegmentItems = $derived(
  shouldExpandTags ? allTagSegmentItems : allTagSegmentItems.slice(0, COLLAPSED_TAG_LIMIT + 1),
);
let tagLabelLookup = $derived(new Map(allTagSegmentItems.map((entry) => [entry.id, entry.label])));
let showPaginationFooter = $derived(
  (deviceStore.communityScope === 'all' || deviceStore.communityScope === 'featured') &&
    presets.length > 0 &&
    (deviceStore.communityTotalCount > presets.length || deviceStore.communityHasMore),
);
let displayedTotalCount = $derived(Math.max(deviceStore.communityTotalCount, presets.length));
const SORT_MODES: readonly CommunitySortMode[] = [
  'downloads',
  'likes',
  'favorites',
  'comments',
  'recommended',
];

function scopeLabel(scope: CommunityScope): string {
  switch (scope) {
    case 'all':
      return m.eq.community.scopeAll;
    case 'featured':
      return m.eq.community.scopeFeatured;
    case 'favorites':
      return m.eq.community.scopeFavorites;
    case 'mine':
      return m.eq.community.scopeMine;
  }
}

let hasActiveFilters = $derived(
  localSearch.trim().length > 0 ||
    deviceStore.communitySelectedTag !== null ||
    deviceStore.communityScope !== 'all',
);

async function handleSearchSubmit(): Promise<void> {
  if (busy) return;
  await deviceStore.searchCommunityPresets(localSearch);
}

function handleScopeChange(scope: CommunityScope): void {
  deviceStore.setCommunityScope(scope);
  if (scope === 'favorites') {
    void deviceStore.refreshFavoriteCommunityPresets();
  }
}

function handleClearFilters(): void {
  localSearch = '';
  deviceStore.setCommunityScope('all');
  deviceStore.setCommunityTag(null);
  void deviceStore.searchCommunityPresets('');
}

async function handleToggleLike(presetId: string): Promise<void> {
  if (busy || pendingPresetId === presetId) return;
  pendingPresetId = presetId;
  try {
    await deviceStore.toggleCommunityLike(presetId);
  } finally {
    if (pendingPresetId === presetId) pendingPresetId = null;
  }
}

async function handleToggleFavorite(presetId: string): Promise<void> {
  if (busy || pendingPresetId === presetId) return;
  pendingPresetId = presetId;
  try {
    await deviceStore.toggleCommunityFavorite(presetId);
  } finally {
    if (pendingPresetId === presetId) pendingPresetId = null;
  }
}

async function handleDeletePreset(presetId: string): Promise<void> {
  if (busy || pendingPresetId === presetId) return;
  pendingPresetId = presetId;
  try {
    await deviceStore.deleteMyCommunityPreset(presetId);
  } finally {
    if (pendingPresetId === presetId) pendingPresetId = null;
  }
}

async function handleWritePreset(preset: CommunityPresetRemoteDto): Promise<void> {
  if (writingPresetId !== null) return;
  writingPresetId = preset.id;
  try {
    await onWritePreset(preset);
  } finally {
    if (writingPresetId === preset.id) writingPresetId = null;
  }
}

function handleOpenPublishRequest(): void {
  if (!deviceStore.communitySession.signedIn) {
    authModalOpen = true;
    return;
  }
  onPublishModalChange(true);
}
</script>

<SectionCard title={m.eq.community.title} testId="community-gallery-card" class="space-y-4">
  {#snippet icon()}
    <Globe class="mt-0.5 h-4 w-4 text-accent-amber" />
  {/snippet}

  {#snippet headerRight()}
    {#if !deviceStore.canWritePeqHardware}
      <span class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-bg/80 px-2.5 py-0.5 text-[10.5px] text-studio-subtle">
        {m.eq.community.writeUnavailableHint}
      </span>
    {/if}
  {/snippet}

  <!-- 官方账号名片横幅（含登录/注册弹窗） -->
  <CommunityAccountBanner
    {authModalOpen}
    onAuthModalChange={(open) => (authModalOpen = open)}
    onOpenPublish={handleOpenPublishRequest}
  />

  <!-- 强力工具栏：Scope 分段导航 + 搜索 + 多维排序 + 刷新 -->
  <div class="space-y-2.5">
    <div class="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center sm:justify-between">
      <!-- Scope 分段导航 -->
      <LiquidGlassSegment
        items={SCOPE_ITEMS}
        value={deviceStore.communityScope}
        layout={isMobileFormFactor ? 'equal' : 'fit'}
        role="tablist"
        ariaLabel={m.eq.community.title}
        slotName="community-scope-tabs"
        accent="cyan"
        class={isMobileFormFactor ? 'w-full' : ''}
        trackClass="max-w-full rounded-full p-0.5 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex items-center justify-center rounded-full px-3 py-1.5 text-xs font-medium"
        onChange={handleScopeChange}
      >
        {#snippet item({ item: entry, active })}
          <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
            {scopeLabel(entry.id)}
          </span>
        {/snippet}
      </LiquidGlassSegment>

      <!-- 搜索 + 排序 + 刷新 -->
      <div class="flex w-full min-w-0 flex-wrap items-center justify-between gap-2 sm:w-auto sm:flex-1 sm:justify-end">
        <form
          onsubmit={(e) => {
            e.preventDefault();
            void handleSearchSubmit();
          }}
          class="relative w-full min-w-0 basis-full sm:w-auto sm:min-w-[170px] sm:max-w-[280px] sm:flex-1 sm:basis-auto"
        >
          <Search
            class="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-studio-subtle"
          />
          <input
            type="search"
            disabled={busy}
            bind:value={localSearch}
            placeholder={m.eq.community.searchPlaceholder}
            class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg py-1.5 pr-7 pl-8 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
          />
          {#if localSearch.length > 0}
            <button
              type="button"
              disabled={busy}
              aria-label={m.eq.community.clearFilters}
              onclick={() => {
                localSearch = '';
                void deviceStore.searchCommunityPresets('');
              }}
              class="studio-focus-ring absolute top-1/2 right-1.5 inline-flex h-5 w-5 -translate-y-1/2 items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
            >
              <X class="h-3 w-3" />
            </button>
          {/if}
        </form>

        <div class="relative inline-flex items-center gap-1.5 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1">
          <ArrowUpDown class="h-3.5 w-3.5 shrink-0 text-studio-subtle" />
          <label for="community-sort-select" class="sr-only">{m.eq.community.sortLabel}</label>
          <select
            id="community-sort-select"
            data-testid="community-sort-select"
            value={deviceStore.communitySort}
            onchange={(e) =>
              deviceStore.setCommunitySort(
                (e.currentTarget as HTMLSelectElement).value as CommunitySortMode,
              )}
            class="bg-transparent py-0.5 text-xs font-medium text-studio-ink focus:outline-none"
          >
            {#each SORT_MODES as mode (mode)}
              <option value={mode} class="bg-studio-panel text-studio-ink">
                {m.eq.community.sortOptions[mode]}
              </option>
            {/each}
          </select>
        </div>

        <button
          type="button"
          disabled={busy}
          onclick={() => void deviceStore.refreshCommunityAll()}
          class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted transition-colors hover:border-studio-muted/45 hover:text-studio-ink"
        >
          <RefreshCw class={`h-3.5 w-3.5 ${deviceStore.communityLoading ? 'animate-spin' : ''}`} />
          <span>{m.eq.community.refreshButton}</span>
        </button>
      </div>
    </div>

    <!-- 标签筛选胶囊（默认单行精简展示，可按需展开全部） -->
    {#if deviceStore.communityTags.length > 0 || hasActiveFilters}
      <div class="flex flex-wrap items-center gap-1.5">
        <LiquidGlassSegment
          items={visibleTagSegmentItems}
          value={deviceStore.communitySelectedTag ?? ALL_TAG_ID}
          layout="wrap"
          role="radiogroup"
          ariaLabel={m.eq.community.allTags}
          slotName="community-tag-pills"
          accent="cyan"
          trackClass="rounded-[var(--studio-radius-control)] p-0.5"
          itemClass="flex items-center justify-center rounded-[var(--studio-radius-control)] px-2.5 py-1 text-[11px] font-medium"
          onChange={(nextId) => {
            const nextTagId = nextId === ALL_TAG_ID ? null : nextId;
            deviceStore.setCommunityTag(nextTagId);
            void deviceStore.searchCommunityPresets();
          }}
        >
          {#snippet item({ item: entry, active })}
            <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
              {tagLabelLookup.get(entry.id) ?? entry.id}
            </span>
          {/snippet}
        </LiquidGlassSegment>

        {#if hasCollapsibleTags}
          <button
            type="button"
            data-testid="community-tags-toggle-btn"
            aria-expanded={shouldExpandTags}
            onclick={() => (tagsExpanded = !shouldExpandTags)}
            class="studio-focus-ring inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-muted transition-colors hover:border-accent-cyan/45 hover:text-studio-ink"
          >
            {#if shouldExpandTags}
              <span>{m.eq.community.collapseTags}</span>
              <ChevronUp class="h-3 w-3" />
            {:else}
              <span>{m.eq.community.expandTags(deviceStore.communityTags.length)}</span>
              <ChevronDown class="h-3 w-3" />
            {/if}
          </button>
        {/if}

        {#if hasActiveFilters}
          <button
            type="button"
            onclick={handleClearFilters}
            class="inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1 text-[11px] text-studio-muted hover:text-studio-ink"
          >
            <X class="h-3 w-3" />
            <span>{m.eq.community.clearFilters}</span>
          </button>
        {/if}
      </div>
    {/if}
  </div>

  <!-- 我的收藏管理栏 -->
  {#if deviceStore.communityScope === 'favorites'}
    <div
      data-testid="community-favorites-toolbar"
      class="flex flex-wrap items-center justify-between gap-2.5 rounded-[var(--studio-radius-card)] border border-accent-amber/30 bg-accent-amber/8 px-3.5 py-2.5"
    >
      <div class="flex min-w-0 items-center gap-2.5">
        <div class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full border border-accent-amber/35 bg-accent-amber/12 text-accent-amber">
          <Star class="h-3.5 w-3.5" fill="currentColor" />
        </div>
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-xs font-semibold text-studio-ink">
              {m.eq.community.favoritesManageTitle}
            </span>
            <span class="rounded-full border border-[var(--studio-card-border-soft)] bg-studio-surface px-2 py-0.5 font-mono text-[10.5px] text-studio-muted tabular-nums">
              {m.eq.community.favoritesManageCount(deviceStore.allFavoriteCommunityPresets.length)}
            </span>
          </div>
          <p class="mt-0.5 text-[11px] text-studio-muted">
            {deviceStore.communitySession.signedIn
              ? m.eq.community.favoritesManageCloudHint
              : m.eq.community.favoritesManageGuestHint}
          </p>
        </div>
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-1.5">
        {#if deviceStore.staleLocalFavoriteCount > 0}
          <button
            type="button"
            disabled={busy}
            onclick={() => deviceStore.pruneStaleLocalFavorites()}
            class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1.5 text-[11px] font-medium text-studio-muted hover:text-studio-ink"
          >
            <Trash2 class="h-3 w-3 text-accent-rose" />
            <span>{m.eq.community.favoritesManagePruneStale(deviceStore.staleLocalFavoriteCount)}</span>
          </button>
        {/if}

        {#if !deviceStore.communitySession.signedIn}
          <button
            type="button"
            onclick={() => (authModalOpen = true)}
            class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1 rounded-full border border-accent-amber/45 bg-accent-amber/12 px-3 py-1.5 text-[11px] font-medium text-accent-amber hover:bg-accent-amber/20"
          >
            <span>{m.eq.community.favoritesManageSignIn}</span>
          </button>
        {/if}

        <button
          type="button"
          disabled={busy}
          data-testid="community-favorites-refresh-btn"
          onclick={() => void deviceStore.refreshFavoriteCommunityPresets()}
          class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1.5 text-[11px] font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <RefreshCw class={`h-3 w-3 ${deviceStore.communityLoading ? 'animate-spin' : ''}`} />
          <span>{m.eq.community.favoritesManageRefresh}</span>
        </button>
      </div>
    </div>
  {/if}

  <!-- 社区错误横幅 -->
  {#if deviceStore.communityError}
    <StatusBanner variant="danger" compact>
      {#snippet icon()}
        <AlertCircle class="mt-0.5 h-4 w-4 text-accent-rose" />
      {/snippet}
      <p class="text-xs text-studio-ink">{m.eq.community.loadFailed}</p>
      {#snippet action()}
        <button
          type="button"
          onclick={() => void deviceStore.refreshCommunityAll()}
          class="rounded-full border border-accent-rose/50 bg-accent-rose/15 px-3 py-1 text-[11px] font-medium text-accent-rose hover:bg-accent-rose/25"
        >
          {m.eq.community.retryButton}
        </button>
      {/snippet}
    </StatusBanner>
  {/if}

  <!-- 画廊网格 / 骨架加载态 / 语义空态 -->
  {#if deviceStore.communityLoading && presets.length === 0}
    <div class="space-y-3" aria-busy="true">
      <div class="flex items-center gap-2 text-xs text-studio-muted">
        <Loader2 class="h-3.5 w-3.5 animate-spin text-accent-cyan" />
        <span>{m.eq.community.loadingList}</span>
      </div>
      <div class="grid grid-cols-1 gap-3.5 md:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
        {#each [1, 2, 3, 4] as idx (idx)}
          <div class="animate-pulse space-y-3 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border-soft)] bg-studio-surface/75 p-3.5">
            <div class="flex items-center gap-2.5">
              <div class="h-7 w-7 rounded-full bg-studio-elevated"></div>
              <div class="h-3 w-24 rounded-full bg-studio-elevated"></div>
            </div>
            <div class="space-y-1.5">
              <div class="h-3.5 w-3/4 rounded-full bg-studio-elevated"></div>
              <div class="h-3 w-full rounded-full bg-studio-elevated/75"></div>
            </div>
            <div class="h-16 w-full rounded-[var(--studio-radius-inner)] bg-studio-elevated/60"></div>
            <div class="grid grid-cols-2 gap-2 pt-1">
              <div class="h-7 rounded-full bg-studio-elevated/80"></div>
              <div class="h-7 rounded-full bg-studio-elevated/80"></div>
            </div>
          </div>
        {/each}
      </div>
    </div>
  {:else if presets.length === 0}
    <div class="space-y-2.5 rounded-[var(--studio-radius-card)] border border-[var(--studio-card-border-soft)] bg-studio-bg/65 px-4 py-8 text-center">
      <p class="text-xs text-studio-muted">
        {#if deviceStore.communityScope === 'favorites'}
          {m.eq.community.emptyFavorites}
        {:else if deviceStore.communityScope === 'mine'}
          {m.eq.community.emptyMine}
        {:else}
          {m.eq.community.emptyPresets}
        {/if}
      </p>
      {#if hasActiveFilters}
        <button
          type="button"
          onclick={handleClearFilters}
          class="studio-focus-ring inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          {m.eq.community.clearFilters}
        </button>
      {/if}
    </div>
  {:else}
    <div class="grid grid-cols-1 gap-3.5 md:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
      {#each presets as preset (preset.id)}
        <CommunityPresetCard
          {preset}
          busy={busy || pendingPresetId === preset.id}
          writing={writingPresetId === preset.id}
          writeDisabled={writingPresetId !== null && writingPresetId !== preset.id}
          canDelete={deviceStore.communityScope === 'mine' && deviceStore.communitySession.signedIn}
          inFavoritesView={deviceStore.communityScope === 'favorites'}
          onPreview={onPreviewPreset}
          onWrite={(target) => void handleWritePreset(target)}
          onToggleLike={(id) => void handleToggleLike(id)}
          onToggleFavorite={(id) => void handleToggleFavorite(id)}
          onOpenComments={(target) => (commentsModalPreset = target)}
          onDelete={(id) => void handleDeletePreset(id)}
        />
      {/each}
    </div>

    {#if showPaginationFooter}
      <div
        data-testid="community-pagination-bar"
        class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/65 px-3.5 py-2.5"
      >
        <span class="font-mono text-[11px] text-studio-muted tabular-nums">
          {m.eq.community.loadedProgress(
            viewI18n.formatNumber(presets.length),
            viewI18n.formatNumber(displayedTotalCount),
          )}
        </span>

        {#if deviceStore.communityHasMore}
          <button
            type="button"
            data-testid="community-load-more-btn"
            disabled={deviceStore.communityLoadingMore || deviceStore.communityLoading}
            onclick={() => void deviceStore.loadMoreCommunityPresets()}
            class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/45 bg-accent-cyan/10 px-4 py-1.5 text-xs font-medium text-accent-cyan transition-colors hover:bg-accent-cyan/20"
          >
            {#if deviceStore.communityLoadingMore}
              <Loader2 class="h-3.5 w-3.5 animate-spin" />
              <span>{m.eq.community.loadingMoreButton}</span>
            {:else}
              <span>{m.eq.community.loadMoreButton}</span>
            {/if}
          </button>
        {/if}
      </div>
    {/if}
  {/if}
</SectionCard>

<CommunityPublishModal
  open={publishModalOpen}
  onOpenChange={onPublishModalChange}
  onRequireSignIn={() => (authModalOpen = true)}
/>

<CommunityCommentsModal
  open={commentsModalPreset !== null}
  preset={commentsModalPreset}
  writing={commentsModalPreset !== null && writingPresetId === commentsModalPreset.id}
  onOpenChange={(nextOpen) => {
    if (!nextOpen) {
      commentsModalPreset = null;
    }
  }}
  {onPreviewPreset}
  onWritePreset={(target) => void handleWritePreset(target)}
  onRequireSignIn={() => {
    commentsModalPreset = null;
    authModalOpen = true;
  }}
/>
