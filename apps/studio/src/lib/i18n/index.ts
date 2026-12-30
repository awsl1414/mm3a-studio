import { enUS } from './locales/en-US';
import { zhCN } from './locales/zh-CN';
import type { Messages, StudioLocale } from './types';

export { formatActionNotice } from './action-notice';
export { formatCommandError } from './error-formatter';
export {
  I18nStore,
  i18nStore,
  type StudioWindowKind,
} from './i18n.svelte';
export {
  DEFAULT_LOCALE,
  type DeepMessageShape,
  isStudioLocale,
  type Messages,
  type StudioLocale,
  SUPPORTED_LOCALES,
} from './types';
export { enUS, zhCN };

export function getMessages(locale: StudioLocale): Messages {
  return locale === 'en-US' ? enUS : zhCN;
}
