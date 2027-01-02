<script lang="ts">
import { Check, Copy, Terminal } from '@lucide/svelte';
import { CLI_SNIPPET, PLATFORM_TABS, type PlatformTabId, pickText } from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let activeTab = $state<PlatformTabId>('macos');
let slideDir = $state<'next' | 'prev'>('next');
let iosScreen = $state<'console' | 'eq' | 'device' | 'settings'>('console');
let copiedCli = $state(false);
let copiedUdev = $state(false);
let cliCopyTimer = 0;
let udevCopyTimer = 0;

$effect(() => {
  return () => {
    if (cliCopyTimer !== 0) {
      window.clearTimeout(cliCopyTimer);
      cliCopyTimer = 0;
    }
    if (udevCopyTimer !== 0) {
      window.clearTimeout(udevCopyTimer);
      udevCopyTimer = 0;
    }
  };
});

let isZh = $derived(siteState.locale === 'zh-CN');
let isDark = $derived(siteState.resolvedScheme === 'dark');

let platformOptions = $derived<readonly SpringSegmentOption<PlatformTabId>[]>(
  PLATFORM_TABS.map((tab) => ({
    value: tab.id,
    label: pickText(tab.label, siteState.locale),
  })),
);

const iosScreens = [
  {
    id: 'console',
    labelZh: '主控台',
    labelEn: 'Console',
    lightSrc: './media/ios-console-light.webp',
    darkSrc: './media/ios-console-dark.webp',
  },
  {
    id: 'eq',
    labelZh: '参数均衡',
    labelEn: 'PEQ',
    lightSrc: './media/ios-eq-light.webp',
    darkSrc: './media/ios-eq-dark.webp',
  },
  {
    id: 'device',
    labelZh: '灯效偏好',
    labelEn: 'Device',
    lightSrc: './media/ios-device-light.webp',
    darkSrc: './media/ios-device-dark.webp',
  },
  {
    id: 'settings',
    labelZh: '外观材质',
    labelEn: 'Theme',
    lightSrc: './media/ios-settings-light.webp',
    darkSrc: './media/ios-settings-dark.webp',
  },
] as const;

let iosOptions = $derived<readonly SpringSegmentOption<'console' | 'eq' | 'device' | 'settings'>[]>(
  iosScreens.map((s) => ({
    value: s.id,
    label: isZh ? s.labelZh : s.labelEn,
  })),
);

let currentIos = $derived(iosScreens.find((item) => item.id === iosScreen) ?? iosScreens[0]);
let currentIosSrc = $derived(isDark ? currentIos.darkSrc : currentIos.lightSrc);
let macosSrc = $derived(
  isDark ? './media/macos-console-dark.webp' : './media/macos-console-light.webp',
);
let desktopEqSrc = $derived(
  isDark ? './media/desktop-eq-dark.webp' : './media/desktop-eq-light.webp',
);
let desktopTraySrc = $derived(
  isDark ? './media/desktop-tray-dark.webp' : './media/desktop-tray-light.webp',
);
let androidSrc = $derived(
  isDark ? './media/android-console-dark.webp' : './media/android-console-light.webp',
);
let activeCliSnippet = $derived(pickText(CLI_SNIPPET, siteState.locale));

function selectPlatformTab(nextId: PlatformTabId) {
  const prevIdx = PLATFORM_TABS.findIndex((t) => t.id === activeTab);
  const nextIdx = PLATFORM_TABS.findIndex((t) => t.id === nextId);
  slideDir = nextIdx >= prevIdx ? 'next' : 'prev';
  activeTab = nextId;
}

