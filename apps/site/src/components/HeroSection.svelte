<script lang="ts">
import { ArrowDownToLine, ExternalLink, Layers } from '@lucide/svelte';
import { HERO_METRICS, HERO_PRIMARY_CTA, pickText, RELEASES_URL } from '../lib/site-data';
import { siteState } from '../lib/site-state.svelte';

let primaryCtaLabel = $derived(
  pickText(HERO_PRIMARY_CTA[siteState.visitorPlatform], siteState.locale),
);
let isZh = $derived(siteState.locale === 'zh-CN');
</script>

<section id="top" class="acoustic-backdrop relative overflow-x-clip border-b border-[var(--border)]">
  <div class="mx-auto max-w-[1200px] px-4 pt-12 pb-14 sm:px-6 sm:pt-16 sm:pb-20 lg:px-8 lg:pt-20">
    <!-- 顶部编辑锁排：克制、直接、零装饰性噪音 -->
    <div class="mx-auto max-w-[780px] text-center stage-reveal">
      <div
        class="mb-6 inline-flex max-w-full items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3.5 py-1.5 text-xs font-medium text-[var(--ink-secondary)] shadow-xs"
      >
        <span
          class="inline-block h-2 w-2 shrink-0 rounded-full bg-[var(--safe)]"
          aria-hidden="true"
        ></span>
        <span class="font-metrology whitespace-nowrap">MOONDROP MM3A · MD-SP-007</span>
        <span class="hidden text-[var(--border-strong)] sm:inline" aria-hidden="true">/</span>
        <span class="hidden whitespace-nowrap sm:inline">
          {isZh ? '开源跨平台控制与固件平台' : 'Open-Source Control & Firmware Suite'}
        </span>
      </div>

      <h1
        class="mx-auto text-[2.15rem] leading-[1.12] font-bold tracking-tight text-[var(--ink)] sm:text-[3rem] lg:text-[3.65rem]"
      >
        {#if isZh}
          桌面监听控制与固件进化，<br class="hidden sm:inline" />一次到位。
        {:else}
          Precision studio control &<br class="hidden sm:inline" /> firmware evolution for MM3A.
        {/if}
      </h1>

      <p
        class="mx-auto mt-5 max-w-[640px] text-base leading-relaxed text-[var(--ink-secondary)] sm:text-lg"
      >
        {#if isZh}
          为 MOONDROP MM3A 打造的跨平台声学监听工作台与固件进化平台。开箱兼容原厂 1.2.5 并保护内置存储寿命，经安全 BLE FF15 无线升级解锁原生系统音量、五路切源与 18 段参数均衡。
        {:else}
          A cross-platform acoustic studio and custom firmware platform built for MOONDROP MM3A. Protects SPI NOR Flash out of the box on stock 1.2.5, and unlocks native OS volume keys, 5-input direct switching, and 18-band PEQ over safe BLE FF15 OTA.
        {/if}
      </p>

      <div class="mt-8 flex flex-wrap items-center justify-center gap-3">
        <a href="#download" class="btn-primary">
          <ArrowDownToLine size={17} aria-hidden="true" />
          <span>{primaryCtaLabel}</span>
        </a>
        <a href="#platforms" class="btn-secondary">
          <Layers size={16} aria-hidden="true" />
          <span>{isZh ? '查看全平台体验' : 'Explore All Platforms'}</span>
        </a>
        <a
          href={RELEASES_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="pressable inline-flex min-h-[46px] items-center gap-1.5 rounded-full px-3.5 text-sm font-medium text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>GitHub Releases</span>
          <ExternalLink size={14} aria-hidden="true" />
        </a>
      </div>
    </div>

    <!-- 多端实机组合舞台：真实 macOS + iOS 27 液态玻璃 + Android 17 -->
    <div class="mt-12 sm:mt-16 stage-reveal-delayed">
      <div class="relative mx-auto max-w-[1120px]">
        <div class="grid grid-cols-1 items-end gap-5 lg:grid-cols-12 lg:gap-4">
          <!-- 左侧 Android 17 小米 13 实机 -->
          <div class="hidden lg:col-span-2 lg:block lg:mb-2 lg:z-20">
            <div class="device-phone device-phone-android">
              <img
                src="./media/android-console.webp"
                alt={isZh ? 'MM3A Studio Android 17 小米 13 实机主控台界面' : 'MM3A Studio running on Android 17 Xiaomi 13'}
                width="720"
                height="1600"
                decoding="async"
                class="block h-auto w-full rounded-[18px]"
              />
            </div>
          </div>

          <!-- 中央旗舰 macOS 实机主控台 -->
          <div class="lg:col-span-8 lg:z-10">
            <div class="device-desktop">
              <img
                src="./media/macos-console-dark.webp"
                alt={isZh ? 'MM3A Studio macOS 桌面端主控台实机界面，展示五路输入源、主输出音量与星月·米娅声学助教' : 'MM3A Studio native macOS desktop console showing 5-input switch, master output, and Mia acoustic assistant'}
                width="1600"
                height="1025"
                fetchpriority="high"
                decoding="async"
                class="block h-auto w-full rounded-[14px] sm:rounded-[18px]"
              />
            </div>
          </div>

          <!-- 右侧 iOS 27 iPhone 18 Pro 原生液态玻璃实机 -->
          <div class="hidden lg:col-span-2 lg:block lg:mb-2 lg:z-20">
            <div class="device-phone device-phone-ios">
              <img
                src="./media/ios-console.webp"
                alt={isZh ? 'MM3A Studio iOS 27 iPhone 18 Pro 原生液态玻璃底栏主控台实机截图' : 'MM3A Studio on iOS 27 iPhone 18 Pro with native Liquid Glass tab bar'}
                width="720"
                height="1566"
                decoding="async"
                class="block h-auto w-full rounded-[20px]"
              />
            </div>
          </div>
        </div>

        <!-- 移动端紧凑并排展示真实 iOS + Android 截屏，避免横向溢出 -->
        <div class="mt-4 grid grid-cols-2 gap-3 lg:hidden">
          <div class="device-phone-mobile">
            <img
              src="./media/ios-console.webp"
              alt={isZh ? 'iOS 27 原生液态玻璃界面' : 'iOS 27 Liquid Glass interface'}
              width="720"
              height="1566"
              loading="lazy"
              decoding="async"
              class="block h-auto w-full rounded-[14px]"
            />
          </div>
          <div class="device-phone-mobile">
            <img
              src="./media/android-console.webp"
              alt={isZh ? 'Android 17 移动主控台界面' : 'Android 17 mobile console'}
              width="720"
              height="1600"
              loading="lazy"
              decoding="async"
              class="block h-auto w-full rounded-[14px]"
            />
          </div>
        </div>

        <p class="mt-5 text-center text-xs text-[var(--ink-muted)]">
          {#if isZh}
            实机运行截图：macOS 桌面主控台（左中） · iOS 27 原生液态玻璃底栏（右） · Android 17 全面屏双通道（左）
          {:else}
            Real device captures: native macOS Studio (center), iOS 27 Liquid Glass tab bar (right), Android 17 Edge-to-Edge (left)
          {/if}
        </p>
      </div>
    </div>

    <!-- 底部四项精密参数基线条（零盒子化卡片，清晰细线分隔） -->
    <div
      class="mt-12 grid grid-cols-2 gap-y-6 border-t border-[var(--border)] pt-8 sm:mt-16 lg:grid-cols-4"
    >
      {#each HERO_METRICS as metric, idx (metric.value)}
        <div
          class={[
            'px-3 sm:px-5',
            idx > 0 ? 'lg:border-l lg:border-[var(--border)]' : '',
            idx % 2 === 1 ? 'border-l border-[var(--border)] lg:border-l' : '',
          ]}
        >
          <div class="font-metrology text-lg font-semibold text-[var(--ink)] sm:text-xl">
            {metric.value}
          </div>
          <div class="mt-1 text-sm font-medium text-[var(--ink)]">
            {pickText(metric.label, siteState.locale)}
          </div>
          <div class="mt-0.5 text-xs text-[var(--ink-muted)]">
            {pickText(metric.detail, siteState.locale)}
          </div>
        </div>
      {/each}
    </div>
  </div>
</section>

<style>
  .device-desktop {
    padding: 6px;
    border-radius: 20px;
    background: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.16),
      rgba(255, 255, 255, 0.04) 40%,
      rgba(16, 19, 26, 0.16)
    );
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-stage);
  }

  .device-phone {
    padding: 6px;
    border-radius: 26px;
    background-color: #161a24;
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow:
      0 28px 54px -18px rgba(0, 0, 0, 0.45),
      inset 0 1px 0 rgba(255, 255, 255, 0.18);
  }

  .device-phone-android {
    border-radius: 24px;
  }

  .device-phone-mobile {
    padding: 5px;
    border-radius: 20px;
    background-color: #161a24;
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-card);
  }
</style>
