import { describe, expect, it, vi } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import { StorageBackupStore } from '../stores/storage-backup.svelte';

describe('StorageBackupStore 跨平台导出落盘契约', () => {
  it('优先调用宿主 exportTextFile 落盘并在成功后展示真实路径', async () => {
    const transport = new MockStudioTransport('Stock125');
    Object.defineProperty(transport, 'isPreview', { value: false, configurable: true });
    const exportSpy = vi
      .spyOn(transport, 'exportTextFile')
      .mockResolvedValue('/data/user/0/com.mm3a.studio/files/exports/backup.json');

    const store = new StorageBackupStore();
    store.attachTransport(transport);
    const saved = await store.exportBundle();
    expect(exportSpy).toHaveBeenCalledTimes(1);
    expect(saved).toBe('/data/user/0/com.mm3a.studio/files/exports/backup.json');
    expect(store.feedback).toEqual({
      kind: 'export_success',
      fileName: '/data/user/0/com.mm3a.studio/files/exports/backup.json',
    });
    expect(store.lastError).toBeNull();
    store.destroy();
  });

  it('桌面端用户取消保存对话框（返回 null）时不报假成功', async () => {
    const transport = new MockStudioTransport('Stock125');
    Object.defineProperty(transport, 'isPreview', { value: false, configurable: true });
    vi.spyOn(transport, 'exportTextFile').mockResolvedValue(null);

    const store = new StorageBackupStore();
    store.attachTransport(transport);
    const saved = await store.exportBundle();
    expect(saved).toBeNull();
    expect(store.feedback).toBeNull();
    expect(store.lastError).toBeNull();
    store.destroy();
  });

  it('非 Preview 宿主缺少 exportTextFile 时拒绝用 blob 假成功并上报明确错误', async () => {
    const transport = new MockStudioTransport('Stock125');
    Object.defineProperty(transport, 'isPreview', { value: false, configurable: true });
    Object.defineProperty(transport, 'exportTextFile', { value: undefined, configurable: true });

    const store = new StorageBackupStore();
    store.attachTransport(transport);
    const saved = await store.exportBundle();
    expect(saved).toBeNull();
    expect(store.feedback).toBeNull();
    expect(store.lastError?.code).toBe('UNSUPPORTED_CAPABILITY');
    expect(store.lastError?.details?.reason).toBe('export_unavailable');
    store.destroy();
  });
});
