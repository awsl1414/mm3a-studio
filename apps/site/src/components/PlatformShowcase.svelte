<script lang="ts">
import { Check, Copy, Laptop, Monitor, ShieldCheck, Terminal } from '@lucide/svelte';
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
    labelZh: '灯效与偏好',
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

<section id="platforms" class="border-t border-[var(--border)] bg-[var(--bg)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div
      class="flex flex-col justify-between gap-5 xl:flex-row xl:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div class="max-w-[540px]">
        <h2 class="text-balance text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
          {#if isZh}
            <span class="inline-block">电脑、手机与命令行，</span><span class="inline-block">每一端都原生顺手</span>
          {:else}
            Native on every desktop, phone, and terminal
          {/if}
        </h2>
        <p class="mt-3 text-base text-[var(--ink-secondary)]">
          {#if isZh}
            切个标签亲眼看看不同设备上的真实界面——macOS、Windows、Linux、iOS、Android 与命令行全部按各自系统习惯原生打磨。
          {:else}
            Switch tabs to explore the real interface on macOS, Windows, Linux, iOS, Android, and CLI—each tailored to feel right at home on its platform.
          {/if}
        </p>
      </div>

      <!-- 六端弹性液态玻璃分段切换条（移动端 3x2 均衡网格，桌面端单行） -->
      <div class="w-full sm:w-auto xl:self-auto">
        <SiteSpringSegment
          options={platformOptions}
          value={activeTab}
          onchange={selectPlatformTab}
          role="tablist"
          variant="accent"
          layout="grid"
          radius="12px"
          ariaLabel={isZh ? '平台展示切换' : 'Platform showcase tabs'}
          containerClass="w-full grid-cols-3 gap-1 rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-1.5 sm:inline-flex sm:w-auto sm:flex-nowrap"
          itemClass="whitespace-nowrap rounded-xl px-2.5 py-2 text-center text-xs font-medium sm:px-3.5 sm:text-sm"
        >
          {#snippet item(opt, active)}
            <span class="stable-inline-stack relative z-10 justify-items-center">
              <span class="stable-stack-item font-semibold" data-active="false" aria-hidden="true">
                {opt.label}
              </span>
              <span
                class={[
                  'stable-stack-item',
                  active ? 'font-semibold text-[var(--on-accent)]' : 'text-[var(--ink-secondary)]',
                ]}
                data-active="true"
              >
                {opt.label}
              </span>
            </span>
          {/snippet}
        </SiteSpringSegment>
      </div>
    </div>

    <!-- 展示主容器（CSS Grid 叠层等高占位 + 方向交叉滑入，全 6 端切换 0.0px 高度跳变） -->
    <div
      role="tabpanel"
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 80 })}
      class="site-card site-card-spotlight mt-8 flex items-start p-6 sm:p-8 lg:items-center lg:p-10"
    >
      <div class="stable-stack w-full items-start lg:items-center">
        {#each PLATFORM_TABS as tab (tab.id)}
          <div
            data-active={tab.id === activeTab ? 'true' : 'false'}
            data-slide-dir={tab.id === activeTab ? slideDir : undefined}
            aria-hidden={tab.id !== activeTab ? 'true' : undefined}
            inert={tab.id !== activeTab}
            class="stable-stack-item platform-panel grid w-full grid-cols-1 items-center gap-8 lg:grid-cols-12"
          >
            <!-- 左侧说明 -->
            <div class="lg:col-span-5">
              <div class="flex flex-wrap gap-2">
                {#each tab.specs as spec (spec)}
                  <span
                    class="font-metrology rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-1 text-[11px] text-[var(--ink-secondary)]"
                  >
                    {spec}
                  </span>
                {/each}
              </div>

              <h3 class="mt-4 text-xl font-bold text-[var(--ink)] sm:text-2xl">
                {pickText(tab.title, siteState.locale)}
              </h3>
              <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
                {pickText(tab.subtitle, siteState.locale)}
              </p>

              <ul class="mt-6 space-y-3">
                {#each tab.highlights as point, idx (idx)}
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
              {#if tab.kind === 'macos'}
                <div class="relative sm:pb-6">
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
                      class="block aspect-[1600/1023] h-auto w-full rounded-[13px]"
                    />
                  </div>
                  <!-- 浮现式透明桌面伙伴角标 -->
                  <div
                    class="mt-3 flex items-center gap-3 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5 sm:absolute sm:right-4 sm:bottom-0 sm:mt-0 sm:bg-[var(--surface)] sm:shadow-md"
                  >
                    <img
                      src="./media/macos-mascot-idle.webp"
                      alt={isZh ? '独立透明桌面伙伴窗口截图' : 'Transparent desktop companion window'}
                      width="420"
                      height="420"
                      loading="lazy"
                      decoding="async"
                      class="h-12 w-12 shrink-0 object-contain"
                    />
                    <div class="text-xs">
                      <div class="font-semibold text-[var(--ink)]">
                        {isZh ? '第 3 透明桌面伙伴窗口' : '3rd Transparent Companion Window'}
                      </div>
                      <div class="text-[var(--ink-muted)]">
                        {isZh ? '米娅 / 小晴 / 露娜 · 一键召回' : 'Mia, Haru & Luna · Recall anytime'}
                      </div>
                    </div>
                  </div>
                </div>
              {:else if tab.kind === 'windows'}
                <div class="space-y-3">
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
                      class="block aspect-[1600/1023] h-auto w-full rounded-[13px]"
                    />
                  </div>

                  <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                    <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5">
                      <div class="flex items-center gap-2 font-metrology text-xs font-semibold text-[var(--accent)]">
                        <Monitor size={14} aria-hidden="true" />
                        <span>Windows 10 / 11 x64</span>
                      </div>
                      <h4 class="mt-1.5 text-sm font-semibold text-[var(--ink)]">
                        {isZh ? '精准多声卡设备识别' : 'Accurate Multi-DAC Device Binding'}
                      </h4>
                      <p class="mt-1 text-xs leading-relaxed text-[var(--ink-secondary)]">
                        {isZh
                          ? '精确绑定 MM3A USB 音频端点，搭配托盘快捷浮窗与原生音量键同步，多声卡桌面互不干扰。'
                          : 'Accurately identifies MM3A alongside silent tray popover and native OS volume sync on multi-DAC desks.'}
                      </p>
                    </div>

                    <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5">
                      <div class="flex items-center gap-2 font-metrology text-xs font-semibold text-[var(--safe)]">
                        <Laptop size={14} aria-hidden="true" />
                        <span>Tray & Global Hotkeys</span>
                      </div>
                      <h4 class="mt-1.5 text-sm font-semibold text-[var(--ink)]">
                        {isZh ? '静默托盘驻留与全局热键' : 'Silent Tray & Media Shortcuts'}
                      </h4>
                      <p class="mt-1 text-xs leading-relaxed text-[var(--ink-secondary)]">
                        {isZh
                          ? '点击任务栏托盘图标秒开快捷面板，不打断游戏或宿主软件即可直切输入源与均衡预设。'
                          : 'Pop open the quick console from the system tray without leaving full-screen games or DAWs.'}
                      </p>
                    </div>
                  </div>

                  <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5">
                    <div class="flex flex-wrap items-center justify-between gap-2 text-xs">
                      <span class="inline-flex items-center gap-2 font-semibold text-[var(--ink)]">
                        <ShieldCheck size={15} aria-hidden="true" class="text-[var(--safe)]" />
                        <span>{isZh ? '标准 MSI / NSIS 安装包 · 自动保留本地调音库' : 'Standard MSI / NSIS Installers · Preserves Local Library'}</span>
                      </span>
                      <span class="font-metrology text-[11px] text-[var(--ink-muted)]">
                        {isZh ? 'USB 有线 + 蓝牙' : 'USB DAC + Bluetooth'}
                      </span>
                    </div>
                  </div>
                </div>
              {:else if tab.kind === 'linux'}
                <div class="flex flex-col items-center gap-5 sm:flex-row sm:items-stretch">
                  <div
                    class={[
                      'w-[214px] shrink-0 overflow-hidden rounded-[22px] border border-[var(--border-strong)] p-1.5 shadow-lg',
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

                  <div class="flex min-w-0 flex-1 flex-col justify-between gap-3">
                    <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-4">
                      <div class="font-metrology text-xs font-semibold text-[var(--safe)]">
                        PipeWire / ALSA · BlueZ
                      </div>
                      <h4 class="mt-1.5 text-sm font-semibold text-[var(--ink)]">
                        {isZh ? 'DEB / RPM / AppImage 免 Root 授权' : 'DEB / RPM / AppImage Rootless USB'}
                      </h4>
                      <p class="mt-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
                        {isZh
                          ? '安装包自动配置免 Root USB 权限规则，便携版环境也可在应用内或终端一键授权。'
                          : 'Packages configure rootless USB device rules automatically; portable builds include one-click authorization.'}
                      </p>
                    </div>

                    <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-4">
                      <div class="font-metrology text-xs font-semibold text-[var(--accent)]">
                        Wayland / X11 · mm3a-daemon
                      </div>
                      <h4 class="mt-1.5 text-sm font-semibold text-[var(--ink)]">
                        {isZh ? '原生桌面快捷键与守护进程协作' : 'Desktop Shortcuts & Local Daemon'}
                      </h4>
                      <p class="mt-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
                        {isZh
                          ? '经 mm3a-daemon 复用单硬件连接，GNOME / KDE / Hyprland 快捷键可直接触发切源或调音脚本。'
                          : 'Multiplex hardware ownership via mm3a-daemon so GNOME, KDE, or Hyprland bindings stay conflict-free.'}
                      </p>
                    </div>

                    <div class="overflow-hidden rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface-code)] text-[var(--ink-code)]">
                      <div class="flex items-center justify-between border-b border-white/10 px-4 py-2.5">
                        <span class="font-metrology flex items-center gap-2 text-xs text-slate-300">
                          <Terminal size={13} aria-hidden="true" />
                          <span>{isZh ? 'Linux 免 Root USB 授权命令' : 'Linux rootless USB rule setup'}</span>
                        </span>
                        <SiteTactileButton
                          variant="code"
                          size="sm"
                          onclick={() => copyText('make install-udev', 'udev')}
                        >
                          <span class="stable-inline-stack justify-items-center">
                            <span
                              class="stable-stack-item inline-flex items-center gap-1.5"
                              data-active={copiedUdev ? 'true' : 'false'}
                              aria-hidden={!copiedUdev ? 'true' : undefined}
                            >
                              <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
                              <span>{isZh ? '已复制' : 'Copied'}</span>
                            </span>
                            <span
                              class="stable-stack-item inline-flex items-center gap-1.5"
                              data-active={!copiedUdev ? 'true' : 'false'}
                              aria-hidden={copiedUdev ? 'true' : undefined}
                            >
                              <Copy size={13} aria-hidden="true" />
                              <span>{isZh ? '复制' : 'Copy'}</span>
                            </span>
                          </span>
                        </SiteTactileButton>
                      </div>
                      <pre class="font-metrology m-0 overflow-x-auto p-3.5 text-xs leading-relaxed"><code># {isZh ? '自动写入免 Root USB 权限规则并重载' : 'Install rootless udev permission rules and reload'}
make install-udev</code></pre>
                    </div>
                  </div>
                </div>
              {:else if tab.kind === 'ios'}
                <div class="flex flex-col items-center gap-5 sm:flex-row sm:justify-center sm:gap-7">
                  <div
                    class="w-[238px] shrink-0 rounded-[32px] border border-white/15 bg-[#161a24] p-2 shadow-xl"
                  >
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

                  <div class="flex w-full max-w-[240px] flex-col gap-2">
                    <div class="text-xs font-medium text-[var(--ink-muted)]">
                      {isZh ? '切换页面预览（跟随浅色 / 深色）' : 'Switch iOS views (Light & Dark synced)'}
                    </div>
                    <SiteSpringSegment
                      options={iosOptions}
                      value={iosScreen}
                      onchange={(next) => (iosScreen = next)}
                      role="group"
                      variant="card"
                      layout="stack"
                      radius="var(--r-control)"
                      ariaLabel={isZh ? 'iOS 界面预览切换' : 'iOS preview switcher'}
                      containerClass="w-full gap-1.5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-1.5"
                      itemClass="flex w-full items-center justify-between rounded-[var(--r-control)] px-3.5 py-2.5 text-left text-sm font-medium"
                    >
                      {#snippet item(opt, active)}
                        <span class={['relative z-10', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]']}>
                          {opt.label}
                        </span>
                        <span
                          class={[
                            'font-metrology relative z-10 text-[11px]',
                            active ? 'text-[var(--accent)] font-semibold' : 'text-[var(--ink-muted)]',
                          ]}
                        >
                          {active ? 'LIVE' : 'VIEW'}
                        </span>
                      {/snippet}
                    </SiteSpringSegment>
                  </div>
                </div>
              {:else if tab.kind === 'android'}
                <div class="flex flex-col items-center gap-6 sm:flex-row sm:justify-center">
                  <div
                    class="w-[238px] shrink-0 rounded-[28px] border border-white/15 bg-[#161a24] p-2 shadow-xl"
                  >
                    <img
                      src={androidSrc}
                      alt={isZh ? 'MM3A Studio Android 移动主控台截图' : 'MM3A Studio Android mobile console'}
                      width="720"
                      height="1559"
                      loading="lazy"
                      decoding="async"
                      class="block aspect-[720/1559] h-auto w-full rounded-[21px]"
                    />
                  </div>

                  <div class="w-full max-w-[280px] space-y-3">
                    <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-4">
                      <div class="text-xs font-semibold text-[var(--accent)]">
                        {isZh ? '蓝牙无线控制 · 社区 · AI · 无线升级' : 'Bluetooth · Hub · AI · Wireless OTA'}
                      </div>
                      <p class="mt-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
                        {isZh
                          ? '支持蓝牙无线连接 MM3A 控制参数、无损试听水月雨社区曲线、咨询只读 AI 顾问及无线固件升级（暂不支持 Android USB 有线控制）。'
                          : 'Connect over Bluetooth for device control, lossless MOONDROP Hub presets, read-only AI guidance, and wireless firmware updates (USB wired control is not supported on Android).'}
                      </p>
                    </div>
                    <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-4">
                      <div class="font-metrology text-xs font-semibold text-[var(--safe)]">
                        {isZh ? '现代 Android 系统原生适配' : 'Modern Android Ready'}
                      </div>
                      <p class="mt-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
                        {isZh
                          ? 'ARM64 原生打包，完整适配 Android 10–17 全面屏手势与系统状态栏避让。'
                          : 'Native ARM64 build designed for Android 10–17 Edge-to-Edge displays and system bars.'}
                      </p>
                    </div>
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
                    <SiteTactileButton
                      variant="code"
                      size="sm"
                      onclick={() => copyText(activeCliSnippet, 'cli')}
                    >
                      <span class="stable-inline-stack justify-items-center">
                        <span
                          class="stable-stack-item inline-flex items-center gap-1.5"
                          data-active={copiedCli ? 'true' : 'false'}
                          aria-hidden={!copiedCli ? 'true' : undefined}
                        >
                          <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
                          <span>{isZh ? '已复制命令' : 'Copied'}</span>
                        </span>
                        <span
                          class="stable-stack-item inline-flex items-center gap-1.5"
                          data-active={!copiedCli ? 'true' : 'false'}
                          aria-hidden={copiedCli ? 'true' : undefined}
                        >
                          <Copy size={13} aria-hidden="true" />
                          <span>{isZh ? '复制示例' : 'Copy'}</span>
                        </span>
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
      transform: translate3d(18px, 0, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  @keyframes platform-slide-in-prev {
    from {
      opacity: 0;
      transform: translate3d(-18px, 0, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  .platform-panel[data-active="true"][data-slide-dir="next"] {
    animation: platform-slide-in-next 320ms var(--ease-out) both;
  }

  .platform-panel[data-active="true"][data-slide-dir="prev"] {
    animation: platform-slide-in-prev 320ms var(--ease-out) both;
  }

  @media (prefers-reduced-motion: reduce) {
    .platform-panel[data-active="true"][data-slide-dir="next"],
    .platform-panel[data-active="true"][data-slide-dir="prev"] {
      animation: none;
    }
  }
</style>
