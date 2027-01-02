import {
  APP_UPDATE_CONSTANTS,
  createDefaultAppUpdatePreferences,
  createDefaultNotificationPreferences,
  LED_DEFAULTS,
  PEQ_LIMITS,
} from '../constants';
import type { StudioTransport } from '../transport';
import type {
  AutomationStateDto,
  HotkeyActionKey,
  MascotDesktopStateDto,
  NavSection,
  NotificationDispatchResultDto,
  StudioSnapshotDto,
  VisualPreferencesDto,
} from '../types';
import type { DeviceHandlers } from './device';
import type { PeqHandlers } from './peq';
import { clone, type MockContext, makeError } from './state';

function cliCommandForAction(action: HotkeyActionKey, maxVol: number): string {
  const largeStep = maxVol >= PEQ_LIMITS.MASTER_VOL_MAX_FINE ? 5 : 2;
  switch (action) {
    case 'volumeStepDown2':
      return `mm3a-cli device set-volume --delta -${largeStep}`;
    case 'volumeStepDown1':
      return 'mm3a-cli device set-volume --delta -1';
    case 'volumeStepUp1':
      return 'mm3a-cli device set-volume --delta +1';
    case 'volumeStepUp2':
      return `mm3a-cli device set-volume --delta +${largeStep}`;
    case 'toggleMute':
      return 'mm3a-cli device mute --toggle';
    case 'switchUsb':
      return 'mm3a-cli device set-source usb';
    case 'switchBluetooth':
      return 'mm3a-cli device set-source bluetooth';
    case 'toggleLedBlackout':
      return 'mm3a-cli device set-led --toggle-blackout';
    case 'openTray':
      return 'mm3a-cli daemon ping';
  }
}

const emitAutomation = (ctx: MockContext): AutomationStateDto => {
  const enabled = ctx.automationState.hotkeys.filter((h) => h.enabled);
  ctx.automationState.status.registeredHotkeyCount = enabled.length;
  ctx.automationState.status.recommendedCliCommands = enabled.map((h) => ({
    actionKey: h.actionKey,
    shortcut: h.shortcut,
    cliCommand: cliCommandForAction(h.actionKey, ctx.state.masterVolumeMax),
  }));
  const out = clone(ctx.automationState);
  ctx.automationBus.emit(out);
  return out;
};

const emitMascot = (ctx: MockContext): MascotDesktopStateDto => {
  const copy = { ...ctx.mascotState };
  ctx.mascotStateBus.emit(copy, false);
  return copy;
};

export const emitExternalNavigate = (ctx: MockContext, tab: NavSection): void => {
  ctx.navigateBus.emit(tab, false);
  ctx.postBus({ senderId: ctx.instanceId, kind: 'navigate', payload: tab });
};

const updateMascot = (ctx: MockContext, patch: Partial<MascotDesktopStateDto>) => {
  ctx.mascotState = { ...ctx.mascotState, ...patch };
  return emitMascot(ctx);
};

const GLASS_MODES = new Set(['off', 'frosted', 'liquid']);
const GLASS_INTENSITIES = new Set(['subtle', 'balanced', 'vivid']);
const GLASS_SCHEMES = new Set(['dark', 'light']);

