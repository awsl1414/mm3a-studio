<script lang="ts">
import { type Snippet, untrack } from 'svelte';
import { getMessagesForLocale, i18nStore } from '../../lib/i18n/i18n.svelte';
import type { StudioLocale } from '../../lib/i18n/types';
import { sharedLiquidGlassRenderer } from '../../lib/liquid-glass-gl';
import type { MobileTabId } from '../../lib/platform-registry';
import { motionStore } from '../../lib/stores/motion.svelte';
import type { NavSection } from '../../lib/types';
import {
  setViewActiveContext,
  setViewI18nContext,
  useViewActive,
} from '../../lib/view-active-context';

interface Props {
  section: NavSection | MobileTabId;
  active: boolean;
  children: Snippet;
}

let { section, active, children }: Props = $props();

// 独立宿主组件为每个保活视图建立隔离的 Svelte Context 作用域，并组合父级保活状态支持移动端嵌套子页。
const parentActive = useViewActive();
const isEffectiveActive = () => active && parentActive();
setViewActiveContext(isEffectiveActive);

// 隐藏保活视图冻结文案语言，切回激活态时在渲染前（$effect.pre）瞬间同步至全局语言，
// 避免语言切换在 onclick 当帧同步重写全部隐藏面板 600+ 文本节点与强制回流。
let viewLocale = $state<StudioLocale>(i18nStore.locale);
$effect.pre(() => {
  if (isEffectiveActive()) {
    viewLocale = i18nStore.locale;
  }
});
let viewMessages = $derived(getMessagesForLocale(viewLocale));
setViewI18nContext({
  get locale() {
    return viewLocale;
  },
  get m() {
    return viewMessages;
  },
  formatNumber(value: number, options?: Intl.NumberFormatOptions) {
    return i18nStore.formatNumberForLocale(viewLocale, value, options);
  },
});

let wasEffectiveActive: boolean | null = null;
$effect(() => {
  const effectiveNow = isEffectiveActive();
  untrack(() => {
    if (wasEffectiveActive === true && !effectiveNow) {
      sharedLiquidGlassRenderer.releaseInactivePanelTextures();
    }
    wasEffectiveActive = effectiveNow;
  });
});

let glideClass = $derived.by(() => {
  if (!active) return 'keep-alive-panel-inactive';
  const spec = motionStore.effectiveSpec;
  if (spec.pageTransitionMs <= 0) return 'keep-alive-panel-instant';
  return spec.pageTransitionOffsetPx >= 5
    ? 'keep-alive-panel-glide-elastic'
    : 'keep-alive-panel-glide-smooth';
});
</script>

<div
  data-view-section={section}
  data-active={active ? '1' : '0'}
  aria-hidden={!active}
  inert={!active}
  class={glideClass}
>
  {@render children()}
</div>

<style>
  /* 隐藏态优先以 content-visibility: hidden 保活 RenderTree 与布局缓存，同时将流内高度与外边距归零，
   * 杜绝切回重页面时整树销毁重建导致的 250ms+ 主线程冻结；不支持时平滑退回 display: none。 */
  .keep-alive-panel-inactive {
    display: none;
  }

  @supports (content-visibility: hidden) {
    .keep-alive-panel-inactive {
      display: block;
      content-visibility: hidden;
      contain: layout style paint;
      height: 0;
      min-height: 0;
      max-height: 0;
      margin: 0;
      padding: 0;
      overflow: hidden;
      visibility: hidden;
      pointer-events: none;
    }
  }

  /* WebKit 在 content-visibility: hidden 子树内仍会按 VSync 轮询活动的 CSS Animation（isSkippedContentAnimation）；
   * 显式将隐藏面板及全部后代的 animation / transition 置空，令 DocumentTimeline 彻底移除动画实例而非仅暂停。 */
  .keep-alive-panel-inactive,
  .keep-alive-panel-inactive :global(*),
  .keep-alive-panel-inactive :global(*::before),
  .keep-alive-panel-inactive :global(*::after) {
    animation: none !important;
    animation-play-state: paused !important;
    transition: none !important;
  }

  /* WKWebView/Safari 避坑：禁止在 @keyframes 内使用 var() 或从 opacity: 0 起播，
   * 否则后台/非焦点窗口的 CoreAnimation 合成层易停滞在 0% 导致整个主视图白屏/黑屏；
   * 避免对数千像素高滚动容器整体施加 transform 合成层，仅做轻量透明度微渐入并在结束即刻释放。 */
  @keyframes keep-alive-view-glide-elastic {
    0% {
      opacity: 0.94;
    }
    100% {
      opacity: 1;
    }
  }

  @keyframes keep-alive-view-glide-smooth {
    0% {
      opacity: 0.95;
    }
    100% {
      opacity: 1;
    }
  }

  .keep-alive-panel-glide-elastic {
    animation-name: keep-alive-view-glide-elastic;
    animation-duration: 140ms;
    animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    animation-fill-mode: none;
  }

  .keep-alive-panel-glide-smooth {
    animation-name: keep-alive-view-glide-smooth;
    animation-duration: 120ms;
    animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    animation-fill-mode: none;
  }

  .keep-alive-panel-instant {
    animation: none;
  }
</style>
