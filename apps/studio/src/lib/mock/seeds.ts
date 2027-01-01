import { DEV_MOCK_AVATAR_PATH_MAP } from '../defaults';
import { DEFAULT_AI_PROVIDER_PRESETS, OFFLINE_RULE_MODEL_ID } from '../stores/ai.svelte';
import type {
  AiModelDiscoveryResultDto,
  AiStatusDto,
  AutomationStateDto,
  CommunityCommentDto,
  FirmwareTrack,
  LinuxUsbPermissionStatusDto,
  MascotDesktopStateDto,
  PowerLifecycleStatusDto,
} from '../types';

export const DEV_BUS_CHANNEL_NAME = 'mm3a-studio-dev-bus';

export const VERSION_BY_TRACK: Record<FirmwareTrack, string> = {
  Stock125: '1.2.5',
  V2Lite: '1.2.5-v2-lite',
  V2Full: '1.2.5-v2-full',
  V2Debug: '1.2.5-v2-debug',
};

export const DEFAULT_LINUX_MANUAL_COMMAND =
  'sudo install -Dm644 packaging/linux/70-mm3a-studio.rules /etc/udev/rules.d/70-mm3a-studio.rules && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw --subsystem-match=usb --action=change';

export const COMMUNITY_ERROR_METHODS = new Set([
  'listCommunityPresets',
  'toggleCommunityLike',
  'toggleCommunityFavorite',
  'listCommunityFavorites',
  'listMyCommunityPresets',
  'deleteCommunityPreset',
  'listCommunityTags',
  'listCommunityComments',
  'postCommunityComment',
  'fetchCommunityAvatar',
  'fetchOfficialFrCatalog',
  'fetchReferenceCurvePoints',
  'publishCommunityPreset',
  'loginCommunity',
  'communitySendEmailCode',
  'communityRegister',
]);

export const HID_COLLISION_METHODS = new Set([
  'setInputSource',
  'setMasterVolume',
  'setMute',
  'setLrReverse',
  'setAutoSleep',
  'setEqPreset',
  'setPeqBand',
  'applyPeqBands',
  'setPreGainDb',
  'setLedState',
  'setLrBalance',
  'setMonoDownmix',
  'setBtGameMode',
  'setPromptToneMuted',
  'setBootDefaultInput',
  'setLdacEnabled',
  'btEnterPairing',
  'btClearPdl',
  'clearBtPairAndPowerOff',
  'setMultipointLabs',
  'readAcmI2cRegister',
  'writeAcmI2cRegister',
  'readDebugRamSnapshot',
]);

export const AI_MODEL_CATALOG: Record<string, AiModelDiscoveryResultDto['models']> = {
  openai_responses: [
    { id: 'gpt-5-mini', displayName: 'GPT-5 Mini', ownedBy: 'openai' },
    { id: 'gpt-5', displayName: 'GPT-5', ownedBy: 'openai' },
  ],
  openai_chat_completions: [
    { id: 'gpt-4.1-mini', displayName: 'GPT-4.1 Mini', ownedBy: 'openai' },
    { id: 'deepseek-chat', displayName: 'DeepSeek Chat', ownedBy: 'deepseek' },
    { id: 'qwen2.5:7b', displayName: 'Qwen 2.5 7B', ownedBy: 'local' },
  ],
  anthropic_messages: [
    { id: 'claude-sonnet-4-5', displayName: 'Claude Sonnet 4.5', ownedBy: 'anthropic' },
    { id: 'claude-haiku-4-5', displayName: 'Claude Haiku 4.5', ownedBy: 'anthropic' },
  ],
  google_gemini: [
    { id: 'gemini-2.5-flash', displayName: 'Gemini 2.5 Flash', ownedBy: 'google' },
    { id: 'gemini-2.5-pro', displayName: 'Gemini 2.5 Pro', ownedBy: 'google' },
  ],
};

export const createInitialLinuxUsbPermission = (): LinuxUsbPermissionStatusDto => ({
  supported: true,
  state: 'authorized',
  ruleInstalled: true,
  rulePath: '/etc/udev/rules.d/70-mm3a-studio.rules',
  deviceDetected: true,
  hidrawNodes: ['/dev/hidraw3'],
  pkexecAvailable: true,
  manualCommand: DEFAULT_LINUX_MANUAL_COMMAND,
});

export const createInitialMascotState = (): MascotDesktopStateDto => ({
  supported: true,
  active: false,
  ready: true,
  dockedToPopover: false,
  dockEdge: null,
  dockPopoverEnabled: true,
  isWayland: false,
  logicalX: 920,
  logicalY: 460,
});

export const createInitialPowerStatus = (): PowerLifecycleStatusDto => ({
  backend: 'preview_mock_power',
  monitoringActive: true,
  isSuspended: false,
  currentGeneration: 1,
  wakeSettleMs: 1_000,
  sleepCount: 0,
  wakeCount: 0,
  lastEvent: null,
  lastEventSource: null,
  lastEventAt: null,
});

