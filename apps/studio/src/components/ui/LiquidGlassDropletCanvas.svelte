<script module lang="ts">
export type {
  DropletCanvasFrame,
  DropletTelemetrySnapshot,
} from '../../lib/liquid-glass';
</script>

<script lang="ts">
import { untrack } from 'svelte';
import {
  type DropletCanvasFrame,
  DropletCanvasLifecycle,
  type DropletTelemetrySnapshot,
  type LensMode,
  type OpticalEngineKind,
} from '../../lib/liquid-glass';
import type { DropletMotionProfile } from '../../lib/spring-physics';
import { glassStore, themeStore } from '../../lib/stores';
import { useViewActive, useViewI18n } from '../../lib/view-active-context';

interface Props {
  trackEl: HTMLElement | null;
  buttonEls: ReadonlyArray<HTMLButtonElement | null>;
  variant: DropletMotionProfile;
  orientation: 'horizontal' | 'vertical';
  bare?: boolean;
  pinned?: boolean;
  enabled: boolean;
  accentColor: string;
  slotName?: string;
  sceneVersion?: string;
  lensMode?: LensMode;
  onEngineChange?: (engine: OpticalEngineKind) => void;
  onTelemetry?: (telemetry: DropletTelemetrySnapshot) => void;
}

let {
  trackEl,
  buttonEls,
  variant,
  orientation,
  bare = false,
  pinned,
  enabled,
  accentColor,
  slotName,
  sceneVersion = '',
  lensMode = 'lens',
  onEngineChange,
  onTelemetry,
}: Props = $props();

const isViewActive = useViewActive();
const viewI18n = useViewI18n();
let viewActive = $derived(isViewActive());

const lifecycle = new DropletCanvasLifecycle({
  getTrackEl: () => trackEl,
  getButtonEls: () => buttonEls,
  getVariant: () => variant,
  getOrientation: () => orientation,
  getBare: () => bare,
  getPinned: () => pinned,
  getEnabled: () => enabled,
  getAccentColor: () => accentColor,
  getSlotName: () => slotName,
  getLensMode: () => lensMode,
  getIntensity: () => glassStore.intensity,
  isViewActive: () => viewActive,
  onEngineChange: (next) => onEngineChange?.(next),
  onTelemetry: (telemetry) => onTelemetry?.(telemetry),
});

export function invalidateScene(): void {
  lifecycle.invalidateScene();
}

export function prepareForInteraction(): OpticalEngineKind {
  return lifecycle.prepareForInteraction();
}

export function renderFrame(frame: DropletCanvasFrame): OpticalEngineKind {
  return lifecycle.renderFrame(frame);
}

export function hideAndSettle(): void {
  lifecycle.hideAndSettle();
}

$effect(() => {
  const track = trackEl;
  let cleanup = () => {};
  untrack(() => {
    cleanup = lifecycle.bindTrack(track);
  });
  return () => cleanup();
});

$effect(() => {
  const _pinned = pinned;
  const _variant = variant;
  const _slotName = slotName;
  const _enabled = enabled;
  const _active = viewActive;
  void _pinned;
  void _variant;
  void _slotName;
  void _enabled;
  void _active;
  untrack(() => {
    lifecycle.syncPinned();
  });
});

$effect(() => {
  const nextSceneKey = `${themeStore.activeThemeId}|${themeStore.theme}|${themeStore.resolvedScheme}|${viewI18n.locale}|${glassStore.mode}|${accentColor}|${sceneVersion}`;
  const _enabled = enabled;
  const _track = trackEl;
  const _active = viewActive;
  void _enabled;
  void _track;
  void _active;
  untrack(() => {
    lifecycle.syncSceneInvalidation(nextSceneKey);
  });
});
</script>
