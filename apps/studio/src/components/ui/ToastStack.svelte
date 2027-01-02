<script lang="ts">
import { AlertCircle, AlertTriangle, CheckCircle2, Info, Sparkles, X } from '@lucide/svelte';
import { formatActionNotice, formatCommandError, type Messages } from '../../lib/i18n';
import { deviceStore, i18nStore, toastStore } from '../../lib/stores';
import type { ToastContent, ToastItem, ToastTone } from '../../lib/types';

let m = $derived(i18nStore.m);
let isMobileFormFactor = $derived(
  __MM3A_MOBILE_BUILD__ || deviceStore.extendedPlatform.formFactor === 'mobile',
);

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

function accentVarForTone(tone: ToastTone): string {
  switch (tone) {
    case 'error':
      return 'var(--color-accent-rose)';
    case 'warning':
      return 'var(--color-accent-amber)';
    case 'quote':
      return 'var(--color-accent-rose)';
    case 'success':
      return 'var(--color-accent-emerald)';
    case 'info':
      return 'var(--color-accent-cyan)';
  }
}

function isCompactSingleLine(text: string): boolean {
  return text.length <= 26 && !text.includes('\n');
}

function handleDismiss(item: ToastItem): void {
  toastStore.dismiss(item.id);
  if (item.content.kind === 'error') {
    deviceStore.clearError();
  }
}

let visibleToasts = $derived(
  toastStore.items
    .map((item) => {
      const text = resolveToastMessage(item.content, m);
      return {
        item,
        text,
        compactPill: isCompactSingleLine(text),
        accentVar: accentVarForTone(item.tone),
      };
    })
    .filter((entry) => entry.text.length > 0),
);
</script>

