<script lang="ts">
import { ArrowUpRight, Maximize2, MessageSquare, Star, X } from '@lucide/svelte';
import { ISSUES_URL, REPO_URL, SPONSOR_QR_SRC } from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let qrModalOpen = $state(false);
let dialogCardEl = $state<HTMLElement | null>(null);
let closeBtnEl = $state<HTMLButtonElement | null>(null);
let isZh = $derived(siteState.locale === 'zh-CN');

const FOCUSABLE_SELECTOR =
  'a[href], button:not([disabled]):not([tabindex="-1"]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

$effect(() => {
  if (!qrModalOpen) {
    return;
  }

  const prevFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const prevOverflow = document.body.style.overflow;
  document.body.style.overflow = 'hidden';

  window.requestAnimationFrame(() => {
    closeBtnEl?.focus();
  });

  const handleTrapKeydown = (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      qrModalOpen = false;
      return;
    }
    if (event.key !== 'Tab' || !dialogCardEl) {
      return;
    }
    const focusables = Array.from(dialogCardEl.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
    if (focusables.length === 0) {
      event.preventDefault();
      return;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;
    if (event.shiftKey) {
      if (active === first || !dialogCardEl.contains(active)) {
        event.preventDefault();
        last.focus();
      }
    } else if (active === last || !dialogCardEl.contains(active)) {
      event.preventDefault();
      first.focus();
    }
  };

  window.addEventListener('keydown', handleTrapKeydown);

  return () => {
    window.removeEventListener('keydown', handleTrapKeydown);
    document.body.style.overflow = prevOverflow;
    if (prevFocused?.isConnected) {
      prevFocused.focus();
    }
  };
});
</script>

<section id="sponsor" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1040px] px-4 sm:px-6 lg:px-8">
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 0 })}
      class="site-card site-card-spotlight p-7 sm:p-10"
    >
      <div class="flex flex-col items-start justify-between gap-8 md:flex-row md:items-center">
        <div class="max-w-[560px]">
          <h2 class="text-xl font-bold tracking-tight text-[var(--ink)] sm:text-2xl">
            {isZh ? '开源免费，欢迎支持持续维护' : 'Free & Open Source — Support Ongoing Craft'}
          </h2>

          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              全部应用、命令行工具与固件补丁均按 MIT 协议免费开源，无广告、无遥测。如果它让你的 MM3A 更顺手，欢迎点亮 GitHub Star 或微信扫码请作者喝杯咖啡。
            {:else}
              All apps, CLI tools, and firmware patches are permanently free and open source under MIT with zero telemetry. If MM3A Studio helped your setup, star on GitHub or buy the author a coffee.
            {/if}
          </p>

          <div class="mt-6 flex flex-wrap items-center gap-3">
            <SiteTactileButton
              href={REPO_URL}
              target="_blank"
              rel="noopener noreferrer"
              variant="primary"
              size="md"
              iconMotion="lift"
            >
              <Star size={15} aria-hidden="true" />
              <span>{isZh ? 'GitHub Star' : 'Star on GitHub'}</span>
            </SiteTactileButton>

            <SiteTactileButton
              href={ISSUES_URL}
              target="_blank"
              rel="noopener noreferrer"
              variant="secondary"
              size="md"
              iconMotion="external"
            >
              <MessageSquare size={15} aria-hidden="true" />
              <span>{isZh ? '反馈建议' : 'Feedback'}</span>
              <ArrowUpRight size={14} aria-hidden="true" />
            </SiteTactileButton>
          </div>
        </div>

        <div class="flex shrink-0 flex-col items-center self-center md:self-auto">
          <button
            type="button"
            onclick={() => (qrModalOpen = true)}
            aria-label={isZh ? '点击放大高清微信赞赏码' : 'Click to enlarge WeChat Reward QR code'}
            class="pressable group flex flex-col items-center rounded-[20px] bg-white p-3 shadow-sm ring-1 ring-black/8"
          >
            <img
              src={SPONSOR_QR_SRC}
              alt={isZh
                ? 'MM3A Studio 开源项目微信赞赏码'
                : 'WeChat Reward QR code for MM3A Studio'}
              width="640"
              height="640"
              loading="lazy"
              decoding="async"
              class="block h-[168px] w-[168px] rounded-[8px] object-contain"
            />
            <span class="mt-1.5 inline-flex items-center gap-1 text-[11px] font-medium text-slate-600 group-hover:text-slate-900">
              <Maximize2 size={11} aria-hidden="true" />
              <span>{isZh ? '微信赞赏 · 点击放大' : 'WeChat QR · Enlarge'}</span>
            </span>
          </button>
        </div>
      </div>
    </div>
  </div>
</section>

{#if qrModalOpen}
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby="sponsor-qr-dialog-title"
    class="sponsor-modal-scrim fixed inset-0 z-50 flex items-center justify-center p-4"
  >
    <button
      type="button"
      tabindex="-1"
      aria-label={isZh ? '关闭放大视图' : 'Close enlarged QR view'}
      onclick={() => (qrModalOpen = false)}
      class="absolute inset-0 cursor-default border-0 bg-transparent"
    ></button>

    <div
      bind:this={dialogCardEl}
      class="sponsor-modal-card relative z-10 w-full max-w-[360px] rounded-[var(--r-shell)] border border-[var(--border-strong)] bg-[var(--surface)] p-6 text-center shadow-2xl"
    >
      <div class="flex items-center justify-between gap-2">
        <h3 id="sponsor-qr-dialog-title" class="text-sm font-semibold text-[var(--ink)]">
          {isZh ? '微信扫一扫赞赏支持' : 'WeChat Reward QR Code'}
        </h3>
        <button
          bind:this={closeBtnEl}
          type="button"
          onclick={() => (qrModalOpen = false)}
          aria-label={isZh ? '关闭' : 'Close'}
          class="pressable inline-flex h-8 w-8 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
        >
          <X size={15} aria-hidden="true" />
        </button>
      </div>

      <div class="mt-4 inline-flex rounded-[20px] bg-white p-3 shadow-md ring-1 ring-black/8">
        <img
          src={SPONSOR_QR_SRC}
          alt={isZh ? 'MM3A Studio 高清放大微信赞赏码' : 'Enlarged WeChat Reward QR code'}
          width="640"
          height="640"
          decoding="async"
          class="block h-[272px] w-[272px] rounded-[8px] object-contain"
        />
      </div>

      <p class="mt-3 mb-0 text-xs text-[var(--ink-muted)]">
        {isZh ? '按 Esc 或点击空白处关闭' : 'Press Esc or click outside to close'}
      </p>
    </div>
  </div>
{/if}

<style>
  .sponsor-modal-scrim {
    background-color: rgba(11, 14, 20, 0.62);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    animation: sponsor-fade-in 180ms var(--ease-out) both;
  }

  .sponsor-modal-card {
    animation: sponsor-pop-in 240ms var(--ease-spring-pop) both;
  }

  @keyframes sponsor-fade-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes sponsor-pop-in {
    from {
      opacity: 0;
      transform: scale(0.94) translate3d(0, 8px, 0);
    }
    to {
      opacity: 1;
      transform: scale(1) translate3d(0, 0, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .sponsor-modal-scrim,
    .sponsor-modal-card {
      animation: none;
    }
  }
</style>
