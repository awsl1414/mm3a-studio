import { i18nStore, type StudioWindowKind } from '../i18n';
import { OnboardingStore } from '../onboarding/store.svelte';
import { normalizeCommandError } from '../transport';
import { AiStore, aiStore } from './ai.svelte';
import { AmbientStore } from './ambient.svelte';
import { AutomationStore } from './automation.svelte';
import { CommunityStore } from './community.svelte';
import { DebugStore } from './debug.svelte';
import { DeviceStore } from './device.svelte';
import { EqWorkbenchStore } from './eq-workbench.svelte';
import { GlassStore } from './glass.svelte';
import { LinuxUsbStore } from './linux-usb.svelte';
import { LogsStore } from './logs.svelte';
import { MascotStore } from './mascot.svelte';
import {
  BUILTIN_MOTION_STYLE_IDS,
  type BuiltinMotionStyleId,
  DEFAULT_MOTION_STYLE_ID,
  type KineticMotionSpec,
  MotionStore,
  type MotionStyleId,
  motionStore,
} from './motion.svelte';
import { NotificationsStore } from './notifications.svelte';
import { buildOtaLinkKey, OtaStore } from './ota.svelte';
import { QuickPeqStore } from './quick-peq.svelte';
import { StorageBackupStore } from './storage-backup.svelte';
import { ThemeStore } from './theme.svelte';
import { ToastStore } from './toast.svelte';
import { AppUpdaterStore, type AppUpdateStatus } from './updater.svelte';

export {
  AiStore,
  AmbientStore,
  AppUpdaterStore,
  type AppUpdateStatus,
  AutomationStore,
  aiStore,
  BUILTIN_MOTION_STYLE_IDS,
  type BuiltinMotionStyleId,
  buildOtaLinkKey,
  CommunityStore,
  DEFAULT_MOTION_STYLE_ID,
  DebugStore,
  DeviceStore,
  EqWorkbenchStore,
  GlassStore,
  i18nStore,
  type KineticMotionSpec,
  LinuxUsbStore,
  LogsStore,
  MascotStore,
  MotionStore,
  type MotionStyleId,
  motionStore,
  NotificationsStore,
  OnboardingStore,
  OtaStore,
  QuickPeqStore,
  StorageBackupStore,
  ThemeStore,
  ToastStore,
};

export const logsStore = new LogsStore();
export const toastStore = new ToastStore();
export const otaStore = new OtaStore({
  getSourceTrack: () =>
    deviceStore.snapshot.connected ? deviceStore.snapshot.firmwareTrack : null,
  getLinkKey: () => buildOtaLinkKey(deviceStore.snapshot, deviceStore.isPreviewMode),
  getIsMobile: () => deviceStore.extendedPlatform.isMobile,
});
export const storageBackupStore = new StorageBackupStore();
export const notificationsStore = new NotificationsStore();
export const onboardingStore = new OnboardingStore({
  logs: logsStore,
  isOtaLocked: () => otaStore.isOtaLocked || deviceStore.isOtaLocked,
});
export const updaterStore = new AppUpdaterStore({
  isOtaInProgress: () => otaStore.isOtaLocked,
  onPreferencesSynced: (prefs) => {
    themeStore.appUpdate = { ...prefs };
  },
  onLog: (level, scope, message) => logsStore.push(level, scope, message),
});

export const communityStore = new CommunityStore({
  logs: logsStore,
  onNotice: (notice) => deviceStore.notify(notice),
  getDefaultPeqPayload: () => ({
    bands: deviceStore.snapshot.peqBands,
    preGainDb: deviceStore.snapshot.preGainDb,
  }),
  getSampleRateHz: () => deviceStore.snapshot.stream.sampleRateHz,
  getMaxPeqBands: () => deviceStore.snapshot.capabilities.max_peq_bands,
  shouldPersistPeqProfile: () =>
    deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent',
  applyPeqBandsToDevice: (bands, preGainDb, persist, title, presetId) =>
    deviceStore.applyRemoteCommunityPeqBands(bands, preGainDb, persist, title, presetId),
});

