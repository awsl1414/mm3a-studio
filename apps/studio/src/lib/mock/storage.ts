import type { StudioTransport } from '../transport';
import type {
  MaintenanceReportDto,
  StorageAiConversationDto,
  StorageAiMessageDto,
  StorageChangedEventDto,
  StorageCommunityFavoriteEntryDto,
  StorageCustomTargetCurveDto,
  StorageImportMode,
  StorageImportReportDto,
  StorageKvNamespace,
  StoragePeqProfileDto,
  StorageRoomMeasurementDto,
} from '../types';
import { clone, type MockContext, makeError } from './state';

const REDACTED_KEY_RE = /secret|token|apikey|password|credential/i;

function mergeByTime<T>(
  target: Map<string, T>,
  items: readonly T[],
  mode: StorageImportMode,
  key: (i: T) => string,
  time: (i: T) => number,
): number {
  let applied = 0;
  for (const item of items) {
    const existing = target.get(key(item));
    if (mode === 'replace_all' || !existing || time(item) > time(existing)) {
      target.set(key(item), clone(item));
      applied += 1;
    }
  }
  return applied;
}

export type StorageHandlers = Required<
  Pick<
    StudioTransport,
    | 'storageListPeqProfiles'
    | 'storageUpsertPeqProfile'
    | 'storageDeletePeqProfile'
    | 'storageReorderPeqProfiles'
    | 'storageListCustomTargets'
    | 'storageUpsertCustomTarget'
    | 'storageDeleteCustomTarget'
    | 'storageListRoomMeasurements'
    | 'storageSaveRoomMeasurement'
    | 'storageDeleteRoomMeasurement'
    | 'storageListCommunityFavorites'
    | 'storageSyncCommunityFavorites'
    | 'storageListAiConversations'
    | 'storageGetAiMessages'
    | 'storageAppendAiMessage'
    | 'storageDeleteAiConversation'
    | 'storageGetKvNamespace'
    | 'storageSetKvEntry'
    | 'storagePutAssetBlob'
    | 'storageGetAssetBlobDataUrl'
    | 'storageDeleteAssetBlob'
    | 'storageExportBundleJson'
    | 'storageImportBundleJson'
    | 'storageGetMaintenanceReport'
    | 'storageRunMaintenanceNow'
  >
>;

