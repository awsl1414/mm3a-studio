import type { Messages } from '../../types';
import { ai } from './ai';
import { automation } from './automation';
import { common } from './common';
import { consoleMessages } from './console';
import { debug } from './debug';
import { easterEggs } from './easter-eggs';
import { eq } from './eq';
import { errors } from './errors';
import { firmware } from './firmware';
import { lightSleep } from './light-sleep';
import { mascot } from './mascot';
import { onboarding } from './onboarding';
import { settings } from './settings';

export const enUS = {
  common,
  console: consoleMessages,
  eq,
  lightSleep,
  firmware,
  debug,
  automation,
  ai,
  settings,
  onboarding,
  easterEggs,
  mascot,
  errors,
} satisfies Messages;