export type SystemHandlers = Required<
  Pick<
    StudioTransport,
    | 'subscribeSnapshot'
    | 'subscribeVuTelemetry'
    | 'subscribePreferences'
    | 'subscribeNavigate'
    | 'subscribeAutomation'
    | 'subscribePowerLifecycle'
    | 'subscribeOtaExitBlocked'
    | 'subscribeAiStatus'
    | 'subscribeStorageChanged'
    | 'subscribeMascotAnchor'
    | 'subscribeMascotCommand'
    | 'subscribeMascotState'
    | 'subscribeMascotTransitionPhase'
    | 'subscribeMascotNearHomeSlot'
    | 'getStudioSnapshot'
    | 'setMinimizeToTray'
    | 'setVisualPreferences'
    | 'checkAppUpdate'
    | 'installAppUpdate'
    | 'restartToApplyUpdate'
    | 'getAppUpdatePreferences'
    | 'setAppUpdatePreferences'
    | 'openAppUpdateUrl'
    | 'openMainWindow'
    | 'notifyMainWindowReady'
    | 'focusMainWindowTab'
    | 'hideTrayWindow'
    | 'getLinuxUsbPermissionStatus'
    | 'installLinuxUdevRules'
    | 'getLiquidGlassCapabilities'
    | 'applyWindowLiquidGlass'
    | 'getSystemColorScheme'
    | 'getPowerLifecycleStatus'
    | 'getAutomationState'
    | 'syncAutomationConfig'
    | 'triggerHotkeyAction'
    | 'evaluateForegroundApp'
    | 'getNotificationPermission'
    | 'requestNotificationPermission'
    | 'sendSystemNotification'
    | 'summonDesktopMascot'
    | 'recallDesktopMascot'
    | 'getDesktopMascotState'
    | 'setMascotHitRegions'
    | 'setMascotDragState'
    | 'moveDesktopMascot'
    | 'setMascotDockPreference'
    | 'notifyMascotReady'
    | 'toggleTrayPopoverWindow'
  >
>;

