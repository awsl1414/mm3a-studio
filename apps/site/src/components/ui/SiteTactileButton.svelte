<script lang="ts">
import type { Snippet } from 'svelte';
import { magneticButton, type RippleTone } from '../../lib/site-motion';

interface Props {
  href?: string;
  target?: string;
  rel?: string;
  type?: 'button' | 'submit' | 'reset';
  variant?: 'primary' | 'secondary' | 'outline' | 'ghost' | 'code';
  size?: 'sm' | 'card' | 'md' | 'lg';
  iconMotion?: 'none' | 'download' | 'external' | 'forward' | 'lift';
  disabled?: boolean;
  ariaLabel?: string;
  title?: string;
  className?: string;
  onclick?: (event: MouseEvent) => void;
  children: Snippet;
}

let {
  href = undefined,
  target = undefined,
  rel = undefined,
  type = 'button',
  variant = 'primary',
  size = 'md',
  iconMotion = 'none',
  disabled = false,
  ariaLabel = undefined,
  title = undefined,
  className = '',
  onclick = undefined,
  children,
}: Props = $props();

let rippleTone = $derived<RippleTone>(
  variant === 'primary' ? 'glass' : variant === 'code' ? 'neutral' : 'accent',
);

let maxOffset = $derived(variant === 'code' || size === 'sm' ? 2.5 : 4.5);
</script>

