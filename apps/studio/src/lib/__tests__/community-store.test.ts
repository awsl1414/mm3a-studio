import { describe, expect, it, vi } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import { CommunityStore } from '../stores/community.svelte';
import { LogsStore } from '../stores/logs.svelte';
import type { CommunityPresetRemoteDto } from '../types';

function makePreset(id: string, title = 'Desktop Flat'): CommunityPresetRemoteDto {
  return {
    id,
    region: 'cn',
    title,
    author: 'Tester',
    summary: 'Graceful degradation test preset',
    tag: 'Monitor',
    tags: ['Monitor'],
    preGainDb: -2,
    bands: [
      {
        index: 0,
        freq_hz: 120,
        q: 1.0,
        gain_db: -1.5,
        filter_type: 'Peaking',
      },
    ],
    likes: 10,
    favoritesCount: 2,
    downloads: 100,
    commentsCount: 0,
    liked: false,
    favorited: false,
    verified: false,
    isFeatured: false,
    authorAvatarUrl: null,
    authorAvatarDataUrl: null,
    createdAt: '2026-12-01T00:00:00Z',
  };
}

describe('CommunityStore 上游异常降级与本地隔离', () => {
  it('refreshAll 遇到 502/429/HTML 异常时不抛错、打标 scope=community 并保留已有预设', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const applyPeq = vi.fn().mockResolvedValue(true);
    const community = new CommunityStore({ logs, applyPeqBandsToDevice: applyPeq });
    community.attachTransport(transport);

    const existing = makePreset('cached-1', 'Previously Loaded');
    community.presets = [existing];

    vi.spyOn(transport, 'listCommunityPresets').mockRejectedValue({
      code: 'IO_ERROR',
      message: '服务端错误（HTTP 502）：上游返回非预期 HTML 错误页（502 Bad Gateway）',
      recoverable: true,
      details: { httpStatus: 502, retryable: true },
    });

    await expect(community.refreshAll({ force: true })).resolves.toBeUndefined();

    expect(community.error).not.toBeNull();
    expect(community.error?.details?.scope).toBe('community');
    expect(community.error?.recoverable).toBe(true);
    expect(community.presets.map((p) => p.id)).toEqual(['cached-1']);
    expect(applyPeq).not.toHaveBeenCalled();
    expect(logs.entries.some((e) => e.level === 'WARN' && e.source === 'MOONDROP_HUB')).toBe(true);
  });

  it('refreshAll 已登录态下 mine/favorites 局部失败会记录 WARN 且不清空已缓存列表', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    vi.spyOn(transport, 'getCommunitySession').mockResolvedValue({
      signedIn: true,
      region: 'cn',
      accountHint: 'a***@example.com',
      nickname: 'DeskUser',
      expiresAtEpochSec: 1_900_000_000,
      username: null,
      userUuid: null,
      email: null,
      bio: null,
      avatarUrl: null,
      avatarDataUrl: null,
      publishedCount: null,
      favoritesCount: null,
    });
    vi.spyOn(transport, 'listCommunityPresets').mockResolvedValue({
      items: [makePreset('p-1')],
      total: 1,
      page: 1,
      pageSize: 20,
      hasMore: false,
    });
    vi.spyOn(transport, 'listCommunityTags').mockResolvedValue([]);
    vi.spyOn(transport, 'listMyCommunityPresets').mockRejectedValue({
      code: 'TIMEOUT',
      message: '请求超时',
      recoverable: true,
    });
    vi.spyOn(transport, 'listCommunityFavorites').mockRejectedValue({
      code: 'RATE_LIMITED',
      message: '触发频率限制（HTTP 429）',
      recoverable: true,
      details: { httpStatus: 429, retryAfterSecs: 30 },
    });

    community.myPresets = [makePreset('mine-cached')];
    community.favoritePresets = [makePreset('fav-cached')];

    await expect(community.refreshAll({ force: true })).resolves.toBeUndefined();

    expect(community.myPresets.map((p) => p.id)).toEqual(['mine-cached']);
    expect(community.favoritePresets.map((p) => p.id)).toEqual(['fav-cached']);
    expect(community.error?.details?.scope).toBe('community');
    const warns = logs.entries.filter((e) => e.level === 'WARN' && e.source === 'MOONDROP_HUB');
    expect(warns.length).toBeGreaterThanOrEqual(2);
  });

  it('applyRemotePreset 在远端下载计数失败时仍保证本地 PEQ 下发成功并记录 WARN', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const applyPeq = vi.fn().mockResolvedValue(true);
    const community = new CommunityStore({ logs, applyPeqBandsToDevice: applyPeq });
    community.attachTransport(transport);

    const preset = makePreset('p-apply', 'Warm Monitor');
    community.presets = [preset];

    vi.spyOn(transport, 'recordCommunityDownload').mockRejectedValue(new Error('502 Bad Gateway'));

    const applied = await community.applyRemotePreset(preset);
    await Promise.resolve();

    expect(applied).toBe(true);
    expect(applyPeq).toHaveBeenCalledTimes(1);
    expect(community.presets[0]?.downloads).toBe(101);
    expect(
      logs.entries.some(
        (e) =>
          e.level === 'WARN' &&
          e.source === 'MOONDROP_HUB' &&
          e.message.includes('record download count failed'),
      ),
    ).toBe(true);
  });

  it('访客收藏本地持久化失败不会抛出未捕获异常且记录 STORAGE WARN', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const preset = makePreset('p-fav');
    community.presets = [preset];

    vi.spyOn(transport, 'storageSetKvEntry').mockRejectedValue(new Error('disk busy'));
    vi.spyOn(transport, 'storageSyncCommunityFavorites').mockRejectedValue(new Error('disk busy'));

    const toggled = await community.toggleFavorite('p-fav');
    await Promise.resolve();

    expect(toggled).toBe(true);
    expect(community.localFavoriteIds).toContain('p-fav');
    expect(logs.entries.some((e) => e.level === 'WARN' && e.source === 'STORAGE')).toBe(true);
  });
});
