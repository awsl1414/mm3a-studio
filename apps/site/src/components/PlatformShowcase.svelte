<script lang="ts">
import { Check, Copy, Terminal } from '@lucide/svelte';
import { CLI_SNIPPET, PLATFORM_TABS, type PlatformTabId, pickText } from '../lib/site-data';
import { siteState } from '../lib/site-state.svelte';

let activeTab = $state<PlatformTabId>('macos');
let iosScreen = $state<'console' | 'eq' | 'device' | 'settings'>('console');
let copiedCli = $state(false);
let copiedUdev = $state(false);

let isZh = $derived(siteState.locale === 'zh-CN');
let current = $derived(PLATFORM_TABS.find((tab) => tab.id === activeTab) ?? PLATFORM_TABS[0]);

const iosScreens = [
  { id: 'console', labelZh: '主控台', labelEn: 'Console', src: './media/ios-console.webp' },
  { id: 'eq', labelZh: '参数均衡', labelEn: 'PEQ', src: './media/ios-eq.webp' },
  { id: 'device', labelZh: '灯效与偏好', labelEn: 'Device', src: './media/ios-device.webp' },
  { id: 'settings', labelZh: '外观材质', labelEn: 'Theme', src: './media/ios-settings.webp' },
] as const;

let currentIos = $derived(iosScreens.find((item) => item.id === iosScreen) ?? iosScreens[0]);

async function copyText(text: string, target: 'cli' | 'udev') {
  try {
    await navigator.clipboard.writeText(text);
    if (target === 'cli') {
      copiedCli = true;
      window.setTimeout(() => (copiedCli = false), 1800);
    } else {
      copiedUdev = true;
      window.setTimeout(() => (copiedUdev = false), 1800);
    }
  } catch {
    // 剪贴板权限受限时静默忽略
  }
}
</script>

