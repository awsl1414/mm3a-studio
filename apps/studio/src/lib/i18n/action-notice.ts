import { getVolumeStepDeltas, resolveMasterVolumeMax } from '../constants';
import type { ActionNotice, HotkeyActionKey } from '../types';
import type { Messages } from './types';

function formatHotkeyActionLabel(action: HotkeyActionKey, m: Messages, maxVolume?: number): string {
  const deltas = getVolumeStepDeltas(resolveMasterVolumeMax(maxVolume), false);
  const largeStep = Math.max(...deltas);
  if (action === 'volumeStepDown2') return m.automation.hotkeys.volumeStepDown(largeStep);
  if (action === 'volumeStepDown1') return m.automation.hotkeys.volumeStepDown(1);
  if (action === 'volumeStepUp1') return m.automation.hotkeys.volumeStepUp(1);
  if (action === 'volumeStepUp2') return m.automation.hotkeys.volumeStepUp(largeStep);
  return m.automation.hotkeys.actions[action];
}

/** 将结构化 `ActionNotice` 格式化为当前语言下的消费级提示文案。 */
export function formatActionNotice(notice: ActionNotice, m: Messages): string {
  const n = m.common.notices;
  switch (notice.kind) {
    case 'snapshot_refreshed':
      return n.snapshotRefreshed;
    case 'connection_restored':
      return n.connectionRestored;
    case 'connection_not_found':
      return n.connectionNotFound;
    case 'input_switched':
      return n.inputSwitched(m.common.inputs[notice.input].label);
    case 'usb_keep_ble_auto_enabled':
      return n.usbKeepBleAutoEnabled;
    case 'volume_stepped':
      return n.volumeStepped(
        notice.delta > 0 ? `+${notice.delta}` : String(notice.delta),
        notice.volume,
        resolveMasterVolumeMax(notice.maxVolume),
      );
    case 'mute_changed':
      return notice.muted ? n.muted : n.unmuted;
    case 'lr_reverse_changed':
      return notice.reversed ? n.lrReversed : n.lrRestored;
    case 'mono_downmix_changed':
      return notice.enabled ? n.monoEnabled : n.monoDisabled;
    case 'bt_game_mode_changed':
      return notice.enabled ? n.btGameEnabled : n.btGameDisabled;
    case 'off_timer_changed':
      return notice.enabled ? n.offTimerEnabled(notice.minutes) : n.offTimerDisabled;
    case 'eq_preset_applied':
      return n.eqPresetApplied;
    case 'quick_peq_pinned':
      return n.quickPeqPinned(notice.title);
    case 'quick_peq_unpinned':
      return n.quickPeqUnpinned(notice.title);
    case 'community_preset_applied':
      return n.communityPresetApplied(m.eq.community.presets[notice.presetId].title);
    case 'community_remote_preset_applied':
      return n.communityPresetApplied(notice.title);
    case 'community_preset_failed':
      return n.communityPresetFailed;
    case 'community_signed_in':
      return n.communitySignedIn(m.eq.community.regions[notice.region]);
    case 'community_signed_out':
      return n.communitySignedOut;
    case 'community_registered':
      return n.communityRegistered(notice.username);
    case 'community_web_opened':
      return n.communityWebOpened;
    case 'community_preset_published':
      return n.communityPresetPublished(notice.title);
    case 'autoeq_applied':
      return n.autoeqApplied(m.eq.autoeq.targetCurves[notice.targetCurve]);
    case 'room_sweep_completed':
      return n.roomSweepCompleted(notice.pointCount);
    case 'apo_imported':
      return n.apoImported(notice.bandCount);
    case 'apo_exported':
      return n.apoExported;
    case 'bt_pairing_entered':
      return n.btPairingEntered;
    case 'bt_pdl_cleared':
      return n.btPdlCleared;
    case 'bt_pair_cleared_and_powered_off':
      return n.btPairClearedAndPoweredOff;
    case 'multipoint_labs_changed':
      return notice.enabled ? n.multipointLabsEnabled : n.multipointLabsDisabled;
    case 'i2c_register_read':
      return n.i2cRegisterRead(notice.busAddress, notice.regHex);
    case 'i2c_register_written':
      return n.i2cRegisterWritten(notice.busAddress, notice.regHex);
    case 'debug_ram_snapshot_captured':
      return n.debugRamSnapshotCaptured;
    case 'debug_agent_armed_changed':
      return notice.armed ? n.debugAgentArmed : n.debugAgentDisarmed;
    case 'boot_default_input_changed':
      return n.bootDefaultInputChanged(
        notice.source ? m.common.inputs[notice.source].label : n.followLastSource,
      );
    case 'usb_keepalive_changed':
      return notice.enabled ? n.usbKeepaliveEnabled : n.usbKeepaliveDisabled;
    case 'automation_saved':
      return n.automationSaved;
    case 'hotkey_triggered':
      return n.hotkeyTriggered(formatHotkeyActionLabel(notice.action, m, notice.maxVolume));
    case 'scene_rule_triggered':
      return n.sceneRuleTriggered(notice.appName);
    case 'firmware_preview_switched':
      return n.firmwarePreviewSwitched(m.common.firmwareTracks[notice.track].label);
    case 'theme_changed':
      return n.themeChanged(m.common.theme.items[notice.theme].label);
    case 'glass_mode_changed':
      return n.glassModeChanged(m.common.glassSurface.modes[notice.mode].label);
    case 'glass_intensity_changed':
      return n.glassIntensityChanged(m.common.glassSurface.intensities[notice.intensity].label);
    case 'locale_changed':
      return n.localeChanged(m.common.locale.names[notice.locale]);
    case 'pure_monitor_changed':
      return notice.enabled ? n.pureMonitorEnabled : n.pureMonitorDisabled;
    case 'avatar_updated':
      return notice.custom ? n.avatarUpdated : n.avatarReset;
    case 'custom_theme_saved':
      return n.customThemeSaved(notice.name);
    case 'custom_theme_deleted':
      return n.customThemeDeleted(notice.name);
    case 'custom_theme_imported':
      return n.customThemeImported(notice.name);
    case 'custom_theme_exported':
      return n.customThemeExported(notice.name);
    case 'linux_usb_authorized':
      return n.linuxUsbAuthorized;
    case 'linux_usb_auth_cancelled':
      return n.linuxUsbAuthCancelled;
    case 'manual_command_copied':
      return n.manualCommandCopied;
    case 'ota_navigation_locked':
      return n.otaNavigationLocked;
  }
}
