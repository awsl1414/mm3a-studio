import { isStudioLocale, type StudioLocale } from '../i18n/types';
import type { CommandError, FirmwareTrack, NavSection, StudioThemeId } from '../types';

export type DevScenarioId =
  | 'v2-full'
  | 'stock-125'
  | 'v2-lite'
  | 'v2-debug'
  | 'offline'
  | 'linux-udev-denied'
  | 'community-error'
  | 'ota-streaming'
  | 'ota-post-commit-hold'
  | 'ota-failed'
  | 'hid-collision';

export type MockOtaPhase =
  'idle' | 'preflight' | 'streaming' | 'post_commit_hold' | 'completed' | 'failed';

export interface DevScenarioMeta {
  id: DevScenarioId;
  label: string;
  description: string;
  track: FirmwareTrack;
  connected: boolean;
}

export const DEV_SCENARIOS: readonly DevScenarioMeta[] = [
  {
    id: 'v2-full',
    label: 'v2-full Online',
    description: 'Connected on V2Full firmware track with full HID/BLE controls.',
    track: 'V2Full',
    connected: true,
  },
  {
    id: 'stock-125',
    label: 'Stock 1.2.5 Flash Guard',
    description: 'Connected on Stock125 track triggering ADR-002 Flash wear lockouts.',
    track: 'Stock125',
    connected: true,
  },
  {
    id: 'v2-lite',
    label: 'v2-lite UAC1 Track',
    description: 'Connected on V2Lite track with UAC1 master volume only.',
    track: 'V2Lite',
    connected: true,
  },
  {
    id: 'v2-debug',
    label: 'v2-debug I2C/RAM Console',
    description: 'Connected on V2Debug track exposing ACM8625S I2C and RAM inspection.',
    track: 'V2Debug',
    connected: true,
  },
  {
    id: 'offline',
    label: 'Offline Fail-Closed',
    description: 'Disconnected Fail-Closed state with all hardware write controls disabled.',
    track: 'Stock125',
    connected: false,
  },
  {
    id: 'linux-udev-denied',
    label: 'Linux udev Permission Denied',
    description: 'Linux platform with hidraw permission_denied triggering udev authorization card.',
    track: 'Stock125',
    connected: false,
  },
  {
    id: 'community-error',
    label: 'Community API Error',
    description:
      'Connected V2Full while MOONDROP Hub requests fail with scoped community error (hardware status stays healthy).',
    track: 'V2Full',
    connected: true,
  },
  {
    id: 'ota-streaming',
    label: 'BLE FF15 OTA Streaming (50%)',
    description:
      'Connected V2Full over Bluetooth with BLE FF15 OTA streaming at 837 / 1674 blocks.',
    track: 'V2Full',
    connected: true,
  },
  {
    id: 'ota-post-commit-hold',
    label: 'BLE FF15 Post-Commit Hold',
    description:
      'Connected V2Full after 90 8B FF final ACK inside non-interruptible >= 5s hold countdown.',
    track: 'V2Full',
    connected: true,
  },
  {
    id: 'ota-failed',
    label: 'BLE FF15 OTA Failed',
    description: 'Connected V2Full over Bluetooth with OTA failed and structured error detail.',
    track: 'V2Full',
    connected: true,
  },
  {
    id: 'hid-collision',
    label: 'HID 0x4B Command Collision',
    description:
      'Connected V2Full exhibiting HID command collision and arming next write/query to throw PROTOCOL_ERROR.',
    track: 'V2Full',
    connected: true,
  },
] as const;

export const DEV_SCENARIO_IDS: readonly DevScenarioId[] = DEV_SCENARIOS.map((item) => item.id);

const DEV_SCENARIO_MAP = new Map<string, DevScenarioMeta>(
  DEV_SCENARIOS.map((item) => [item.id, item]),
);

