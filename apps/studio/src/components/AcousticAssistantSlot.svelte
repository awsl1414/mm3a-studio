<script lang="ts">
import { Eye, EyeOff, ImagePlus, RotateCcw, Sparkles } from '@lucide/svelte';
import { MAX_CUSTOM_AVATAR_BYTES } from '../lib/constants';
import { deviceStore, i18nStore, themeStore } from '../lib/stores';

const uid = $props.id();
const gradientId = `${uid}-assistant-ring`;

let fileInput: HTMLInputElement | null = null;

let m = $derived(i18nStore.m);
let mood = $derived(themeStore.deriveMood(deviceStore.activeSection, deviceStore.snapshot));
let moodCopy = $derived(m.easterEggs.moods[mood]);
let avatarErrorMessage = $derived(
  themeStore.avatarErrorCode ? m.easterEggs.avatarErrors[themeStore.avatarErrorCode] : null,
);

function triggerUpload(): void {
  fileInput?.click();
}

function handleAvatarSelected(event: Event): void {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  if (!file.type.startsWith('image/')) {
    themeStore.setAvatarErrorCode('invalid_file_type');
    input.value = '';
    return;
  }
  if (file.size > MAX_CUSTOM_AVATAR_BYTES) {
    themeStore.setAvatarErrorCode('file_too_large');
    input.value = '';
    return;
  }
  const reader = new FileReader();
  reader.onload = () => {
    if (typeof reader.result === 'string' && reader.result.startsWith('data:image/')) {
      themeStore.setCustomAssistantAvatar(reader.result);
    } else {
      themeStore.setAvatarErrorCode('invalid_data_url');
    }
  };
  reader.onerror = () => {
    themeStore.setAvatarErrorCode('read_failed');
  };
  reader.readAsDataURL(file);
  input.value = '';
}
</script>

<div class="rounded-xl border border-studio-border bg-studio-bg/80 p-2.5">
  <div class="flex items-center justify-between gap-2">
    <span class="inline-flex items-center gap-1 font-mono text-[10px] font-semibold text-accent-rose">
      <Sparkles class="h-3 w-3" />
      <span>{moodCopy.badge}</span>
    </span>
    <div class="flex items-center gap-1">
      <button
        type="button"
        onclick={triggerUpload}
        title={m.easterEggs.assistantSlot.uploadTooltip}
        class="rounded-md p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
      >
        <ImagePlus class="h-3 w-3" />
      </button>
      {#if themeStore.customAssistantAvatar}
        <button
          type="button"
          onclick={() => themeStore.setCustomAssistantAvatar(null)}
          title={m.easterEggs.assistantSlot.resetAvatarTooltip}
          class="rounded-md p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
        >
          <RotateCcw class="h-3 w-3" />
        </button>
      {/if}
      <button
        type="button"
        onclick={() => themeStore.togglePureMonitorMode()}
        title={themeStore.pureMonitorMode
          ? m.easterEggs.assistantSlot.expandTooltip
          : m.easterEggs.assistantSlot.collapseTooltip}
        class="rounded-md p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
      >
        {#if themeStore.pureMonitorMode}
          <Eye class="h-3 w-3" />
        {:else}
          <EyeOff class="h-3 w-3" />
        {/if}
      </button>
    </div>
  </div>

  <input
    bind:this={fileInput}
    type="file"
    accept="image/png,image/webp,image/svg+xml,image/jpeg"
    onchange={handleAvatarSelected}
    class="hidden"
  />

  {#if avatarErrorMessage}
    <p class="mt-1.5 rounded-lg border border-accent-rose/40 bg-accent-rose/10 px-2 py-1 text-[10px] text-accent-rose">
      {avatarErrorMessage}
    </p>
  {/if}

  {#if !themeStore.pureMonitorMode}
    <div class="mt-2 flex items-start gap-2.5">
      <div
        class="relative flex h-11 w-11 shrink-0 items-center justify-center overflow-hidden rounded-xl border border-accent-rose/40 bg-studio-panel"
      >
        {#if themeStore.customAssistantAvatar}
          <img
            src={themeStore.customAssistantAvatar}
            alt={m.easterEggs.assistantSlot.customAvatarAlt}
            class="h-full w-full object-cover"
          />
        {:else}
          <!-- 原创轻量矢量星月声学助教剪影（严守开源版权边界，不内置官方商图） -->
          <svg
            viewBox="0 0 48 48"
            class="h-10 w-10"
            role="img"
            aria-label={m.easterEggs.assistantSlot.defaultIconAriaLabel}
          >
            <defs>
              <linearGradient id={gradientId} x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" stop-color="var(--color-accent-cyan)" />
                <stop offset="100%" stop-color="var(--color-accent-rose)" />
              </linearGradient>
            </defs>
            <circle
              cx="24"
              cy="24"
              r="19"
              fill="none"
              stroke={`url(#${gradientId})`}
              stroke-width="1.6"
              stroke-dasharray="4 3"
            />
            <path
              d="M12 25 C12 16 17 11 24 11 C31 11 36 16 36 25"
              fill="none"
              stroke="var(--color-accent-cyan)"
              stroke-width="2"
              stroke-linecap="round"
            />
            <rect x="9" y="22" width="4" height="8" rx="2" fill="var(--color-accent-rose)" />
            <rect x="35" y="22" width="4" height="8" rx="2" fill="var(--color-accent-rose)" />
            <text
              x="24"
              y="29"
              text-anchor="middle"
              fill="var(--color-studio-ink)"
              font-size="8.5"
              font-family="monospace"
            >
              {moodCopy.expression}
            </text>
          </svg>
        {/if}
      </div>

      <div class="min-w-0 flex-1">
        <p class="text-[11px] leading-relaxed text-studio-muted">
          {moodCopy.line}
        </p>
      </div>
    </div>
  {:else}
    <p class="mt-1.5 text-[10px] text-studio-subtle">
      {m.easterEggs.assistantSlot.pureMonitorCollapsedHint}
    </p>
  {/if}
</div>
