<script lang="ts">
import { AlertCircle, AlertTriangle, CheckCircle2, Info, Sparkles, X } from '@lucide/svelte';
import { formatActionNotice, formatCommandError, type Messages } from '../../lib/i18n';
import { deviceStore, i18nStore, toastStore } from '../../lib/stores';
import type { ToastContent, ToastItem, ToastTone } from '../../lib/types';

let m = $derived(i18nStore.m);

function resolveToastMessage(content: ToastContent, messages: Messages): string {
  switch (content.kind) {
    case 'notice':
      return formatActionNotice(content.notice, messages);
    case 'error':
      return formatCommandError(content.error, messages, i18nStore.locale);
    case 'secret_quote':
      return messages.easterEggs.secretQuotes[content.index] ?? '';
    case 'ota_exit_blocked': {
      const remainingSec = Math.ceil(content.holdRemainingMs / 1_000);
      return remainingSec > 0
        ? messages.common.notices.otaExitBlocked(remainingSec)
        : messages.common.notices.otaExitBlockedGeneric;
    }
    case 'raw':
      return content.text;
  }
}

function borderClassForTone(tone: ToastTone): string {
  switch (tone) {
    case 'error':
      return 'border-accent-rose/60';
    case 'warning':
      return 'border-accent-amber/55';
    case 'quote':
      return 'border-accent-rose/45';
    case 'success':
      return 'border-accent-emerald/45';
    case 'info':
      return 'border-[var(--studio-card-border)]';
  }
}

function handleDismiss(item: ToastItem): void {
  toastStore.dismiss(item.id);
  if (item.content.kind === 'error') {
    deviceStore.clearError();
  }
}

let visibleToasts = $derived(
  toastStore.items
    .map((item) => ({ item, text: resolveToastMessage(item.content, m) }))
    .filter((entry) => entry.text.length > 0),
);
</script>

{#if visibleToasts.length > 0}
  <!-- 顶栏正下方居中轻薄 Liquid Glass 胶囊微反馈栈：避开右上连接详情浮窗、左下角助教与底部 EQ 推子 -->
  <div
    data-testid="studio-toast-stack"
    class={`pointer-events-none fixed left-1/2 z-[60] flex w-[min(calc(100vw-2rem),24rem)] -translate-x-1/2 flex-col items-center gap-2 ${
      deviceStore.activeSection === 'debug'
        ? 'bottom-5'
        : 'top-[calc(max(env(safe-area-inset-top,0px),var(--android-safe-top,0px))+64px)]'
    }`}
    aria-live="polite"
  >
    {#each visibleToasts as { item, text } (item.id)}
      <div
        role={item.tone === 'error' || item.tone === 'warning' ? 'alert' : 'status'}
        data-toast-id={item.id}
        data-toast-tone={item.tone}
        onmouseenter={() => toastStore.pause(item.id)}
        onmouseleave={() => toastStore.resume(item.id)}
        onfocusin={() => toastStore.pause(item.id)}
        onfocusout={() => toastStore.resume(item.id)}
        class={`studio-surface-glass studio-glass-floating pointer-events-auto flex w-full items-start justify-between gap-2.5 rounded-[var(--studio-radius-inner)] border bg-studio-surface/94 px-3.5 py-2.5 text-xs text-studio-ink shadow-xl backdrop-blur-md transition-[transform,opacity,border-color,box-shadow] duration-200 ${borderClassForTone(item.tone)}`}
      >
        <div class="flex min-w-0 flex-1 items-start gap-2">
          {#if item.tone === 'error'}
            <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
          {:else if item.tone === 'warning'}
            <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber" />
          {:else if item.tone === 'quote'}
            <Sparkles class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
          {:else if item.tone === 'success'}
            <CheckCircle2 class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-emerald" />
          {:else}
            <Info class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" />
          {/if}
          <p class="line-clamp-2 min-w-0 flex-1 break-words text-[11px] leading-snug text-studio-ink">
            {text}
          </p>
        </div>
        <button
          type="button"
          onclick={() => handleDismiss(item)}
          aria-label={m.common.actions.dismissToastAriaLabel}
          class="studio-focus-ring -my-1.5 -mr-1.5 inline-flex min-h-9 min-w-9 shrink-0 items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-panel/60 hover:text-studio-ink sm:my-0 sm:mr-0 sm:min-h-6 sm:min-w-6"
        >
          <X class="h-3.5 w-3.5" />
        </button>
      </div>
    {/each}
  </div>
{/if}