export const debugStore = new DebugStore({
  logs: logsStore,
  isOtaLocked: () => deviceStore.isOtaLocked || otaStore.isOtaLocked,
  canWriteI2c: () => deviceStore.canUseUsbDebug && !otaStore.isOtaLocked,
  onError: (err) => deviceStore.reportError(err),
  onSuccessClearError: () => deviceStore.clearError(),
  onNotice: (notice) => deviceStore.notify(notice),
});

export const linuxUsbStore = new LinuxUsbStore({
  logs: logsStore,
  isLinuxOs: () => deviceStore.extendedPlatform.os === 'linux',
  onError: (err) => deviceStore.reportError(err),
  onNotice: (notice) => deviceStore.notify(notice),
  onAuthorized: async () => {
    deviceStore.clearError();
    await deviceStore.refreshSnapshot();
  },
});

export const quickPeqStore = new QuickPeqStore({
  logs: logsStore,
  getHardwareBandLimit: () => deviceStore.snapshot.capabilities.max_peq_bands,
  canWritePeqHardware: () => deviceStore.canWritePeqHardware,
  getSampleRateHz: () => deviceStore.snapshot.stream.sampleRateHz,
  getPersistMode: () => deviceStore.getSwitchPersistenceMode('peq_profile'),
  applyPeqBands: (bands, preGainDb, persist) =>
    deviceStore.applyPeqBands(bands, preGainDb, persist),
  onNotice: (notice) => deviceStore.notify(notice),
});
export const automationStore = new AutomationStore({
  onError: (err) => {
    deviceStore.reportError(err);
    logsStore.push('WARN', 'AUTOMATION', `${err.code}: ${err.message}`);
  },
  onNotice: (notice) => deviceStore.notify(notice),
});

export const themeStore = new ThemeStore({
  logs: logsStore,
  i18n: i18nStore,
  useHostSystemColorScheme: () =>
    !__MM3A_MOBILE_BUILD__ && deviceStore.extendedPlatform.formFactor !== 'mobile',
  onNotice: (notice) => deviceStore.notify(notice),
  onSecretQuote: (index) => toastStore.pushSecretQuote(index),
  onThemeApplied: (immediate, source) => {
    glassStore.notifyThemeChanged(immediate, source);
    if (source === 'local') {
      onboardingStore.markAppearanceCustomized();
    }
  },
  onGlassPreferencesSynced: (mode, intensity) => glassStore.applyFromPreferences(mode, intensity),
  onKonamiUnlocked: () => ambientStore.triggerCelebrationBurst(undefined, undefined, 'overdrive'),
  onSecretKeyword: (keyword) => ambientStore.handleSecretKeyword(keyword),
});

export const glassStore = new GlassStore({
  logs: logsStore,
  onNotice: (notice) => deviceStore.notify(notice),
  onPreferencesChanged: (mode, intensity) => themeStore.setGlassPreferences(mode, intensity),
  getThemeContext: () => {
    const palette = themeStore.getActivePalette();
    return {
      colorScheme: palette.scheme,
      tintHex: palette.tokens.bg,
      followSystem: themeStore.appearanceMode === 'system',
    };
  },
});

export const mascotStore = new MascotStore({
  themeStore,
});

export const ambientStore = new AmbientStore({
  themeStore,
  logs: logsStore,
  onDropOpened: ({ festivalId, openedDropCount }) => {
    const eggs = i18nStore.m.easterEggs;
    const surpriseText =
      festivalId === 'christmas' && openedDropCount > 1
        ? eggs.giftDrop.surprises[(openedDropCount - 2) % eggs.giftDrop.surprises.length]
        : eggs.festivals[festivalId].dropSurprise;
    toastStore.push({
      tone: 'quote',
      content: { kind: 'raw', text: surpriseText },
      dedupeKey: 'easter-egg:festival-drop',
    });
    mascotStore.triggerTapReaction();
  },
  onSecretKeyword: (keyword) => {
    const eggs = i18nStore.m.easterEggs;
    const text = keyword === 'gift' ? eggs.giftDrop.showerStarted : eggs.secretKeywords[keyword];
    toastStore.push({
      tone: 'quote',
      content: { kind: 'raw', text },
      dedupeKey: 'easter-egg:secret-keyword',
    });
    mascotStore.triggerTapReaction();
  },
});