export function createStorageHandlers(ctx: MockContext): StorageHandlers {
  const emit = (ev: StorageChangedEventDto) => ctx.storageChangedBus.emit(ev);
  const upsert = async <T extends { id: string }>(
    method: string,
    store: Map<string, T>,
    domain: StorageChangedEventDto['domain'],
    rec: T,
  ) => {
    await ctx.beforeRpcCall(method);
    store.set(rec.id, clone(rec));
    emit({ domain, key: rec.id });
    return clone(rec);
  };
  const del = async <T>(
    method: string,
    store: Map<string, T>,
    domain: StorageChangedEventDto['domain'],
    id: string,
  ) => {
    await ctx.beforeRpcCall(method);
    const ok = store.delete(id);
    if (ok) emit({ domain, key: id });
    return ok;
  };
  const report = (): MaintenanceReportDto => {
    const aiMessages = [...ctx.storageAiMessages.values()].reduce((s, list) => s + list.length, 0);
    const blobsBytes = [...ctx.storageBlobs.values()].reduce((s, i) => s + i.meta.byteSize, 0);
    const total =
      ctx.storagePeqProfiles.size +
      ctx.storageCustomTargets.size +
      ctx.storageRoomMeasurements.size +
      ctx.storageCommunityFavorites.size +
      ctx.storageAiConversations.size +
      aiMessages +
      ctx.storageKv.size +
      ctx.storageBlobs.size;
    return {
      ranAtMs: ctx.lastMaintenanceRanAtMs,
      previousAppVersion: '0.1.0',
      currentAppVersion: '0.1.0',
      schemaVersion: 1,
      dbIntegrityOk: true,
      corruptDbRecovered: false,
      upgradeHooksRan: [],
      orphanedBlobsRemoved: 0,
      staleCacheFilesRemoved: ctx.lastMaintenanceCacheFilesRemoved,
      staleBackupsPruned: 0,
      bytesFreed: ctx.lastMaintenanceBytesFreed,
      walCheckpointed: true,
      storageStats: {
        peqProfiles: ctx.storagePeqProfiles.size,
        customTargetCurves: ctx.storageCustomTargets.size,
        roomMeasurements: ctx.storageRoomMeasurements.size,
        communityFavoritesCache: ctx.storageCommunityFavorites.size,
        aiConversations: ctx.storageAiConversations.size,
        aiMessages,
        appKvState: ctx.storageKv.size,
        assetBlobs: ctx.storageBlobs.size,
        dbBytes: 65_536 + total * 1_024,
        blobsBytes,
        cacheBytes: ctx.mockCacheBytes,
      },
    };
  };

  const h: StorageHandlers = {
    async storageListPeqProfiles(kind) {
      await ctx.beforeRpcCall('storageListPeqProfiles');
      return clone(
        [...ctx.storagePeqProfiles.values()]
          .filter((p) => !kind || p.kind === kind)
          .sort((a, b) => a.sortOrder - b.sortOrder || b.updatedAt - a.updatedAt),
      );
    },
    async storageUpsertPeqProfile(p) {
      if (p.preGainDb > 0 || p.preGainDb < -128 || !Number.isFinite(p.preGainDb)) {
        await ctx.beforeRpcCall('storageUpsertPeqProfile');
        throw makeError('INVALID_ARGS', 'preGainDb must be within [-128, 0] dB', {
          reason: 'storage_invalid_input',
          field: 'pre_gain_db',
        });
      }
      return upsert('storageUpsertPeqProfile', ctx.storagePeqProfiles, 'peq_profiles', p);
    },
    storageDeletePeqProfile: (id) =>
      del('storageDeletePeqProfile', ctx.storagePeqProfiles, 'peq_profiles', id),
    async storageReorderPeqProfiles(ids) {
      await ctx.beforeRpcCall('storageReorderPeqProfiles');
      const now = Date.now();
      ids.forEach((id, idx) => {
        const e = ctx.storagePeqProfiles.get(id);
        if (e) {
          e.sortOrder = idx;
          e.updatedAt = now;
        }
      });
      emit({ domain: 'peq_profiles' });
    },
    async storageListCustomTargets() {
      await ctx.beforeRpcCall('storageListCustomTargets');
      return clone(
        [...ctx.storageCustomTargets.values()].sort((a, b) => b.updatedAt - a.updatedAt),
      );
    },
    storageUpsertCustomTarget: (c) =>
      upsert('storageUpsertCustomTarget', ctx.storageCustomTargets, 'custom_targets', c),
    storageDeleteCustomTarget: (id) =>
      del('storageDeleteCustomTarget', ctx.storageCustomTargets, 'custom_targets', id),
    async storageListRoomMeasurements() {
      await ctx.beforeRpcCall('storageListRoomMeasurements');
      return clone(
        [...ctx.storageRoomMeasurements.values()].sort((a, b) => b.updatedAt - a.updatedAt),
      );
    },
    storageSaveRoomMeasurement: (m) =>
      upsert('storageSaveRoomMeasurement', ctx.storageRoomMeasurements, 'room_measurements', m),
    storageDeleteRoomMeasurement: (id) =>
      del('storageDeleteRoomMeasurement', ctx.storageRoomMeasurements, 'room_measurements', id),
    async storageListCommunityFavorites(region) {
      await ctx.beforeRpcCall('storageListCommunityFavorites');
      return clone(
        [...ctx.storageCommunityFavorites.values()]
          .filter((e) => !region || e.region === region)
          .sort((a, b) => a.sortOrder - b.sortOrder || b.syncedAt - a.syncedAt),
      );
    },
    async storageSyncCommunityFavorites(entries, replaceRegion) {
      await ctx.beforeRpcCall('storageSyncCommunityFavorites');
      if (replaceRegion)
        for (const [id, e] of ctx.storageCommunityFavorites)
          if (e.region === replaceRegion) ctx.storageCommunityFavorites.delete(id);
      for (const e of entries) ctx.storageCommunityFavorites.set(e.presetId, clone(e));
      emit({ domain: 'community_favorites' });
      return h.storageListCommunityFavorites(replaceRegion ?? null);
    },
    async storageListAiConversations(scene) {
      await ctx.beforeRpcCall('storageListAiConversations');
      return clone(
        [...ctx.storageAiConversations.values()]
          .filter((c) => !scene || c.scene === scene)
          .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt),
      );
    },
    async storageGetAiMessages(id) {
      await ctx.beforeRpcCall('storageGetAiMessages');
      return clone(ctx.storageAiMessages.get(id) ?? []);
    },
    async storageAppendAiMessage(msg, conv) {
      await ctx.beforeRpcCall('storageAppendAiMessage');
      if (conv) ctx.storageAiConversations.set(conv.id, clone(conv));
      const target = ctx.storageAiConversations.get(msg.conversationId);
      if (!target)
        throw makeError('INVALID_ARGS', `AI conversation not found: ${msg.conversationId}`, {
          reason: 'storage_not_found',
        });
      const list = ctx.storageAiMessages.get(msg.conversationId) ?? [];
      list.push(clone(msg));
      ctx.storageAiMessages.set(msg.conversationId, list);
      target.updatedAt = Math.max(target.updatedAt, msg.createdAt);
      emit({ domain: 'ai_conversations', key: msg.conversationId });
      return clone(msg);
    },
    async storageDeleteAiConversation(id) {
      await ctx.beforeRpcCall('storageDeleteAiConversation');
      const ok = ctx.storageAiConversations.delete(id);
      ctx.storageAiMessages.delete(id);
      if (ok) emit({ domain: 'ai_conversations', key: id });
      return ok;
    },
    async storageGetKvNamespace(ns) {
      await ctx.beforeRpcCall('storageGetKvNamespace');
      return clone(
        [...ctx.storageKv.values()]
          .filter((e) => e.namespace === ns)
          .sort((a, b) => a.key.localeCompare(b.key)),
      );
    },
    async storageSetKvEntry(key, namespace, value) {
      await ctx.beforeRpcCall('storageSetKvEntry');
      if (value === null || value === undefined) {
        ctx.storageKv.delete(key);
        emit({ domain: 'kv_state', namespace, key });
        return null;
      }
      const entry = { key, namespace, value: clone(value), updatedAt: Date.now() };
      ctx.storageKv.set(key, entry);
      emit({ domain: 'kv_state', namespace, key });
      return clone(entry);
    },
    async storagePutAssetBlob(id, purpose, dataUrl) {
      await ctx.beforeRpcCall('storagePutAssetBlob');
      const match = /^data:(image\/(?:png|webp|jpeg|svg\+xml));base64,([A-Za-z0-9+/=\s]+)$/i.exec(
        dataUrl.trim(),
      );
      if (!match)
        throw makeError('INVALID_ARGS', 'Invalid image data URL', {
          reason: 'storage_invalid_mime',
        });
      const mimeType = match[1].toLowerCase();
      const byteSize = Math.floor((match[2].replace(/\s+/g, '').length * 3) / 4);
      if (byteSize > 2 * 1024 * 1024)
        throw makeError('INVALID_ARGS', 'Asset blob exceeds 2 MiB', {
          reason: 'storage_blob_too_large',
        });
      if (purpose === 'assistant_avatar')
        for (const [k, item] of ctx.storageBlobs)
          if (item.meta.purpose === 'assistant_avatar' && k !== id) ctx.storageBlobs.delete(k);
      const ext =
        mimeType === 'image/png'
          ? 'png'
          : mimeType === 'image/webp'
            ? 'webp'
            : mimeType === 'image/jpeg'
              ? 'jpg'
              : 'svg';
      const sha256 = id
        .replace(/[^a-f0-9]/gi, '')
        .padEnd(64, '0')
        .slice(0, 64)
        .toLowerCase();
      const meta = {
        id,
        purpose,
        mimeType,
        byteSize: Math.max(1, byteSize),
        sha256,
        relPath: `${sha256}.${ext}`,
        updatedAt: Date.now(),
      };
      ctx.storageBlobs.set(id, { meta, dataUrl });
      emit({ domain: 'asset_blobs', purpose, key: id });
      return clone(meta);
    },
    async storageGetAssetBlobDataUrl(purpose, id) {
      await ctx.beforeRpcCall('storageGetAssetBlobDataUrl');
      if (id) return ctx.storageBlobs.get(id)?.dataUrl ?? null;
      for (const item of ctx.storageBlobs.values())
        if (item.meta.purpose === purpose) return item.dataUrl;
      return null;
    },
    async storageDeleteAssetBlob(purpose, id) {
      await ctx.beforeRpcCall('storageDeleteAssetBlob');
      let deleted = false;
      if (id) deleted = ctx.storageBlobs.delete(id);
      else if (purpose)
        for (const [k, item] of ctx.storageBlobs)
          if (item.meta.purpose === purpose) {
            ctx.storageBlobs.delete(k);
            deleted = true;
          }
      if (deleted) emit({ domain: 'asset_blobs', purpose: purpose ?? null });
      return deleted;
    },
    async storageExportBundleJson() {
      await ctx.beforeRpcCall('storageExportBundleJson');
      const kvState: Record<
        string,
        { namespace: StorageKvNamespace; value: unknown; updatedAt: number }
      > = {};
      for (const e of ctx.storageKv.values())
        if (!REDACTED_KEY_RE.test(e.key))
          kvState[e.key] = {
            namespace: e.namespace,
            value: clone(e.value),
            updatedAt: e.updatedAt,
          };
      return JSON.stringify(
        {
          schemaVersion: 1,
          exportedAt: new Date().toISOString(),
          appVersion: '0.1.0',
          redacted: true,
          peqProfiles: [...ctx.storagePeqProfiles.values()],
          customTargetCurves: [...ctx.storageCustomTargets.values()],
          roomMeasurements: [...ctx.storageRoomMeasurements.values()],
          communityFavorites: [...ctx.storageCommunityFavorites.values()],
          aiConversations: [...ctx.storageAiConversations.values()].map((c) => ({
            ...clone(c),
            messages: clone(ctx.storageAiMessages.get(c.id) ?? []),
          })),
          kvState,
          preferences: clone(ctx.state.preferences),
        },
        null,
        2,
      );
    },
    async storageImportBundleJson(json, mode) {
      await ctx.beforeRpcCall('storageImportBundleJson');
      let parsed: Record<string, unknown>;
      try {
        const raw: unknown = JSON.parse(json);
        if (typeof raw !== 'object' || raw === null || Array.isArray(raw))
          throw new Error('Root must be object');
        parsed = raw as Record<string, unknown>;
      } catch (err) {
        throw makeError(
          'INVALID_ARGS',
          `Invalid backup JSON: ${err instanceof Error ? err.message : String(err)}`,
          { reason: 'storage_serialization_failed' },
        );
      }
      const ver = typeof parsed.schemaVersion === 'number' ? parsed.schemaVersion : 0;
      if (ver !== 1)
        throw makeError('INVALID_ARGS', `Unsupported schemaVersion: ${ver}`, {
          reason: 'storage_unsupported_schema',
          foundVersion: ver,
          supportedVersion: 1,
        });
      const m: StorageImportMode = mode ?? 'merge_keep_newer';
      if (m === 'replace_all') {
        ctx.storagePeqProfiles.clear();
        ctx.storageCustomTargets.clear();
        ctx.storageRoomMeasurements.clear();
        ctx.storageCommunityFavorites.clear();
        ctx.storageAiConversations.clear();
        ctx.storageAiMessages.clear();
        ctx.storageKv.clear();
      }
      const peqList = Array.isArray(parsed.peqProfiles)
        ? (parsed.peqProfiles as StoragePeqProfileDto[])
        : [];
      for (const p of peqList)
        if (typeof p.preGainDb === 'number' && p.preGainDb > 0)
          throw makeError('INVALID_ARGS', 'Positive preGainDb rejected', {
            reason: 'storage_invalid_input',
          });
      const rawConvs = Array.isArray(parsed.aiConversations)
        ? (parsed.aiConversations as Array<
            StorageAiConversationDto & { messages?: StorageAiMessageDto[] }
          >)
        : [];
      let aiConversationsApplied = 0;
      let aiMessagesApplied = 0;
      for (const item of rawConvs) {
        if (!item || typeof item.id !== 'string' || !item.id) continue;
        const { messages, ...conv } = item;
        const existing = ctx.storageAiConversations.get(conv.id);
        if (m === 'replace_all' || !existing || conv.updatedAt > existing.updatedAt) {
          ctx.storageAiConversations.set(conv.id, clone(conv));
          aiConversationsApplied += 1;
          if (Array.isArray(messages)) {
            const clonedMsgs = clone(messages);
            ctx.storageAiMessages.set(conv.id, clonedMsgs);
            aiMessagesApplied += clonedMsgs.length;
          }
        }
      }
      const out: StorageImportReportDto = {
        peqProfilesApplied: mergeByTime(
          ctx.storagePeqProfiles,
          peqList,
          m,
          (p) => p.id,
          (p) => p.updatedAt,
        ),
        customTargetCurvesApplied: mergeByTime(
          ctx.storageCustomTargets,
          Array.isArray(parsed.customTargetCurves)
            ? (parsed.customTargetCurves as StorageCustomTargetCurveDto[])
            : [],
          m,
          (c) => c.id,
          (c) => c.updatedAt,
        ),
        roomMeasurementsApplied: mergeByTime(
          ctx.storageRoomMeasurements,
          Array.isArray(parsed.roomMeasurements)
            ? (parsed.roomMeasurements as StorageRoomMeasurementDto[])
            : [],
          m,
          (r) => r.id,
          (r) => r.updatedAt,
        ),
        communityFavoritesApplied: mergeByTime(
          ctx.storageCommunityFavorites,
          Array.isArray(parsed.communityFavorites)
            ? (parsed.communityFavorites as StorageCommunityFavoriteEntryDto[])
            : [],
          m,
          (f) => f.presetId,
          (f) => f.syncedAt,
        ),
        aiConversationsApplied,
        aiMessagesApplied,
        kvEntriesApplied: 0,
        kvEntriesRedactedSkipped: 0,
        backupPath: null,
      };
      const kv =
        typeof parsed.kvState === 'object' &&
        parsed.kvState !== null &&
        !Array.isArray(parsed.kvState)
          ? (parsed.kvState as Record<
              string,
              { namespace: StorageKvNamespace; value: unknown; updatedAt: number }
            >)
          : {};
      for (const [k, e] of Object.entries(kv)) {
        if (REDACTED_KEY_RE.test(k)) {
          out.kvEntriesRedactedSkipped += 1;
          continue;
        }
        const ex = ctx.storageKv.get(k);
        if (m === 'replace_all' || !ex || e.updatedAt > ex.updatedAt) {
          ctx.storageKv.set(k, {
            key: k,
            namespace: e.namespace,
            value: clone(e.value),
            updatedAt: e.updatedAt,
          });
          out.kvEntriesApplied += 1;
        }
      }
      emit({ domain: 'all' });
      return out;
    },
    async storageGetMaintenanceReport() {
      await ctx.beforeRpcCall('storageGetMaintenanceReport');
      return report();
    },
    async storageRunMaintenanceNow(aggressive = true) {
      await ctx.beforeRpcCall('storageRunMaintenanceNow');
      const freed = aggressive ? ctx.mockCacheBytes : 0;
      ctx.lastMaintenanceCacheFilesRemoved = aggressive && ctx.mockCacheBytes > 0 ? 2 : 0;
      if (aggressive) ctx.mockCacheBytes = 0;
      ctx.lastMaintenanceRanAtMs = Date.now();
      ctx.lastMaintenanceBytesFreed = freed;
      const out = report();
      emit({ domain: 'all' });
      return out;
    },
  };
  return h;
}
