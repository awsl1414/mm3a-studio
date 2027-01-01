import { resolveTemporalGreetingId } from '../../easter-eggs';
import type { Messages } from '../../i18n';
import { normalizeCommandError, type StudioTransport } from '../../transport';
import type {
  NotificationDispatchResultDto,
  NotificationPreferencesDto,
  TemporalGreetingId,
} from '../../types';
import type { LogsStore } from '../logs.svelte';
import { formatLocalDateKey } from './helpers';

/** 启动挂载后执行一次深夜伴听 / 节日问候检查，严格按自然日 `YYYY-MM-DD:<id>` 去重。 */
export async function dispatchTemporalGreeting(params: {
  transport: StudioTransport;
  messages: Messages;
  notifications: NotificationPreferencesDto;
  logs: LogsStore;
  now?: Date;
  onMarkShown: (dedupeKey: string) => void;
}): Promise<{
  greetingId: TemporalGreetingId | null;
  result: NotificationDispatchResultDto | null;
}> {
  const now = params.now ?? new Date();
  const greetingId = resolveTemporalGreetingId(now);
  if (!greetingId) return { greetingId: null, result: null };

  if (!params.notifications.enabled) {
    return {
      greetingId,
      result: {
        sent: false,
        permission: 'granted',
        skipReason: 'disabledByUser',
        errorMessage: null,
      },
    };
  }
  if (!params.notifications.categories.careGreetings) {
    return {
      greetingId,
      result: {
        sent: false,
        permission: 'granted',
        skipReason: 'categoryDisabled',
        errorMessage: null,
      },
    };
  }

  const dedupeKey = `${formatLocalDateKey(now)}:${greetingId}`;
  if (params.notifications.lastGreetingNoticeKey === dedupeKey) {
    return {
      greetingId,
      result: {
        sent: false,
        permission: 'granted',
        skipReason: 'alreadyShownToday',
        errorMessage: null,
      },
    };
  }

  const greeting = params.messages.easterEggs.greetings[greetingId];
  try {
    const result = await params.transport.sendSystemNotification({
      category: 'careGreetings',
      title: greeting.badge,
      body: greeting.message,
      dedupeKey,
      cooldownMs: null,
    });
    if (result.sent || result.skipReason === 'alreadyShownToday') {
      params.onMarkShown(dedupeKey);
    } else if (result.errorMessage) {
      params.logs.push(
        'WARN',
        'NOTIFICATIONS',
        `Temporal greeting skipped (${result.skipReason ?? 'unknown'}): ${result.errorMessage}`,
      );
    }
    return { greetingId, result };
  } catch (err) {
    const normalized = normalizeCommandError(err);
    params.logs.push('WARN', 'NOTIFICATIONS', `Temporal greeting failed: ${normalized.message}`);
    return {
      greetingId,
      result: {
        sent: false,
        permission: 'unsupported',
        skipReason: 'pluginError',
        errorMessage: normalized.message,
      },
    };
  }
}