async function copyText(text: string, target: 'cli' | 'udev') {
  try {
    await navigator.clipboard.writeText(text);
    if (target === 'cli') {
      copiedCli = true;
      if (cliCopyTimer !== 0) {
        window.clearTimeout(cliCopyTimer);
      }
      cliCopyTimer = window.setTimeout(() => {
        cliCopyTimer = 0;
        copiedCli = false;
      }, 1800);
    } else {
      copiedUdev = true;
      if (udevCopyTimer !== 0) {
        window.clearTimeout(udevCopyTimer);
      }
      udevCopyTimer = window.setTimeout(() => {
        udevCopyTimer = 0;
        copiedUdev = false;
      }, 1800);
    }
  } catch {
    // 忽略受限剪贴板
  }
}
</script>

<section id="platforms" class="border-t border-[var(--border)] bg-[var(--bg)] py-20 sm:py-28">
  <div class="mx-auto max-w-[1160px] px-4 sm:px-6 lg:px-8">
    <div
      class="flex flex-col justify-between gap-5 xl:flex-row xl:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div>
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.25rem]">
          {isZh ? '每一端都按原生习惯打磨' : 'Native on every platform'}
        </h2>
        <p class="mt-2.5 text-base text-[var(--ink-secondary)]">
          {isZh
            ? '切换标签预览各平台真实界面，自动跟随当前深浅外观。'
            : 'Switch tabs to preview real light & dark captures across every device.'}
        </p>
      </div>

      <div class="w-full sm:w-auto">
        <SiteSpringSegment
          options={platformOptions}
          value={activeTab}
          onchange={selectPlatformTab}
          role="tablist"
          variant="accent"
          layout="grid"
          radius="12px"
          idPrefix="platform-showcase"
          controlsId="platform-showcase-panel"
          ariaLabel={isZh ? '平台展示切换' : 'Platform showcase tabs'}
          containerClass="w-full grid-cols-3 gap-1 rounded-[18px] border border-[var(--border)] bg-[var(--surface)] p-1.5 sm:inline-flex sm:w-auto sm:flex-nowrap"
          itemClass="whitespace-nowrap rounded-[12px] px-3 py-2 text-center text-xs font-medium sm:px-3.5 sm:text-sm"
        >
          {#snippet item(opt, active)}
            <span
              class={[
                'relative z-10',
                active ? 'font-semibold text-[var(--on-accent)]' : 'text-[var(--ink-secondary)]',
              ]}
            >
              {opt.label}
            </span>
          {/snippet}
        </SiteSpringSegment>
      </div>
    </div>

    <!-- 放大界面视觉占比（4:8），文字仅保留标题 + 1 句说明 + 3 短标签 -->
    <div
      id="platform-showcase-panel"
      role="tabpanel"
      aria-labelledby={`platform-showcase-tab-${activeTab}`}
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 70 })}
      class="site-card site-card-spotlight mt-9 p-6 sm:p-8 lg:p-10"
    >
      <div class="stable-stack w-full items-center">
        {#each PLATFORM_TABS as tab (tab.id)}
          <div
            data-active={tab.id === activeTab ? 'true' : 'false'}
            data-slide-dir={tab.id === activeTab ? slideDir : undefined}
            aria-hidden={tab.id !== activeTab ? 'true' : undefined}
            inert={tab.id !== activeTab}
            class="stable-stack-item platform-panel grid w-full grid-cols-1 items-center gap-8 lg:grid-cols-12 lg:gap-10"
          >
            <!-- 精简左侧说明（4 列） -->
            <div class="lg:col-span-4">
              <h3 class="text-xl font-bold text-[var(--ink)] sm:text-2xl">
                {pickText(tab.title, siteState.locale)}
              </h3>
              <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
                {pickText(tab.subtitle, siteState.locale)}
              </p>

              <div class="mt-6 flex flex-wrap gap-2">
                {#each tab.specs as spec (spec.zh)}
                  <span
                    class="rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-3 py-1 text-xs font-medium text-[var(--ink-secondary)]"
                  >
                    {pickText(spec, siteState.locale)}
                  </span>
                {/each}
              </div>
            </div>

            <!-- 放大右侧真实界面舞台（8 列，零多余灰框嵌套） -->
            <div class="lg:col-span-8">
              {#if tab.kind === 'macos'}
                <div
                  class={[
                    'overflow-hidden rounded-[18px] border border-[var(--border-strong)] p-1.5 shadow-lg',
                    isDark ? 'bg-[#0c1018]' : 'bg-[var(--bg-subtle)]',
                  ]}
                >
                  <img
                    src={macosSrc}
                    alt={isZh ? 'macOS 桌面主控台界面' : 'macOS Studio main console'}
                    width="1600"
                    height="1023"
                    loading="lazy"
                    decoding="async"
                    class="block aspect-[1600/1023] h-auto w-full rounded-[12px]"
                  />
                </div>
              {:else if tab.kind === 'windows'}
                <div
                  class={[
                    'overflow-hidden rounded-[18px] border border-[var(--border-strong)] p-1.5 shadow-lg',
                    isDark ? 'bg-[#0c1018]' : 'bg-[var(--bg-subtle)]',
                  ]}
                >
                  <img
                    src={desktopEqSrc}
                    alt={isZh ? 'Windows 桌面端 18 段参数均衡工作台界面' : 'Windows desktop 18-band parametric EQ workbench'}
                    width="1600"
                    height="1023"
                    loading="lazy"
                    decoding="async"
                    class="block aspect-[1600/1023] h-auto w-full rounded-[12px]"
                  />
                </div>
              {:else if tab.kind === 'linux'}
                <div class="flex flex-col items-center justify-center gap-6 sm:flex-row sm:items-center">
                  <div
                    class={[
                      'w-[228px] shrink-0 overflow-hidden rounded-[22px] border border-[var(--border-strong)] p-1.5 shadow-lg',
                      isDark ? 'bg-[#0c1018]' : 'bg-[var(--bg-subtle)]',
                    ]}
                  >
                    <img
                      src={desktopTraySrc}
                      alt={isZh ? 'Linux 桌面端托盘快捷主控浮窗界面' : 'Linux desktop tray quick popover console'}
                      width="760"
                      height="1080"
                      loading="lazy"
                      decoding="async"
                      class="block aspect-[760/1080] h-auto w-full rounded-[16px]"
                    />
                  </div>

                  <div class="w-full max-w-[340px] space-y-3">
                    <p class="m-0 text-sm leading-relaxed text-[var(--ink-secondary)]">
                      {isZh
                        ? 'DEB / RPM / Pacman 安装包自动写入免 Root USB 规则，便携版可执行下方命令一键授权。'
                        : 'DEB, RPM & Pacman configure rootless USB automatically; portable builds run one command.'}
                    </p>
                    <div class="overflow-hidden rounded-[18px] border border-[var(--border)] bg-[var(--surface-code)] text-[var(--ink-code)]">
                      <div class="flex items-center justify-between border-b border-white/10 px-3.5 py-2">
                        <span class="font-metrology flex items-center gap-1.5 text-[11px] text-slate-300">
                          <Terminal size={12} aria-hidden="true" />
                          <span>udev</span>
                        </span>
                        <SiteTactileButton
                          variant="code"
                          size="sm"
                          onclick={() => copyText('make install-udev', 'udev')}
                        >
                          <span class="inline-flex items-center gap-1">
                            {#if copiedUdev}
                              <Check size={12} aria-hidden="true" />
                              <span>{isZh ? '已复制' : 'Copied'}</span>
                            {:else}
                              <Copy size={12} aria-hidden="true" />
                              <span>{isZh ? '复制' : 'Copy'}</span>
                            {/if}
                          </span>
                        </SiteTactileButton>
                      </div>
                      <pre class="font-metrology m-0 px-3.5 py-3 text-xs"><code>make install-udev</code></pre>
                    </div>
                  </div>
                </div>
              {:else if tab.kind === 'ios'}
                <div class="flex flex-col items-center justify-center gap-6 sm:flex-row sm:gap-8">
                  <div class="w-[236px] shrink-0 rounded-[32px] border border-white/15 bg-[#161a24] p-2 shadow-xl">
                    {#key currentIosSrc}
                      <img
                        src={currentIosSrc}
                        alt={`MM3A Studio iOS — ${isZh ? currentIos.labelZh : currentIos.labelEn}`}
                        width="720"
                        height="1559"
                        loading="lazy"
                        decoding="async"
                        class="panel-cross-enter block aspect-[720/1559] h-auto w-full rounded-[24px]"
                      />
                    {/key}
                  </div>

                  <div class="w-full max-w-[210px]">
                    <SiteSpringSegment
                      options={iosOptions}
                      value={iosScreen}
                      onchange={(next) => (iosScreen = next)}
                      role="group"
                      variant="card"
                      layout="stack"
                      radius="10px"
                      ariaLabel={isZh ? 'iOS 界面预览切换' : 'iOS preview switcher'}
                      containerClass="w-full gap-1 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-1"
                      itemClass="flex w-full items-center justify-between rounded-[var(--r-control)] px-3.5 py-2.5 text-left text-sm font-medium"
                    >
                      {#snippet item(opt, active)}
                        <span class={['relative z-10', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]']}>
                          {opt.label}
                        </span>
                      {/snippet}
                    </SiteSpringSegment>
                  </div>
                </div>
              {:else if tab.kind === 'android'}
                <div class="flex justify-center">
                  <div class="w-[236px] shrink-0 rounded-[28px] border border-white/15 bg-[#161a24] p-2 shadow-xl">
                    <img
                      src={androidSrc}
                      alt={isZh ? 'MM3A Studio Android 移动主控台截图' : 'MM3A Studio Android mobile console'}
                      width="720"
                      height="1559"
                      loading="lazy"
                      decoding="async"
                      class="block aspect-[720/1559] h-auto w-full rounded-[20px]"
                    />
                  </div>
                </div>
              {:else}
                <div class="overflow-hidden rounded-[18px] border border-[var(--border)] bg-[var(--surface-code)] text-[var(--ink-code)] shadow-md">
                  <div class="flex items-center justify-between border-b border-white/10 px-4 py-2.5">
                    <span class="font-metrology text-xs text-slate-300">mm3a-cli --json</span>
                    <SiteTactileButton
                      variant="code"
                      size="sm"
                      onclick={() => copyText(activeCliSnippet, 'cli')}
                    >
                      <span class="inline-flex items-center gap-1.5">
                        {#if copiedCli}
                          <Check size={13} aria-hidden="true" />
                          <span>{isZh ? '已复制' : 'Copied'}</span>
                        {:else}
                          <Copy size={13} aria-hidden="true" />
                          <span>{isZh ? '复制' : 'Copy'}</span>
                        {/if}
                      </span>
                    </SiteTactileButton>
                  </div>
                  <pre class="font-metrology m-0 overflow-x-auto p-4 text-xs leading-relaxed text-slate-200"><code>{activeCliSnippet}</code></pre>
                </div>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </div>
  </div>
</section>

<style>
  @keyframes platform-slide-in-next {
    from {
      opacity: 0;
      transform: translate3d(16px, 0, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  @keyframes platform-slide-in-prev {
    from {
      opacity: 0;
      transform: translate3d(-16px, 0, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  .platform-panel[data-active="true"][data-slide-dir="next"] {
    animation: platform-slide-in-next 300ms var(--ease-out) both;
  }

  .platform-panel[data-active="true"][data-slide-dir="prev"] {
    animation: platform-slide-in-prev 300ms var(--ease-out) both;
  }

  @media (prefers-reduced-motion: reduce) {
    .platform-panel[data-active="true"][data-slide-dir="next"],
    .platform-panel[data-active="true"][data-slide-dir="prev"] {
      animation: none;
    }
  }
</style>
