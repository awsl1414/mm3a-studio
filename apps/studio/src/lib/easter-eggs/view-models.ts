import type { Messages } from '../i18n/types';
import type { ActiveShowState, CommemorativeCardState } from '../stores/ambient.svelte';

export interface ActiveShowBannerView {
  badge: string;
  body: string;
  accentHex: string;
}

export interface CommemorativeCardView {
  badge: string;
  title: string;
  body: string;
  meta: string | null;
  accentHex: string;
}

export function buildActiveShowBannerView(
  show: ActiveShowState | null,
  suppressed: boolean,
  m: Messages,
): ActiveShowBannerView | null {
  if (suppressed || !show) return null;
  const eggs = m.easterEggs;
  if (show.festivalId) {
    const fest = eggs.festivals[show.festivalId];
    return {
      badge: eggs.theater.showBadgeLabel(fest.name),
      body: fest.greeting,
      accentHex: show.accentHex,
    };
  }
  if (show.showId === 'overdrive') {
    return {
      badge: eggs.theater.overdriveBadge,
      body: eggs.moods.secret_overdrive.line,
      accentHex: show.accentHex,
    };
  }
  return {
    badge: eggs.theater.badgeCardTitle,
    body: eggs.theater.badgeRippleSubline,
    accentHex: show.accentHex,
  };
}

export function buildCommemorativeCardView(
  card: CommemorativeCardState | null,
  suppressed: boolean,
  m: Messages,
): CommemorativeCardView | null {
  if (suppressed || !card) return null;
  const eggs = m.easterEggs;
  if (card.source === 'overdrive') {
    return {
      badge: eggs.theater.overdriveBadge,
      title: eggs.moods.secret_overdrive.badge,
      body: eggs.theater.overdriveBody,
      meta: null,
      accentHex: card.accentHex,
    };
  }
  if (card.source === 'badge' && card.quoteIndex !== null) {
    const quote = eggs.secretQuotes[card.quoteIndex % eggs.secretQuotes.length];
    return {
      badge: eggs.theater.badgeCardTitle,
      title: `#${String(card.quoteIndex + 1).padStart(2, '0')}`,
      body: quote,
      meta: null,
      accentHex: card.accentHex,
    };
  }
  if (card.source === 'keyword' && card.keyword) {
    const festName = card.festivalId ? eggs.festivals[card.festivalId].name : null;
    return {
      badge: festName ?? eggs.theater.badgeCardTitle,
      title: card.keyword.toUpperCase(),
      body: eggs.theater.keywords[card.keyword],
      meta: null,
      accentHex: card.accentHex,
    };
  }
  if (card.festivalId) {
    const fest = eggs.festivals[card.festivalId];
    const body =
      card.festivalId === 'christmas' && card.openedDropCount > 1
        ? eggs.giftDrop.surprises[(card.openedDropCount - 2) % eggs.giftDrop.surprises.length]
        : fest.dropSurprise;
    return {
      badge: fest.name,
      title: fest.dropName,
      body,
      meta: eggs.theater.openedCounter(card.openedDropCount),
      accentHex: card.accentHex,
    };
  }
  return null;
}