i18nStore.setLocaleChangeHandler((next) => {
  themeStore.setLocale(next);
});

let skipInitialPreviewSync = false;
let mountGeneration = 0;
let devHarnessCleanup: (() => void) | null = null;
let lastSyncedEqPreset: string | null = null;

export const deviceStore = new DeviceStore({
  logs: logsStore,
  toast: toastStore,
  community: communityStore,
  debug: debugStore,
  linuxUsb: linuxUsbStore,
  isExternalOtaLocked: () => otaStore.isOtaLocked,
  onPreferencesSynced: (prefs) => {
    if (skipInitialPreviewSync && deviceStore.isPreviewMode) {
      return;
    }
    themeStore.applyPreferences(prefs, { source: 'snapshot' });
    updaterStore.applyPreferencesFromHost(prefs.appUpdate);
  },
  onOtaStatusSynced: (ota) => {
    otaStore.syncOtaStatus(ota);
    onboardingStore.syncOtaLocked(otaStore.isOtaLocked);
  },
  onSnapshotSynced: (snap) => {
    otaStore.syncDeviceLinkState(buildOtaLinkKey(snap, deviceStore.isPreviewMode));
    const presetChangedToBuiltin =
      deviceStore.isPreviewMode &&
      lastSyncedEqPreset !== null &&
      lastSyncedEqPreset !== snap.eqPreset &&
      snap.eqPreset !== 'CustomPeq';
    lastSyncedEqPreset = snap.eqPreset;
    eqWorkbenchStore.syncFromDevice(snap.peqBands, snap.preGainDb, presetChangedToBuiltin);
    quickPeqStore.syncFromHardwareSnapshot(snap.eqPreset, snap.peqBands, snap.preGainDb);
  },
});

export const eqWorkbenchStore = new EqWorkbenchStore({
  getTransport: () => deviceStore.getTransport(),
  getSampleRateHz: () => deviceStore.snapshot.stream.sampleRateHz,
  getHardwareBandLimit: () => deviceStore.snapshot.capabilities.max_peq_bands,
  applyToDevice: (bands, preGainDb, persist) =>
    deviceStore.applyPeqBands(bands, preGainDb, persist),
  logs: logsStore,
});

/**
 * 在 `App.svelte` / `TrayApp.svelte` / `MascotPetApp.svelte` 的 `onMount` 中统一启动（杜绝在 `$effect` 中因主题/语言变化反复重连）。
 *
 * 存储优先级策略：
 * - 首帧先从极薄 `boot-hint` 防闪烁绘制；
 * - 宿主快照与分级存储连接就绪后，全部偏好与业务状态无条件以 Rust 宿主为准覆盖同步。
 */
