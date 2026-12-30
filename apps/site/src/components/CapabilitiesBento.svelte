<script lang="ts">
import { Cpu, Radio, SlidersHorizontal, Sparkles } from '@lucide/svelte';
import { computeCurvePaths, PEQ_PREVIEW_PRESETS } from '../lib/acoustic-curve';
import { HARDWARE_INPUTS, pickText } from '../lib/site-data';
import { siteState } from '../lib/site-state.svelte';

let activeInputId = $state<'bt' | 'usb' | 'aux' | 'opt' | 'coax'>('usb');
let activePresetId = $state<string>('vdsf');
let miaHappy = $state(false);

let isZh = $derived(siteState.locale === 'zh-CN');
let activeInput = $derived(
  HARDWARE_INPUTS.find((item) => item.id === activeInputId) ?? HARDWARE_INPUTS[1],
);
let activePreset = $derived(
  PEQ_PREVIEW_PRESETS.find((item) => item.id === activePresetId) ?? PEQ_PREVIEW_PRESETS[1],
);

const SVG_W = 420;
const SVG_H = 164;
let curve = $derived(computeCurvePaths(activePreset.bands, SVG_W, SVG_H, 14, 18, 92));
</script>

<section id="features" class="py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="max-w-[680px]">
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
        {isZh ? '为日常桌面监听与深度调音而建' : 'Engineered for daily desk control and deep tuning'}
      </h2>
      <p class="mt-3 text-base text-[var(--ink-secondary)]">
        {#if isZh}
          把旋钮盲切、防削波调音、官方社区预设与低开销桌面陪伴整合进一套统一架构。点击下方交互面板，预览真实硬件工作流。
        {:else}
          Direct hardware switching, anti-clipping parametric EQ, official community presets, and zero-clutter desktop control in one unified architecture.
        {/if}
      </p>
    </div>

    <div class="mt-10 grid grid-cols-1 gap-5 lg:grid-cols-12">
      <!-- Card 1 (7 cols): 60/40 主控台与五路硬件直切 -->
      <article class="site-card flex flex-col justify-between p-6 sm:p-7 lg:col-span-7">
        <div>
          <div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2.5">
              <span
                class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]"
              >
                <Radio size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '60/40 实时主控台与五路硬件切源' : '60/40 Live Console & 5-Input Direct Switch'}
              </h3>
            </div>
            <span
              class="font-metrology rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-1 text-xs text-[var(--ink-secondary)]"
            >
              {activeInput.rate}
            </span>
          </div>

          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              直接按硬件输入编号切源，彻底告别反复按压实体旋钮循环试探；面板指示灯色标与真实采样率徽章同步反馈，同时完整保留 AUX 异或补偿与 2.5 kHz 分频安全边界。
            {:else}
              Jump straight to any of MM3A's five inputs without cycling the rear knob. Real-time WS2812B LED mapping and sample-rate readback stay in sync with crossover-safe L/R channel swap.
            {/if}
          </p>
        </div>

        <!-- 真实五路色标交互切换器 -->
        <div
          class="mt-6 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5"
        >
          <div class="grid grid-cols-2 gap-2 sm:grid-cols-5">
            {#each HARDWARE_INPUTS as item (item.id)}
              <button
                type="button"
                onclick={() => (activeInputId = item.id)}
                aria-pressed={item.id === activeInputId}
                class={[
                  'pressable flex flex-col items-start rounded-[var(--r-control)] border px-3 py-2.5 text-left',
                  item.id === activeInputId
                    ? 'border-[var(--accent)] bg-[var(--surface)] shadow-xs'
                    : 'border-transparent bg-transparent hover:bg-[var(--surface)]',
                ]}
              >
                <span class="flex w-full items-center justify-between gap-1">
                  <span
                    class="inline-block h-2.5 w-2.5 rounded-full"
                    style:background-color={item.ledColor}
                    style:box-shadow={item.ledRingLight ? 'inset 0 0 0 1px rgba(16,19,26,0.28)' : 'none'}
                    aria-hidden="true"
                  ></span>
                  <span class="text-[11px] text-[var(--ink-muted)]">
                    {pickText(item.ledName, siteState.locale)}
                  </span>
                </span>
                <span class="mt-2 text-xs font-semibold text-[var(--ink)]">
                  {pickText(item.name, siteState.locale)}
                </span>
              </button>
            {/each}
          </div>

          <div
            class="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] pt-3 text-xs"
          >
            <div class="flex items-center gap-2 text-[var(--ink)]">
              <span
                class="inline-block h-2 w-2 rounded-full"
                style:background-color={activeInput.ledColor}
                style:box-shadow={activeInput.ledRingLight ? 'inset 0 0 0 1px rgba(16,19,26,0.35)' : 'none'}
                aria-hidden="true"
              ></span>
              <span class="font-medium">{pickText(activeInput.codec, siteState.locale)}</span>
            </div>
            <span class="font-metrology text-[11px] text-[var(--ink-muted)]">
              {pickText(activeInput.channel, siteState.locale)}
            </span>
          </div>
        </div>
      </article>

      <!-- Card 2 (5 cols): 120fps 参数均衡与声学测量 -->
      <article class="site-card flex flex-col justify-between p-6 sm:p-7 lg:col-span-5">
        <div>
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2.5">
              <span
                class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-[var(--warm-soft)] text-[var(--warm)]"
              >
                <SlidersHorizontal size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '120fps 参数均衡与校准' : '120fps Parametric EQ'}
              </h3>
            </div>
            <span class="font-metrology text-xs font-medium text-[var(--ink-muted)]">
              PRE {activePreset.preGainDb.toFixed(1)} dB
            </span>
          </div>

          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              v2-full 原生解锁对称 18 段 PEQ 与 0.05 dB 演播室平衡；内置麦克风房间扫频、AutoEQ 求解与 Equalizer APO / REW 导入导出，调音写段前自动压低余量防爆音。
            {:else}
              Unlocks symmetric 18-band PEQ and 0.05 dB L/R balance on v2-full, with microphone room sweep, AutoEQ solver, Equalizer APO / REW import-export, and anti-pop headroom ducking.
            {/if}
          </p>
        </div>

        <!-- 实时二阶 Biquad 频响曲线演示 -->
        <div class="mt-5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3">
          <svg
            viewBox={`0 0 ${SVG_W} ${SVG_H}`}
            role="img"
            aria-label={isZh ? '交互式参数均衡频响曲线预览' : 'Interactive parametric EQ frequency response preview'}
            class="block h-[148px] w-full overflow-visible"
          >
            <defs>
              <linearGradient id="peq-fill-grad" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.26" />
                <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.01" />
              </linearGradient>
            </defs>
            <!-- 网格基准线 -->
            {#each [24, 54, 82, 110, 140] as gy (gy)}
              <line
                x1="14"
                y1={gy}
                x2={SVG_W - 14}
                y2={gy}
                stroke={gy === 82 ? 'var(--border-strong)' : 'var(--border)'}
                stroke-dasharray={gy === 82 ? '3 3' : undefined}
                stroke-width="1"
              />
            {/each}

            <!-- 频响面积与曲线 -->
            <path d={curve.areaPath} fill="url(#peq-fill-grad)" />
            <path
              d={curve.linePath}
              fill="none"
              stroke="var(--accent)"
              stroke-width="2.25"
              stroke-linecap="round"
              stroke-linejoin="round"
            />

            <!-- 频段控制节点 -->
            {#each curve.nodes as node (node.id)}
              <circle
                cx={node.x}
                cy={node.y}
                r="4.2"
                fill="var(--surface)"
                stroke="var(--accent)"
                stroke-width="2"
              />
            {/each}

            <!-- 对数频率刻度 -->
            <g class="font-metrology" fill="var(--ink-muted)" font-size="9.5">
              <text x="14" y="158">20 Hz</text>
              <text x="108" y="158">100</text>
              <text x="206" y="158">1 kHz</text>
              <text x="304" y="158">5k</text>
              <text x="378" y="158">20k</text>
            </g>
          </svg>

          <div class="mt-2.5 flex flex-wrap gap-1.5">
            {#each PEQ_PREVIEW_PRESETS as preset (preset.id)}
              <button
                type="button"
                onclick={() => (activePresetId = preset.id)}
                aria-pressed={preset.id === activePresetId}
                class={[
                  'pressable rounded-full border px-2.5 py-1 text-xs font-medium',
                  preset.id === activePresetId
                    ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--on-accent)]'
                    : 'border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)]',
                ]}
              >
                {isZh ? preset.labelZh : preset.labelEn}
              </button>
            {/each}
          </div>
          <p class="mt-2 text-xs text-[var(--ink-muted)]">
            {isZh ? activePreset.summaryZh : activePreset.summaryEn}
          </p>
        </div>
      </article>

      <!-- Card 3 (5 cols): MOONDROP 官方社区直连 & AI 只读听感助手 -->
      <article class="site-card flex flex-col justify-between p-6 sm:p-7 lg:col-span-5">
        <div>
          <div class="flex items-center gap-2.5">
            <span
              class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-[var(--safe-soft)] text-[var(--safe)]"
            >
              <Sparkles size={18} aria-hidden="true" />
            </span>
            <h3 class="text-lg font-semibold text-[var(--ink)]">
              {isZh ? '水月雨社区直连与 AI 只读助手' : 'MOONDROP Hub & Read-Only AI'}
            </h3>
          </div>
          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              直接浏览、试听、收藏并一键应用 hub.moondroplab.tech 社区调音与参考频响；支持中国区与国际区账号云同步，并内置多协议只读声学顾问。
            {:else}
              Browse, audition, and apply community PEQ curves directly from hub.moondroplab.tech with CN & Global account sync, plus a strictly read-only acoustic AI advisor.
            {/if}
          </p>
        </div>

        <div class="mt-6 space-y-2.5">
          <div
            class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="font-metrology text-xs font-medium text-[var(--ink)]">
                hub.moondroplab.tech
              </span>
              <span
                class="rounded-full bg-[var(--safe-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--safe)]"
              >
                {isZh ? 'CN / Global 双区' : 'CN & Global Sync'}
              </span>
            </div>
            <p class="mt-1.5 text-xs text-[var(--ink-secondary)]">
              {isZh
                ? '官方参考频响、目标曲线对比、社区预设检索与我的调音云端管理。'
                : 'Official reference FR targets, community search, likes, and cloud preset sync.'}
            </p>
          </div>

          <div
            class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? '多协议只读声学顾问' : 'Multi-Provider Read-Only AI'}
              </span>
              <span
                class="rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)]"
              >
                {isZh ? '严格只读 · 不写硬件' : 'Read-Only Safe'}
              </span>
            </div>
            <p class="mt-1.5 text-xs text-[var(--ink-secondary)]">
              {isZh
                ? '支持自备 OpenAI / Claude / Gemini 兼容端点，结合当前听音场景与频响给出客观调音建议，修改权始终由您确认。'
                : 'Bring your own OpenAI, Claude, or Gemini endpoint for acoustic guidance. Hardware writes always remain under manual user confirmation.'}
            </p>
          </div>
        </div>
      </article>

      <!-- Card 4 (7 cols): 全栈性能 × 正交双层美学与星月·米娅 -->
      <article class="site-card flex flex-col justify-between p-6 sm:p-7 lg:col-span-7">
        <div class="grid grid-cols-1 items-center gap-6 sm:grid-cols-12">
          <div class="sm:col-span-7">
            <div class="flex items-center gap-2.5">
              <span
                class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]"
              >
                <Cpu size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '全栈原生性能与正交双层美学' : 'Native Performance & Orthogonal Craft'}
              </h3>
            </div>

            <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
              {#if isZh}
                Rust Edition 2024 异步底座承载 48 项非阻塞控制指令，主线程零卡顿。界面将「外观明暗 × 双版主题（星月监听 / 樱羽晴空）× 表面材质（液态玻璃 / 经典磨砂 / 纯色）× 动效物理」彻底正交解耦。
              {:else}
                A Rust Edition 2024 async core powers 48 non-blocking commands with zero UI stalls. Light/Dark polarity, dual themes, surface materials (Liquid Glass / Frosted / Solid), and motion physics stay cleanly orthogonal.
              {/if}
            </p>

            <ul class="mt-4 space-y-1.5 text-xs text-[var(--ink-secondary)]">
              <li class="flex items-center gap-2">
                <span class="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" aria-hidden="true"></span>
                <span>
                  {isZh
                    ? '原创声学伙伴「星月·米娅」支持 11 种音频联动姿态与 15 组节日限定剧场'
                    : 'Original mascot Hoshizuki Mia with 11 reactive poses and 15 seasonal scenes'}
                </span>
              </li>
              <li class="flex items-center gap-2">
                <span class="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" aria-hidden="true"></span>
                <span>
                  {isZh
                    ? '支持本地自定义立绘导入与「纯净监听模式」一键隐藏，绝不打扰专业工作'
                    : 'Supports local custom artwork or one-click Pure Monitor Mode for zero distraction'}
                </span>
              </li>
            </ul>
          </div>

          <!-- 原创星月·米娅交互预览卡（100% 原创版权安全资产） -->
          <div class="sm:col-span-5">
            <button
              type="button"
              onclick={() => (miaHappy = !miaHappy)}
              aria-pressed={miaHappy}
              class="pressable group flex w-full flex-col items-center rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-4 text-center"
            >
              <div
                class="relative flex h-36 w-36 items-center justify-center overflow-hidden rounded-2xl bg-[var(--surface)] p-2 shadow-xs"
              >
                <img
                  src={miaHappy ? './media/mia-portrait-happy.webp' : './media/mia-portrait-idle.webp'}
                  alt={isZh ? 'MM3A Studio 原创声学助教星月·米娅立绘' : 'Hoshizuki Mia original acoustic assistant illustration'}
                  width="320"
                  height="320"
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-contain"
                />
              </div>
              <div class="mt-3 text-xs font-semibold text-[var(--ink)]">
                {isZh ? '星月·米娅 · 原创声学伙伴' : 'Hoshizuki Mia · Original Mascot'}
              </div>
              <div class="mt-1 text-[11px] text-[var(--ink-muted)]">
                {#if miaHappy}
                  {isZh ? '“24-bit/96 kHz 已锁定，祝听音愉快”' : '"24-bit/96 kHz locked. Enjoy the session."'}
                {:else}
                  {isZh ? '点击切换监听神态 · 支持纯净模式关闭' : 'Click to preview mood · Toggleable anytime'}
                {/if}
              </div>
            </button>
          </div>
        </div>
      </article>
    </div>
  </div>
</section>
