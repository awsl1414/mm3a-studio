<script lang="ts">
import {
  ArrowDownLeft,
  Coffee,
  Footprints,
  Headphones,
  LayoutDashboard,
  PanelTop,
  Sparkles,
  Volume2,
  VolumeX,
} from '@lucide/svelte';
import { onMount, tick } from 'svelte';
import MascotCharacter from './components/mascot/MascotCharacter.svelte';
import {
  MASCOT_STAGE_HEIGHT,
  MASCOT_STAGE_WIDTH,
  MascotPetController,
} from './lib/controllers/mascot-pet-controller.svelte';
import { deviceStore, mascotStore, themeStore } from './lib/stores';

const pet = new MascotPetController();

onMount(() => pet.mount());

$effect(() => {
  pet.syncSnapshotReaction(deviceStore.snapshot, pet.stageVisible, mascotStore.audioReactive);
});

$effect(() => {
  pet.syncVuTelemetry(
    deviceStore.snapshot,
    deviceStore.vuTelemetry,
    pet.stageVisible,
    mascotStore.audioReactive,
  );
});

$effect(() => {
  // 监听气泡、菜单以及停靠状态/姿态/停靠边变化，仅在可见态按帧合并刷新透明穿透命中区
  void pet.bubbleText;
  void pet.menuOpen;
  void pet.machine.state;
  void pet.machine.pose;
  void pet.machine.dockEdge;
  if (!pet.stageVisible) return;
  void tick().then(() => pet.scheduleHitRegionsReport());
});

$effect(() => {
  // 同步宿主推进的最新逻辑坐标（浮窗跟随/尾沿补齐/650ms 复位），杜绝拖拽或漫步瞬移回旧坐标
  pet.syncHostWindowPosition(mascotStore.desktopState.logicalX, mascotStore.desktopState.logicalY);
});

$effect(() => pet.syncVisibilityLoop(pet.stageVisible));

$effect(() => {
  pet.syncPersonaPredecode(mascotStore.persona, mascotStore.customAvatar, pet.stageVisible);
});
let dockOverlayInsetClass = $derived(
  pet.machine.dockEdge === 'left_peek'
    ? 'left-1.5 right-[80px]'
    : pet.machine.dockEdge === 'right_peek'
      ? 'left-[80px] right-1.5'
      : 'left-3 right-3',
);
</script>

<!-- 260×280 纯透明独立桌面桌宠舞台：上方预留 88px 玻璃对话气泡，底部居中 184×184 角色舞台 -->
<div
  bind:this={pet.stageEl}
  data-testid="desktop-mascot-stage"
  class="relative h-[280px] w-[260px] overflow-hidden bg-transparent select-none"
  style={`opacity:${mascotStore.floatingOpacity};`}
