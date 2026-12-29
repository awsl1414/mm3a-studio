import { i18nStore, type StudioWindowKind } from '../i18n';
import { AutomationStore } from './automation.svelte';
import { DeviceStore } from './device.svelte';
import { LogsStore } from './logs.svelte';
import { OtaStore } from './ota.svelte';
import { ThemeStore } from './theme.svelte';

export { AutomationStore, DeviceStore, i18nStore, LogsStore, OtaStore, ThemeStore };

export const logsStore = new LogsStore();
export const otaStore = new OtaStore();
export const automationStore = new AutomationStore();

export const themeStore = new ThemeStore({
  logs: logsStore,
  i18n: i18nStore,
  onNotice: (notice) => deviceStore.notify(notice),
});

i18nStore.setLocaleChangeHandler((next) => {
  themeStore.setLocale(next);
});

let skipInitialPreviewSync = false;

export const deviceStore = new DeviceStore({
  logs: logsStore,
  onPreferencesSynced: (prefs) => {
    if (skipInitialPreviewSync) {
      return;
    }
    themeStore.applyPreferences(prefs);
  },
  onOtaStatusSynced: (ota) => {
    otaStore.syncOtaStatus(ota);
  },
});

/**
 * 在 `App.svelte` / `TrayApp.svelte` 的 `onMount` 中统一启动（杜绝在 `$effect` 中因主题/语言变化反复重连）。
 *
 * 偏好优先级策略：
 * - 原生 Tauri 宿主：磁盘 `preferences.json` 为绝对真相源，首帧先从 `localStorage` 防闪烁绘制，随后以宿主快照覆盖同步；
 * - 浏览器 Dev 预览模式（无磁盘宿主）：若 `localStorage` 已有用户偏好，启动后回灌至 `MockStudioTransport` 保持刷新不丢失。
 */
export async function mountStudioStores(windowKind: StudioWindowKind = 'main'): Promise<void> {
  const hasStoredPrefs = themeStore.hasStoredVisualPreferences();
  themeStore.hydrateFromStorage(windowKind);

  const isNativePreviewOverride = hasStoredPrefs;
  skipInitialPreviewSync = isNativePreviewOverride;
  const transport = await deviceStore.init();
  skipInitialPreviewSync = false;

  if (transport) {
    await themeStore.attachTransport(transport);
    if (transport.isPreview && hasStoredPrefs) {
      await themeStore.persistPreferencesToHost();
    } else {
      themeStore.applyPreferences(deviceStore.snapshot.preferences);
    }
    if (import.meta.env.DEV && transport.isPreview) {
      const { DEV_MOCK_DEBUG_LOGS } = await import('../defaults');
      logsStore.seed(DEV_MOCK_DEBUG_LOGS);
    }
  }
}

export function unmountStudioStores(): void {
  deviceStore.destroy();
  themeStore.destroy();
  otaStore.destroy();
}