export function createSystemHandlers(
  ctx: MockContext,
  dev: DeviceHandlers,
  peq: PeqHandlers,
): SystemHandlers {
  return {
    subscribeSnapshot: ctx.snapshotBus.subscribe,
    subscribeVuTelemetry: ctx.vuBus.subscribe,
    subscribePreferences: ctx.prefBus.subscribe,
    subscribeNavigate: ctx.navigateBus.subscribe,
    subscribeAutomation: ctx.automationBus.subscribe,
    subscribePowerLifecycle: ctx.powerBus.subscribe,
    subscribeOtaExitBlocked: ctx.otaExitBlockedBus.subscribe,
    subscribeAiStatus: ctx.aiStatusBus.subscribe,
    subscribeStorageChanged: ctx.storageChangedBus.subscribe,
    subscribeMascotAnchor: ctx.mascotAnchorBus.subscribe,
    subscribeMascotCommand: ctx.mascotCommandBus.subscribe,
    subscribeMascotState: ctx.mascotStateBus.subscribe,
    subscribeMascotTransitionPhase: ctx.mascotTransitionPhaseBus.subscribe,
    subscribeMascotNearHomeSlot: ctx.mascotNearHomeSlotBus.subscribe,

    async getStudioSnapshot(_options?: { passive?: boolean }) {
      await ctx.beforeRpcCall('getStudioSnapshot');
      return clone(ctx.state);
    },
    async setMinimizeToTray(enabled) {
      await ctx.beforeRpcCall('setMinimizeToTray');
      return ctx.emitPreferences(
        ctx.commit((s) => {
          const nextRev = (s.preferences.preferencesRevision ?? 0) + 1;
          s.preferences = {
            ...s.preferences,
            minimizeToTray: enabled,
            preferencesRevision: nextRev,
          };
        }).preferences,
      );
    },
    async setVisualPreferences(preferences) {
      await ctx.beforeRpcCall('setVisualPreferences');
      const nextRev = (ctx.state.preferences.preferencesRevision ?? 0) + 1;
      const next: VisualPreferencesDto = {
        ...preferences,
        appearanceMode: preferences.appearanceMode ?? 'system',
        customThemes: preferences.customThemes.map((t) => ({
          ...t,
          variants: { light: { ...t.variants.light }, dark: { ...t.variants.dark } },
        })),
        overdriveUnlocked: preferences.overdriveUnlocked || preferences.theme === 'vdsf-overdrive',
        notifications: preferences.notifications
          ? {
              enabled: preferences.notifications.enabled,
              categories: { ...preferences.notifications.categories },
              trayMinimizeHintShown: preferences.notifications.trayMinimizeHintShown,
              lastGreetingNoticeKey: preferences.notifications.lastGreetingNoticeKey ?? null,
            }
          : createDefaultNotificationPreferences(),
        ambientEffect: preferences.ambientEffect ?? 'off',
        ambientEffectIntensity: preferences.ambientEffectIntensity ?? 'balanced',
        festiveEasterEggsEnabled: preferences.festiveEasterEggsEnabled ?? true,
        glassMode: preferences.glassMode ?? 'liquid',
        glassIntensity: preferences.glassIntensity ?? 'balanced',
        appUpdate: preferences.appUpdate
          ? {
              ...preferences.appUpdate,
              skippedVersion: preferences.appUpdate.skippedVersion ?? null,
            }
          : createDefaultAppUpdatePreferences(),
        preferencesRevision: nextRev,
      };
      return ctx.emitPreferences(
        ctx.commit((s) => {
          s.preferences = next;
        }).preferences,
      );
    },
    async checkAppUpdate() {
      await ctx.beforeRpcCall('checkAppUpdate');
      return {
        currentVersion: APP_UPDATE_CONSTANTS.CURRENT_VERSION,
        latestVersion: null,
        tagName: null,
        updateAvailable: false,
        isPrerelease: false,
        canAutoInstall: false,
        installSource: 'direct',
        packageManagerCommand: null,
        releaseNotes: null,
        publishedAt: null,
        releaseUrl: APP_UPDATE_CONSTANTS.RELEASES_URL,
        manifestUrl: null,
        androidApkUrl: null,
        checkedAtMs: Date.now(),
        platform: 'linux',
      };
    },
    async installAppUpdate() {
      await ctx.beforeRpcCall('installAppUpdate');
      throw makeError('UNSUPPORTED_CAPABILITY', 'Preview does not support native app self-update', {
        reason: 'app_update_unavailable',
      });
    },
    async restartToApplyUpdate() {
      await ctx.beforeRpcCall('restartToApplyUpdate');
      throw makeError('UNSUPPORTED_CAPABILITY', 'Preview does not support native restart', {
        reason: 'app_update_not_ready',
      });
    },
    async getAppUpdatePreferences() {
      await ctx.beforeRpcCall('getAppUpdatePreferences');
      return clone(ctx.state.preferences.appUpdate ?? createDefaultAppUpdatePreferences());
    },
    async setAppUpdatePreferences(prefs) {
      await ctx.beforeRpcCall('setAppUpdatePreferences');
      const normalized = {
        autoCheckOnStartup: Boolean(prefs.autoCheckOnStartup),
        includePrereleases: Boolean(prefs.includePrereleases),
        skippedVersion: prefs.skippedVersion?.trim() || null,
      };
      ctx.emitPreferences(
        ctx.commit((s) => {
          s.preferences = { ...s.preferences, appUpdate: normalized };
        }).preferences,
        false,
      );
      return clone(normalized);
    },
    async openAppUpdateUrl(url) {
      await ctx.beforeRpcCall('openAppUpdateUrl');
      return url;
    },
    async openMainWindow() {
      await ctx.beforeRpcCall('openMainWindow');
      ctx.lastFocusedTab = null;
      if (typeof window !== 'undefined' && window.location.pathname.endsWith('tray.html'))
        window.open('/', '_blank', 'noopener');
    },
    async notifyMainWindowReady() {},
    async focusMainWindowTab(tab) {
      await ctx.beforeRpcCall('focusMainWindowTab');
      ctx.lastFocusedTab = tab ?? null;
      if (tab) emitExternalNavigate(ctx, tab);
    },
    async hideTrayWindow() {
      await ctx.beforeRpcCall('hideTrayWindow');
    },
    async getLinuxUsbPermissionStatus() {
      await ctx.beforeRpcCall('getLinuxUsbPermissionStatus');
      return clone(ctx.linuxUsbPermission);
    },
    async installLinuxUdevRules() {
      await ctx.beforeRpcCall('installLinuxUdevRules');
      if (ctx.linuxUsbAuthMode === 'pkexec_unavailable' || !ctx.linuxUsbPermission.pkexecAvailable)
        throw makeError('INVALID_ARGS', 'pkexec is unavailable', {
          reason: 'linux_pkexec_unavailable',
        });
      if (ctx.linuxUsbAuthMode === 'cancel')
        return {
          authorized: false,
          cancelled: true,
          status: clone(ctx.linuxUsbPermission),
          message: null,
        };
      ctx.linuxUsbPermission = {
        ...ctx.linuxUsbPermission,
        state: 'authorized',
        ruleInstalled: true,
        rulePath: '/etc/udev/rules.d/70-mm3a-studio.rules',
      };
      return {
        authorized: true,
        cancelled: false,
        status: clone(ctx.linuxUsbPermission),
        message: null,
      };
    },
    async getLiquidGlassCapabilities() {
      return {
        nativeSupported: false,
        active: false,
        backend: 'web-liquid-glass',
        platform: ctx.state.platform.os,
      };
    },
    async applyWindowLiquidGlass(req) {
      if (!GLASS_MODES.has(req.mode))
        throw makeError('INVALID_ARGS', `Invalid glass mode: ${String(req.mode)}`, {
          reason: 'invalid_glass_mode',
          mode: req.mode,
        });
      if (req.intensity != null && !GLASS_INTENSITIES.has(req.intensity))
        throw makeError('INVALID_ARGS', `Invalid glass intensity: ${String(req.intensity)}`, {
          reason: 'invalid_glass_intensity',
          intensity: req.intensity,
        });
      if (req.colorScheme != null && !GLASS_SCHEMES.has(req.colorScheme))
        throw makeError('INVALID_ARGS', `Invalid color scheme: ${String(req.colorScheme)}`, {
          reason: 'invalid_glass_color_scheme',
          colorScheme: req.colorScheme,
        });
      return {
        nativeSupported: false,
        active: false,
        backend: 'web-liquid-glass',
        platform: ctx.state.platform.os,
      };
    },
    async getSystemColorScheme() {
      if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return 'light';
      return window.matchMedia('(prefers-color-scheme: dark)').matches &&
        !window.matchMedia('(prefers-color-scheme: light)').matches
        ? 'dark'
        : 'light';
    },
    async getPowerLifecycleStatus() {
      await ctx.beforeRpcCall('getPowerLifecycleStatus');
      return { ...ctx.powerStatus };
    },
    async getAutomationState() {
      await ctx.beforeRpcCall('getAutomationState');
      return emitAutomation(ctx);
    },
    async syncAutomationConfig(hotkeys, sceneRules) {
      await ctx.beforeRpcCall('syncAutomationConfig');
      const seen = new Set<string>();
      for (const h of hotkeys) {
        if (!h.enabled) continue;
        const norm = h.shortcut
          .split('+')
          .map((t) => t.trim().toLowerCase())
          .filter(Boolean)
          .join('+');
        if (!norm)
          throw makeError('INVALID_ARGS', `Shortcut ${h.id} empty`, {
            reason: 'hotkey_shortcut_empty',
            hotkeyId: h.id,
          });
        if (seen.has(norm))
          throw makeError('INVALID_ARGS', `Conflicting shortcut: ${h.shortcut}`, {
            reason: 'hotkey_shortcut_conflict',
            shortcut: h.shortcut,
          });
        seen.add(norm);
      }
      for (const r of sceneRules)
        if (r.enabled && !r.processHint.trim())
          throw makeError('INVALID_ARGS', `Rule ${r.appName} needs processHint`, {
            reason: 'scene_rule_process_hint_empty',
            ruleId: r.id,
          });
      ctx.automationState.hotkeys = clone(hotkeys);
      ctx.automationState.sceneRules = clone(sceneRules);
      return emitAutomation(ctx);
    },
    async triggerHotkeyAction(action) {
      await ctx.beforeRpcCall('triggerHotkeyAction');
      let snap: StudioSnapshotDto;
      const largeStep = ctx.state.masterVolumeMax >= PEQ_LIMITS.MASTER_VOL_MAX_FINE ? 5 : 2;
      const unmuteEntry = ctx.storageKv.get('console.volume_unmute_on_up');
      const unmuteOnUp = typeof unmuteEntry?.value === 'boolean' ? unmuteEntry.value : true;
      if (action === 'toggleMute') snap = await dev.toggleMute();
      else if (action === 'volumeStepDown2')
        snap = await dev.stepMasterVolume(-largeStep, unmuteOnUp);
      else if (action === 'volumeStepDown1') snap = await dev.stepMasterVolume(-1, unmuteOnUp);
      else if (action === 'volumeStepUp1') snap = await dev.stepMasterVolume(1, unmuteOnUp);
      else if (action === 'volumeStepUp2') snap = await dev.stepMasterVolume(largeStep, unmuteOnUp);
      else if (action === 'switchUsb') snap = await dev.setInputSource('Usb');
      else if (action === 'switchBluetooth') snap = await dev.setInputSource('Bluetooth');
      else if (action === 'toggleLedBlackout') {
        const brightness =
          ctx.state.led.brightness > 0
            ? LED_DEFAULTS.BRIGHTNESS_MIN
            : LED_DEFAULTS.DEFAULT_BRIGHTNESS;
        const mode = brightness === 0 ? 'stock' : ctx.state.led.mode;
        snap = await dev.setLedState({
          ...ctx.state.led,
          mode,
          brightness,
          custom_rgb_enabled: mode === 'custom_rgb',
        });
      } else snap = clone(ctx.state);
      ctx.automationState.status.lastHotkeyAction = action;
      emitAutomation(ctx);
      return snap;
    },
    async evaluateForegroundApp(processName) {
      await ctx.beforeRpcCall('evaluateForegroundApp');
      const trimmed = processName.trim();
      if (trimmed) {
        ctx.automationState.status.lastForegroundProcess = trimmed;
        const lower = trimmed.toLowerCase();
        const matched = [...ctx.automationState.sceneRules]
          .sort((a, b) => (b.priority ?? 0) - (a.priority ?? 0))
          .find(
            (r) =>
              r.enabled &&
              r.processHint.trim() &&
              lower.includes(r.processHint.trim().toLowerCase()),
          );
        if (matched && ctx.automationState.status.activeSceneRuleId !== matched.id) {
          if (
            ctx.state.capabilities.supports_hid_input_switch ||
            ctx.state.capabilities.supports_ble_gaia_f23
          )
            await dev.setInputSource(matched.inputSource);
          await peq.setEqPreset(matched.eqPreset);
          if (
            ctx.state.capabilities.supports_hid_led_rgb ||
            ctx.state.capabilities.supports_ble_gaia_f31
          )
            await dev.setBtGameMode(matched.btGameMode);
          Object.assign(ctx.automationState.status, {
            activeSceneRuleId: matched.id,
            lastTriggeredRuleId: matched.id,
            lastTriggeredAppName: matched.appName,
            lastTriggeredAt: new Date().toISOString(),
          });
        }
      }
      return emitAutomation(ctx);
    },
    async getNotificationPermission() {
      await ctx.beforeRpcCall('getNotificationPermission');
      return ctx.notificationPermission;
    },
    async requestNotificationPermission() {
      await ctx.beforeRpcCall('requestNotificationPermission');
      if (ctx.notificationPermission === 'prompt') ctx.notificationPermission = 'granted';
      return ctx.notificationPermission;
    },
    async sendSystemNotification(req) {
      await ctx.beforeRpcCall('sendSystemNotification');
      const prefs = ctx.state.preferences.notifications;
      const p = ctx.notificationPermission;
      const skip = (
        skipReason: NotificationDispatchResultDto['skipReason'],
        errorMessage: string | null = null,
      ) => ({ sent: false, permission: p, skipReason, errorMessage });
      if (req.category !== 'test') {
        if (!prefs.enabled) return skip('disabledByUser');
        if (!prefs.categories[req.category]) return skip('categoryDisabled');
      }
      const key = req.dedupeKey?.trim() || null;
      if (req.category === 'careGreetings' && key && prefs.lastGreetingNoticeKey === key)
        return skip('alreadyShownToday');
      if (
        req.category === 'trayHints' &&
        key === 'tray-minimize-hint' &&
        prefs.trayMinimizeHintShown
      )
        return skip('alreadyShownToday');
      const now = Date.now();
      const cd = req.cooldownMs ?? 0;
      const cdKey = key ?? req.category;
      if (cd > 0) {
        const prev = ctx.notificationCooldowns.get(cdKey);
        if (prev !== undefined && now - prev < cd) return skip('cooldownSuppressed');
      }
      if (p === 'unsupported') return skip('unsupported');
      if (p !== 'granted') return skip('permissionDenied');
      if (ctx.notificationErrorOverride) return skip('pluginError', ctx.notificationErrorOverride);
      if (cd > 0) ctx.notificationCooldowns.set(cdKey, now);
      ctx.sentNotifications.push({ ...clone(req), timestamp: now });
      if (req.category === 'careGreetings' && key) {
        ctx.emitPreferences(
          ctx.commit((s) => {
            s.preferences = {
              ...s.preferences,
              notifications: {
                ...s.preferences.notifications,
                categories: { ...s.preferences.notifications.categories },
                lastGreetingNoticeKey: key,
              },
            };
          }).preferences,
          false,
        );
      }
      return { sent: true, permission: p, skipReason: null, errorMessage: null };
    },
    async summonDesktopMascot(anchor) {
      await ctx.beforeRpcCall('summonDesktopMascot');
      const logicalX = anchor ? Math.round(anchor.slotX + anchor.slotWidth + 24) : 920;
      const logicalY = anchor ? Math.round(anchor.slotY) : 460;
      ctx.mascotCommandBus.emit(
        {
          action: 'hop_out',
          targetLogicalX: logicalX,
          targetLogicalY: logicalY,
          reducedMotion: Boolean(anchor?.reducedMotion),
        },
        false,
      );
      return updateMascot(ctx, { active: true, ready: true, logicalX, logicalY });
    },
    async recallDesktopMascot() {
      await ctx.beforeRpcCall('recallDesktopMascot');
      ctx.mascotCommandBus.emit(
        { action: 'return_home', targetLogicalX: null, targetLogicalY: null, reducedMotion: false },
        false,
      );
      return updateMascot(ctx, { active: false, dockedToPopover: false, dockEdge: null });
    },
    async getDesktopMascotState() {
      await ctx.beforeRpcCall('getDesktopMascotState');
      return { ...ctx.mascotState };
    },
    async setMascotHitRegions() {
      await ctx.beforeRpcCall('setMascotHitRegions');
    },
    async setMascotDragState(dragging, x, y) {
      await ctx.beforeRpcCall('setMascotDragState');
      const pos =
        !dragging && typeof x === 'number' && typeof y === 'number'
          ? { logicalX: Math.round(x), logicalY: Math.round(y) }
          : {};
      return updateMascot(ctx, pos);
    },
    async moveDesktopMascot(x, y) {
      await ctx.beforeRpcCall('moveDesktopMascot');
      ctx.mascotState = { ...ctx.mascotState, logicalX: Math.round(x), logicalY: Math.round(y) };
    },
    async setMascotDockPreference(dock) {
      await ctx.beforeRpcCall('setMascotDockPreference');
      const enabled = Boolean(dock);
      return updateMascot(ctx, {
        dockPopoverEnabled: enabled,
        dockedToPopover: enabled ? ctx.mascotState.dockedToPopover : false,
        dockEdge: enabled ? ctx.mascotState.dockEdge : null,
      });
    },
    async notifyMascotReady() {
      await ctx.beforeRpcCall('notifyMascotReady');
      return updateMascot(ctx, { ready: true });
    },
    async toggleTrayPopoverWindow() {
      await ctx.beforeRpcCall('toggleTrayPopoverWindow');
      ctx.mockPopoverVisible = !ctx.mockPopoverVisible;
      return ctx.mockPopoverVisible;
    },
  };
}