>
  <!-- 音频律动音符、星光与热可可爱心粒子 Canvas（空闲自动停止 RAF，0% CPU） -->
  <canvas
    bind:this={pet.canvasEl}
    width={MASCOT_STAGE_WIDTH}
    height={MASCOT_STAGE_HEIGHT}
    class="pointer-events-none absolute inset-0 z-20 h-full w-full"
    aria-hidden="true"
  ></canvas>

  <!-- 顶部克制玻璃对话气泡 -->
  {#if pet.bubbleText && !pet.menuOpen}
    <div
      bind:this={pet.bubbleHitEl}
      data-mascot-hit="bubble"
      role="status"
      class={`pet-glass-bubble absolute top-2 z-30 rounded-[var(--studio-radius-inner)] px-3 py-2 text-[11px] leading-snug text-studio-ink ${dockOverlayInsetClass}`}
    >
      <div class="flex items-center justify-between gap-1.5">
        <span class="inline-flex min-w-0 items-center gap-1 text-[10px] font-semibold text-accent-cyan">
          <Sparkles class="h-3 w-3 shrink-0" />
          <span class="truncate">{pet.displayName}</span>
        </span>
        {#if deviceStore.isOnline}
          <span class="shrink-0 font-mono text-[9px] text-studio-subtle tabular-nums">
            {deviceStore.snapshot.muted
              ? pet.mascotCopy.expressions.muted.chip
              : `${deviceStore.snapshot.masterVolume}/${deviceStore.snapshot.masterVolumeMax}`}
          </span>
        {/if}
      </div>
      <p class="mt-1 line-clamp-2 text-[11px] text-studio-muted">{pet.bubbleText}</p>
    </div>
  {/if}

  <!-- 右键精致毛玻璃快捷菜单（高可读高密度，完全落于 260×280 舞台内零溢出） -->
  {#if pet.menuOpen}
    <div
      bind:this={pet.menuHitEl}
      data-mascot-hit="menu"
      role="menu"
      aria-label={pet.petCopy.menuAriaLabel}
      class={`pet-context-menu absolute top-2 z-40 rounded-[var(--studio-radius-inner)] p-1.5 text-[11px] font-medium text-studio-ink ${dockOverlayInsetClass}`}
    >
      <!-- 趣味二次元双列互动胶囊（递热可可 / 贴耳试听） -->
      <div class="mb-1 grid grid-cols-2 gap-1">
        <button
          type="button"
          role="menuitem"
          disabled={pet.otaActive}
          aria-label={pet.storyCopy.interactions.menuOfferCocoaAria}
          onclick={() => pet.triggerFunInteraction('hot_cocoa')}
          class="pet-menu-item pet-menu-item-fun flex items-center justify-center gap-1 rounded-[var(--studio-radius-control)] px-2 py-1 text-[10.5px] font-semibold text-accent-amber disabled:cursor-not-allowed disabled:text-studio-disabled"
        >
          <Coffee class="h-3 w-3 shrink-0" />
          <span class="truncate">{pet.storyCopy.interactions.menuOfferCocoa}</span>
        </button>

        <button
          type="button"
          role="menuitem"
          disabled={pet.otaActive}
          aria-label={pet.storyCopy.interactions.menuEarListenAria}
          onclick={() => pet.triggerFunInteraction('ear_listen')}
          class="pet-menu-item pet-menu-item-fun flex items-center justify-center gap-1 rounded-[var(--studio-radius-control)] px-2 py-1 text-[10.5px] font-semibold text-accent-cyan disabled:cursor-not-allowed disabled:text-studio-disabled"
        >
          <Headphones class="h-3 w-3 shrink-0" />
          <span class="truncate">{pet.storyCopy.interactions.menuEarListen}</span>
        </button>
      </div>

      <button
        type="button"
        role="menuitem"
        onclick={pet.triggerPatHead}
        class="pet-menu-item flex w-full items-center gap-2 rounded-[var(--studio-radius-control)] px-2.5 py-1 text-left"
      >
        <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
        <span>{pet.petCopy.menuPatHead}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={!deviceStore.canControlMasterVolume || pet.otaActive}
        title={deviceStore.canControlMasterVolume
          ? undefined
          : pet.mascotCopy.bubble.muteUnavailableTooltip}
        onclick={pet.handleToggleMuteFromMenu}
        class="pet-menu-item flex w-full items-center gap-2 rounded-[var(--studio-radius-control)] px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        {#if deviceStore.snapshot.muted}
          <Volume2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" />
          <span>{pet.petCopy.menuUnmute}</span>
        {:else}
          <VolumeX class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
          <span>{pet.petCopy.menuMute}</span>
        {/if}
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={pet.otaActive}
        onclick={pet.handleTogglePopoverFromMenu}
        class="pet-menu-item flex w-full items-center gap-2 rounded-[var(--studio-radius-control)] px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        <PanelTop class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
        <span>{pet.petCopy.menuTogglePopover}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        disabled={pet.otaActive}
        onclick={pet.handleToggleRoamingFromMenu}
        class="pet-menu-item flex w-full items-center gap-2 rounded-[var(--studio-radius-control)] px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        <Footprints class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
        <span>{mascotStore.desktopRoaming ? pet.petCopy.menuRoamingOn : pet.petCopy.menuRoamingOff}</span>
      </button>

      <div class="my-1 border-t border-studio-border/80"></div>

      <button
        type="button"
        role="menuitem"
        disabled={pet.otaActive}
        onclick={pet.handleOpenConsoleFromMenu}
        class="pet-menu-item flex w-full items-center gap-2 rounded-[var(--studio-radius-control)] px-2.5 py-1 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
      >
        <LayoutDashboard class="h-3.5 w-3.5 shrink-0 text-studio-muted" />
        <span>{pet.petCopy.menuOpenConsole}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onclick={pet.handleRecallHomeFromMenu}
        class="pet-menu-item pet-menu-item-accent flex w-full items-center gap-2 rounded-[var(--studio-radius-control)] px-2.5 py-1 text-left font-semibold text-accent-cyan"
      >
        <ArrowDownLeft class="h-3.5 w-3.5 shrink-0" />
        <span>{pet.petCopy.menuRecallHome}</span>
      </button>
    </div>
  {/if}

  <!-- 底部居中 1:1 二次元角色交互区（定位层与动画层分离，严守零双重变换与零裁切溢出） -->
  <button
    bind:this={pet.charHitEl}
    data-mascot-hit="character"
    type="button"
    aria-label={pet.petCopy.stageAriaLabel}
    onpointerdown={pet.handleCharacterPointerDown}
    onpointermove={pet.handleCharacterPointerMove}
    onpointerup={(e) => void pet.handleCharacterPointerUp(e)}
    onpointercancel={pet.handleCharacterPointerCancel}
    onpointerleave={pet.handleCharacterPointerLeave}
    oncontextmenu={pet.handleContextMenu}
    class={`absolute bottom-1 left-1/2 z-10 flex h-[184px] w-[184px] -translate-x-1/2 items-center justify-center bg-transparent p-0 focus-visible:outline-none ${
      pet.machine.state === 'dragging' ? 'cursor-grabbing' : 'cursor-grab'
    }`}
  >
    <!-- 着陆 / 回巢瞬间的脚底星月传送光环与 4 颗矢量星芒音符 -->
    {#if (pet.landingPortalActive || pet.isReturningHome) && !pet.reducedMotion}
      <svg
        viewBox="0 0 184 184"
        class={[
          'pointer-events-none absolute inset-0 z-20 h-full w-full overflow-visible',
          pet.isReturningHome ? 'pet-portal-gather' : 'pet-portal-land',
        ]}
        aria-hidden="true"
      >
        <ellipse
          cx="92"
          cy="166"
          rx="66"
          ry="15"
          fill="none"
          stroke={pet.activeLedHex}
          stroke-width="2.2"
          stroke-dasharray="9 5"
        />
        <ellipse
          cx="92"
          cy="166"
          rx="42"
          ry="9"
          fill="none"
          stroke="var(--color-accent-amber)"
          stroke-width="1.5"
          opacity="0.92"
        />
        <polygon
          points="32,126 35,132 41,135 35,138 32,144 29,138 23,135 29,132"
          fill="var(--color-accent-cyan)"
        />
        <polygon
          points="152,118 154.5,123.5 160,126 154.5,128.5 152,134 149.5,128.5 144,126 149.5,123.5"
          fill="var(--color-accent-amber)"
        />
        <text x="44" y="106" fill={pet.activeLedHex} font-size="14" font-weight="700">♪</text>
        <text x="132" y="102" fill="var(--color-accent-rose)" font-size="13" font-weight="700">♫</text>
      </svg>
    {/if}

    <!-- 跃出入场层（与定位层、着陆 Q 弹层解耦：严禁 scale(0)，仅变换 transform/opacity） -->
    <div
      data-mascot-entrance={pet.entranceStage}
      class={['pet-entrance-layer relative h-full w-full', `pet-entrance-${pet.entranceStage}`]}
    >
      <!-- 角色物理演出层（着陆 Q 弹 / 回巢轻蹲起跳 / 双击星光小跳跃） -->
      <div
        class={[
          'pet-stage-fx relative h-full w-full',
          pet.stageVisible && !pet.reducedMotion && pet.landingPortalActive && 'pet-landing-jelly',
          pet.stageVisible && !pet.reducedMotion && pet.isReturningHome && 'pet-return-leap',
          pet.stageVisible && !pet.reducedMotion && pet.machine.sparkleHopActive && 'pet-sparkle-hop',
        ]}
      >
        <MascotCharacter
          variant="pet"
          persona={mascotStore.persona}
          expression={pet.expression}
          pose={pet.machine.pose}
          facing={pet.machine.facing}
          theme={themeStore.theme}
          ledColorHex={pet.activeLedHex}
          customAvatar={mascotStore.customAvatar}
          vuLevel={pet.liveVuLevel}
          audioReactive={mascotStore.audioReactive}
          tapped={mascotStore.tapActive}
          gazeX={pet.gazeX}
          gazeY={pet.gazeY}
          dragTiltDeg={pet.machine.dragTiltDeg}
          reducedMotion={pet.reducedMotion}
          paused={!pet.stageVisible}
          isNightSleep={pet.machine.isNightSleep}
          ariaLabel={pet.displayName}
          class="h-full w-full"
        />
      </div>
    </div>
  </button>
</div>

<style>
  .pet-entrance-layer {
    transform-origin: 50% 92%;
  }

  .pet-entrance-hidden,
  .pet-entrance-armed {
    opacity: 0;
    transform: translateY(18px) scale(0.86);
    transition: none;
  }

  .pet-entrance-entering {
    opacity: 1;
    transform: translateY(0) scale(1);
    transition:
      transform 340ms cubic-bezier(0.22, 1.28, 0.36, 1),
      opacity 220ms cubic-bezier(0.23, 1, 0.32, 1);
  }

  .pet-entrance-visible {
    opacity: 1;
    transform: translateY(0) scale(1);
  }

  .pet-stage-fx {
    transform-origin: 50% 92%;
  }

  .pet-landing-jelly {
    animation: pet-stage-land-jelly 440ms cubic-bezier(0.22, 1.45, 0.36, 1);
  }

  .pet-return-leap {
    animation: pet-stage-return-leap 340ms cubic-bezier(0.4, 0, 0.2, 1) forwards;
  }

  .pet-sparkle-hop {
    animation: pet-stage-sparkle-hop 540ms cubic-bezier(0.22, 1.35, 0.36, 1) 2;
  }

  .pet-portal-land {
    transform-origin: 50% 90%;
    animation: pet-portal-ring-fade 560ms ease-out forwards;
  }

  .pet-portal-gather {
    transform-origin: 50% 90%;
    animation: pet-portal-ring-gather 340ms ease-in forwards;
  }

  .pet-glass-bubble {
    border: 1px solid color-mix(in oklab, var(--color-accent-cyan) 44%, var(--color-studio-border));
    background-color: color-mix(in oklab, var(--color-studio-surface) 93%, var(--color-studio-bg));
    -webkit-backdrop-filter: blur(20px) saturate(155%);
    backdrop-filter: blur(20px) saturate(155%);
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 22%, transparent),
      0 12px 26px -10px color-mix(in oklab, #02040a 62%, transparent);
  }

  .pet-context-menu {
    border: 1px solid color-mix(in oklab, var(--color-studio-border) 86%, #ffffff 14%);
    background-color: color-mix(in oklab, var(--color-studio-surface) 94%, var(--color-studio-bg));
    -webkit-backdrop-filter: blur(22px) saturate(165%);
    backdrop-filter: blur(22px) saturate(165%);
    box-shadow:
      inset 0 1px 0 0 color-mix(in oklab, #ffffff 24%, transparent),
      inset 0 -1px 0 0 color-mix(in oklab, var(--color-studio-border-soft) 70%, transparent),
      0 18px 36px -10px color-mix(in oklab, #02040a 72%, transparent),
      0 4px 12px -4px color-mix(in oklab, #02040a 42%, transparent);
  }

  .pet-menu-item {
    transition:
      background-color 140ms ease,
      transform 140ms cubic-bezier(0.22, 1, 0.36, 1),
      color 140ms ease;
  }

  .pet-menu-item:hover:not(:disabled) {
    background-color: color-mix(in oklab, var(--color-studio-elevated) 84%, transparent);
  }

  @media (hover: hover) and (pointer: fine) {
    .pet-menu-item:hover:not(:disabled) {
      transform: translateX(1.5px);
    }
  }

  .pet-menu-item:active:not(:disabled) {
    transform: scale(0.985);
  }

  .pet-menu-item-fun {
    background-color: color-mix(in oklab, var(--color-studio-panel) 80%, transparent);
    border: 1px solid color-mix(in oklab, var(--color-studio-border) 75%, transparent);
  }

  .pet-menu-item-fun:hover:not(:disabled) {
    background-color: color-mix(in oklab, var(--color-studio-elevated) 92%, transparent);
  }

  .pet-menu-item-accent {
    background-color: color-mix(in oklab, var(--color-accent-cyan) 12%, transparent);
  }

  .pet-menu-item-accent:hover:not(:disabled) {
    background-color: color-mix(in oklab, var(--color-accent-cyan) 22%, transparent);
  }

  @keyframes pet-stage-land-jelly {
    0% {
      transform: translateY(-10px) scaleX(0.93) scaleY(1.08);
    }
    38% {
      transform: translateY(2px) scaleX(1.09) scaleY(0.89);
    }
    70% {
      transform: translateY(-3px) scaleX(0.97) scaleY(1.03);
    }
    100% {
      transform: translateY(0) scaleX(1) scaleY(1);
    }
  }

  @keyframes pet-stage-return-leap {
    0% {
      transform: translateY(0) scaleX(1) scaleY(1);
      opacity: 1;
    }
    32% {
      transform: translateY(4px) scaleX(1.08) scaleY(0.9);
      opacity: 1;
    }
    100% {
      transform: translateY(-16px) scaleX(0.9) scaleY(1.06);
      opacity: 0.85;
    }
  }

  @keyframes pet-stage-sparkle-hop {
    0%,
    100% {
      transform: translateY(0) scaleX(1) scaleY(1) rotate(0deg);
    }
    24% {
      transform: translateY(3px) scaleX(1.06) scaleY(0.92) rotate(-2deg);
    }
    54% {
      transform: translateY(-14px) scaleX(0.96) scaleY(1.05) rotate(3deg);
    }
    82% {
      transform: translateY(1px) scaleX(1.04) scaleY(0.96) rotate(-1deg);
    }
  }

  @keyframes pet-portal-ring-fade {
    0% {
      transform: scale(0.75);
      opacity: 0.95;
    }
    50% {
      transform: scale(1.08);
      opacity: 0.82;
    }
    100% {
      transform: scale(1.24);
      opacity: 0;
    }
  }

  @keyframes pet-portal-ring-gather {
    0% {
      transform: scale(1.18);
      opacity: 0.2;
    }
    55% {
      transform: scale(0.95);
      opacity: 0.95;
    }
    100% {
      transform: scale(0.55);
      opacity: 0.1;
    }
  }

  :global(:root[data-motion-style='minimal']) .pet-entrance-hidden,
  :global(:root[data-motion-style='minimal']) .pet-entrance-armed {
    opacity: 0;
    transform: none;
    transition: none;
  }

  :global(:root[data-motion-style='minimal']) .pet-entrance-entering {
    opacity: 1;
    transform: none;
    transition: opacity 180ms cubic-bezier(0.23, 1, 0.32, 1);
  }

  :global(:root[data-motion-style='minimal']) .pet-entrance-visible {
    opacity: 1;
    transform: none;
  }

  :global(:root[data-motion-style='minimal']) .pet-landing-jelly,
  :global(:root[data-motion-style='minimal']) .pet-return-leap,
  :global(:root[data-motion-style='minimal']) .pet-sparkle-hop,
  :global(:root[data-motion-style='minimal']) .pet-portal-land,
  :global(:root[data-motion-style='minimal']) .pet-portal-gather {
    animation: none;
  }
</style>