<section id="platforms" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="flex flex-col justify-between gap-5 xl:flex-row xl:items-end">
      <div class="max-w-[540px]">
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
          {isZh ? '桌面、移动与命令行，同一套硬件真相' : 'Desktop, mobile, and CLI on one shared core'}
        </h2>
        <p class="mt-3 text-base text-[var(--ink-secondary)]">
          {#if isZh}
            全 5 端共享同一套 Rust 协议编解码与硬件安全校验，同时针对每个系统的窗口形态、音频接口与交互习惯做原生打磨。
          {:else}
            All five platforms share the same Rust protocol and hardware safety layer while adopting each OS's native windowing, audio APIs, and interaction model.
          {/if}
        </p>
      </div>

      <!-- 分段平台切换条（桌面单行不换行） -->
      <div
        role="tablist"
        aria-label={isZh ? '平台展示切换' : 'Platform showcase tabs'}
        class="inline-flex shrink-0 flex-wrap gap-1 self-start rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-1.5 xl:flex-nowrap xl:self-auto"
      >
        {#each PLATFORM_TABS as tab (tab.id)}
          <button
            type="button"
            role="tab"
            aria-selected={tab.id === activeTab}
            onclick={() => (activeTab = tab.id)}
            class={[
              'pressable whitespace-nowrap rounded-xl px-3 py-2 text-xs font-medium sm:px-3.5 sm:text-sm',
              tab.id === activeTab
                ? 'bg-[var(--accent)] text-[var(--on-accent)]'
                : 'text-[var(--ink-secondary)] hover:text-[var(--ink)]',
            ]}
          >
            {pickText(tab.label, siteState.locale)}
          </button>
        {/each}
      </div>
    </div>

    <!-- 展示主容器 -->
    <div
      role="tabpanel"
      class="site-card mt-8 grid grid-cols-1 items-center gap-8 p-6 sm:p-8 lg:grid-cols-12 lg:p-10"
    >
      <!-- 左侧说明 -->
      <div class="lg:col-span-5">
        <div class="flex flex-wrap gap-2">
          {#each current.specs as spec (spec)}
            <span
              class="font-metrology rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-1 text-[11px] text-[var(--ink-secondary)]"
            >
              {spec}
            </span>
          {/each}
        </div>

        <h3 class="mt-4 text-xl font-bold text-[var(--ink)] sm:text-2xl">
          {pickText(current.title, siteState.locale)}
        </h3>
        <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
          {pickText(current.subtitle, siteState.locale)}
        </p>

        <ul class="mt-6 space-y-3">
          {#each current.highlights as point, idx (idx)}
            <li class="flex items-start gap-2.5 text-sm text-[var(--ink)]">
              <span
                class="mt-2 inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]"
                aria-hidden="true"
              ></span>
              <span>{pickText(point, siteState.locale)}</span>
            </li>
          {/each}
        </ul>
      </div>

      <!-- 右侧真实设备视觉 / 交互终端 -->
      <div class="lg:col-span-7">
        {#if current.kind === 'macos'}
          <div class="relative">
            <div
              class="overflow-hidden rounded-[18px] border border-[var(--border-strong)] bg-[#0c1018] p-1.5 shadow-lg"
            >
              <img
                src="./media/macos-console-dark.webp"
                alt={isZh ? 'macOS 桌面主控台实机界面' : 'macOS Studio main console'}
                width="1600"
                height="1025"
                loading="lazy"
                decoding="async"
                class="block h-auto w-full rounded-[13px]"
              />
            </div>
            <!-- 浮现式透明桌面伙伴实机角标 -->
            <div
              class="mt-3 flex items-center gap-3 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5 sm:absolute sm:right-4 sm:-bottom-5 sm:mt-0 sm:bg-[var(--surface)] sm:shadow-md"
            >
              <img
                src="./media/macos-mascot-idle.webp"
                alt={isZh ? '独立透明桌面伙伴窗口实机截图' : 'Transparent desktop mascot window'}
                width="520"
                height="560"
                loading="lazy"
                decoding="async"
                class="h-12 w-12 shrink-0 rounded-xl object-contain"
              />
              <div class="text-xs">
                <div class="font-semibold text-[var(--ink)]">
                  {isZh ? '第 3 透明桌宠窗口' : '3rd Transparent Mascot Window'}
                </div>
                <div class="text-[var(--ink-muted)]">
                  {isZh ? '零点击遮挡穿透 · 支持一键召回' : 'Click-through alpha · Recall anytime'}
                </div>
              </div>
            </div>
          </div>
        {:else if current.kind === 'ios'}
          <div class="flex flex-col items-center gap-5 sm:flex-row sm:justify-center sm:gap-7">
            <div
              class="w-[238px] shrink-0 rounded-[32px] border border-white/15 bg-[#161a24] p-2 shadow-xl"
            >
              <img
                src={currentIos.src}
                alt={`MM3A Studio iOS 27 — ${isZh ? currentIos.labelZh : currentIos.labelEn}`}
                width="720"
                height="1566"
                loading="lazy"
                decoding="async"
                class="block h-auto w-full rounded-[24px]"
              />
            </div>

            <div class="flex w-full max-w-[240px] flex-col gap-2">
              <div class="text-xs font-medium text-[var(--ink-muted)]">
                {isZh ? '切换实机页面预览（iPhone 18 Pro · iOS 27）' : 'Switch real iOS 27 captures'}
              </div>
              {#each iosScreens as screen (screen.id)}
                <button
                  type="button"
                  onclick={() => (iosScreen = screen.id)}
                  aria-pressed={screen.id === iosScreen}
                  class={[
                    'pressable flex items-center justify-between rounded-[var(--r-control)] border px-3.5 py-2.5 text-left text-sm font-medium',
                    screen.id === iosScreen
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--ink)]'
                      : 'border-[var(--border)] bg-[var(--bg-subtle)] text-[var(--ink-secondary)]',
                  ]}
                >
                  <span>{isZh ? screen.labelZh : screen.labelEn}</span>
                  <span class="font-metrology text-[11px] text-[var(--ink-muted)]">
                    {screen.id === iosScreen ? 'LIVE' : 'VIEW'}
                  </span>
                </button>
              {/each}
            </div>
          </div>
        {:else if current.kind === 'android'}
          <div class="flex flex-col items-center gap-6 sm:flex-row sm:justify-center">
            <div
              class="w-[238px] shrink-0 rounded-[28px] border border-white/15 bg-[#161a24] p-2 shadow-xl"
            >
              <img
                src="./media/android-console.webp"
                alt={isZh ? 'MM3A Studio Android 17 小米 13 实机截图' : 'MM3A Studio Android 17 on Xiaomi 13'}
                width="720"
                height="1600"
                loading="lazy"
                decoding="async"
                class="block h-auto w-full rounded-[21px]"
              />
            </div>

            <div class="w-full max-w-[280px] space-y-3">
              <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-4">
                <div class="font-metrology text-xs font-semibold text-[var(--accent)]">
                  BLE GATT + USB OTG HID
                </div>
                <p class="mt-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
                  {isZh
                    ? '日常无线连接蓝牙低功耗，插上 USB-C 转接线即可切换有线 HID 模式进行高频电平观测与快速调参。'
                    : 'Use BLE wirelessly day to day, or plug in a USB-C OTG cable for high-rate wired HID telemetry and rapid tuning.'}
                </p>
              </div>
              <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-4">
                <div class="font-metrology text-xs font-semibold text-[var(--safe)]">
                  16 KB Page-Size Ready
                </div>
                <p class="mt-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
                  {isZh
                    ? 'ARM64 原生构建满足 Android 15–17 的 16 KB 内存页对齐要求与 Edge-to-Edge 系统栏避让。'
                    : 'Native ARM64 build complies with Android 15–17 16 KB page alignment and Edge-to-Edge insets.'}
                </p>
              </div>
            </div>
          </div>
        {:else if current.kind === 'desktop'}
          <div class="space-y-4">
            <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-5">
                <div class="font-metrology text-xs font-semibold text-[var(--accent)]">
                  Windows 10 / 11 x64
                </div>
                <h4 class="mt-2 text-base font-semibold text-[var(--ink)]">
                  {isZh ? 'WASAPI 精准设备识别' : 'WASAPI ContainerId Binding'}
                </h4>
                <p class="mt-2 text-xs leading-relaxed text-[var(--ink-secondary)]">
                  {isZh
                    ? '通过 ContainerId 精确识别 MM3A USB DAC 身份，配合托盘快捷浮窗、开机自启与系统原生音量同步，多声卡桌面零误控。'
                    : 'Matches MM3A accurately via WASAPI ContainerId alongside silent tray popover, auto-start, and native OS volume sync.'}
                </p>
              </div>

              <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-5">
                <div class="font-metrology text-xs font-semibold text-[var(--safe)]">
                  Linux · PipeWire / ALSA
                </div>
                <h4 class="mt-2 text-base font-semibold text-[var(--ink)]">
                  {isZh ? 'DEB / RPM / AppImage + udev' : 'DEB / RPM / AppImage + udev'}
                </h4>
                <p class="mt-2 text-xs leading-relaxed text-[var(--ink-secondary)]">
                  {isZh
                    ? '安装包自动部署 70-mm3a-studio.rules (35d8:012e, uaccess)，非安装包环境也可在应用内或终端一键授权。'
                    : 'Packages install 70-mm3a-studio.rules (35d8:012e, uaccess) automatically; portable builds include one-click authorization.'}
                </p>
              </div>
            </div>

            <div class="overflow-hidden rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface-code)] text-[var(--ink-code)]">
              <div class="flex items-center justify-between border-b border-white/10 px-4 py-2.5">
                <span class="font-metrology flex items-center gap-2 text-xs text-slate-300">
                  <Terminal size={13} aria-hidden="true" />
                  <span>Linux udev rule (35d8:012e)</span>
                </span>
                <button
                  type="button"
                  onclick={() => copyText('make install-udev', 'udev')}
                  class="pressable inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/5 px-2.5 py-1 text-xs text-slate-200 hover:bg-white/10"
                >
                  {#if copiedUdev}
                    <Check size={13} aria-hidden="true" />
                    <span>{isZh ? '已复制' : 'Copied'}</span>
                  {:else}
                    <Copy size={13} aria-hidden="true" />
                    <span>{isZh ? '复制' : 'Copy'}</span>
                  {/if}
                </button>
              </div>
              <pre class="font-metrology m-0 overflow-x-auto p-4 text-xs leading-relaxed"><code># {isZh ? '自动写入 /etc/udev/rules.d/70-mm3a-studio.rules 并重载' : 'Install /etc/udev/rules.d/70-mm3a-studio.rules and reload'}
make install-udev</code></pre>
            </div>
          </div>
        {:else}
          <div class="overflow-hidden rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface-code)] text-[var(--ink-code)] shadow-md">
            <div class="flex items-center justify-between border-b border-white/10 px-4 py-3">
              <div class="flex items-center gap-2">
                <span class="h-2.5 w-2.5 rounded-full bg-rose-400/80" aria-hidden="true"></span>
                <span class="h-2.5 w-2.5 rounded-full bg-amber-400/80" aria-hidden="true"></span>
                <span class="h-2.5 w-2.5 rounded-full bg-emerald-400/80" aria-hidden="true"></span>
                <span class="font-metrology ml-2 text-xs text-slate-300">mm3a-cli --json</span>
              </div>
              <button
                type="button"
                onclick={() => copyText(CLI_SNIPPET, 'cli')}
                class="pressable inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/5 px-2.5 py-1 text-xs text-slate-200 hover:bg-white/10"
              >
                {#if copiedCli}
                  <Check size={13} aria-hidden="true" />
                  <span>{isZh ? '已复制命令' : 'Copied'}</span>
                {:else}
                  <Copy size={13} aria-hidden="true" />
                  <span>{isZh ? '复制示例' : 'Copy'}</span>
                {/if}
              </button>
            </div>
            <pre class="font-metrology m-0 overflow-x-auto p-4 text-xs leading-relaxed text-slate-200"><code>{CLI_SNIPPET}</code></pre>
          </div>
        {/if}
      </div>
    </div>
  </div>
</section>