{#if visibleToasts.length > 0}
  <!-- 桌面端锚定视口右下角，移动端锚定顶栏安全区下方居中，均采用内容自适应紧凑液态玻璃胶囊 -->
  <div
    data-testid="studio-toast-stack"
    data-placement={isMobileFormFactor ? 'mobile-top' : 'desktop-bottom-right'}
    class={isMobileFormFactor
      ? 'pointer-events-none fixed top-[calc(max(env(safe-area-inset-top,0px),var(--android-safe-top,0px))+56px)] left-1/2 z-[60] flex w-max max-w-[calc(100vw-2rem)] -translate-x-1/2 flex-col items-center gap-2'
      : 'pointer-events-none fixed right-5 bottom-5 z-[60] flex max-w-[min(22rem,calc(100vw-2.5rem))] flex-col items-end gap-2'}
    aria-live="polite"
  >
    {#each visibleToasts as { item, text, compactPill, accentVar } (item.id)}
      <div
        role={item.tone === 'error' || item.tone === 'warning' ? 'alert' : 'status'}
        data-toast-id={item.id}
        data-toast-tone={item.tone}
        style:--toast-accent={accentVar}
        onmouseenter={() => toastStore.pause(item.id)}
        onmouseleave={() => toastStore.resume(item.id)}
        onfocusin={() => toastStore.pause(item.id)}
        onfocusout={() => toastStore.resume(item.id)}
        class={`studio-surface-glass studio-glass-floating studio-toast-item pointer-events-auto flex w-fit max-w-[min(22rem,calc(100vw-2rem))] items-center border text-xs text-studio-ink ${
          compactPill ? 'rounded-full' : 'rounded-2xl'
        } ${
          isMobileFormFactor
            ? 'studio-toast-enter-mobile gap-1.5 py-1.5 pr-1.5 pl-3'
            : 'studio-toast-enter-desktop gap-2 py-2 pr-2 pl-3'
        }`}
      >
        <div class="flex min-w-0 items-center gap-2">
          {#if item.tone === 'error'}
            <AlertCircle class="h-3.5 w-3.5 shrink-0 text-accent-rose" aria-hidden="true" />
          {:else if item.tone === 'warning'}
            <AlertTriangle class="h-3.5 w-3.5 shrink-0 text-accent-amber" aria-hidden="true" />
          {:else if item.tone === 'quote'}
            <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent-rose" aria-hidden="true" />
          {:else if item.tone === 'success'}
            <CheckCircle2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" aria-hidden="true" />
          {:else}
            <Info class="h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
          {/if}
          <p class="line-clamp-2 min-w-0 break-words text-[12px] font-medium leading-snug text-studio-ink">
            {text}
          </p>
        </div>
        <button
          type="button"
          onclick={() => handleDismiss(item)}
          aria-label={m.common.actions.dismissToastAriaLabel}
          class={`studio-focus-ring inline-flex shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated/80 hover:text-studio-ink ${
            isMobileFormFactor ? 'min-h-8 min-w-8' : 'h-6 w-6'
          }`}
        >
          <X class="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  @keyframes studio-toast-in-up {
    from {
      opacity: 0;
      transform: translate3d(0, 8px, 0) scale(0.95);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  @keyframes studio-toast-in-down {
    from {
      opacity: 0;
      transform: translate3d(0, -8px, 0) scale(0.95);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  /* 覆写全局 .studio-glass-floating 的中性极淡描边与纯白底（特异性高于 :root[data-os][data-glass]），
     确保亮/暗主题均具备清晰层次与语义边界 */
  .studio-toast-item.studio-surface-glass.studio-glass-floating[data-toast-tone] {
    background-color: color-mix(in oklab, var(--toast-accent) 7%, var(--lg-bg-elevated));
    border-color: color-mix(in oklab, var(--toast-accent) 34%, var(--color-studio-border));
    box-shadow:
      0 12px 30px -10px rgba(17, 19, 24, 0.2),
      0 3px 10px -2px rgba(17, 19, 24, 0.09),
      0 0 0 0.5px color-mix(in oklab, var(--color-studio-ink) 8%, transparent),
      var(--lg-fresnel-inset);
    transition-property: border-color, box-shadow, background-color;
    transition-duration: 180ms;
    transition-timing-function: var(--ease-out-strong);
  }

  :global(:root[data-scheme='dark'])
    .studio-toast-item.studio-surface-glass.studio-glass-floating[data-toast-tone] {
    background-color: color-mix(in oklab, var(--toast-accent) 11%, var(--lg-bg-elevated));
    border-color: color-mix(in oklab, var(--toast-accent) 44%, rgba(255, 255, 255, 0.16));
    box-shadow:
      0 16px 38px -10px rgba(0, 0, 0, 0.65),
      0 4px 12px -2px rgba(0, 0, 0, 0.36),
      var(--lg-fresnel-inset);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme]))
      .studio-toast-item.studio-surface-glass.studio-glass-floating[data-toast-tone] {
      background-color: color-mix(in oklab, var(--toast-accent) 11%, var(--lg-bg-elevated));
      border-color: color-mix(in oklab, var(--toast-accent) 44%, rgba(255, 255, 255, 0.16));
      box-shadow:
        0 16px 38px -10px rgba(0, 0, 0, 0.65),
        0 4px 12px -2px rgba(0, 0, 0, 0.36),
        var(--lg-fresnel-inset);
    }
  }

  :global(:root[data-glass='off'])
    .studio-toast-item.studio-surface-glass.studio-glass-floating[data-toast-tone] {
    background-color: color-mix(in oklab, var(--toast-accent) 8%, var(--color-studio-panel));
  }

  .studio-toast-enter-desktop {
    animation: studio-toast-in-up 190ms var(--ease-out-strong) both;
  }

  .studio-toast-enter-mobile {
    animation: studio-toast-in-down 190ms var(--ease-out-strong) both;
  }

  :global(:root[data-motion-style='minimal']) .studio-toast-enter-desktop,
  :global(:root[data-motion-style='minimal']) .studio-toast-enter-mobile {
    animation: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .studio-toast-enter-desktop,
    .studio-toast-enter-mobile {
      animation: none;
    }
  }
</style>
