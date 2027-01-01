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

function makeSession(overrides: Partial<import('../types').CommunitySessionDto> = {}) {
  return {
    signedIn: true,
    region: 'cn' as const,
    accountHint: 'a***@example.com',
    nickname: 'AccountA',
    expiresAtEpochSec: 1_900_000_000,
    username: 'user_a',
    userUuid: 'uuid-a',
    email: null,
    bio: null,
    avatarUrl: null,
    avatarDataUrl: null,
    publishedCount: 1,
    favoritesCount: 0,
    ...overrides,
  };
}

function createDeferred<T>() {
  let resolve!: (val: T) => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe('CommunityStore 跨账号/跨区隔离与 sessionEpoch 竞态防护', () => {
  it('账号 A 收藏预设 X 后登出或切换账号 B，访客态与账号 B 均看不到 X', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const presetX = makePreset('preset-x', 'Account A Secret Fav');
    const sessionA = makeSession({ userUuid: 'uuid-a', nickname: 'AccountA', region: 'cn' });
    const sessionB = makeSession({ userUuid: 'uuid-b', nickname: 'AccountB', region: 'cn' });
    const guestSession = makeSession({
      signedIn: false,
      userUuid: null,
      nickname: null,
      accountHint: null,
    });

    const setKvSpy = vi.spyOn(transport, 'storageSetKvEntry');
    const syncFavSpy = vi.spyOn(transport, 'storageSyncCommunityFavorites');

    vi.spyOn(transport, 'loginCommunity')
      .mockResolvedValueOnce(sessionA)
      .mockResolvedValueOnce(sessionB);
    vi.spyOn(transport, 'logoutCommunity').mockResolvedValue(guestSession);
    vi.spyOn(transport, 'getCommunitySession').mockResolvedValue(sessionA);
    vi.spyOn(transport, 'listCommunityPresets').mockResolvedValue({
      items: [presetX],
      total: 1,
      page: 1,
      pageSize: 20,
      hasMore: false,
    });
    vi.spyOn(transport, 'listCommunityTags').mockResolvedValue([]);
    vi.spyOn(transport, 'listMyCommunityPresets').mockResolvedValue([]);
    vi.spyOn(transport, 'listCommunityFavorites').mockResolvedValue([]);
    vi.spyOn(transport, 'toggleCommunityFavorite').mockResolvedValue({
      favorited: true,
      favoritesCount: 1,
    });

    await community.login({
      region: 'cn',
      authMode: 'password',
      account: 'a@test.com',
      secret: 'pw',
    });
    await Promise.resolve();
    community.presets = [presetX];
    community.hasLoadedFavoritePresets = true;

    const ok = await community.toggleFavorite('preset-x');
    expect(ok).toBe(true);
    expect(community.isPresetFavorited('preset-x')).toBe(true);
    expect(community.allFavoritePresets.map((p) => p.id)).toEqual(['preset-x']);
    expect(community.localFavoriteIds).toEqual([]);
    expect(setKvSpy).not.toHaveBeenCalled();
    expect(syncFavSpy).not.toHaveBeenCalled();

    // 登出 -> 访客态看不到账号 A 收藏
    await community.logout();
    expect(community.isPresetFavorited('preset-x')).toBe(false);
    expect(community.allFavoritePresets).toEqual([]);
    expect(community.presets.every((p) => !p.favorited && !p.liked)).toBe(true);

    // 登录账号 B -> 看不到账号 A 收藏
    vi.spyOn(transport, 'getCommunitySession').mockResolvedValue(sessionB);
    await community.login({
      region: 'cn',
      authMode: 'password',
      account: 'b@test.com',
      secret: 'pw',
    });
    await new Promise((r) => setTimeout(r, 0));
    expect(community.isPresetFavorited('preset-x')).toBe(false);
    expect(community.allFavoritePresets).toEqual([]);
  });

  it('在途慢 toggleFavorite / toggleLike / loadMyPresets 在 logout 或切号后晚归会被丢弃', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const sessionA = makeSession({ userUuid: 'uuid-a', favoritesCount: 0 });
    const sessionB = makeSession({ userUuid: 'uuid-b', favoritesCount: 5 });
    const preset1 = makePreset('p-1');
    community.session = sessionA;
    community.presets = [preset1];
    community.hasLoadedFavoritePresets = true;

    const favDef = createDeferred<{ favorited: boolean; favoritesCount: number }>();
    const likeDef = createDeferred<{ liked: boolean; likes: number }>();
    const mineDef = createDeferred<CommunityPresetRemoteDto[]>();

    vi.spyOn(transport, 'toggleCommunityFavorite').mockReturnValue(favDef.promise);
    vi.spyOn(transport, 'toggleCommunityLike').mockReturnValue(likeDef.promise);
    vi.spyOn(transport, 'listMyCommunityPresets')
      .mockReturnValueOnce(mineDef.promise)
      .mockResolvedValue([]);
    vi.spyOn(transport, 'loginCommunity').mockResolvedValue(sessionB);
    vi.spyOn(transport, 'getCommunitySession').mockResolvedValue(sessionB);
    vi.spyOn(transport, 'listCommunityPresets').mockResolvedValue({
      items: [makePreset('b-preset')],
      total: 1,
      page: 1,
      pageSize: 20,
      hasMore: false,
    });
    vi.spyOn(transport, 'listCommunityTags').mockResolvedValue([]);
    vi.spyOn(transport, 'listCommunityFavorites').mockResolvedValue([]);

    const favTask = community.toggleFavorite('p-1');
    const likeTask = community.toggleLike('p-1');
    const mineTask = community.loadMyPresets();

    await community.login({
      region: 'cn',
      authMode: 'password',
      account: 'b@test.com',
      secret: 'pw',
    });
    await new Promise((r) => setTimeout(r, 0));

    favDef.resolve({ favorited: true, favoritesCount: 99 });
    likeDef.resolve({ liked: true, likes: 777 });
    mineDef.resolve([makePreset('stale-a-mine')]);

    expect(await favTask).toBe(false);
    expect(await likeTask).toBe(false);
    await mineTask;

    expect(community.myPresets.map((p) => p.id)).not.toContain('stale-a-mine');
    expect(community.favoritePresets).toEqual([]);
    expect(community.presets.find((p) => p.id === 'p-1')).toBeUndefined();
    expect(community.session.userUuid).toBe('uuid-b');
    expect(community.session.favoritesCount).toBe(0);
  });

  it('切区 cn -> en（scope=all）自动清空旧区 presets/tags 并触发强制刷新', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    community.scope = 'all';
    community.session = makeSession({ region: 'cn', userUuid: 'uuid-cn' });
    community.presets = [makePreset('cn-preset', 'CN Only')];
    community.tags = [{ uuid: 'tag-cn', title: 'CN Tag', tagType: 'music' }];
    community.selectedTag = 'tag-cn';

    const enSession = makeSession({ region: 'en', userUuid: 'uuid-en' });
    const enPreset = { ...makePreset('en-preset', 'EN Only'), region: 'en' as const };
    vi.spyOn(transport, 'loginCommunity').mockResolvedValue(enSession);
    vi.spyOn(transport, 'getCommunitySession').mockResolvedValue(enSession);
    const listSpy = vi.spyOn(transport, 'listCommunityPresets').mockResolvedValue({
      items: [enPreset],
      total: 1,
      page: 1,
      pageSize: 20,
      hasMore: false,
    });
    vi.spyOn(transport, 'listCommunityTags').mockResolvedValue([
      { uuid: 'tag-en', title: 'EN Tag', tagType: 'music' },
    ]);
    vi.spyOn(transport, 'listMyCommunityPresets').mockResolvedValue([]);
    vi.spyOn(transport, 'listCommunityFavorites').mockResolvedValue([]);

    await community.login({
      region: 'en',
      authMode: 'password',
      account: 'en@test.com',
      secret: 'pw',
    });
    await new Promise((r) => setTimeout(r, 0));

    expect(listSpy).toHaveBeenCalledTimes(1);
    expect(community.selectedTag).toBeNull();
    expect(community.tags.map((t) => t.uuid)).toEqual(['tag-en']);
    expect(community.presets.map((p) => p.id)).toEqual(['en-preset']);
  });

  it('连续多轮 登录 A -> 收藏 -> 登出 -> 登录 B -> 收藏 -> 登出 无串号残留', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const pA = makePreset('fav-a');
    const pB = makePreset('fav-b');
    const guest = makeSession({
      signedIn: false,
      userUuid: null,
      nickname: null,
      accountHint: null,
    });
    vi.spyOn(transport, 'logoutCommunity').mockResolvedValue(guest);
    vi.spyOn(transport, 'listCommunityTags').mockResolvedValue([]);
    vi.spyOn(transport, 'listMyCommunityPresets').mockResolvedValue([]);
    vi.spyOn(transport, 'listCommunityFavorites').mockResolvedValue([]);
    vi.spyOn(transport, 'listCommunityPresets').mockResolvedValue({
      items: [pA, pB],
      total: 2,
      page: 1,
      pageSize: 20,
      hasMore: false,
    });
    vi.spyOn(transport, 'toggleCommunityFavorite').mockResolvedValue({
      favorited: true,
      favoritesCount: 1,
    });

    // Round 1: A
    const sessA = makeSession({ userUuid: 'uuid-a' });
    vi.spyOn(transport, 'loginCommunity').mockResolvedValueOnce(sessA);
    vi.spyOn(transport, 'getCommunitySession').mockResolvedValueOnce(sessA);
    await community.login({ region: 'cn', authMode: 'password', account: 'a@t.com', secret: 'pw' });
    await new Promise((r) => setTimeout(r, 0));
    await community.toggleFavorite('fav-a');
    expect(community.allFavoritePresets.map((p) => p.id)).toEqual(['fav-a']);
    await community.logout();
    expect(community.allFavoritePresets).toEqual([]);

    // Round 2: B
    const sessB = makeSession({ userUuid: 'uuid-b' });
    vi.spyOn(transport, 'loginCommunity').mockResolvedValueOnce(sessB);
    vi.spyOn(transport, 'getCommunitySession').mockResolvedValueOnce(sessB);
    await community.login({ region: 'cn', authMode: 'password', account: 'b@t.com', secret: 'pw' });
    await new Promise((r) => setTimeout(r, 0));
    expect(community.isPresetFavorited('fav-a')).toBe(false);
    await community.toggleFavorite('fav-b');
    expect(community.allFavoritePresets.map((p) => p.id)).toEqual(['fav-b']);
    await community.logout();
    expect(community.allFavoritePresets).toEqual([]);
    expect(community.localFavoriteIds).toEqual([]);
  });
});
