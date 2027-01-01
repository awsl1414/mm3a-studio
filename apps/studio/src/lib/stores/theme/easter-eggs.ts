import {
  advanceKonamiProgress,
  advanceSecretKeywordBuffer,
  BADGE_TAP_TRIGGER_COUNT,
  BADGE_TAP_WINDOW_MS,
  isEditableEventTarget,
  KONAMI_SEQUENCE,
  SECRET_ACOUSTIC_QUOTE_COUNT,
} from '../../easter-eggs';
import type { SecretKeywordId } from '../../types';
import type { LogsStore } from '../logs.svelte';

/** 主题彩蛋触发状态机：独立封装 Konami 序列、秘密口令缓冲与徽章连点彩蛋。 */
export class ThemeEasterEggController {
  private konamiIndex = 0;
  private secretKeywordBuffer = '';
  private badgeTapCount = 0;
  private badgeTapWindowStart = 0;
  private quoteCursor = 0;

  constructor(
    private readonly opts: {
      logs: LogsStore;
      onKonamiUnlocked: () => void;
      onSecretKeyword?: (keyword: SecretKeywordId) => void;
      onSecretQuote: (index: number) => void;
    },
  ) {}

  reset(): void {
    this.secretKeywordBuffer = '';
  }

  handleKeydown(event: KeyboardEvent): void {
    if (isEditableEventTarget(event.target)) return;
    this.konamiIndex = advanceKonamiProgress(this.konamiIndex, event.key);
    if (this.konamiIndex >= KONAMI_SEQUENCE.length) {
      this.konamiIndex = 0;
      this.opts.onKonamiUnlocked();
      this.opts.logs.push('INFO', 'EASTER_EGG', 'Konami verified -> unlocked vdsf-overdrive');
    }
    const { nextBuffer, matched } = advanceSecretKeywordBuffer(this.secretKeywordBuffer, event.key);
    this.secretKeywordBuffer = nextBuffer;
    if (matched) this.opts.onSecretKeyword?.(matched);
  }

  tapBrandBadge(): void {
    const now = Date.now();
    if (now - this.badgeTapWindowStart > BADGE_TAP_WINDOW_MS) {
      this.badgeTapCount = 0;
      this.badgeTapWindowStart = now;
    }
    this.badgeTapCount += 1;
    if (this.badgeTapCount >= BADGE_TAP_TRIGGER_COUNT) {
      this.badgeTapCount = 0;
      const nextIndex = this.quoteCursor % SECRET_ACOUSTIC_QUOTE_COUNT;
      this.quoteCursor += 1;
      this.opts.onSecretQuote(nextIndex);
      this.opts.logs.push('INFO', 'EASTER_EGG', `Brand badge quote #${nextIndex + 1}`);
    }
  }
}