{#if href}
  <a
    {href}
    {target}
    {rel}
    aria-label={ariaLabel}
    {title}
    {onclick}
    {@attach magneticButton({ maxOffset, ripple: true, rippleTone, disabled })}
    class={[
      'tactile-btn',
      `tactile-btn-${variant}`,
      `tactile-btn-${size}`,
      iconMotion !== 'none' ? `tactile-icon-${iconMotion}` : '',
      className,
    ]}
  >
    <span class="tactile-btn-spotlight" aria-hidden="true"></span>
    <span class="tactile-btn-shimmer" aria-hidden="true"></span>
    <span class="tactile-btn-content">
      {@render children()}
    </span>
  </a>
{:else}
  <button
    {type}
    {disabled}
    aria-label={ariaLabel}
    {title}
    {onclick}
    {@attach magneticButton({ maxOffset, ripple: true, rippleTone, disabled })}
    class={[
      'tactile-btn',
      `tactile-btn-${variant}`,
      `tactile-btn-${size}`,
      iconMotion !== 'none' ? `tactile-icon-${iconMotion}` : '',
      className,
    ]}
  >
    <span class="tactile-btn-spotlight" aria-hidden="true"></span>
    <span class="tactile-btn-shimmer" aria-hidden="true"></span>
    <span class="tactile-btn-content">
      {@render children()}
    </span>
  </button>
{/if}

<style>
  @layer components {
    .tactile-btn {
      position: relative;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      overflow: hidden;
      border-radius: var(--r-pill);
      text-decoration: none;
      cursor: pointer;
      isolation: isolate;
      user-select: none;
      will-change: transform;
      transition:
        background-color 180ms var(--ease-out),
        border-color 180ms var(--ease-out),
        color 180ms var(--ease-out),
        box-shadow 220ms var(--ease-out);
    }

    .tactile-btn:disabled {
      cursor: not-allowed;
      opacity: 0.6;
    }

    .tactile-btn-sm {
      min-height: 36px;
      padding: 0 0.875rem;
      font-size: 0.75rem;
      font-weight: 500;
    }

    .tactile-btn-card {
      min-height: 42px;
      padding: 0 0.875rem;
      font-size: 0.8125rem;
      font-weight: 600;
    }

    .tactile-btn-md {
      min-height: 46px;
      padding: 0 1.3rem;
      font-size: 0.9375rem;
      font-weight: 600;
    }

    .tactile-btn-lg {
      min-height: 50px;
      padding: 0 1.55rem;
      font-size: 0.95rem;
      font-weight: 600;
    }

    .tactile-btn-content {
      position: relative;
      z-index: 2;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 0.45rem;
      white-space: nowrap;
    }

    /* 旗舰主按钮：光学渐变 + 顶边镜面高光 + 外环光晕 */
    .tactile-btn-primary {
      background: linear-gradient(
        180deg,
        color-mix(in srgb, var(--accent) 100%, #ffffff 12%),
        var(--accent)
      );
      color: var(--on-accent);
      border: 1px solid color-mix(in srgb, var(--accent) 72%, #ffffff 28%);
      box-shadow:
        0 1px 2px rgba(0, 0, 0, 0.14),
        0 10px 26px -12px var(--accent-ring),
        inset 0 1px 0 rgba(255, 255, 255, 0.34);
    }

    /* 次级光学玻璃按钮 */
    .tactile-btn-secondary {
      background-color: var(--surface);
      color: var(--ink);
      font-weight: 500;
      border: 1px solid var(--border-strong);
      box-shadow:
        0 1px 2px rgba(16, 19, 26, 0.05),
        inset 0 1px 0 var(--pill-glass-specular);
    }

    /* 描边操作按钮（浅/深双外观稳定可见边框） */
    .tactile-btn-outline {
      background-color: transparent;
      color: var(--ink-secondary);
      font-weight: 500;
      border: 1px solid var(--border-strong);
    }

    /* 轻量幽灵按钮 */
    .tactile-btn-ghost {
      background-color: transparent;
      color: var(--ink-secondary);
      font-weight: 500;
      border: 1px solid transparent;
    }

    /* 暗色代码块操作按钮 */
    .tactile-btn-code {
      border-radius: var(--r-control);
      min-height: 30px;
      padding: 0 0.7rem;
      font-size: 0.75rem;
      font-weight: 500;
      background-color: rgba(255, 255, 255, 0.06);
      color: #e2e8f0;
      border: 1px solid rgba(255, 255, 255, 0.15);
    }
  }

  /* 指针聚光高光层 */
  .tactile-btn-spotlight {
    position: absolute;
    inset: 0;
    z-index: 1;
    pointer-events: none;
    opacity: 0;
    background: radial-gradient(
      110px circle at var(--btn-mx, 50%) var(--btn-my, 50%),
      var(--btn-spotlight-color, rgba(255, 255, 255, 0.28)),
      transparent 72%
    );
    transition: opacity 220ms var(--ease-out);
  }

  .tactile-btn-secondary .tactile-btn-spotlight {
    --btn-spotlight-color: var(--accent-soft);
  }

  .tactile-btn-code .tactile-btn-spotlight {
    --btn-spotlight-color: rgba(255, 255, 255, 0.18);
  }

  /* 斜向光学玻璃扫光层（纯 GPU transform） */
  .tactile-btn-shimmer {
    position: absolute;
    inset: -2px;
    z-index: 1;
    pointer-events: none;
    opacity: 0;
    background: linear-gradient(
      108deg,
      transparent 28%,
      rgba(255, 255, 255, 0.34) 48%,
      rgba(255, 255, 255, 0.08) 58%,
      transparent 72%
    );
    transform: translate3d(-115%, 0, 0);
  }

  .tactile-btn-secondary .tactile-btn-shimmer,
  .tactile-btn-outline .tactile-btn-shimmer,
  .tactile-btn-ghost .tactile-btn-shimmer {
    background: linear-gradient(
      108deg,
      transparent 30%,
      var(--btn-secondary-sheen) 50%,
      transparent 70%
    );
  }

  @keyframes btn-shimmer-sweep {
    0% {
      opacity: 0;
      transform: translate3d(-115%, 0, 0);
    }
    18% {
      opacity: 1;
    }
    82% {
      opacity: 0.9;
    }
    100% {
      opacity: 0;
      transform: translate3d(115%, 0, 0);
    }
  }

  /* 方向性图标微动效 */
  .tactile-btn-content :global(svg) {
    transition: transform 240ms var(--ease-spring-pop);
  }

  @media (hover: hover) and (pointer: fine) {
    .tactile-btn:not(:disabled):hover .tactile-btn-spotlight {
      opacity: 1;
    }

    .tactile-btn:not(:disabled):hover .tactile-btn-shimmer {
      animation: btn-shimmer-sweep 680ms var(--ease-out) 1;
    }

    .tactile-btn-primary:not(:disabled):hover {
      background: linear-gradient(
        180deg,
        color-mix(in srgb, var(--accent-hover) 100%, #ffffff 14%),
        var(--accent-hover)
      );
      box-shadow:
        0 2px 4px rgba(0, 0, 0, 0.16),
        0 16px 34px -10px var(--accent-ring),
        0 0 0 3px var(--accent-soft),
        inset 0 1px 0 rgba(255, 255, 255, 0.44);
    }

    .tactile-btn-secondary:not(:disabled):hover {
      background-color: var(--surface-raised);
      border-color: color-mix(in srgb, var(--accent) 48%, var(--border-strong));
      box-shadow:
        0 10px 26px -14px var(--accent-ring),
        inset 0 1px 0 var(--pill-glass-specular);
    }

    .tactile-btn-outline:not(:disabled):hover {
      color: var(--ink);
      background-color: var(--accent-soft);
      border-color: color-mix(in srgb, var(--accent) 46%, var(--border-strong));
    }

    .tactile-btn-ghost:not(:disabled):hover {
      color: var(--ink);
      background-color: var(--accent-soft);
      border-color: var(--border);
    }

    .tactile-btn-code:not(:disabled):hover {
      background-color: rgba(255, 255, 255, 0.13);
      border-color: rgba(255, 255, 255, 0.28);
    }

    .tactile-icon-download:not(:disabled):hover .tactile-btn-content :global(svg:first-child) {
      transform: translate3d(0, 2.5px, 0);
    }

    .tactile-icon-external:not(:disabled):hover .tactile-btn-content :global(svg:last-child) {
      transform: translate3d(2.5px, -2.5px, 0);
    }

    .tactile-icon-forward:not(:disabled):hover .tactile-btn-content :global(svg:last-child) {
      transform: translate3d(3px, 0, 0);
    }

    .tactile-icon-lift:not(:disabled):hover .tactile-btn-content :global(svg:first-child) {
      transform: translate3d(0, -2px, 0) scale(1.06);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .tactile-btn,
    .tactile-btn-spotlight,
    .tactile-btn-content :global(svg) {
      transition-duration: 0.01ms;
    }

    .tactile-btn:hover .tactile-btn-shimmer {
      animation: none;
    }
  }
</style>