const VALID_TRACKS = new Set<string>(['Stock125', 'V2Lite', 'V2Full', 'V2Debug']);
const VALID_THEMES = new Set<string>(['starlight-monitor', 'sakura-sky', 'vdsf-overdrive']);
const VALID_VIEWS = new Set<string>([
  'console',
  'eq_community',
  'light_sleep',
  'firmware',
  'automation',
  'settings',
  'debug',
]);

export const COMMUNITY_SCENARIO_ERROR: Readonly<CommandError> = {
  code: 'TRANSPORT_IO',
  message: 'COMMUNITY_API_ERROR: MOONDROP Hub service unavailable (code 10042)',
  recoverable: true,
  details: {
    reason: 'community_api_error',
    scope: 'community',
    apiCode: 10042,
    errorCode: 'COMMUNITY_API_ERROR',
  },
};

export const HID_COLLISION_SCENARIO_ERROR: Readonly<CommandError> = {
  code: 'PROTOCOL_ERROR',
  message: 'HID 0x4B command collision: expected 0x09, received 0x23',
  recoverable: true,
  details: {
    reason: 'hid_command_collision',
    expectedCmd: '0x09',
    actualCmd: '0x23',
  },
};

export function isDevScenarioId(value: unknown): value is DevScenarioId {
  return typeof value === 'string' && DEV_SCENARIO_MAP.has(value);
}

export function getDevScenarioMeta(id: DevScenarioId): DevScenarioMeta {
  const found = DEV_SCENARIO_MAP.get(id);
  if (!found) {
    return DEV_SCENARIOS[0];
  }
  return found;
}

export function isValidNavView(value: unknown): value is NavSection {
  return typeof value === 'string' && VALID_VIEWS.has(value);
}

export function isValidDevTrack(value: unknown): value is FirmwareTrack {
  return typeof value === 'string' && VALID_TRACKS.has(value);
}

export function isValidDevTheme(value: unknown): value is StudioThemeId {
  return typeof value === 'string' && VALID_THEMES.has(value);
}

export interface DevQueryOptions {
  scenario?: DevScenarioId;
  track?: FirmwareTrack;
  locale?: StudioLocale;
  theme?: StudioThemeId;
  view?: NavSection;
  platform?: string;
  latencyMs: number;
  bridgeEnabled: boolean;
}

/**
 * 解析开发环境 URL Query 引导参数（仅在 `import.meta.env.DEV` 调用）。
 */
export function parseDevQuery(search?: string): DevQueryOptions {
  const raw =
    search !== undefined ? search : typeof window !== 'undefined' ? window.location.search : '';
  const params = new URLSearchParams(raw);

  const rawScenario = params.get('scenario')?.trim();
  const rawTrack = params.get('track')?.trim();
  const rawLocale = params.get('locale')?.trim();
  const rawTheme = params.get('theme')?.trim();
  const rawView = params.get('view')?.trim();
  const rawPlatform = (params.get('mm3a_platform') ?? params.get('platform'))?.trim().toLowerCase();
  const rawLatency = params.get('latency')?.trim();
  const rawBridge = params.get('bridge')?.trim().toLowerCase();

  let latencyMs = 0;
  if (rawLatency !== undefined && /^\d+$/.test(rawLatency)) {
    const parsed = Number.parseInt(rawLatency, 10);
    if (Number.isSafeInteger(parsed) && parsed >= 0) {
      latencyMs = parsed;
    }
  }

  const bridgeEnabled = rawBridge !== '0' && rawBridge !== 'false';

  return {
    scenario: isDevScenarioId(rawScenario) ? rawScenario : undefined,
    track: isValidDevTrack(rawTrack) ? rawTrack : undefined,
    locale: isStudioLocale(rawLocale) ? rawLocale : undefined,
    theme: isValidDevTheme(rawTheme) ? rawTheme : undefined,
    view: isValidNavView(rawView) ? rawView : undefined,
    platform: rawPlatform || undefined,
    latencyMs,
    bridgeEnabled,
  };
}
