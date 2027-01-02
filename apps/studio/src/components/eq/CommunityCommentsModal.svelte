<script lang="ts">
import {
  AlertCircle,
  BadgeCheck,
  Check,
  Download,
  Info,
  Loader2,
  LogIn,
  MessageSquare,
  RefreshCw,
  Send,
  Sliders,
  Sparkles,
} from '@lucide/svelte';
import { formatCommandError } from '../../lib/i18n';
import { deviceStore, i18nStore, otaStore } from '../../lib/stores';
import type { CommandError, CommunityCommentDto, CommunityPresetRemoteDto } from '../../lib/types';
import { AppModal, StatusBanner } from '../ui';
import DefaultAvatar from './DefaultAvatar.svelte';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

const COMMENT_MAX_CHARS = 500;

interface Props {
  open: boolean;
  preset: CommunityPresetRemoteDto | null;
  writing?: boolean;
  onOpenChange: (open: boolean) => void;
  onPreviewPreset: (preset: CommunityPresetRemoteDto) => void;
  onWritePreset?: (preset: CommunityPresetRemoteDto) => void;
  onRequireSignIn: () => void;
}

let {
  open,
  preset,
  writing = false,
  onOpenChange,
  onPreviewPreset,
  onWritePreset,
  onRequireSignIn,
}: Props = $props();

let comments = $state.raw<CommunityCommentDto[]>([]);
let loading = $state(false);
let loadError = $state<CommandError | null>(null);
let postError = $state<CommandError | null>(null);
let draft = $state('');
let submitting = $state(false);
let previewFeedback = $state(false);
let loadSeq = 0;

let m = $derived(i18nStore.m);
let activePreset = $derived.by(() => {
  if (!preset) return null;
  return (
    deviceStore.communityPresets.find((item) => item.id === preset.id) ??
    deviceStore.favoriteCommunityPresets.find((item) => item.id === preset.id) ??
    preset
  );
});
let draftCharCount = $derived(Array.from(draft).length);
let trimmedDraftLen = $derived(Array.from(draft.trim()).length);
let canSubmit = $derived(
  !submitting && trimmedDraftLen >= 1 && trimmedDraftLen <= COMMENT_MAX_CHARS,
);
let displayedCount = $derived(
  activePreset ? Math.max(activePreset.commentsCount, comments.length) : comments.length,
);
let dateFormatter = $derived(
  new Intl.DateTimeFormat(i18nStore.locale, {
    dateStyle: 'medium',
    timeStyle: 'short',
  }),
);
let activeTags = $derived.by(() => {
  if (!activePreset) return [];
  if (activePreset.tags && activePreset.tags.length > 0) return activePreset.tags;
  return activePreset.tag ? [activePreset.tag] : [];
});
let formattedDownloads = $derived(
  activePreset
    ? m.eq.community
        .downloadsLabel(activePreset.downloads)
        .replace(String(activePreset.downloads), i18nStore.formatNumber(activePreset.downloads))
    : '',
);
let loadErrorMessage = $derived(
  loadError ? formatCommandError(loadError, m, i18nStore.locale) : '',
);
let postErrorMessage = $derived(
  postError ? formatCommandError(postError, m, i18nStore.locale) : '',
);
let canWritePreset = $derived(deviceStore.canWritePeqHardware && !otaStore.isOtaLocked && !writing);

function formatCommentTime(createdAtMs: number): string {
  if (!Number.isFinite(createdAtMs) || createdAtMs <= 0) {
    return m.eq.community.comments.unknownTime;
  }
  const date = new Date(createdAtMs);
  if (Number.isNaN(date.getTime())) {
    return m.eq.community.comments.unknownTime;
  }
  return dateFormatter.format(date);
}

async function fetchComments(targetPresetId: string): Promise<void> {
  const currentSeq = ++loadSeq;
  loading = true;
  loadError = null;
  try {
    const items = await deviceStore.loadCommunityComments(targetPresetId);
    if (currentSeq !== loadSeq) return;
    comments = items;
  } catch (err) {
    if (currentSeq !== loadSeq) return;
    loadError = err as CommandError;
  } finally {
    if (currentSeq === loadSeq) {
      loading = false;
    }
  }
}

$effect(() => {
  if (!open || !preset) {
    loadSeq += 1;
    loading = false;
    return;
  }
  const targetId = preset.id;
  draft = '';
  postError = null;
  previewFeedback = false;
  comments = [];
  void fetchComments(targetId);
});

