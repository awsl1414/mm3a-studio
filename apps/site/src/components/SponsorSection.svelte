<script lang="ts">
import {
  ArrowUpRight,
  Heart,
  Maximize2,
  MessageSquare,
  ShieldCheck,
  Star,
  X,
} from '@lucide/svelte';
import {
  ISSUES_URL,
  pickText,
  REPO_URL,
  SPONSOR_QR_SRC,
  SPONSOR_TRUST_PILLS,
} from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let qrModalOpen = $state(false);
let isZh = $derived(siteState.locale === 'zh-CN');

function handleKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && qrModalOpen) {
    qrModalOpen = false;
  }
}
</script>

<svelte:window onkeydown={handleKeydown} />

<section id="sponsor" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 0 })}
      class="site-card site-card-spotlight sponsor-shell overflow-hidden p-6 sm:p-10 lg:p-12"
    >
      <div class="grid grid-cols-1 items-center gap-8 lg:grid-cols-12 lg:gap-12">
        <!-- 左侧：真诚克制的开源声明与社区行动按钮 -->
        <div class="lg:col-span-7">
          <div
            class="inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-3 py-1 text-xs font-medium text-[var(--sakura)]"
          >
            <Heart size={13} aria-hidden="true" />
            <span>{isZh ? '赞赏与开源支持' : 'Open-Source Sponsorship'}</span>
          </div>

          <h2 class="mt-4 text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.1rem]">
            {#if isZh}
              <span class="inline-block">100% 开源免费，</span><br class="hidden sm:inline" /><span
                class="inline-block"
              >为声学精度与长期维护而建</span>
            {:else}
              100% Open Source &amp; Free —<br class="hidden sm:inline" /> Built for Lasting Craft
            {/if}
          </h2>

          <p class="mt-4 text-sm leading-relaxed text-[var(--ink-secondary)] sm:text-base">
            {#if isZh}
              MM3A Studio 全栈代码、硬件协议逆向文档、自定义固件补丁与 7+1 离线防变砖仿真套件全部开源免费，无广告、无遥测、不锁付费功能。如果它让你的桌面监听体验更顺手，欢迎在 GitHub 点亮 Star、提交真实使用反馈，或通过右侧微信赞赏码请作者喝杯咖啡，支持多平台长期适配与演进。
            {:else}
              Every piece of MM3A Studio—its five native apps, protocol research docs, declarative v2 firmware patches, and 7+1 offline simulation suite—is permanently open source, ad-free, and zero-telemetry. If it improved your desk monitoring workflow, consider starring the repository, sharing feedback, or supporting ongoing maintenance via WeChat Reward.
            {/if}
          </p>

          <div class="mt-5 flex flex-wrap gap-2">
            {#each SPONSOR_TRUST_PILLS as pill (pill.zh)}
              <span
                class="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-3 py-1 text-xs font-medium text-[var(--ink-secondary)]"
              >
                <ShieldCheck size={13} aria-hidden="true" class="text-[var(--safe)]" />
                <span>{pickText(pill, siteState.locale)}</span>
              </span>
            {/each}
          </div>

          <div class="mt-7 flex flex-wrap items-center gap-3">
            <SiteTactileButton
              href={REPO_URL}
              target="_blank"
              rel="noopener noreferrer"
              variant="primary"
              size="lg"
              iconMotion="lift"
            >
              <Star size={16} aria-hidden="true" />
              <span>{isZh ? '在 GitHub 点亮 Star' : 'Star on GitHub'}</span>
            </SiteTactileButton>

            <SiteTactileButton
              href={ISSUES_URL}
              target="_blank"
              rel="noopener noreferrer"
              variant="secondary"
              size="lg"
              iconMotion="external"
            >
              <MessageSquare size={15} aria-hidden="true" />
              <span>{isZh ? '提交建议与反馈' : 'Share Feedback'}</span>
              <ArrowUpRight size={14} aria-hidden="true" />
            </SiteTactileButton>
          </div>
        </div>

        <!-- 右侧：纯白安全保护底框承托微信赞赏码（深色模式下保持纯白确保微信 100% 秒扫） -->
        <div class="flex flex-col items-center lg:col-span-5">
          <div
            class="sponsor-qr-pedestal flex w-full max-w-[304px] flex-col items-center rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--bg-subtle)] p-5 text-center"
          >
            <button
              type="button"
              onclick={() => (qrModalOpen = true)}
              aria-label={isZh ? '点击放大高清微信赞赏码' : 'Click to enlarge WeChat Reward QR code'}
              class="pressable group relative flex flex-col items-center rounded-[20px] bg-white p-3.5 shadow-md ring-1 ring-black/8"
            >
              <img
                src={SPONSOR_QR_SRC}
                alt={isZh
                  ? 'MM3A Studio 开源项目微信赞赏码，使用微信扫一扫赞赏支持'
                  : 'WeChat Reward QR code for sponsoring MM3A Studio open-source development'}
                width="640"
                height="640"
                loading="lazy"
                decoding="async"
                class="block h-[212px] w-[212px] rounded-[12px] object-contain sm:h-[228px] sm:w-[228px]"
              />
              <span
                class="mt-2 inline-flex items-center gap-1 rounded-full bg-slate-100 px-2.5 py-0.5 text-[11px] font-medium text-slate-600 transition-colors group-hover:bg-slate-200 group-hover:text-slate-900"
              >
                <Maximize2 size={11} aria-hidden="true" />
                <span>{isZh ? '点击放大高清二维码' : 'Click to enlarge QR'}</span>
              </span>
            </button>

            <div class="mt-4 text-sm font-semibold text-[var(--ink)]">
              {isZh ? '微信扫一扫赞赏支持' : 'Scan with WeChat to Sponsor'}
            </div>
            <p class="mt-1 mb-0 text-xs text-[var(--ink-muted)]">
              {isZh
                ? '完全自愿 · 每一份心意都将用于设备测试与持续更新'
                : 'Completely optional · Helps fund hardware testing & updates'}
            </p>
          </div>
        </div>
      </div>
    </div>
  </div>
</section>

<!-- 高清放大查看层（固定视口浮层，不改变文档流，0.00 px 布局跳变） -->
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
      class="sponsor-modal-card relative z-10 w-full max-w-[380px] rounded-[var(--r-shell)] border border-[var(--border-strong)] bg-[var(--surface)] p-6 text-center shadow-2xl"
    >
      <div class="flex items-center justify-between gap-2">
        <h3 id="sponsor-qr-dialog-title" class="text-sm font-semibold text-[var(--ink)]">
          {isZh ? '微信扫一扫赞赏支持' : 'WeChat Reward QR Code'}
        </h3>
        <button
          type="button"
          onclick={() => (qrModalOpen = false)}
          aria-label={isZh ? '关闭' : 'Close'}
          class="pressable inline-flex h-8 w-8 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
        >
          <X size={15} aria-hidden="true" />
        </button>
      </div>

      <div class="mt-4 inline-flex rounded-[22px] bg-white p-4 shadow-md ring-1 ring-black/8">
        <img
          src={SPONSOR_QR_SRC}
          alt={isZh
            ? 'MM3A Studio 高清放大微信赞赏码'
            : 'Enlarged WeChat Reward QR code for MM3A Studio'}
          width="640"
          height="640"
          decoding="async"
          class="block h-[288px] w-[288px] rounded-[14px] object-contain sm:h-[304px] sm:w-[304px]"
        />
      </div>

      <p class="mt-4 mb-0 text-xs text-[var(--ink-muted)]">
        {isZh
          ? '感谢支持开源声学项目 · 按 Esc 或点击空白处关闭'
          : 'Thank you for supporting open-source acoustics · Press Esc to close'}
      </p>
    </div>
  </div>
{/if}

<style>
  .sponsor-shell {
    background-image: radial-gradient(
      520px circle at 88% 18%,
      color-mix(in srgb, var(--sakura) 8%, transparent),
      transparent 70%
    );
  }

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
