import { clampPreGainDb } from '../constants';
import { recommendedPreGainDb } from '../peq-math';
import type {
  CommunityPresetRemoteDto,
  CommunityScope,
  CommunitySessionDto,
  CommunitySortMode,
  CommunityTagDto,
  PeqBand,
  StorageCommunityFavoriteEntryDto,
} from '../types';

export const KV_KEY_LOCAL_FAVORITE_IDS = 'community.local_favorite_ids';
export const COMMUNITY_REFRESH_TTL_MS = 5 * 60 * 1_000;

export function createSignedOutSession(): CommunitySessionDto {
  return {
    signedIn: false,
    region: 'cn',
    accountHint: null,
    nickname: null,
    expiresAtEpochSec: null,
    username: null,
    userUuid: null,
    email: null,
    bio: null,
    avatarUrl: null,
    avatarDataUrl: null,
    publishedCount: null,
    favoritesCount: null,
  };
}

export function accountIdentityKey(session: CommunitySessionDto): string {
  if (!session.signedIn) {
    return `guest:${session.region}`;
  }
  const id = session.userUuid ?? session.username ?? session.accountHint ?? session.nickname ?? '';
  return `${session.region}:${id}`;
}

export function presetToFavoriteCacheEntry(
  preset: CommunityPresetRemoteDto,
  sortOrder: number,
): StorageCommunityFavoriteEntryDto {
  const now = Date.now();
  return {
    presetId: preset.id,
    region: preset.region,
    title: preset.title || preset.id,
    author: preset.author ?? '',
    summary: preset.summary ?? '',
    preGainDb: clampPreGainDb(preset.preGainDb),
    bands: preset.bands.map((b, index) => ({
      index,
      freqHz: b.freq_hz,
      q: b.q,
      gainDb: b.gain_db,
      filterType: b.filter_type,
      enabled: b.filter_type !== 'Off',
    })),
    tags: [...(preset.tags ?? [])],
    remoteMeta: {
      downloads: preset.downloads,
      likes: preset.likes,
      favoritesCount: preset.favoritesCount,
      commentsCount: preset.commentsCount,
      verified: preset.verified,
      isFeatured: preset.isFeatured,
    },
    sortOrder,
    syncedAt: now,
    createdAt: now,
  };
}

export function normalizeFavoritedList(
  favs: readonly CommunityPresetRemoteDto[],
): CommunityPresetRemoteDto[] {
  return favs.map((item) => ({
    ...item,
    favorited: true,
    favoritesCount: Math.max(item.favoritesCount, 1),
  }));
}

export function syncFavoriteFlagsInList(
  items: readonly CommunityPresetRemoteDto[],
  favIds: ReadonlySet<string>,
): CommunityPresetRemoteDto[] {
  return items.map((item) => {
    const nextFav = favIds.has(item.id);
    if (nextFav === item.favorited && (!nextFav || item.favoritesCount >= 1)) {
      return item;
    }
    return {
      ...item,
      favorited: nextFav,
      favoritesCount: nextFav ? Math.max(item.favoritesCount, 1) : item.favoritesCount,
    };
  });
}

export function clearInteractionFlags(
  items: readonly CommunityPresetRemoteDto[],
): CommunityPresetRemoteDto[] {
  return items.map((item) =>
    item.liked || item.favorited ? { ...item, liked: false, favorited: false } : item,
  );
}

export function resolveAccountFavoritePresets(
  signedIn: boolean,
  hasLoadedFavoritePresets: boolean,
  favoritePresets: readonly CommunityPresetRemoteDto[],
  presets: readonly CommunityPresetRemoteDto[],
  myPresets: readonly CommunityPresetRemoteDto[],
  localFavoriteIds: readonly string[],
): CommunityPresetRemoteDto[] {
  if (signedIn) {
    if (hasLoadedFavoritePresets) {
      return [...favoritePresets];
    }
    const byId = new Map<string, CommunityPresetRemoteDto>();
    for (const item of presets) {
      if (item.favorited) {
        byId.set(item.id, item);
      }
    }
    return [...byId.values()];
  }
  const byId = new Map<string, CommunityPresetRemoteDto>();
  for (const id of localFavoriteIds) {
    if (byId.has(id)) continue;
    const localMatch =
      presets.find((item) => item.id === id) ?? myPresets.find((item) => item.id === id);
    if (localMatch) {
      byId.set(id, localMatch);
    }
  }
  return [...byId.values()];
}

export function computeStaleLocalFavoriteCount(
  localFavoriteIds: readonly string[],
  presets: readonly CommunityPresetRemoteDto[],
  myPresets: readonly CommunityPresetRemoteDto[],
  favoritePresets: readonly CommunityPresetRemoteDto[],
): number {
  if (localFavoriteIds.length === 0) return 0;
  const knownIds = new Set<string>();
  for (const item of presets) knownIds.add(item.id);
  for (const item of myPresets) knownIds.add(item.id);
  for (const item of favoritePresets) knownIds.add(item.id);
  if (knownIds.size === 0) return 0;
  let stale = 0;
  for (const id of localFavoriteIds) {
    if (!knownIds.has(id)) stale += 1;
  }
  return stale;
}

