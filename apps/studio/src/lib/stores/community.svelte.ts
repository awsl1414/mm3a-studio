import { clampPreGainDb } from '../constants';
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
import {
  accountIdentityKey,
  COMMUNITY_REFRESH_TTL_MS,
  clampCommunityPresetForDevice,
  clearInteractionFlags,
  computeStaleLocalFavoriteCount,
  createSignedOutSession,
  filterAndSortPresets,
  KV_KEY_LOCAL_FAVORITE_IDS,
  mergePresetPage,
  normalizeFavoritedList,
  presetToFavoriteCacheEntry,
  resolveAccountFavoritePresets,
  resolveTagId,
  syncFavoriteFlagsInList,
} from './community-helpers';
import type { LogsStore } from './logs.svelte';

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
 * - 所有异步读查询接入 `LatestRequestGate`，且全部异步读写受 `sessionEpoch` 门控隔绝跨号/登出晚归；
 * - 已登录云收藏与访客本机 `localFavoriteIds` 物理隔离，彻底杜绝跨账号收藏串号。
 */
export class CommunityStore {
  session = $state<CommunitySessionDto>(createSignedOutSession());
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
  private readonly applyPeqBandsToDevice?: CommunityStoreOptions['applyPeqBandsToDevice'];

  private readonly searchGate = new LatestRequestGate();
  private readonly loadMoreGate = new LatestRequestGate();
  private readonly refreshGate = new LatestRequestGate();
  private readonly favoritesGate = new LatestRequestGate();
  private readonly mineGate = new LatestRequestGate();
  private readonly tagsGate = new LatestRequestGate();
  private readonly commentsGate = new LatestRequestGate();
  private readonly storageFavoritesGate = new LatestRequestGate();
  private readonly pendingPresetOps = new Set<string>();
  private readonly localFavoriteCacheById = new Map<string, StorageCommunityFavoriteEntryDto>();

  /** 每次 login / logout / destroy 单调递增，用于丢弃跨会话在途读写响应。 */
  private sessionEpoch = 0;
  private authAttemptSeq = 0;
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

  allFavoritePresets = $derived.by<CommunityPresetRemoteDto[]>(() =>
    resolveAccountFavoritePresets(
      this.session.signedIn,
      this.hasLoadedFavoritePresets,
      this.favoritePresets,
      this.presets,
      this.myPresets,
      this.localFavoriteIds,
    ),
  );

  staleLocalFavoriteCount = $derived.by<number>(() =>
    computeStaleLocalFavoriteCount(
      this.localFavoriteIds,
      this.presets,
      this.myPresets,
      this.favoritePresets,
    ),
  );

  sortedPresets = $derived.by<CommunityPresetRemoteDto[]>(() =>
    filterAndSortPresets({
      scope: this.scope,
      session: this.session,
      presets: this.presets,
      myPresets: this.myPresets,
      hasLoadedMyPresets: this.hasLoadedMyPresets,
      allFavoritePresets: this.allFavoritePresets,
      selectedTag: this.selectedTag,
      tags: this.tags,
      searchQuery: this.searchQuery,
      sort: this.sort,
    }),
  );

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

  private bumpSessionEpoch(): void {
    this.sessionEpoch += 1;
    this.invalidateReadGates();
  }

  private resetAccountScopedState(clearCatalog: boolean): void {
    this.myPresets = [];
    this.hasLoadedMyPresets = false;
    this.favoritePresets = [];
    this.hasLoadedFavoritePresets = false;
    this.communityLastLoadedAt = null;
    if (clearCatalog) {
      this.presets = [];
      this.tags = [];
      this.selectedTag = null;
      this.totalCount = 0;
      this.currentPage = 1;
      this.hasMore = false;
    } else {
      this.presets = clearInteractionFlags(this.presets);
    }
  }

  destroy(): void {
    this.authAttemptSeq += 1;
    this.bumpSessionEpoch();
    this.transport = null;
  }

  private tagCommunityError(err: CommandError): CommandError {
    return { ...err, details: { ...err.details, scope: 'community' } };
  }