export const createInitialAiStatus = (): AiStatusDto => ({
  schemaVersion: 2,
  enabled: false,
  activeProfileId: null,
  activeProviderKind: 'offline_rule',
  activeModel: OFFLINE_RULE_MODEL_ID,
  profiles: [],
  featureBindings: {
    peqAssistantProfileId: null,
    mascotChatProfileId: null,
    diagnosticsProfileId: null,
  },
  enableMascotChat: true,
  enablePeqAssistant: true,
  enableDiagnostics: true,
  secretStorageBackend: 'os_keyring',
  providerPresets: DEFAULT_AI_PROVIDER_PRESETS.map((preset) => ({ ...preset })),
});

export const createInitialAutomationState = (): AutomationStateDto => ({
  hotkeys: [
    {
      id: 'hk-vol-down-2',
      actionKey: 'volumeStepDown2',
      shortcut: 'Ctrl + Alt + Shift + Down',
      enabled: true,
    },
    {
      id: 'hk-vol-down-1',
      actionKey: 'volumeStepDown1',
      shortcut: 'Ctrl + Alt + Down',
      enabled: true,
    },
    { id: 'hk-vol-up-1', actionKey: 'volumeStepUp1', shortcut: 'Ctrl + Alt + Up', enabled: true },
    {
      id: 'hk-vol-up-2',
      actionKey: 'volumeStepUp2',
      shortcut: 'Ctrl + Alt + Shift + Up',
      enabled: true,
    },
    { id: 'hk-mute', actionKey: 'toggleMute', shortcut: 'Ctrl + Alt + M', enabled: true },
    { id: 'hk-usb', actionKey: 'switchUsb', shortcut: 'Ctrl + Alt + 1', enabled: true },
    { id: 'hk-bt', actionKey: 'switchBluetooth', shortcut: 'Ctrl + Alt + 2', enabled: true },
    { id: 'hk-led', actionKey: 'toggleLedBlackout', shortcut: 'Ctrl + Alt + L', enabled: true },
    { id: 'hk-tray', actionKey: 'openTray', shortcut: 'Ctrl + Alt + Space', enabled: false },
  ],
  sceneRules: [
    {
      id: 'rule-daw',
      appName: 'Ableton Live / REAPER',
      processHint: 'reaper',
      inputSource: 'Usb',
      eqPreset: 'Monitor',
      btGameMode: false,
      priority: 20,
      cooldownMs: 1_500,
      enabled: true,
    },
    {
      id: 'rule-fps',
      appName: 'CS2 / Valorant',
      processHint: 'cs2',
      inputSource: 'Usb',
      eqPreset: 'Game',
      btGameMode: true,
      priority: 15,
      cooldownMs: 1_500,
      enabled: true,
    },
    {
      id: 'rule-media',
      appName: 'mpv / PotPlayer',
      processHint: 'mpv',
      inputSource: 'Optical',
      eqPreset: 'Cinema',
      btGameMode: false,
      priority: 10,
      cooldownMs: 1_500,
      enabled: false,
    },
  ],
  status: {
    shortcutBackend: 'native_active',
    foregroundMonitorMode: 'active_polling',
    isWayland: false,
    waylandCompositor: null,
    schedulerRunning: true,
    registeredHotkeyCount: 8,
    activeSceneRuleId: null,
    lastForegroundProcess: null,
    lastTriggeredRuleId: null,
    lastTriggeredAppName: null,
    lastTriggeredAt: null,
    lastHotkeyAction: null,
    degradationReason: null,
    recommendedCliCommands: [],
  },
});

export function createInitialCommunityComments(): Map<string, CommunityCommentDto[]> {
  const now = Date.now();
  const h = 3_600_000;
  const cmt = (
    id: string,
    peqConfigId: string,
    author: string,
    avatar: string | null,
    content: string,
    agoH: number,
  ): CommunityCommentDto => ({
    id,
    peqConfigId,
    author,
    avatarUrl: avatar ? (DEV_MOCK_AVATAR_PATH_MAP[avatar] ?? null) : null,
    content,
    createdAtMs: now - agoH * h,
  });
  return new Map([
    [
      'hub-vdsf-nearfield',
      [
        cmt(
          'cmt-vdsf-1',
          'hub-vdsf-nearfield',
          'Acoustics_Lin',
          '/avatars/acoustics-lin.svg',
          '60cm 桌面 155 Hz 衰减准确，中频结像收紧。',
          4,
        ),
        cmt(
          'cmt-vdsf-2',
          'hub-vdsf-nearfield',
          'KatoMonitor',
          '/avatars/kato-monitor.svg',
          '11.5 kHz 空气感自然不刺耳。',
          19,
        ),
      ],
    ],
    [
      'hub-late-night-loudness',
      [
        cmt(
          'cmt-night-1',
          'hub-late-night-loudness',
          'MOONDROP Lab',
          '/avatars/moondrop-lab.svg',
          '夜间低音量等响度耐听，余量充足。',
          8,
        ),
      ],
    ],
    [
      'hub-anime-vocal',
      [
        cmt(
          'cmt-vocal-1',
          'hub-anime-vocal',
          'KatoMonitor',
          '/avatars/kato-monitor.svg',
          '6.8 kHz 齿音控制顺滑，人声清晰。',
          11,
        ),
      ],
    ],
    [
      'hub-fps-footsteps',
      [
        cmt(
          'cmt-fps-1',
          'hub-fps-footsteps',
          'TacticalEar',
          null,
          '低频收干净后脚步声定位清晰。',
          27,
        ),
      ],
    ],
  ]);
}