export async function mountStudioStores(windowKind: StudioWindowKind = 'main'): Promise<void> {
  const gen = ++mountGeneration;
  if (devHarnessCleanup) {
    devHarnessCleanup();
    devHarnessCleanup = null;
  }

  const hasStoredPrefs = themeStore.hasStoredVisualPreferences();
  themeStore.hydrateFromStorage(windowKind);
  glassStore.hydrateFromStorage();

  skipInitialPreviewSync = hasStoredPrefs;
  // 托盘浮窗（popover）与桌宠（mascot）使用被动缓存快照水合，仅订阅事件流增量更新，
  // 绝不干扰主窗冷启动探测或重置断连 BLE 扫描退避。
  const transport = await deviceStore.init({ passive: windowKind !== 'main' });
  skipInitialPreviewSync = false;

  if (gen !== mountGeneration) {
    return;
  }

  if (transport) {
    otaStore.attachTransport(transport);
    storageBackupStore.attachTransport(transport);
    notificationsStore.attachTransport(transport);

    const isNativePreviewOverride = transport.isPreview && hasStoredPrefs;

    const isMobileRuntime = __MM3A_MOBILE_BUILD__ || deviceStore.extendedPlatform.isMobile;

    // 关键路径仅单轮并发拉取当前窗口首帧可见 Store，避免串行瀑布流击穿原生主窗 Ready-to-Show 兜底阈值。
    const criticalTasks: Promise<unknown>[] = [themeStore.attachTransport(transport)];
    // 独立透明桌宠窗口（mascot）绝不参与原生窗口液态玻璃同步，避免破坏透明穿透。
    if (windowKind !== 'mascot') {
      criticalTasks.push(
        glassStore.attachTransport(transport, { isPrimaryWindow: windowKind === 'main' }),
      );
    }
    if (!isMobileRuntime) {
      criticalTasks.push(mascotStore.attachTransport(transport));
    }
    if (windowKind === 'main' || windowKind === 'popover') {
      criticalTasks.push(
        quickPeqStore.attachTransport(transport),
        onboardingStore.attachTransport(transport, windowKind),
      );
    }

    await Promise.all(criticalTasks);
    if (gen !== mountGeneration) {
      return;
    }

    if (isNativePreviewOverride) {
      await themeStore.persistPreferencesToHost();
    } else {
      themeStore.applyPreferences(deviceStore.snapshot.preferences, { source: 'snapshot' });
    }
    updaterStore.applyPreferencesFromHost(deviceStore.snapshot.preferences.appUpdate);
    if (gen !== mountGeneration) {
      return;
    }

    // 亮窗后后台并发水合非首屏必需 Store（快捷键、调音工作台、AI 助手、应用自升级静默检新），绝不阻塞首帧 Ready-to-Show。
    if (windowKind === 'main') {
      void themeStore.maybeDispatchTemporalGreeting(transport, i18nStore.m);
      const deferredTasks: Promise<unknown>[] = [
        eqWorkbenchStore.attachTransport(transport),
        aiStore.attachTransport(transport),
        updaterStore.attach({ scheduleStartup: true }),
      ];
      if (!isMobileRuntime) {
        deferredTasks.push(
          automationStore.attachTransport(transport),
          ambientStore.attachTransport(transport),
        );
      }
      void Promise.allSettled(deferredTasks).then(() => {
        if (gen !== mountGeneration) {
          automationStore.destroy();
          ambientStore.destroy();
          eqWorkbenchStore.destroy();
          aiStore.destroy();
          updaterStore.destroy();
        }
      });
    } else if (windowKind === 'popover') {
      void automationStore.attachTransport(transport).then(() => {
        if (gen !== mountGeneration) {
          automationStore.destroy();
        }
      });
    }

    if (import.meta.env.DEV || __MM3A_DEV_BUNDLE__) {
      void (async () => {
        try {
          if (transport.isPreview) {
            const { DEV_MOCK_DEBUG_LOGS } = await import('../defaults');
            if (gen !== mountGeneration) {
              return;
            }
            logsStore.seed(DEV_MOCK_DEBUG_LOGS);
          }

          const { installStudioDevHarness } = await import('../dev');
          if (gen !== mountGeneration) {
            return;
          }
          const handle = installStudioDevHarness({
            windowKind,
            transport,
            deviceStore,
            otaStore,
            themeStore,
            logsStore,
            automationStore,
            i18nStore,
            glassStore,
            mascotStore,
            eqWorkbenchStore,
            onboardingStore,
          });
          devHarnessCleanup = () => handle.destroy();
          await handle.api.ready();
        } catch (err) {
          if (gen === mountGeneration) {
            const normalized = normalizeCommandError(err);
            logsStore.push('WARN', 'DEV', `${normalized.code}: ${normalized.message}`);
          }
        }
      })();
    }
  }
}

export function unmountStudioStores(): void {
  mountGeneration += 1;
  lastSyncedEqPreset = null;
  if (devHarnessCleanup) {
    devHarnessCleanup();
    devHarnessCleanup = null;
  }
  deviceStore.destroy();
  themeStore.destroy();
  ambientStore.destroy();
  mascotStore.destroy();
  glassStore.destroy();
  automationStore.destroy();
  otaStore.destroy();
  storageBackupStore.destroy();
  notificationsStore.destroy();
  onboardingStore.destroy();
  toastStore.destroy();
  quickPeqStore.destroy();
  eqWorkbenchStore.destroy();
  aiStore.destroy();
  updaterStore.destroy();
}