  private logWarn(source: string, message: string): void {
    this.logs.push('WARN', source, message);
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
      if (!isCurrent || isCurrent()) this.error = null;
      return result;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      if (!isCurrent || isCurrent()) this.error = normalized;
      this.logWarn('MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  private async runAuthAction<T>(
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null> {
    if (!this.transport) {
      if (!isCurrent || isCurrent()) {
        this.authError = this.tagCommunityError({
          code: 'DEVICE_NOT_FOUND',
          message: 'Transport is not initialized yet',
          recoverable: true,
          details: { reason: 'no_transport' },
        });
      }
      return null;
    }
    this.authError = null;
    try {
      return await action(this.transport);
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      if (!isCurrent || isCurrent()) this.authError = normalized;
      this.logWarn('MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      return null;
    }
  }

  private applySyncedFavorites(
    favs: readonly CommunityPresetRemoteDto[],
  ): CommunityPresetRemoteDto[] {
    const normalized = normalizeFavoritedList(favs);
    this.favoritePresets = normalized;
    this.hasLoadedFavoritePresets = true;
    const favIds = new Set(normalized.map((item) => item.id));
    this.presets = syncFavoriteFlagsInList(this.presets, favIds);
    this.myPresets = syncFavoriteFlagsInList(this.myPresets, favIds);
    this.session = { ...this.session, favoritesCount: normalized.length };
    return normalized;
  }

  async reloadFavoritesFromStorage(): Promise<void> {
    const transport = this.transport;
    if (!transport) return;
    const ticket = this.storageFavoritesGate.next();
    const epoch = this.sessionEpoch;
    let cachedEntries: StorageCommunityFavoriteEntryDto[] = [];
    let kvIds: string[] | null = null;
    try {
      await Promise.all([
        transport.storageListCommunityFavorites
          ? transport
              .storageListCommunityFavorites()
              .then((cached) => {
                cachedEntries = cached;
              })
              .catch((err) => {
                this.logWarn(
                  'STORAGE',
                  `reload favorite cache failed: ${normalizeCommandError(err).message}`,
                );
              })
          : Promise.resolve(),
        transport.storageGetKvNamespace
          ? transport
              .storageGetKvNamespace('community')
              .then((entries) => {
                const idsEntry = entries.find((e) => e.key === KV_KEY_LOCAL_FAVORITE_IDS);
                if (idsEntry && Array.isArray(idsEntry.value)) {
                  kvIds = Array.from(
                    new Set(
                      idsEntry.value.filter(
                        (item): item is string => typeof item === 'string' && item.length > 0,
                      ),
                    ),
                  );
                }
              })
              .catch((err) => {
                this.logWarn(
                  'STORAGE',
                  `reload local favorite ids failed: ${normalizeCommandError(err).message}`,
                );
              })
          : Promise.resolve(),
      ]);
      if (epoch === this.sessionEpoch && this.storageFavoritesGate.isLatest(ticket)) {
        // KV 中存在 `community.local_favorite_ids`（即使为空数组）时即作为访客收藏唯一真相源，
        // 避免 SQLite 旧缓存行在取消收藏后被并集回灌导致“僵尸恢复”。
        const authoritativeIds =
          kvIds !== null
            ? kvIds
            : Array.from(new Set(cachedEntries.map((entry) => entry.presetId)));
        const authoritativeSet = new Set(authoritativeIds);
        this.localFavoriteCacheById.clear();
        for (const entry of cachedEntries) {
          if (authoritativeSet.has(entry.presetId)) {
            this.localFavoriteCacheById.set(entry.presetId, entry);
          }
        }
        this.localFavoriteIds = authoritativeIds;
      }
    } finally {
      this.storageFavoritesGate.settle(ticket);
    }
  }

  private persistLocalFavorites(ids: readonly string[], affectedRegion?: CommunityRegion): void {
    const transport = this.transport;
    if (!transport) return;
    if (transport.storageSetKvEntry) {
      void transport
        .storageSetKvEntry(KV_KEY_LOCAL_FAVORITE_IDS, 'community', [...ids])
        .catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logWarn(
            'STORAGE',
            `persist local favorite ids failed: ${normalized.code}: ${normalized.message}`,
          );
        });
    }
    if (transport.storageSyncCommunityFavorites) {
      const presetMap = new Map<string, CommunityPresetRemoteDto>();
      for (const p of this.presets) presetMap.set(p.id, p);
      const idSet = new Set(ids);
      const regionsToSync = new Set<CommunityRegion>();
      if (affectedRegion) regionsToSync.add(affectedRegion);

      for (const [cachedId, cachedEntry] of this.localFavoriteCacheById) {
        if (!idSet.has(cachedId)) {
          regionsToSync.add(cachedEntry.region);
          this.localFavoriteCacheById.delete(cachedId);
        }
      }

      ids.forEach((id, idx) => {
        const preset = presetMap.get(id);
        if (preset && preset.bands.length > 0) {
          const entry = presetToFavoriteCacheEntry(preset, idx);
          this.localFavoriteCacheById.set(id, entry);
          regionsToSync.add(entry.region);
        } else {
          const existing = this.localFavoriteCacheById.get(id);
          if (existing) {
            this.localFavoriteCacheById.set(id, { ...existing, sortOrder: idx });
            regionsToSync.add(existing.region);
          }
        }
      });

      if (regionsToSync.size === 0 && ids.length === 0) {
        regionsToSync.add(this.session.region);
      }

      for (const region of regionsToSync) {
        const regionEntries: StorageCommunityFavoriteEntryDto[] = [];
        for (const id of ids) {
          const entry = this.localFavoriteCacheById.get(id);
          if (entry && entry.region === region) {
            regionEntries.push(entry);
          }
        }
        void transport.storageSyncCommunityFavorites(regionEntries, region).catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logWarn(
            'STORAGE',
            `sync community favorites cache failed: ${normalized.code}: ${normalized.message}`,
          );
        });
      }
    }
  }

  isPresetFavorited(presetId: string): boolean {
    if (this.session.signedIn) {
      if (this.hasLoadedFavoritePresets) {
        return this.favoritePresets.some((item) => item.id === presetId);
      }
      const found =
        this.presets.find((item) => item.id === presetId) ??
        this.myPresets.find((item) => item.id === presetId);
      return Boolean(found?.favorited);
    }
    return this.localFavoriteIds.includes(presetId);
  }

  private buildListParams(page = 1): CommunityListParams {
    return {
      query: this.searchQuery.trim() || null,
      tagId: resolveTagId(this.selectedTag, this.tags),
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
    this.presets = mergePresetPage(
      this.presets,
      pageResult.items,
      this.favoritePresets,
      this.session.signedIn,
      append,
    );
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

  setTag(tag: string | null): void {
    this.selectedTag = resolveTagId(tag, this.tags);
  }

  async loadMyPresets(): Promise<CommunityPresetRemoteDto[]> {
    const epoch = this.sessionEpoch;
    const ticket = this.mineGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.mineGate.isLatest(ticket);
    try {
      const mine = await this.runQuery((t) => t.listMyCommunityPresets(), isCurrent);
      if (mine && isCurrent()) {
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
    const epoch = this.sessionEpoch;
    const ticket = this.favoritesGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.favoritesGate.isLatest(ticket);
    this.favoritesLoading = true;
    try {
      const favs = await this.runQuery((t) => t.listCommunityFavorites(), isCurrent);
      if (!favs || !isCurrent()) return this.favoritePresets;
      return this.applySyncedFavorites(favs);
    } finally {
      if (isCurrent()) this.favoritesLoading = false;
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
    const epoch = this.sessionEpoch;
    const ticket = this.tagsGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.tagsGate.isLatest(ticket);
    try {
      const tags = await this.runQuery((t) => t.listCommunityTags(), isCurrent);
      if (tags && isCurrent()) {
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
    if (query !== undefined) this.searchQuery = query;
    this.loadMoreGate.invalidate();
    this.loadingMore = false;
    const epoch = this.sessionEpoch;
    const ticket = this.searchGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.searchGate.isLatest(ticket);
    this.searchLoading = true;
    const transport = this.transport;
    const listParams = this.buildListParams(1);
    try {
      const [sessionRes, presetsRes] = await Promise.allSettled([
        transport.getCommunitySession(),
        transport.listCommunityPresets(listParams),
      ]);
      if (!isCurrent()) return;
      let batchError: CommandError | null = null;
      if (sessionRes.status === 'fulfilled') {
        this.session = sessionRes.value;
      } else {
        batchError = this.tagCommunityError(normalizeCommandError(sessionRes.reason));
        this.logWarn('MOONDROP_HUB', `${batchError.code}: ${batchError.message}`);
      }
      if (presetsRes.status === 'fulfilled') {
        this.applyPageResult(presetsRes.value, false);
      } else {
        const err = this.tagCommunityError(normalizeCommandError(presetsRes.reason));
        this.logWarn('MOONDROP_HUB', `${err.code}: ${err.message}`);
        batchError = batchError ?? err;
      }
      this.error = batchError;
    } finally {
      if (isCurrent()) this.searchLoading = false;
      this.searchGate.settle(ticket);
    }
  }

  async refreshAll(options?: { force?: boolean }): Promise<void> {
    if (!this.transport) return;
    if (this.communityRefreshPromise && options?.force !== true) {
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
    const epoch = this.sessionEpoch;
    const ticket = this.refreshGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.refreshGate.isLatest(ticket);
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
        if (!isCurrent()) return;
        let batchError: CommandError | null = null;
        if (sessionRes.status === 'fulfilled') {
          this.session = sessionRes.value;
        } else {
          batchError = this.tagCommunityError(normalizeCommandError(sessionRes.reason));
          this.logWarn('MOONDROP_HUB', `${batchError.code}: ${batchError.message}`);
        }
        if (presetsRes.status === 'fulfilled') {
          this.applyPageResult(presetsRes.value, false);
        } else {
          const err = this.tagCommunityError(normalizeCommandError(presetsRes.reason));
          this.logWarn('MOONDROP_HUB', `${err.code}: ${err.message}`);
          batchError = batchError ?? err;
        }
        if (tagsRes.status === 'fulfilled') {
          this.tags = tagsRes.value;
        } else {
          const err = this.tagCommunityError(normalizeCommandError(tagsRes.reason));
          this.logWarn('MOONDROP_HUB', `${err.code}: ${err.message}`);
          batchError = batchError ?? err;
        }

        if (this.session.signedIn) {
          const [mineRes, favsRes] = await Promise.allSettled([
            transport.listMyCommunityPresets(),
            transport.listCommunityFavorites(),
          ]);
          if (!isCurrent()) return;
          if (mineRes.status === 'fulfilled') {
            this.myPresets = mineRes.value;
            this.hasLoadedMyPresets = true;
          } else {
            const err = this.tagCommunityError(normalizeCommandError(mineRes.reason));
            this.logWarn('MOONDROP_HUB', `${err.code}: ${err.message}`);
            batchError = batchError ?? err;
          }
          if (favsRes.status === 'fulfilled') {
            this.applySyncedFavorites(favsRes.value);
          } else {
            const err = this.tagCommunityError(normalizeCommandError(favsRes.reason));
            this.logWarn('MOONDROP_HUB', `${err.code}: ${err.message}`);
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
        if (isCurrent()) {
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
    if (query !== undefined) this.searchQuery = query;
    this.loadMoreGate.invalidate();
    this.loadingMore = false;
    const listParams = this.buildListParams(1);
    const epoch = this.sessionEpoch;
    const ticket = this.searchGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.searchGate.isLatest(ticket);
    this.searchLoading = true;
    try {
      const pageResult = await this.runQuery((t) => t.listCommunityPresets(listParams), isCurrent);
      if (pageResult && isCurrent()) this.applyPageResult(pageResult, false);
    } finally {
      if (isCurrent()) this.searchLoading = false;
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
    const listParams = this.buildListParams(this.currentPage + 1);
    const epoch = this.sessionEpoch;
    const ticket = this.loadMoreGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.loadMoreGate.isLatest(ticket);
    this.loadingMore = true;
    try {
      const pageResult = await this.runQuery((t) => t.listCommunityPresets(listParams), isCurrent);
      if (pageResult && isCurrent()) this.applyPageResult(pageResult, true);
    } finally {
      if (isCurrent()) this.loadingMore = false;
      this.loadMoreGate.settle(ticket);
    }
  }

  async login(req: CommunityLoginRequest): Promise<boolean> {
    const attempt = ++this.authAttemptSeq;
    const isCurrentAttempt = () => attempt === this.authAttemptSeq;
    const session = await this.runAuthAction((t) => t.loginCommunity(req), isCurrentAttempt);
    if (!session || !isCurrentAttempt()) return false;
    const prevRegion = this.session.region;
    const prevIdentity = accountIdentityKey(this.session);
    const nextIdentity = accountIdentityKey(session);
    const regionOrAccountChanged = prevRegion !== session.region || prevIdentity !== nextIdentity;
    this.bumpSessionEpoch();
    this.session = session;
    this.authError = null;
    this.resetAccountScopedState(regionOrAccountChanged);
    this.logs.push(
      'INFO',
      'MOONDROP_HUB',
      `Session authenticated (region=${session.region}, authMode=${req.authMode})`,
    );
    this.onNotice?.({ kind: 'community_signed_in', region: session.region });
    void this.refreshAll({ force: true });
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
    const attempt = ++this.authAttemptSeq;
    const isCurrentAttempt = () => attempt === this.authAttemptSeq;
    const session = await this.runQuery((t) => t.logoutCommunity(), isCurrentAttempt);
    if (!session || !isCurrentAttempt()) return false;
    this.bumpSessionEpoch();
    this.session = session;
    this.authError = null;
    this.resetAccountScopedState(false);
    this.logs.push('INFO', 'MOONDROP_HUB', 'Signed out of MOONDROP Hub');
    this.onNotice?.({ kind: 'community_signed_out' });
    return true;
  }

  async toggleLike(presetId: string): Promise<boolean> {
    const opKey = `like:${presetId}`;
    if (this.pendingPresetOps.has(opKey)) return false;
    const epoch = this.sessionEpoch;
    const isCurrent = () => epoch === this.sessionEpoch;
    this.pendingPresetOps.add(opKey);
    try {
      const result = await this.runQuery((t) => t.toggleCommunityLike(presetId), isCurrent);
      if (!result || !isCurrent()) return false;
      const patch = (item: CommunityPresetRemoteDto) =>
        item.id === presetId ? { ...item, liked: result.liked, likes: result.likes } : item;
      this.presets = this.presets.map(patch);
      this.myPresets = this.myPresets.map(patch);
      this.favoritePresets = this.favoritePresets.map(patch);
      return true;
    } finally {
      if (isCurrent()) this.pendingPresetOps.delete(opKey);
    }
  }

  async toggleFavorite(presetId: string): Promise<boolean> {
    const opKey = `fav:${presetId}`;
    if (this.pendingPresetOps.has(opKey)) return false;
    const epoch = this.sessionEpoch;
    const isCurrent = () => epoch === this.sessionEpoch;
    this.pendingPresetOps.add(opKey);
    try {
      if (this.session.signedIn && this.transport) {
        const result = await this.runQuery((t) => t.toggleCommunityFavorite(presetId), isCurrent);
        if (!result || !isCurrent()) return false;
        const prevItem =
          this.favoritePresets.find((item) => item.id === presetId) ??
          this.presets.find((item) => item.id === presetId) ??
          this.myPresets.find((item) => item.id === presetId);
        const prevFavorited = Boolean(prevItem?.favorited);
        const effectiveCount = result.favorited
          ? Math.max(result.favoritesCount, 1)
          : Math.max(0, result.favoritesCount);
        const patch = (item: CommunityPresetRemoteDto) =>
          item.id === presetId
            ? { ...item, favorited: result.favorited, favoritesCount: effectiveCount }
            : item;
        this.presets = this.presets.map(patch);
        this.myPresets = this.myPresets.map(patch);
        if (result.favorited) {
          if (this.favoritePresets.some((item) => item.id === presetId)) {
            this.favoritePresets = this.favoritePresets.map((item) =>
              item.id === presetId
                ? { ...item, favorited: true, favoritesCount: effectiveCount }
                : item,
            );
          } else if (prevItem) {
            this.favoritePresets = [
              { ...prevItem, favorited: true, favoritesCount: effectiveCount },
              ...this.favoritePresets,
            ];
          }
        } else {
          this.favoritePresets = this.favoritePresets.filter((item) => item.id !== presetId);
        }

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
      const targetPreset =
        this.presets.find((item) => item.id === presetId) ??
        this.myPresets.find((item) => item.id === presetId);
      const nextLocal = exists
        ? this.localFavoriteIds.filter((id) => id !== presetId)
        : [...this.localFavoriteIds, presetId];
      this.localFavoriteIds = nextLocal;
      this.persistLocalFavorites(nextLocal, targetPreset?.region);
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
      if (isCurrent()) this.pendingPresetOps.delete(opKey);
    }
  }

  async loadComments(presetId: string): Promise<CommunityCommentDto[]> {
    const epoch = this.sessionEpoch;
    const ticket = this.commentsGate.next();
    const isCurrent = () => epoch === this.sessionEpoch && this.commentsGate.isLatest(ticket);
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
      if (isCurrent()) this.commentsError = null;
      return comments;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      if (isCurrent()) this.commentsError = normalized;
      this.logWarn('MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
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
    const epoch = this.sessionEpoch;
    const isCurrent = () => epoch === this.sessionEpoch;
    this.commentsError = null;
    try {
      const created = await this.transport.postCommunityComment(presetId, content);
      if (!isCurrent()) {
        return created;
      }
      const inc = (item: CommunityPresetRemoteDto) =>
        item.id === presetId ? { ...item, commentsCount: item.commentsCount + 1 } : item;
      this.presets = this.presets.map(inc);
      this.favoritePresets = this.favoritePresets.map(inc);
      this.myPresets = this.myPresets.map(inc);
      this.logs.push('INFO', 'MOONDROP_HUB', `Posted comment on preset "${presetId}"`);
      return created;
    } catch (err) {
      const normalized = this.tagCommunityError(normalizeCommandError(err));
      if (isCurrent()) this.commentsError = normalized;
      this.logWarn('MOONDROP_HUB', `${normalized.code}: ${normalized.message}`);
      throw normalized;
    }
  }

  async deleteMyPreset(presetId: string): Promise<boolean> {
    const epoch = this.sessionEpoch;
    const isCurrent = () => epoch === this.sessionEpoch;
    const ok = await this.runQuery(async (t) => {
      await t.deleteCommunityPreset(presetId);
      return true;
    }, isCurrent);
    if (!ok || !isCurrent()) return false;
    this.presets = this.presets.filter((item) => item.id !== presetId);
    this.myPresets = this.myPresets.filter((item) => item.id !== presetId);
    this.favoritePresets = this.favoritePresets.filter((item) => item.id !== presetId);
    if (this.session.signedIn) {
      const currentCount = this.session.publishedCount ?? this.myPresets.length;
      this.session = { ...this.session, publishedCount: Math.max(0, currentCount - 1) };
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
    const epoch = this.sessionEpoch;
    const isCurrent = () => epoch === this.sessionEpoch;
    const published = await this.runQuery((t) => t.publishCommunityPreset(payload), isCurrent);
    if (!published || !isCurrent()) return null;
    this.presets = [published, ...this.presets];
    this.myPresets = [published, ...this.myPresets];
    if (this.session.signedIn) {
      this.session = { ...this.session, publishedCount: (this.session.publishedCount ?? 0) + 1 };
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
    if (!this.applyPeqBandsToDevice) return false;
    const epoch = this.sessionEpoch;
    const { bands, preGainDb } = clampCommunityPresetForDevice(
      preset,
      this.getSampleRateHz?.() ?? 48_000,
      this.getMaxPeqBands?.() ?? 8,
    );
    const persist = this.shouldPersistPeqProfile?.() ?? true;
    const ok = await this.applyPeqBandsToDevice(bands, preGainDb, persist, preset.title, preset.id);
    if (ok && epoch === this.sessionEpoch) {
      const inc = (item: CommunityPresetRemoteDto) =>
        item.id === preset.id ? { ...item, downloads: item.downloads + 1 } : item;
      this.presets = this.presets.map(inc);
      this.favoritePresets = this.favoritePresets.map(inc);
      this.myPresets = this.myPresets.map(inc);
      if (this.transport?.recordCommunityDownload) {
        void this.transport.recordCommunityDownload(preset.id).catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logWarn(
            'MOONDROP_HUB',
            `record download count failed: ${normalized.code}: ${normalized.message}`,
          );
        });
      }
    }
    return ok;
  }
}
