import { clampPreGainDb } from '../constants';
import { recommendedPreGainDb } from '../peq-math';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  ActionNotice,
  CommandError,
  CommunityCommentDto,
  CommunityListParams,
  CommunityLoginRequest,
  CommunityPresetRemoteDto,
  CommunityRegion,
  CommunityRegisterRequest,
  CommunityRegisterResultDto,
  CommunityScope,
  CommunitySessionDto,
  CommunitySortMode,
  CommunityTagDto,
  PeqBand,
  PublishPresetRequest,
  StorageCommunityFavoriteEntryDto,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';
import type { LogsStore } from './logs.svelte';

const KV_KEY_LOCAL_FAVORITE_IDS = 'community.local_favorite_ids';
const COMMUNITY_REFRESH_TTL_MS = 5 * 60 * 1_000;

function presetToFavoriteCacheEntry(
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

export interface CommunityStoreOptions {
  logs: LogsStore;
  onNotice?: (notice: ActionNotice) => void;
  getDefaultPeqPayload?: () => { bands: PeqBand[]; preGainDb: number };
  getSampleRateHz?: () => number;
  getMaxPeqBands?: () => number;
  shouldPersistPeqProfile?: () => boolean;
  applyPeqBandsToDevice?: (
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
    title: string,
    presetId: string,
  ) => Promise<boolean>;
}

/**
 * 水月雨官方社区（MOONDROP Hub）专责领域 Store：
 * - 单一数据源承载账号会话、预设列表、收藏/我的发布、标签与评论状态；
 * - 所有异步读查询均接入 `LatestRequestGate`，彻底消除快速切标签/搜索/翻页时的乱序覆写与 `loading` 闪烁；
 * - 所有社区错误均打标 `details.scope = 'community'`，绝不污染硬件连接状态灯。
 */
export class CommunityStore {
  session = $state<CommunitySessionDto>({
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
  });
  presets = $state<CommunityPresetRemoteDto[]>([]);
  authError = $state<CommandError | null>(null);
  error = $state<CommandError | null>(null);
  commentsError = $state<CommandError | null>(null);
  scope = $state<CommunityScope>('all');
  sort = $state<CommunitySortMode>('downloads');
  selectedTag = $state<string | null>(null);
  searchQuery = $state('');
  tags = $state<CommunityTagDto[]>([]);
  localFavoriteIds = $state<string[]>([]);
  favoritePresets = $state<CommunityPresetRemoteDto[]>([]);
  hasLoadedFavoritePresets = $state(false);
  myPresets = $state<CommunityPresetRemoteDto[]>([]);
  hasLoadedMyPresets = $state(false);
  totalCount = $state(0);
  currentPage = $state(1);
  pageSize = $state(20);
  hasMore = $state(false);
  loadingMore = $state(false);

  private searchLoading = $state(false);
  private refreshLoading = $state(false);
  private favoritesLoading = $state(false);
  private manualLoading = $state(false);

  private transport: StudioTransport | null = null;
  private readonly logs: LogsStore;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly getDefaultPeqPayload?: () => { bands: PeqBand[]; preGainDb: number };
  private readonly getSampleRateHz?: () => number;
  private readonly getMaxPeqBands?: () => number;
  private readonly shouldPersistPeqProfile?: () => boolean;
  private readonly applyPeqBandsToDevice?: (
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
    title: string,
    presetId: string,
  ) => Promise<boolean>;

  private readonly searchGate = new LatestRequestGate();
  private readonly loadMoreGate = new LatestRequestGate();
  private readonly refreshGate = new LatestRequestGate();
  private readonly favoritesGate = new LatestRequestGate();
  private readonly mineGate = new LatestRequestGate();
  private readonly tagsGate = new LatestRequestGate();
  private readonly commentsGate = new LatestRequestGate();
  private readonly storageFavoritesGate = new LatestRequestGate();

  private communityLastLoadedAt: number | null = null;
  private communityRefreshPromise: Promise<void> | null = null;

  get loading(): boolean {
    return this.searchLoading || this.refreshLoading || this.favoritesLoading || this.manualLoading;
  }

  set loading(value: boolean) {
    this.manualLoading = value;
    if (!value) {
      this.searchLoading = false;
      this.refreshLoading = false;
      this.favoritesLoading = false;
    }
  }

  signedIn = $derived(this.session.signedIn);
  accountName = $derived(this.session.nickname ?? this.session.accountHint);

  /**
   * 合并远端云收藏（已登录）与本机收藏的完整收藏预设列表，
   * 避免受公共列表第一页截断，同时保留访客态或尚未同步的本机收藏。
   */
  allFavoritePresets = $derived.by<CommunityPresetRemoteDto[]>(() => {
    const byId = new Map<string, CommunityPresetRemoteDto>();
    if (this.session.signedIn) {
      if (this.hasLoadedFavoritePresets) {
        for (const item of this.favoritePresets) {
          byId.set(item.id, item);
        }
      } else {
        for (const item of this.presets) {
          if (item.favorited) {
            byId.set(item.id, item);
          }
        }
      }
    }
    for (const id of this.localFavoriteIds) {
      if (byId.has(id)) continue;
      const localMatch =
        this.presets.find((item) => item.id === id) ??
        this.myPresets.find((item) => item.id === id);
      if (localMatch) {
        byId.set(id, localMatch);
      }
    }
    return [...byId.values()];
  });

  staleLocalFavoriteCount = $derived.by<number>(() => {
    if (this.localFavoriteIds.length === 0) return 0;
    const knownIds = new Set<string>();
    for (const item of this.presets) knownIds.add(item.id);
    for (const item of this.myPresets) knownIds.add(item.id);
    for (const item of this.favoritePresets) knownIds.add(item.id);
    if (knownIds.size === 0) return 0;
    let stale = 0;
    for (const id of this.localFavoriteIds) {
      if (!knownIds.has(id)) stale += 1;
    }
    return stale;
  });

  sortedPresets = $derived.by<CommunityPresetRemoteDto[]>(() => {
    const scope = this.scope;
    let source: CommunityPresetRemoteDto[];

    if (scope === 'mine') {
      if (!this.session.signedIn) {
        return [];
      }
      if (this.hasLoadedMyPresets) {
        source = [...this.myPresets];
      } else {
        const nick = this.session.nickname;
        const uname = this.session.username;
        source = this.presets.filter(
          (item) =>
            (nick !== null && item.author === nick) ||
            (uname !== null && uname !== undefined && item.author === uname),
        );
      }
    } else if (scope === 'featured') {
      source = this.presets.filter((item) => item.isFeatured || item.verified);
    } else if (scope === 'favorites') {
      source = [...this.allFavoritePresets];
    } else {
      source = [...this.presets];
    }

    const selectedTag = this.selectedTag?.trim() ?? '';
    if (selectedTag) {
      const matchedTag = this.tags.find(
        (tag) => tag.uuid === selectedTag || tag.title.toLowerCase() === selectedTag.toLowerCase(),
      );
      const tagNeedles = new Set<string>([selectedTag.toLowerCase()]);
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

    const search = this.searchQuery.trim().toLowerCase();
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

    const sortMode = this.sort;
    source.sort((a, b) => {
      switch (sortMode) {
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
  });

  constructor(options: CommunityStoreOptions) {
    this.logs = options.logs;
    this.onNotice = options.onNotice;
    this.getDefaultPeqPayload = options.getDefaultPeqPayload;
    this.getSampleRateHz = options.getSampleRateHz;
    this.getMaxPeqBands = options.getMaxPeqBands;
    this.shouldPersistPeqProfile = options.shouldPersistPeqProfile;
    this.applyPeqBandsToDevice = options.applyPeqBandsToDevice;
  }

  attachTransport(transport: StudioTransport | null): void {
    this.transport = transport;
  }

  clearAuthError(): void {
    this.authError = null;
  }

  private invalidateReadGates(): void {
    this.searchGate.invalidate();
    this.loadMoreGate.invalidate();
    this.refreshGate.invalidate();
    this.favoritesGate.invalidate();
    this.mineGate.invalidate();
    this.tagsGate.invalidate();
    this.commentsGate.invalidate();
    this.storageFavoritesGate.invalidate();
    this.pendingPresetOps.clear();
    this.communityRefreshPromise = null;
    this.searchLoading = false;
    this.loadingMore = false;
    this.refreshLoading = false;
    this.favoritesLoading = false;
  }

  private readonly pendingPresetOps = new Set<string>();

  destroy(): void {
    this.invalidateReadGates();
    this.transport = null;
  }

  private tagCommunityError(err: CommandError): CommandError {
    return {
      ...err,
      details: {
        ...err.details,
        scope: 'community',
      },
    };
  }

  private async runQuery<T>(
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null> {
    if (!this.transport) {
      if (!isCurrent || isCurrent()) {
        this.error = this.tagCommunityError({
          code: 'DEVICE_NOT_FOUND',
          message: 'Transport is not initialized yet',
          recoverable: true,
          details: { reason: 'no_transport' },
        });
      }
      return null;
    }
    try {
      const result = await action(this.transport);
      if (!isCurrent || isCurrent()) {
        this.error = null;
      }
      return result;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      if (!isCurrent || isCurrent()) {
        this.error = normalized;
      }
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  private async runAuthAction<T>(
    action: (transport: StudioTransport) => Promise<T>,
  ): Promise<T | null> {
    if (!this.transport) {
      this.authError = this.tagCommunityError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      return null;
    }
    this.authError = null;
    try {
      return await action(this.transport);
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      this.authError = normalized;
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  async reloadFavoritesFromStorage(): Promise<void> {
    const transport = this.transport;
    if (!transport) return;
    const ticket = this.storageFavoritesGate.next();
    const mergedIds = new Set<string>();
    try {
      await Promise.all([
        transport.storageListCommunityFavorites
          ? transport
              .storageListCommunityFavorites()
              .then((cached) => {
                for (const entry of cached) {
                  mergedIds.add(entry.presetId);
                }
              })
              .catch((err) => {
                const normalized = normalizeCommandError(err);
                this.logs.push(
                  'WARN',
                  'STORAGE',
                  `reload favorite cache failed: ${normalized.message}`,
                );
              })
          : Promise.resolve(),
        transport.storageGetKvNamespace
          ? transport
              .storageGetKvNamespace('community')
              .then((entries) => {
                const idsEntry = entries.find((e) => e.key === KV_KEY_LOCAL_FAVORITE_IDS);
                if (idsEntry && Array.isArray(idsEntry.value)) {
                  for (const item of idsEntry.value) {
                    if (typeof item === 'string' && item.length > 0) {
                      mergedIds.add(item);
                    }
                  }
                }
              })
              .catch((err) => {
                const normalized = normalizeCommandError(err);
                this.logs.push(
                  'WARN',
                  'STORAGE',
                  `reload local favorite ids failed: ${normalized.message}`,
                );
              })
          : Promise.resolve(),
      ]);
      if (this.storageFavoritesGate.isLatest(ticket)) {
        this.localFavoriteIds = Array.from(mergedIds);
      }
    } finally {
      this.storageFavoritesGate.settle(ticket);
    }
  }

  private persistLocalFavorites(ids: readonly string[]): void {
    const transport = this.transport;
    if (!transport) return;
    if (transport.storageSetKvEntry) {
      void transport
        .storageSetKvEntry(KV_KEY_LOCAL_FAVORITE_IDS, 'community', [...ids])
        .catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logs.push(
            'WARN',
            'STORAGE',
            `persist local favorite ids failed: ${normalized.code}: ${normalized.message}`,
          );
        });
    }
    if (transport.storageSyncCommunityFavorites) {
      const presetMap = new Map<string, CommunityPresetRemoteDto>();
      for (const p of this.favoritePresets) presetMap.set(p.id, p);
      for (const p of this.presets) {
        if (!presetMap.has(p.id)) presetMap.set(p.id, p);
      }
      const cacheEntries: StorageCommunityFavoriteEntryDto[] = [];
      ids.forEach((id, idx) => {
        const preset = presetMap.get(id);
        if (preset && preset.bands.length > 0) {
          cacheEntries.push(presetToFavoriteCacheEntry(preset, idx));
        }
      });
      if (cacheEntries.length > 0) {
        void transport.storageSyncCommunityFavorites(cacheEntries, null).catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logs.push(
            'WARN',
            'STORAGE',
            `sync community favorites cache failed: ${normalized.code}: ${normalized.message}`,
          );
        });
      }
    }
  }

  isPresetFavorited(presetId: string): boolean {
    if (this.session.signedIn) {
      if (this.favoritePresets.some((item) => item.id === presetId)) {
        return true;
      }
      if (!this.hasLoadedFavoritePresets) {
        const found =
          this.presets.find((item) => item.id === presetId) ??
          this.myPresets.find((item) => item.id === presetId);
        if (found?.favorited) {
          return true;
        }
      }
    }
    return this.localFavoriteIds.includes(presetId);
  }

  private buildListParams(page = 1): CommunityListParams {
    return {
      query: this.searchQuery.trim() || null,
      tagId: this.resolveSelectedTagId(),
      page,
      pageSize: this.pageSize,
      sort: this.sort,
      featuredOnly: this.scope === 'featured' ? true : null,
    };
  }

  private applyPageResult(
    pageResult: {
      items: CommunityPresetRemoteDto[];
      total: number;
      page: number;
      pageSize: number;
      hasMore: boolean;
    },
    append: boolean,
  ): void {
    const favIdSet = new Set(this.favoritePresets.map((item) => item.id));
    const normalizedItems = pageResult.items.map((item) => {
      const isFav = item.favorited || favIdSet.has(item.id);
      return isFav
        ? {
            ...item,
            favorited: true,
            favoritesCount: Math.max(item.favoritesCount, 1),
          }
        : item;
    });
    if (append) {
      const existing = new Set(this.presets.map((item) => item.id));
      const added = normalizedItems.filter((item) => !existing.has(item.id));
      this.presets = [...this.presets, ...added];
    } else {
      this.presets = normalizedItems;
    }
    this.totalCount = Math.max(pageResult.total, this.presets.length);
    this.currentPage = pageResult.page;
    this.hasMore = pageResult.hasMore;
  }

  setScope(scope: CommunityScope): void {
    const prevScope = this.scope;
    this.scope = scope;
    if (scope === 'mine' && this.session.signedIn && this.transport) {
      void this.loadMyPresets();
    } else if (scope === 'favorites' && this.session.signedIn && this.transport) {
      void this.refreshFavoritePresets();
    } else if (
      this.transport &&
      scope !== prevScope &&
      (scope === 'all' || scope === 'featured') &&
      (prevScope === 'all' || prevScope === 'featured')
    ) {
      void this.searchPresets();
    }
  }

  setSort(sort: CommunitySortMode): void {
    if (this.sort === sort) return;
    this.sort = sort;
    if (this.transport && (this.scope === 'all' || this.scope === 'featured')) {
      void this.searchPresets();
    }
  }

  private resolveSelectedTagId(): string | null {
    const raw = this.selectedTag?.trim() ?? '';
    if (!raw) return null;
    const matched = this.tags.find(
      (item) => item.uuid === raw || item.title.toLowerCase() === raw.toLowerCase(),
    );
    return matched ? matched.uuid : raw;
  }

  setTag(tag: string | null): void {
    const trimmed = tag?.trim() ?? '';
    if (!trimmed) {
      this.selectedTag = null;
      return;
    }
    const matched = this.tags.find(
      (item) => item.uuid === trimmed || item.title.toLowerCase() === trimmed.toLowerCase(),
    );
    this.selectedTag = matched ? matched.uuid : trimmed;
  }

  async loadMyPresets(): Promise<CommunityPresetRemoteDto[]> {
    const ticket = this.mineGate.next();
    try {
      const mine = await this.runQuery(
        (t) => t.listMyCommunityPresets(),
        () => this.mineGate.isLatest(ticket),
      );
      if (mine && this.mineGate.isLatest(ticket)) {
        this.myPresets = mine;
        this.hasLoadedMyPresets = true;
      }
      return this.myPresets;
    } finally {
      this.mineGate.settle(ticket);
    }
  }

  async refreshFavoritePresets(): Promise<CommunityPresetRemoteDto[]> {
    if (!this.transport || !this.session.signedIn) {
      return this.allFavoritePresets;
    }
    const ticket = this.favoritesGate.next();
    this.favoritesLoading = true;
    try {
      const favs = await this.runQuery(
        (t) => t.listCommunityFavorites(),
        () => this.favoritesGate.isLatest(ticket),
      );
      if (!favs || !this.favoritesGate.isLatest(ticket)) {
        return this.favoritePresets;
      }
      const normalized = favs.map((item) => ({
        ...item,
        favorited: true,
        favoritesCount: Math.max(item.favoritesCount, 1),
      }));
      this.favoritePresets = normalized;
      this.hasLoadedFavoritePresets = true;
      const favIdSet = new Set(normalized.map((item) => item.id));
      this.presets = this.presets.map((item) => {
        const nextFav = favIdSet.has(item.id);
        if (nextFav === item.favorited && (!nextFav || item.favoritesCount >= 1)) {
          return item;
        }
        return {
          ...item,
          favorited: nextFav,
          favoritesCount: nextFav ? Math.max(item.favoritesCount, 1) : item.favoritesCount,
        };
      });
      this.myPresets = this.myPresets.map((item) => {
        const nextFav = favIdSet.has(item.id);
        if (nextFav === item.favorited && (!nextFav || item.favoritesCount >= 1)) {
          return item;
        }
        return {
          ...item,
          favorited: nextFav,
          favoritesCount: nextFav ? Math.max(item.favoritesCount, 1) : item.favoritesCount,
        };
      });
      this.session = {
        ...this.session,
        favoritesCount: normalized.length,
      };
      return normalized;
    } finally {
      if (this.favoritesGate.isLatest(ticket)) {
        this.favoritesLoading = false;
      }
      this.favoritesGate.settle(ticket);
    }
  }

  pruneStaleLocalFavorites(): number {
    if (this.localFavoriteIds.length === 0) return 0;
    const knownIds = new Set<string>();
    for (const item of this.presets) knownIds.add(item.id);
    for (const item of this.myPresets) knownIds.add(item.id);
    for (const item of this.favoritePresets) knownIds.add(item.id);
    if (knownIds.size === 0) return 0;
    const kept = this.localFavoriteIds.filter((id) => knownIds.has(id));
    const removed = this.localFavoriteIds.length - kept.length;
    if (removed > 0) {
      this.localFavoriteIds = kept;
      this.persistLocalFavorites(kept);
    }
    return removed;
  }

  async loadTags(): Promise<CommunityTagDto[]> {
    const ticket = this.tagsGate.next();
    try {
      const tags = await this.runQuery(
        (t) => t.listCommunityTags(),
        () => this.tagsGate.isLatest(ticket),
      );
      if (tags && this.tagsGate.isLatest(ticket)) {
        this.tags = tags;
        return tags;
      }
      return this.tags;
    } finally {
      this.tagsGate.settle(ticket);
    }
  }

  async loadState(query?: string): Promise<void> {
    if (!this.transport) return;
    if (query !== undefined) {
      this.searchQuery = query;
    }
    this.loadMoreGate.invalidate();
    this.loadingMore = false;
    const ticket = this.searchGate.next();
    this.searchLoading = true;
    const transport = this.transport;
    const listParams = this.buildListParams(1);
    try {
      const [sessionRes, presetsRes] = await Promise.allSettled([
        transport.getCommunitySession(),
        transport.listCommunityPresets(listParams),
      ]);
      if (!this.searchGate.isLatest(ticket)) return;
      let batchError: CommandError | null = null;
      if (sessionRes.status === 'fulfilled') {
        this.session = sessionRes.value;
      } else {
        batchError = this.tagCommunityError(normalizeCommandError(sessionRes.reason));
        this.logs.push('WARN', 'MOONDROP_HUB', `${batchError.code}: ${batchError.message}`);
      }
      if (presetsRes.status === 'fulfilled') {
        this.applyPageResult(presetsRes.value, false);
      } else {
        const err = this.tagCommunityError(normalizeCommandError(presetsRes.reason));
        this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
        batchError = batchError ?? err;
      }
      this.error = batchError;
    } finally {
      if (this.searchGate.isLatest(ticket)) {
        this.searchLoading = false;
      }
      this.searchGate.settle(ticket);
    }
  }

  async refreshAll(options?: { force?: boolean }): Promise<void> {
    if (!this.transport) return;
    if (this.communityRefreshPromise) {
      return this.communityRefreshPromise;
    }
    if (
      options?.force === false &&
      this.communityLastLoadedAt !== null &&
      Date.now() - this.communityLastLoadedAt < COMMUNITY_REFRESH_TTL_MS
    ) {
      return;
    }
    this.loadMoreGate.invalidate();
    this.loadingMore = false;
    const ticket = this.refreshGate.next();
    this.refreshLoading = true;
    const transport = this.transport;
    const listParams = this.buildListParams(1);
    const task = (async () => {
      try {
        const [sessionRes, presetsRes, tagsRes] = await Promise.allSettled([
          transport.getCommunitySession(),
          transport.listCommunityPresets(listParams),
          transport.listCommunityTags(),
        ]);
        if (!this.refreshGate.isLatest(ticket)) return;
        let batchError: CommandError | null = null;
        if (sessionRes.status === 'fulfilled') {
          this.session = sessionRes.value;
        } else {
          batchError = this.tagCommunityError(normalizeCommandError(sessionRes.reason));
          this.logs.push('WARN', 'MOONDROP_HUB', `${batchError.code}: ${batchError.message}`);
        }
        if (presetsRes.status === 'fulfilled') {
          this.applyPageResult(presetsRes.value, false);
        } else {
          const err = this.tagCommunityError(normalizeCommandError(presetsRes.reason));
          this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
          batchError = batchError ?? err;
        }
        if (tagsRes.status === 'fulfilled') {
          this.tags = tagsRes.value;
        } else {
          const err = this.tagCommunityError(normalizeCommandError(tagsRes.reason));
          this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
          batchError = batchError ?? err;
        }

        if (this.session.signedIn) {
          const [mineRes, favsRes] = await Promise.allSettled([
            transport.listMyCommunityPresets(),
            transport.listCommunityFavorites(),
          ]);
          if (!this.refreshGate.isLatest(ticket)) return;
          if (mineRes.status === 'fulfilled') {
            this.myPresets = mineRes.value;
            this.hasLoadedMyPresets = true;
          } else {
            const err = this.tagCommunityError(normalizeCommandError(mineRes.reason));
            this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
            batchError = batchError ?? err;
          }
          if (favsRes.status === 'fulfilled') {
            const normalizedFavs = favsRes.value.map((item) => ({
              ...item,
              favorited: true,
              favoritesCount: Math.max(item.favoritesCount, 1),
            }));
            this.favoritePresets = normalizedFavs;
            this.hasLoadedFavoritePresets = true;
            const favIds = new Set(normalizedFavs.map((item) => item.id));
            this.presets = this.presets.map((item) => {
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
            this.myPresets = this.myPresets.map((item) => {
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
            this.session = {
              ...this.session,
              favoritesCount: normalizedFavs.length,
            };
          } else {
            const err = this.tagCommunityError(normalizeCommandError(favsRes.reason));
            this.logs.push('WARN', 'MOONDROP_HUB', `${err.code}: ${err.message}`);
            batchError = batchError ?? err;
          }
        } else {
          this.myPresets = [];
          this.hasLoadedMyPresets = false;
          this.favoritePresets = [];
          this.hasLoadedFavoritePresets = false;
        }

        if (batchError) {
          this.error = batchError;
        } else {
          this.communityLastLoadedAt = Date.now();
          this.error = null;
        }
      } finally {
        if (this.refreshGate.isLatest(ticket)) {
          this.refreshLoading = false;
          this.communityRefreshPromise = null;
        }
        this.refreshGate.settle(ticket);
      }
    })();

    this.communityRefreshPromise = task;
    return task;
  }

  async searchPresets(query?: string): Promise<void> {
    if (query !== undefined) {
      this.searchQuery = query;
    }
    this.loadMoreGate.invalidate();
    this.loadingMore = false;
    const listParams = this.buildListParams(1);
    const ticket = this.searchGate.next();
    this.searchLoading = true;
    try {
      const pageResult = await this.runQuery(
        (t) => t.listCommunityPresets(listParams),
        () => this.searchGate.isLatest(ticket),
      );
      if (pageResult && this.searchGate.isLatest(ticket)) {
        this.applyPageResult(pageResult, false);
      }
    } finally {
      if (this.searchGate.isLatest(ticket)) {
        this.searchLoading = false;
      }
      this.searchGate.settle(ticket);
    }
  }

  async loadMorePresets(): Promise<void> {
    if (
      !this.transport ||
      this.loading ||
      this.loadingMore ||
      !this.hasMore ||
      (this.scope !== 'all' && this.scope !== 'featured')
    ) {
      return;
    }
    const nextPage = this.currentPage + 1;
    const listParams = this.buildListParams(nextPage);
    const ticket = this.loadMoreGate.next();
    this.loadingMore = true;
    try {
      const pageResult = await this.runQuery(
        (t) => t.listCommunityPresets(listParams),
        () => this.loadMoreGate.isLatest(ticket),
      );
      if (pageResult && this.loadMoreGate.isLatest(ticket)) {
        this.applyPageResult(pageResult, true);
      }
    } finally {
      if (this.loadMoreGate.isLatest(ticket)) {
        this.loadingMore = false;
      }
      this.loadMoreGate.settle(ticket);
    }
  }

  async login(req: CommunityLoginRequest): Promise<boolean> {
    const session = await this.runAuthAction((t) => t.loginCommunity(req));
    if (!session) return false;
    this.invalidateReadGates();
    this.session = session;
    this.authError = null;
    // 严禁在日志中输出明文密码、验证码或 Token。
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Session authenticated (region=${session.region}, authMode=${req.authMode})`,
    );
    this.onNotice?.({ kind: 'community_signed_in', region: session.region });
    if (this.scope === 'favorites') {
      void this.refreshFavoritePresets();
    } else if (this.scope === 'mine') {
      void this.loadMyPresets();
    }
    return true;
  }

  async sendEmailCode(region: CommunityRegion, email: string): Promise<boolean> {
    const res = await this.runAuthAction(async (t) => {
      await t.communitySendEmailCode(region, email);
      return true;
    });
    if (!res) return false;
    this.logs.push('INFO', 'MOONDROP_HUB', `Email verification code sent (region=${region})`);
    return true;
  }

  async register(request: CommunityRegisterRequest): Promise<CommunityRegisterResultDto | null> {
    const result = await this.runAuthAction((t) => t.communityRegister(request));
    if (!result) return null;
    this.authError = null;
    // 严禁在日志中输出明文密码、验证码或完整邮箱。
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Account registered (region=${result.region}, username=${result.username})`,
    );
    this.onNotice?.({ kind: 'community_registered', username: result.username });
    return result;
  }

  async openWeb(region: CommunityRegion): Promise<string | null> {
    const url = await this.runAuthAction((t) => t.openCommunityWeb(region));
    if (!url) return null;
    this.logs.push('INFO', 'MOONDROP_HUB', `Opened official web portal (${url})`);
    this.onNotice?.({ kind: 'community_web_opened' });
    return url;
  }

  async logout(): Promise<boolean> {
    const session = await this.runQuery((t) => t.logoutCommunity());
    if (!session) return false;
    this.invalidateReadGates();
    this.session = session;
    this.authError = null;
    this.myPresets = [];
    this.hasLoadedMyPresets = false;
    this.favoritePresets = [];
    this.hasLoadedFavoritePresets = false;
    this.logs.push('INFO', 'MOONDROP_HUB', 'Signed out of MOONDROP Hub');
    this.onNotice?.({ kind: 'community_signed_out' });
    return true;
  }

  async toggleLike(presetId: string): Promise<boolean> {
    const opKey = `like:${presetId}`;
    if (this.pendingPresetOps.has(opKey)) {
      return false;
    }
    this.pendingPresetOps.add(opKey);
    try {
      const result = await this.runQuery((t) => t.toggleCommunityLike(presetId));
      if (!result) return false;
      this.presets = this.presets.map((item) =>
        item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item,
      );
      this.myPresets = this.myPresets.map((item) =>
        item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item,
      );
      this.favoritePresets = this.favoritePresets.map((item) =>
        item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item,
      );
      return true;
    } finally {
      this.pendingPresetOps.delete(opKey);
    }
  }

  async toggleFavorite(presetId: string): Promise<boolean> {
    const opKey = `fav:${presetId}`;
    if (this.pendingPresetOps.has(opKey)) {
      return false;
    }
    this.pendingPresetOps.add(opKey);
    try {
      if (this.session.signedIn && this.transport) {
        const result = await this.runQuery((t) => t.toggleCommunityFavorite(presetId));
        if (!result) return false;
        const prevItem =
          this.favoritePresets.find((item) => item.id === presetId) ??
          this.presets.find((item) => item.id === presetId) ??
          this.myPresets.find((item) => item.id === presetId);
        const prevFavorited = prevItem
          ? prevItem.favorited
          : this.localFavoriteIds.includes(presetId);

        // 仅原地合并 favorited 与 favoritesCount，绝不用部分响应整对象覆盖完整预设；
        // 收藏为 true 时保证计数至少为 1，消除服务端缓存延迟导致的「★ 0」矛盾态。
        const effectiveFavoritesCount = result.favorited
          ? Math.max(result.favoritesCount, 1)
          : Math.max(0, result.favoritesCount);
        this.presets = this.presets.map((item) =>
          item.id === presetId
            ? { ...item, favorited: result.favorited, favoritesCount: effectiveFavoritesCount }
            : item,
        );
        this.myPresets = this.myPresets.map((item) =>
          item.id === presetId
            ? { ...item, favorited: result.favorited, favoritesCount: effectiveFavoritesCount }
            : item,
        );
        if (result.favorited) {
          const existsInFavs = this.favoritePresets.some((item) => item.id === presetId);
          if (existsInFavs) {
            this.favoritePresets = this.favoritePresets.map((item) =>
              item.id === presetId
                ? { ...item, favorited: true, favoritesCount: effectiveFavoritesCount }
                : item,
            );
          } else if (prevItem) {
            this.favoritePresets = [
              { ...prevItem, favorited: true, favoritesCount: effectiveFavoritesCount },
              ...this.favoritePresets,
            ];
          }
        } else {
          this.favoritePresets = this.favoritePresets.filter((item) => item.id !== presetId);
        }
        const nextLocal = result.favorited
          ? Array.from(new Set([...this.localFavoriteIds, presetId]))
          : this.localFavoriteIds.filter((id) => id !== presetId);
        this.localFavoriteIds = nextLocal;
        this.persistLocalFavorites(nextLocal);

        const knownFavCount = this.hasLoadedFavoritePresets
          ? this.favoritePresets.length
          : this.presets.filter((item) => item.favorited).length;
        const currentSessionCount = this.session.favoritesCount;
        let nextSessionFavCount: number;
        if (typeof currentSessionCount === 'number') {
          if (result.favorited && !prevFavorited) {
            nextSessionFavCount = currentSessionCount + 1;
          } else if (!result.favorited && prevFavorited) {
            nextSessionFavCount = Math.max(0, currentSessionCount - 1);
          } else {
            nextSessionFavCount = Math.max(currentSessionCount, knownFavCount);
          }
        } else {
          nextSessionFavCount = knownFavCount;
        }
        this.session = { ...this.session, favoritesCount: nextSessionFavCount };
        return true;
      }

      const exists = this.localFavoriteIds.includes(presetId);
      const nextLocal = exists
        ? this.localFavoriteIds.filter((id) => id !== presetId)
        : [...this.localFavoriteIds, presetId];
      this.localFavoriteIds = nextLocal;
      this.persistLocalFavorites(nextLocal);
      this.presets = this.presets.map((item) =>
        item.id === presetId
          ? {
              ...item,
              favorited: !exists,
              favoritesCount: Math.max(0, item.favoritesCount + (exists ? -1 : 1)),
            }
          : item,
      );
      return true;
    } finally {
      this.pendingPresetOps.delete(opKey);
    }
  }

  async loadComments(presetId: string): Promise<CommunityCommentDto[]> {
    const ticket = this.commentsGate.next();
    if (!this.transport) {
      const err = this.tagCommunityError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      this.commentsError = err;
      this.commentsGate.settle(ticket);
      throw err;
    }
    this.commentsError = null;
    try {
      const comments = await this.transport.listCommunityComments(presetId);
      if (this.commentsGate.isLatest(ticket)) {
        this.commentsError = null;
      }
      return comments;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      if (this.commentsGate.isLatest(ticket)) {
        this.commentsError = normalized;
      }
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      throw normalized;
    } finally {
      this.commentsGate.settle(ticket);
    }
  }

  async postComment(presetId: string, content: string): Promise<CommunityCommentDto> {
    if (!this.transport) {
      const err = this.tagCommunityError({
        code: 'DEVICE_NOT_FOUND',
        message: 'Transport is not initialized yet',
        recoverable: true,
        details: { reason: 'no_transport' },
      });
      this.commentsError = err;
      throw err;
    }
    this.commentsError = null;
    try {
      const created = await this.transport.postCommunityComment(presetId, content);
      const incrementCount = (item: CommunityPresetRemoteDto): CommunityPresetRemoteDto =>
        item.id === presetId ? { ...item, commentsCount: item.commentsCount + 1 } : item;
      this.presets = this.presets.map(incrementCount);
      this.favoritePresets = this.favoritePresets.map(incrementCount);
      this.myPresets = this.myPresets.map(incrementCount);
      this.logs.push('INFO', 'MOONDROP_HUB', `Posted comment on preset "${presetId}"`);
      return created;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      this.commentsError = normalized;
      this.logs.push('WARN', 'MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      throw normalized;
    }
  }

  async deleteMyPreset(presetId: string): Promise<boolean> {
    const ok = await this.runQuery(async (t) => {
      await t.deleteCommunityPreset(presetId);
      return true;
    });
    if (!ok) return false;
    this.presets = this.presets.filter((item) => item.id !== presetId);
    this.myPresets = this.myPresets.filter((item) => item.id !== presetId);
    this.favoritePresets = this.favoritePresets.filter((item) => item.id !== presetId);
    if (this.localFavoriteIds.includes(presetId)) {
      this.localFavoriteIds = this.localFavoriteIds.filter((id) => id !== presetId);
      this.persistLocalFavorites(this.localFavoriteIds);
    }
    if (this.session.signedIn) {
      const currentCount = this.session.publishedCount ?? this.myPresets.length;
      this.session = {
        ...this.session,
        publishedCount: Math.max(0, currentCount - 1),
      };
    }
    this.logs.push('INFO', 'MOONDROP_HUB', `Deleted community preset "${presetId}"`);
    return true;
  }

  async publishCurrentPeq(
    req: Omit<PublishPresetRequest, 'bands' | 'preGainDb'>,
    overridePayload?: { bands: PeqBand[]; preGainDb: number },
  ): Promise<CommunityPresetRemoteDto | null> {
    const fallbackPayload = this.getDefaultPeqPayload?.() ?? { bands: [], preGainDb: 0 };
    const sourceBands = overridePayload?.bands ?? fallbackPayload.bands;
    const sourcePreGainDb = overridePayload?.preGainDb ?? fallbackPayload.preGainDb;
    const payload: PublishPresetRequest = {
      ...req,
      bands: sourceBands.map((b) => ({ ...b })),
      preGainDb: clampPreGainDb(sourcePreGainDb),
    };
    const published = await this.runQuery((t) => t.publishCommunityPreset(payload));
    if (!published) return null;
    this.presets = [published, ...this.presets];
    this.myPresets = [published, ...this.myPresets];
    if (this.session.signedIn) {
      const currentCount = this.session.publishedCount ?? 0;
      this.session = {
        ...this.session,
        publishedCount: currentCount + 1,
      };
    }
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Published 8-band PEQ preset "${published.title}" (region=${published.region})`,
    );
    this.onNotice?.({ kind: 'community_preset_published', title: published.title });
    return published;
  }

  async applyRemotePreset(preset: CommunityPresetRemoteDto): Promise<boolean> {
    const sampleRateHz = this.getSampleRateHz?.() ?? 48_000;
    const maxBands = Math.max(1, this.getMaxPeqBands?.() ?? 8);
    const clampedBands = preset.bands.slice(0, maxBands).map((band, idx) => ({
      ...band,
      index: idx,
    }));
    const safePreGain = clampPreGainDb(
      Math.min(preset.preGainDb, recommendedPreGainDb(clampedBands, sampleRateHz)),
    );
    const persist = this.shouldPersistPeqProfile?.() ?? true;
    if (!this.applyPeqBandsToDevice) {
      return false;
    }
    const ok = await this.applyPeqBandsToDevice(
      clampedBands,
      safePreGain,
      persist,
      preset.title,
      preset.id,
    );
    if (ok) {
      const incrementDownloads = (item: CommunityPresetRemoteDto): CommunityPresetRemoteDto =>
        item.id === preset.id ? { ...item, downloads: item.downloads + 1 } : item;
      this.presets = this.presets.map(incrementDownloads);
      this.favoritePresets = this.favoritePresets.map(incrementDownloads);
      this.myPresets = this.myPresets.map(incrementDownloads);
      if (this.transport?.recordCommunityDownload) {
        void this.transport.recordCommunityDownload(preset.id).catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logs.push(
            'WARN',
            'MOONDROP_HUB',
            `record download count failed: ${normalized.code}: ${normalized.message}`,
          );
        });
      }
    }
    return ok;
  }
}
