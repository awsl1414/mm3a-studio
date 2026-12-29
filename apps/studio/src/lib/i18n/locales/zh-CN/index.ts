import { automation } from './automation';
import { common } from './common';
import { consoleMessages } from './console';
import { debug } from './debug';
import { easterEggs } from './easter-eggs';
import { eq } from './eq';
import { errors } from './errors';
import { firmware } from './firmware';
import { lightSleep } from './light-sleep';

export const zhCN = {
  common,
  console: consoleMessages,
  eq,
  lightSleep,
  firmware,
  debug,
  automation,
  easterEggs,
  errors,
} as const;
