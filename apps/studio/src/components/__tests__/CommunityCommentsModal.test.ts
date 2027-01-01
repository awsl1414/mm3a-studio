import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { deviceStore, i18nStore } from '../../lib/stores';
import type { CommunityCommentDto, CommunityPresetRemoteDto } from '../../lib/types';
import CommunityCommentsModal from '../eq/CommunityCommentsModal.svelte';

function makePreset(overrides: Partial<CommunityPresetRemoteDto> = {}): CommunityPresetRemoteDto {
  return {
    id: '6c0a051c-73ad-4d86-89e1-506c2b859603',
    title: 'Desk Nearfield Reference',
    summary: 'Calm nearfield tuning.',
    tag: 'Nearfield',
    tags: ['Nearfield'],
    author: 'DeskHiFi',
    region: 'cn',
    downloads: 120,
    likes: 12,
    liked: false,
    favoritesCount: 8,
    favorited: false,
    commentsCount: 50,
    isFeatured: false,
    verified: true,
    bands: [
      {
        index: 0,
        freq_hz: 160,
        q: 1.4,
        gain_db: -2.5,
        filter_type: 'Peaking',
      },
    ],
    preGainDb: -2.0,
    authorAvatarUrl: null,
    authorAvatarDataUrl: null,
    createdAt: null,
    ...overrides,
  };
}

async function flushAsync(): Promise<void> {
  await Promise.resolve();
  await new Promise((resolve) => setTimeout(resolve, 0));
  flushSync();
}

describe('CommunityCommentsModal 评论空态与上游差异透明提示', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;
  let savedPresets: CommunityPresetRemoteDto[];
  let savedFavorites: CommunityPresetRemoteDto[];

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    savedPresets = deviceStore.communityPresets;
    savedFavorites = deviceStore.favoriteCommunityPresets;
    deviceStore.communityPresets = [];
    deviceStore.favoriteCommunityPresets = [];
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    deviceStore.communityPresets = savedPresets;
    deviceStore.favoriteCommunityPresets = savedFavorites;
    vi.restoreAllMocks();
    host.remove();
  });

  it('commentsCount > 0 且接口返回空数组时展示上游未返回说明与内联重新拉取按钮', async () => {
    const loadSpy = vi.spyOn(deviceStore, 'loadCommunityComments').mockResolvedValue([]);
    const preset = makePreset({ commentsCount: 50 });

    instance = mount(CommunityCommentsModal, {
      target: host,
      props: {
        open: true,
        preset,
        onOpenChange: () => {},
        onPreviewPreset: () => {},
        onRequireSignIn: () => {},
      },
    });
    await flushAsync();

    const notice = document.querySelector<HTMLElement>(
      '[data-testid="comments-upstream-empty-notice"]',
    );
    expect(notice).not.toBeNull();
    expect(notice?.textContent).toContain('官方社区暂未公开返回评论内容');
    expect(notice?.textContent).toContain('50');
    expect(notice?.textContent).not.toContain('暂无评论');
    expect(document.querySelector('[data-testid="comments-empty-state"]')).toBeNull();

    // 切换至 en-US 验证双语文案
    i18nStore.setLocale('en-US');
    flushSync();
    expect(notice?.textContent).toContain('Comments not returned by MOONDROP Hub');
    expect(notice?.textContent).toContain('50 comments or ratings');

    // 点击卡片内「重新拉取 / Refresh」按钮触发再次请求
    const refreshBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="comments-upstream-empty-refresh-btn"]',
    );
    expect(refreshBtn).not.toBeNull();
    refreshBtn?.click();
    await flushAsync();
    expect(loadSpy).toHaveBeenCalledTimes(2);
    expect(loadSpy).toHaveBeenLastCalledWith(preset.id);
  });

  it('commentsCount === 0 且接口返回空数组时保留常规暂无评论空态', async () => {
    vi.spyOn(deviceStore, 'loadCommunityComments').mockResolvedValue([]);
    const preset = makePreset({ id: 'preset-no-comments', commentsCount: 0 });

    instance = mount(CommunityCommentsModal, {
      target: host,
      props: {
        open: true,
        preset,
        onOpenChange: () => {},
        onPreviewPreset: () => {},
        onRequireSignIn: () => {},
      },
    });
    await flushAsync();

    expect(document.querySelector('[data-testid="comments-upstream-empty-notice"]')).toBeNull();
    const emptyState = document.querySelector<HTMLElement>('[data-testid="comments-empty-state"]');
    expect(emptyState).not.toBeNull();
    expect(emptyState?.textContent).toContain('暂无评论');
    expect(emptyState?.textContent).toContain('先试听预览，再分享你的听感');
  });

  it('接口返回评论列表时正常渲染全部评论条目', async () => {
    const sampleComments: CommunityCommentDto[] = [
      {
        id: 'cmt-hub-001',
        peqConfigId: '6c0a051c-73ad-4d86-89e1-506c2b859603',
        author: 'DeskHiFi',
        avatarUrl: null,
        content: '中频很通透',
        createdAtMs: 1_785_528_164_025,
      },
    ];
    vi.spyOn(deviceStore, 'loadCommunityComments').mockResolvedValue(sampleComments);

    instance = mount(CommunityCommentsModal, {
      target: host,
      props: {
        open: true,
        preset: makePreset({ commentsCount: 50 }),
        onOpenChange: () => {},
        onPreviewPreset: () => {},
        onRequireSignIn: () => {},
      },
    });
    await flushAsync();

    expect(document.querySelector('[data-testid="comments-upstream-empty-notice"]')).toBeNull();
    expect(document.querySelector('[data-testid="comments-empty-state"]')).toBeNull();
    const items = document.querySelectorAll<HTMLElement>('[data-testid="community-comment-item"]');
    expect(items).toHaveLength(1);
    expect(items[0]?.textContent).toContain('DeskHiFi');
    expect(items[0]?.textContent).toContain('中频很通透');
  });
});