export function resolveTagId(
  selectedTag: string | null,
  tags: readonly CommunityTagDto[],
): string | null {
  const raw = selectedTag?.trim() ?? '';
  if (!raw) return null;
  const matched = tags.find(
    (item) => item.uuid === raw || item.title.toLowerCase() === raw.toLowerCase(),
  );
  return matched ? matched.uuid : raw;
}

export function mergePresetPage(
  currentPresets: readonly CommunityPresetRemoteDto[],
  incomingItems: readonly CommunityPresetRemoteDto[],
  favoritePresets: readonly CommunityPresetRemoteDto[],
  signedIn: boolean,
  append: boolean,
): CommunityPresetRemoteDto[] {
  const favIdSet = signedIn ? new Set(favoritePresets.map((item) => item.id)) : new Set<string>();
  const normalizedItems = incomingItems.map((item) => {
    const isFav = signedIn ? item.favorited || favIdSet.has(item.id) : false;
    return isFav
      ? {
          ...item,
          favorited: true,
          favoritesCount: Math.max(item.favoritesCount, 1),
        }
      : signedIn
        ? item
        : { ...item, liked: false, favorited: false };
  });
  if (!append) {
    return normalizedItems;
  }
  const existing = new Set(currentPresets.map((item) => item.id));
  const added = normalizedItems.filter((item) => !existing.has(item.id));
  return [...currentPresets, ...added];
}

export function filterAndSortPresets(params: {
  scope: CommunityScope;
  session: CommunitySessionDto;
  presets: readonly CommunityPresetRemoteDto[];
  myPresets: readonly CommunityPresetRemoteDto[];
  hasLoadedMyPresets: boolean;
  allFavoritePresets: readonly CommunityPresetRemoteDto[];
  selectedTag: string | null;
  tags: readonly CommunityTagDto[];
  searchQuery: string;
  sort: CommunitySortMode;
}): CommunityPresetRemoteDto[] {
  const {
    scope,
    session,
    presets,
    myPresets,
    hasLoadedMyPresets,
    allFavoritePresets,
    selectedTag,
    tags,
    searchQuery,
    sort,
  } = params;

  let source: CommunityPresetRemoteDto[];
  if (scope === 'mine') {
    if (!session.signedIn) {
      return [];
    }
    if (hasLoadedMyPresets) {
      source = [...myPresets];
    } else {
      const nick = session.nickname;
      const uname = session.username;
      source = presets.filter(
        (item) =>
          (nick !== null && item.author === nick) ||
          (uname !== null && uname !== undefined && item.author === uname),
      );
    }
  } else if (scope === 'featured') {
    source = presets.filter((item) => item.isFeatured || item.verified);
  } else if (scope === 'favorites') {
    source = [...allFavoritePresets];
  } else {
    source = [...presets];
  }

  const trimmedTag = selectedTag?.trim() ?? '';
  if (trimmedTag) {
    const matchedTag = tags.find(
      (tag) => tag.uuid === trimmedTag || tag.title.toLowerCase() === trimmedTag.toLowerCase(),
    );
    const tagNeedles = new Set<string>([trimmedTag.toLowerCase()]);
    if (matchedTag) {
      tagNeedles.add(matchedTag.uuid.toLowerCase());
      tagNeedles.add(matchedTag.title.toLowerCase());
    }
    source = source.filter(
      (item) =>
        tagNeedles.has(item.tag.toLowerCase()) ||
        item.tags.some((t) => tagNeedles.has(t.toLowerCase())),
    );
  }

  const search = searchQuery.trim().toLowerCase();
  if (search) {
    source = source.filter(
      (item) =>
        item.title.toLowerCase().includes(search) ||
        item.summary.toLowerCase().includes(search) ||
        item.author.toLowerCase().includes(search) ||
        item.tag.toLowerCase().includes(search) ||
        item.tags.some((t) => t.toLowerCase().includes(search)),
    );
  }

  source.sort((a, b) => {
    switch (sort) {
      case 'likes':
        return b.likes - a.likes || b.downloads - a.downloads;
      case 'favorites':
        return b.favoritesCount - a.favoritesCount || b.likes - a.likes;
      case 'downloads':
        return b.downloads - a.downloads || b.likes - a.likes;
      case 'comments':
        return b.commentsCount - a.commentsCount || b.likes - a.likes;
      default: {
        const scoreA =
          (a.isFeatured ? 4000 : 0) +
          (a.verified ? 1500 : 0) +
          a.likes * 2 +
          a.favoritesCount * 3 +
          a.downloads * 0.05;
        const scoreB =
          (b.isFeatured ? 4000 : 0) +
          (b.verified ? 1500 : 0) +
          b.likes * 2 +
          b.favoritesCount * 3 +
          b.downloads * 0.05;
        return scoreB - scoreA;
      }
    }
  });

  return source;
}

export function clampCommunityPresetForDevice(
  preset: CommunityPresetRemoteDto,
  sampleRateHz: number,
  maxBands: number,
): { bands: PeqBand[]; preGainDb: number } {
  const safeMax = Math.max(1, maxBands);
  const clampedBands = preset.bands.slice(0, safeMax).map((band, idx) => ({
    ...band,
    index: idx,
  }));
  const safePreGain = clampPreGainDb(
    Math.min(preset.preGainDb, recommendedPreGainDb(clampedBands, sampleRateHz)),
  );
  return { bands: clampedBands, preGainDb: safePreGain };
}