function handleQuickPreview(): void {
  if (!activePreset) return;
  onPreviewPreset(activePreset);
  previewFeedback = true;
}

async function handleSubmit(): Promise<void> {
  if (!activePreset || !canSubmit) return;
  if (!deviceStore.communitySession.signedIn) {
    onRequireSignIn();
    return;
  }
  submitting = true;
  postError = null;
  try {
    const created = await deviceStore.postCommunityComment(activePreset.id, draft.trim());
    comments = [created, ...comments.filter((item) => item.id !== created.id)];
    draft = '';
  } catch (err) {
    postError = err as CommandError;
  } finally {
    submitting = false;
  }
}

function handleComposerKeydown(event: KeyboardEvent): void {
  if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
    event.preventDefault();
    void handleSubmit();
  }
}
</script>

<AppModal
  {open}
  {onOpenChange}
  title={m.eq.community.comments.modalTitle}
  subtitle={activePreset ? activePreset.title : undefined}
  maxWidth="xl"
  closeDisabled={submitting}
>
  {#snippet icon()}
    <MessageSquare class="h-4 w-4 text-accent-cyan" />
  {/snippet}

  {#if activePreset}
    <div data-testid="community-comments-modal" class="space-y-3.5">
      <!-- 顶部预设完整信息：完整标题、完整说明、全部标签、迷你频响曲线与预览/写入按钮 -->
      <div class="space-y-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex min-w-0 items-center gap-2">
            <DefaultAvatar
              src={activePreset.authorAvatarDataUrl}
              name={activePreset.author}
              size={28}
            />
            <div class="min-w-0">
              <div class="flex items-center gap-1">
                <span
                  class="truncate text-xs font-semibold text-studio-ink"
                  title={activePreset.author}
                >
                  {activePreset.author}
                </span>
                {#if activePreset.verified}
                  <BadgeCheck class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
                {/if}
                {#if activePreset.isFeatured}
                  <span
                    class="inline-flex shrink-0 items-center gap-0.5 rounded-full border border-accent-amber/40 bg-accent-amber/12 px-1.5 py-0.5 text-[9.5px] font-semibold text-accent-amber"
                  >
                    <Sparkles class="h-2.5 w-2.5" />
                    {m.eq.community.scopeFeatured}
                  </span>
                {/if}
              </div>
              <span class="block font-mono text-[10.5px] text-studio-subtle tabular-nums">
                {formattedDownloads} · {m.eq.community.comments.countBadge(displayedCount)}
              </span>
            </div>
          </div>

          <div class="flex shrink-0 flex-wrap items-center gap-1.5">
            <button
              type="button"
              data-testid="comments-modal-preview-btn"
              onclick={handleQuickPreview}
              class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/50 bg-accent-cyan/14 px-3 py-1.5 text-xs font-semibold text-accent-cyan transition-colors hover:bg-accent-cyan/24"
            >
              {#if previewFeedback}
                <Check class="h-3.5 w-3.5 shrink-0" />
                <span>{m.eq.community.comments.previewLoaded}</span>
              {:else}
                <Sliders class="h-3.5 w-3.5 shrink-0" />
                <span>{m.eq.community.comments.previewButton}</span>
              {/if}
            </button>

            {#if onWritePreset}
              <button
                type="button"
                data-testid="comments-modal-write-btn"
                disabled={!canWritePreset}
                title={deviceStore.canWritePeqHardware && !otaStore.isOtaLocked
                  ? m.eq.community.comments.writeButton
                  : m.eq.community.writeUnavailableHint}
                onclick={() => {
                  if (canWritePreset) onWritePreset(activePreset);
                }}
                class={`studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-semibold transition-colors ${
                  deviceStore.canWritePeqHardware && !otaStore.isOtaLocked
                    ? 'border-accent-amber/50 bg-accent-amber/14 text-accent-amber hover:bg-accent-amber/24'
                    : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-muted'
                }`}
              >
                {#if writing}
                  <Loader2 class="h-3.5 w-3.5 shrink-0 animate-spin" />
                  <span>{m.eq.community.writingToDevice}</span>
                {:else}
                  <Download class="h-3.5 w-3.5 shrink-0" />
                  <span>{m.eq.community.comments.writeButton}</span>
                {/if}
              </button>
            {/if}

            <button
              type="button"
              disabled={loading}
              aria-label={m.eq.community.comments.refreshButton}
              title={m.eq.community.comments.refreshButton}
              onclick={() => void fetchComments(activePreset.id)}
              class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-full border border-[var(--studio-card-border)] bg-studio-surface p-1.5 text-studio-muted transition-colors hover:border-studio-muted/45 hover:text-studio-ink"
            >
              <RefreshCw class={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
            </button>
          </div>
        </div>

        {#if activePreset.summary.trim().length > 0}
          <div class="rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-surface/70 px-2.5 py-2">
            <p class="whitespace-pre-wrap break-words text-xs leading-relaxed text-studio-ink/90">
              {activePreset.summary}
            </p>
          </div>
        {/if}

        {#if activeTags.length > 0}
          <div class="flex flex-wrap items-center gap-1.5">
            {#each activeTags as tag (tag)}
              <span
                title={tag}
                class="max-w-full break-words rounded-full border border-accent-cyan/30 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan"
              >
                {tag}
              </span>
            {/each}
          </div>
        {/if}

        <MiniCurveSparkline
          bands={activePreset.bands}
          preGainDb={activePreset.preGainDb}
          sampleRateHz={deviceStore.snapshot.stream.sampleRateHz}
          height={54}
          accent={activePreset.isFeatured ? 'amber' : 'cyan'}
        />
      </div>

      <!-- 评论列表区域 -->
      <div class="space-y-2">
        {#if loadError}
          <StatusBanner variant="danger" compact>
            {#snippet icon()}
              <AlertCircle class="mt-0.5 h-4 w-4 text-accent-rose" />
            {/snippet}
            <div class="space-y-0.5">
              <p class="text-xs font-medium text-studio-ink">
                {m.eq.community.comments.loadErrorTitle}
              </p>
              <p class="text-[11px] text-studio-muted">{loadErrorMessage}</p>
            </div>
            {#snippet action()}
              <button
                type="button"
                onclick={() => void fetchComments(activePreset.id)}
                class="studio-focus-ring rounded-full border border-accent-rose/50 bg-accent-rose/15 px-3 py-1 text-[11px] font-medium text-accent-rose transition-colors hover:bg-accent-rose/25"
              >
                {m.eq.community.comments.retryButton}
              </button>
            {/snippet}
          </StatusBanner>
        {/if}

        <div data-testid="community-comments-list" class="space-y-2">
          {#if loading && comments.length === 0}
            <div class="space-y-2" aria-busy="true">
              <div class="flex items-center gap-2 text-xs text-studio-muted">
                <Loader2 class="h-3.5 w-3.5 animate-spin text-accent-cyan" />
                <span>{m.eq.community.comments.loading}</span>
              </div>
              {#each [1, 2, 3] as idx (idx)}
                <div class="animate-pulse space-y-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/70 p-3">
                  <div class="flex items-center justify-between gap-2">
                    <div class="flex items-center gap-2">
                      <div class="h-6 w-6 rounded-full bg-studio-elevated"></div>
                      <div class="h-3 w-24 rounded bg-studio-elevated"></div>
                    </div>
                    <div class="h-2.5 w-20 rounded bg-studio-elevated/80"></div>
                  </div>
                  <div class="h-3 w-5/6 rounded bg-studio-elevated/75"></div>
                </div>
              {/each}
            </div>
          {:else if !loadError && comments.length === 0}
            {#if activePreset.commentsCount > 0}
              <div
                data-testid="comments-upstream-empty-notice"
                class="space-y-2 rounded-[var(--studio-radius-inner)] border border-accent-amber/30 bg-accent-amber/8 px-4 py-5 text-center"
              >
                <Info class="mx-auto h-5 w-5 text-accent-amber" />
                <p class="text-xs font-medium text-studio-ink">
                  {m.eq.community.comments.upstreamEmptyTitle}
                </p>
                <p class="mx-auto max-w-md text-[11px] leading-relaxed text-studio-muted">
                  {m.eq.community.comments.upstreamEmptyBody(activePreset.commentsCount)}
                </p>
                <button
                  type="button"
                  data-testid="comments-upstream-empty-refresh-btn"
                  disabled={loading}
                  onclick={() => void fetchComments(activePreset.id)}
                  class="studio-btn-secondary studio-focus-ring studio-disabled-surface mt-1 inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-[11px] font-medium text-studio-ink transition-colors hover:border-accent-cyan/45 hover:text-accent-cyan"
                >
                  <RefreshCw class={`h-3 w-3 ${loading ? 'animate-spin' : ''}`} />
                  <span>{m.eq.community.comments.upstreamEmptyRefresh}</span>
                </button>
              </div>
            {:else}
              <div
                data-testid="comments-empty-state"
                class="space-y-1.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/60 px-4 py-6 text-center"
              >
                <MessageSquare class="mx-auto h-5 w-5 text-studio-subtle" />
                <p class="text-xs font-medium text-studio-ink">
                  {m.eq.community.comments.emptyTitle}
                </p>
                <p class="text-[11px] leading-relaxed text-studio-muted">
                  {m.eq.community.comments.emptyHint}
                </p>
              </div>
            {/if}
          {:else}
            {#each comments as item (item.id)}
              <article
                data-testid="community-comment-item"
                class="space-y-1.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 p-3"
              >
                <div class="flex items-center justify-between gap-2">
                  <div class="flex min-w-0 items-center gap-2">
                    <DefaultAvatar src={item.avatarUrl} name={item.author} size={26} />
                    <span class="truncate text-xs font-semibold text-studio-ink">
                      {item.author}
                    </span>
                  </div>
                  <time class="shrink-0 font-mono text-[10.5px] text-studio-subtle tabular-nums">
                    {formatCommentTime(item.createdAtMs)}
                  </time>
                </div>
                <p class="whitespace-pre-wrap break-words text-xs leading-relaxed text-studio-ink/90">
                  {item.content}
                </p>
              </article>
            {/each}
          {/if}
        </div>
      </div>

      <!-- 底部评论发表区 -->
      <div class="border-t border-studio-border-soft pt-3">
        {#if postError}
          <div class="mb-2.5">
            <StatusBanner variant="danger" compact>
              {#snippet icon()}
                <AlertCircle class="mt-0.5 h-4 w-4 text-accent-rose" />
              {/snippet}
              <div class="space-y-0.5">
                <p class="text-xs font-medium text-studio-ink">
                  {m.eq.community.comments.postErrorTitle}
                </p>
                <p class="text-[11px] text-studio-muted">{postErrorMessage}</p>
              </div>
            </StatusBanner>
          </div>
        {/if}

        {#if deviceStore.communitySession.signedIn}
          <form
            onsubmit={(e) => {
              e.preventDefault();
              void handleSubmit();
            }}
            class="space-y-2"
          >
            <label for="community-comment-input" class="sr-only">
              {m.eq.community.comments.composerLabel}
            </label>
            <textarea
              id="community-comment-input"
              data-testid="community-comment-textarea"
              rows="3"
              maxlength={COMMENT_MAX_CHARS}
              disabled={submitting}
              bind:value={draft}
              onkeydown={handleComposerKeydown}
              placeholder={m.eq.community.comments.composerPlaceholder}
              class="studio-focus-ring studio-disabled-input w-full resize-none rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 text-xs leading-relaxed text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
            ></textarea>

            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="flex items-center gap-2.5 text-[11px] text-studio-subtle">
                <span class="font-mono tabular-nums">
                  {m.eq.community.comments.charCount(draftCharCount, COMMENT_MAX_CHARS)}
                </span>
                <span>{m.eq.community.comments.shortcutHint}</span>
              </div>

              <button
                type="submit"
                data-testid="community-comment-submit-btn"
                disabled={!canSubmit}
                class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-cyan px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
              >
                {#if submitting}
                  <Loader2 class="h-3.5 w-3.5 animate-spin" />
                  <span>{m.eq.community.comments.submittingButton}</span>
                {:else}
                  <Send class="h-3.5 w-3.5" />
                  <span>{m.eq.community.comments.submitButton}</span>
                {/if}
              </button>
            </div>
          </form>
        {:else}
          <div
            data-testid="community-comment-guest-banner"
            class="flex flex-wrap items-center justify-between gap-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-3.5 py-2.5"
          >
            <p class="min-w-0 flex-1 text-xs leading-relaxed text-studio-muted">
              {m.eq.community.comments.guestNotice}
            </p>
            <button
              type="button"
              data-testid="community-comment-signin-btn"
              onclick={onRequireSignIn}
              class="studio-btn-primary studio-focus-ring inline-flex shrink-0 items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
            >
              <LogIn class="h-3.5 w-3.5" />
              <span>{m.eq.community.comments.guestSignInButton}</span>
            </button>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</AppModal>
