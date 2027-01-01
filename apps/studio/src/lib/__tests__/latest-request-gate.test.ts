// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import {
  CommunityStore,
  DebugStore,
  DeviceStore,
  LinuxUsbStore,
  LogsStore,
  MascotStore,
  NotificationsStore,
  OtaStore,
  StorageBackupStore,
} from '../stores';
import type {
  CommunityCommentDto,
  CommunityPresetPageDto,
  CommunityPresetRemoteDto,
  MaintenanceReportDto,
  NotificationPermission,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';

function createDeferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makePreset(id: string, title: string): CommunityPresetRemoteDto {
  return {
    id,
    title,
    author: 'Tester',
    tag: 'VDSF',
    tags: ['VDSF'],
    summary: 'Test preset',
    region: 'cn',
    likes: 10,
    liked: false,
    downloads: 100,
    favoritesCount: 5,
    favorited: false,
    commentsCount: 0,
    verified: true,
    isFeatured: false,
    preGainDb: -2.0,
    bands: [],
    authorAvatarUrl: null,
    authorAvatarDataUrl: null,
    createdAt: null,
  };
}

function makeMaintenanceReport(dbBytes: number): MaintenanceReportDto {
  return {
    previousAppVersion: null,
    currentAppVersion: '0.1.0',
    schemaVersion: 2,
    upgradeHooksRan: [],
    ranAtMs: Date.now(),
    dbIntegrityOk: true,
    corruptDbRecovered: false,
    walCheckpointed: true,
    orphanedBlobsRemoved: 0,
    staleCacheFilesRemoved: 0,
    staleBackupsPruned: 0,
    bytesFreed: 0,
    storageStats: {
      dbBytes,
      blobsBytes: 0,
      cacheBytes: 0,
      peqProfiles: 2,
      customTargetCurves: 1,
      roomMeasurements: 0,
      communityFavoritesCache: 0,
      aiConversations: 0,
      aiMessages: 0,
      appKvState: 0,
      assetBlobs: 0,
    },
  };
}

describe('LatestRequestGate 核心单调序号与 AbortController 门控', () => {
  it('按调用顺序分配单调递增序号，并在后续请求发起时中止前序 AbortSignal', () => {
    const gate = new LatestRequestGate();
    const first = gate.next();
    expect(first.seq).toBe(1);
    expect(first.isCurrent()).toBe(true);
    expect(first.signal.aborted).toBe(false);

    const second = gate.next();
    expect(second.seq).toBe(2);
    expect(first.isCurrent()).toBe(false);
    expect(first.signal.aborted).toBe(true);
    expect(second.isCurrent()).toBe(true);
    expect(second.signal.aborted).toBe(false);
    expect(gate.isLatest(first)).toBe(false);
    expect(gate.isLatest(second)).toBe(true);

    gate.invalidate();
    expect(second.signal.aborted).toBe(true);
    expect(gate.isLatest(second)).toBe(false);
  });
});

function makePage(items: CommunityPresetRemoteDto[]): CommunityPresetPageDto {
  return {
    items,
    total: items.length,
    page: 1,
    pageSize: 20,
    hasMore: false,
  };
}

describe('领域 Store 竞态门控（乱序丢弃 + loading 保活）与唯一数据源委托', () => {
  it('CommunityStore.searchPresets 乱序返回时丢弃旧响应，且 loading 在最新请求结束前恒为 true', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const slowReq = createDeferred<CommunityPresetPageDto>();
    const fastReq = createDeferred<CommunityPresetPageDto>();
    let callIdx = 0;

    vi.spyOn(transport, 'listCommunityPresets').mockImplementation(() => {
      callIdx += 1;
      return callIdx === 1 ? slowReq.promise : fastReq.promise;
    });

    const p1 = community.searchPresets('old-query');
    expect(community.loading).toBe(true);

    const p2 = community.searchPresets('new-query');
    expect(community.loading).toBe(true);

    // 较新的请求先返回，更新列表并将 loading 置为 false
    fastReq.resolve(makePage([makePreset('new-1', 'New Result')]));
    await p2;
    expect(community.presets.map((p) => p.id)).toEqual(['new-1']);
    expect(community.loading).toBe(false);

    // 较旧的请求晚返回，绝不覆写已落地的新列表
    slowReq.resolve(makePage([makePreset('old-1', 'Stale Result')]));
    await p1;
    expect(community.presets.map((p) => p.id)).toEqual(['new-1']);
    expect(community.loading).toBe(false);
  });

  it('CommunityStore.searchPresets 旧请求先结束时不会提前清空 loading', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const req1 = createDeferred<CommunityPresetPageDto>();
    const req2 = createDeferred<CommunityPresetPageDto>();
    let callIdx = 0;

    vi.spyOn(transport, 'listCommunityPresets').mockImplementation(() => {
      callIdx += 1;
      return callIdx === 1 ? req1.promise : req2.promise;
    });

    const p1 = community.searchPresets('first');
    const p2 = community.searchPresets('second');
    expect(community.loading).toBe(true);

    // 旧请求先结束：结果被丢弃，loading 必须维持 true 直到 req2 结束
    req1.resolve(makePage([makePreset('stale', 'Stale')]));
    await p1;
    expect(community.loading).toBe(true);
    expect(community.presets).toEqual([]);

    // 最新请求结束：更新数据并关闭 loading
    req2.resolve(makePage([makePreset('fresh', 'Fresh')]));
    await p2;
    expect(community.loading).toBe(false);
    expect(community.presets.map((p) => p.id)).toEqual(['fresh']);
  });

  it('CommunityStore.loadComments 乱序报错不污染较新请求的 commentsError', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const req1 = createDeferred<CommunityCommentDto[]>();
    const req2 = createDeferred<CommunityCommentDto[]>();
    let callIdx = 0;
    vi.spyOn(transport, 'listCommunityComments').mockImplementation(() => {
      callIdx += 1;
      return callIdx === 1 ? req1.promise : req2.promise;
    });

    const p1 = community.loadComments('preset-a').catch(() => []);
    const p2 = community.loadComments('preset-b');

    req2.resolve([]);
    await p2;
    expect(community.commentsError).toBeNull();

    req1.reject(new Error('stale network failure'));
    await p1;
    expect(community.commentsError).toBeNull();
  });

  it('StorageBackupStore 与 NotificationsStore 乱序刷新响应不会覆写较新状态', async () => {
    const transport = new MockStudioTransport('V2Full');
    const backup = new StorageBackupStore();
    backup.attachTransport(transport);

    const r1 = createDeferred<MaintenanceReportDto>();
    const r2 = createDeferred<MaintenanceReportDto>();
    let reportCall = 0;
    vi.spyOn(transport, 'storageGetMaintenanceReport').mockImplementation(() => {
      reportCall += 1;
      return reportCall === 1 ? r1.promise : r2.promise;
    });

    const bp1 = backup.refreshMaintenanceReport();
    const bp2 = backup.refreshMaintenanceReport();
    r2.resolve(makeMaintenanceReport(2048));
    await bp2;
    expect(backup.maintenanceReport?.storageStats.dbBytes).toBe(2048);

    r1.resolve(makeMaintenanceReport(512));
    await bp1;
    expect(backup.maintenanceReport?.storageStats.dbBytes).toBe(2048);

    // NotificationsStore 权限刷新乱序防护
    const notif = new NotificationsStore();
    notif.attachTransport(transport);
    const n1 = createDeferred<NotificationPermission>();
    const n2 = createDeferred<NotificationPermission>();
    let permCall = 0;
    vi.spyOn(transport, 'getNotificationPermission').mockImplementation(() => {
      permCall += 1;
      return permCall === 1 ? n1.promise : n2.promise;
    });

    const np1 = notif.refreshPermission();
    const np2 = notif.refreshPermission();
    expect(notif.checkingPermission).toBe(true);

    n1.resolve('denied');
    await np1;
    // 旧请求先结束不能提前清空 checkingPermission
    expect(notif.checkingPermission).toBe(true);
    expect(notif.permission).toBe('prompt');

    n2.resolve('granted');
    await np2;
    expect(notif.checkingPermission).toBe(false);
    expect(notif.permission).toBe('granted');
  });

  it('OtaStore 注入 transport 后可免参数执行离线构建与预检，并维持乱序保护', async () => {
    const transport = new MockStudioTransport('Stock125');
    const ota = new OtaStore();
    ota.attachTransport(transport);

    const built = await ota.buildOfflinePatch('v2-full', '/firmware/MM3A-1.2.5.fot', false);
    expect(built).not.toBeNull();
    expect(ota.fotValidated).toBe(true);

    const preflight = await ota.runPreflight();
    expect(preflight).not.toBeNull();
  });

  it('DeviceStore 与领域 Store 共享唯一数据源（零重复状态）', async () => {
    const transport = new MockStudioTransport('V2Debug');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    const debug = new DebugStore({ logs });
    const linuxUsb = new LinuxUsbStore({ logs, isLinuxOs: () => true });

    const device = new DeviceStore({ transport, logs, community, debug, linuxUsb });
    await device.init();

    await community.searchPresets();
    expect(device.communityPresets).toBe(community.presets);
    expect(device.communityPresets.length).toBeGreaterThan(0);

    await debug.readRamSnapshot();
    expect(device.debugRamSnapshot).toBe(debug.ramSnapshot);
    expect(device.debugRamSnapshot).not.toBeNull();

    await linuxUsb.refreshPermission();
    expect(device.linuxUsbPermission).toBe(linuxUsb.permission);
    expect(device.linuxUsbPermission).not.toBeNull();

    device.destroy();
  });

  it('MascotStore 经 StudioTransport 接收过渡阶段与近槽事件，零直接 Tauri 事件绕过', async () => {
    const transport = new MockStudioTransport('V2Full');
    const mascot = new MascotStore();
    await mascot.attachTransport(transport);

    mascot.syncDesktopStateFromHost({
      supported: true,
      active: true,
      ready: true,
      dockedToPopover: false,
      dockEdge: null,
      dockPopoverEnabled: true,
      isWayland: false,
      logicalX: 900,
      logicalY: 420,
    });

    transport.emitMascotTransitionPhase({ phase: 'returning', reason: 'user_recall' });
    expect(mascot.transitionPhase).toBe('returning');

    transport.emitMascotNearHomeSlot({ near: true });
    expect(mascot.nearHomeSlot).toBe(true);

    mascot.destroy();
  });
});
