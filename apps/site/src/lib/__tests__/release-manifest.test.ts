import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  ALL_ASSET_SLOT_IDS,
  compareSemver,
  createFallbackDualChannelState,
  createFallbackReleaseManifest,
  fetchDualChannelReleases,
  formatBytes,
  type GithubReleaseAsset,
  type GithubReleasePayload,
  getActiveReleaseManifest,
  hydrateReleaseManifestFromPayload,
  isPreviewReleaseTag,
  isStableReleaseTag,
  parseSemver,
  type ReleaseAssetSlotId,
  resolveCliSlotId,
  resolveDefaultCliArch,
  resolveDualChannelReleases,
  resolveLinuxSlotId,
  resolveRecommendedSlotId,
  resolveWindowsSlotId,
} from '../release-manifest.ts';

function makeAsset(
  name: string,
  size = 12_345_678,
  digest?: string,
  tag = 'v1.0.0',
): GithubReleaseAsset {
  return {
    name,
    browser_download_url: `https://github.com/awsl1414/mm3a-studio/releases/download/${tag}/${name}`,
    size,
    digest: digest ?? null,
  };
}

function makeFullAssetSet(tag: string, digest?: string): GithubReleaseAsset[] {
  return [
    makeAsset(`MM3A-Studio-${tag}-aarch64.dmg.sig`, 512, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-aarch64.app.tar.gz`, 18_000_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-aarch64.app.tar.gz.sig`, 512, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-x64-setup.exe.sig`, 512, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-amd64.AppImage.sig`, 512, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-arm64.AppImage.sig`, 512, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-x86_64.pkg.tar.zst.sig`, 512, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-aarch64.pkg.tar.zst.sig`, 512, undefined, tag),
    makeAsset('latest.json', 2048, undefined, tag),
    makeAsset(
      `MM3A-Studio-${tag}-aarch64.dmg`,
      18_200_000,
      digest ? `sha256:${digest}` : undefined,
      tag,
    ),
    makeAsset(`MM3A-Studio-${tag}-x64-setup.exe`, 15_400_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-x64.msi`, 16_100_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-amd64.AppImage`, 24_800_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-amd64.deb`, 14_200_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-x86_64.pkg.tar.zst`, 13_900_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-x86_64.rpm`, 14_500_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-arm64.AppImage`, 23_900_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-arm64.deb`, 13_700_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-aarch64.pkg.tar.zst`, 13_400_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-aarch64.rpm`, 14_000_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-arm64-v8a.apk`, 19_600_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-ios-unsigned.ipa`, 17_100_000, undefined, tag),
    makeAsset(`MM3A-Studio-${tag}-ios.ipa`, 17_300_000, undefined, tag),
    makeAsset(`mm3a-cli-${tag}-macos-aarch64.tar.gz`, 5_200_000, undefined, tag),
    makeAsset(`mm3a-cli-${tag}-windows-x64.zip`, 5_800_000, undefined, tag),
    makeAsset(`mm3a-cli-${tag}-linux-x86_64.tar.gz`, 5_400_000, undefined, tag),
    makeAsset(`mm3a-cli-${tag}-linux-aarch64.tar.gz`, 5_300_000, undefined, tag),
    makeAsset('SHA256SUMS.txt', 2_048, undefined, tag),
  ];
}

function makeReleasePayload(
  tag: string,
  options: {
    prerelease?: boolean;
    draft?: boolean;
    publishedAt?: string;
    assets?: GithubReleaseAsset[];
  } = {},
): GithubReleasePayload {
  return {
    tag_name: tag,
    prerelease: options.prerelease ?? false,
    draft: options.draft ?? false,
    published_at: options.publishedAt ?? '2026-08-15T10:30:00Z',
    html_url: `https://github.com/awsl1414/mm3a-studio/releases/tag/${tag}`,
    assets: options.assets ?? makeFullAssetSet(tag),
  };
}

describe('release-manifest 18-slot hydration engine', () => {
  it('defines all 18 fallback slots with expected naming templates', () => {
    const manifest = createFallbackReleaseManifest();
    assert.equal(ALL_ASSET_SLOT_IDS.length, 18);
    assert.equal(manifest.source, 'fallback');
    assert.equal(manifest.tagName, null);

    for (const slotId of ALL_ASSET_SLOT_IDS) {
      const slot = manifest.assets[slotId];
      assert.equal(slot.id, slotId);
      assert.equal(slot.available, false);
      assert.equal(slot.sizeBytes, null);
      assert.equal(slot.sha256, null);
      assert.ok(slot.fileName.length > 0);
      assert.ok(slot.downloadUrl.startsWith('https://github.com/'));
    }

    assert.equal(manifest.assets['macos-arm64-dmg'].fileName, 'MM3A-Studio-latest-aarch64.dmg');
    assert.equal(manifest.assets['windows-x64-exe'].fileName, 'MM3A-Studio-latest-x64-setup.exe');
    assert.equal(manifest.assets['windows-x64-msi'].fileName, 'MM3A-Studio-latest-x64.msi');
    assert.equal(
      manifest.assets['linux-x64-pacman'].fileName,
      'MM3A-Studio-latest-x86_64.pkg.tar.zst',
    );
    assert.equal(
      manifest.assets['linux-arm64-pacman'].fileName,
      'MM3A-Studio-latest-aarch64.pkg.tar.zst',
    );
    assert.equal(
      manifest.assets['cli-linux-arm64'].fileName,
      'mm3a-cli-latest-linux-aarch64.tar.gz',
    );
    assert.equal(manifest.assets.checksums.fileName, 'SHA256SUMS.txt');
  });

  it('hydrates all 18 canonical W119A assets while rejecting .sig and updater artifacts', () => {
    const tag = 'v1.0.0';
    const digest = 'a'.repeat(64);

    // 刻意把 .sig 签名文件、.app.tar.gz 更新包与 latest.json 排在前面，确保过滤绝不误匹配
    const assets: GithubReleaseAsset[] = [
      makeAsset(`MM3A-Studio-${tag}-aarch64.dmg.sig`, 512),
      makeAsset(`MM3A-Studio-${tag}-aarch64.app.tar.gz`, 18_000_000),
      makeAsset(`MM3A-Studio-${tag}-aarch64.app.tar.gz.sig`, 512),
      makeAsset(`MM3A-Studio-${tag}-x64-setup.exe.sig`, 512),
      makeAsset(`MM3A-Studio-${tag}-amd64.AppImage.sig`, 512),
      makeAsset(`MM3A-Studio-${tag}-arm64.AppImage.sig`, 512),
      makeAsset(`MM3A-Studio-${tag}-x86_64.pkg.tar.zst.sig`, 512),
      makeAsset(`MM3A-Studio-${tag}-aarch64.pkg.tar.zst.sig`, 512),
      makeAsset('latest.json', 2048),
      makeAsset(`MM3A-Studio-${tag}-aarch64.dmg`, 18_200_000, `sha256:${digest}`),
      makeAsset(`MM3A-Studio-${tag}-x64-setup.exe`, 15_400_000),
      makeAsset(`MM3A-Studio-${tag}-x64.msi`, 16_100_000),
      makeAsset(`MM3A-Studio-${tag}-amd64.AppImage`, 24_800_000),
      makeAsset(`MM3A-Studio-${tag}-amd64.deb`, 14_200_000),
      makeAsset(`MM3A-Studio-${tag}-x86_64.pkg.tar.zst`, 13_900_000),
      makeAsset(`MM3A-Studio-${tag}-x86_64.rpm`, 14_500_000),
      makeAsset(`MM3A-Studio-${tag}-arm64.AppImage`, 23_900_000),
      makeAsset(`MM3A-Studio-${tag}-arm64.deb`, 13_700_000),
      makeAsset(`MM3A-Studio-${tag}-aarch64.pkg.tar.zst`, 13_400_000),
      makeAsset(`MM3A-Studio-${tag}-aarch64.rpm`, 14_000_000),
      makeAsset(`MM3A-Studio-${tag}-arm64-v8a.apk`, 19_600_000),
      makeAsset(`MM3A-Studio-${tag}-ios-unsigned.ipa`, 17_100_000),
      makeAsset(`MM3A-Studio-${tag}-ios.ipa`, 17_300_000),
      makeAsset(`mm3a-cli-${tag}-macos-aarch64.tar.gz`, 5_200_000),
      makeAsset(`mm3a-cli-${tag}-windows-x64.zip`, 5_800_000),
      makeAsset(`mm3a-cli-${tag}-linux-x86_64.tar.gz`, 5_400_000),
      makeAsset(`mm3a-cli-${tag}-linux-aarch64.tar.gz`, 5_300_000),
      makeAsset('SHA256SUMS.txt', 2_048),
    ];

    const manifest = hydrateReleaseManifestFromPayload({
      tag_name: tag,
      published_at: '2026-08-15T10:30:00Z',
      html_url: `https://github.com/awsl1414/mm3a-studio/releases/tag/${tag}`,
      assets,
    });

    assert.equal(manifest.source, 'github-api');
    assert.equal(manifest.tagName, tag);
    assert.equal(manifest.publishedAt, '2026-08-15');

    const expectedNames: Record<ReleaseAssetSlotId, string> = {
      'macos-arm64-dmg': `MM3A-Studio-${tag}-aarch64.dmg`,
      'windows-x64-exe': `MM3A-Studio-${tag}-x64-setup.exe`,
      'windows-x64-msi': `MM3A-Studio-${tag}-x64.msi`,
      'linux-x64-appimage': `MM3A-Studio-${tag}-amd64.AppImage`,
      'linux-x64-deb': `MM3A-Studio-${tag}-amd64.deb`,
      'linux-x64-pacman': `MM3A-Studio-${tag}-x86_64.pkg.tar.zst`,
      'linux-x64-rpm': `MM3A-Studio-${tag}-x86_64.rpm`,
      'linux-arm64-appimage': `MM3A-Studio-${tag}-arm64.AppImage`,
      'linux-arm64-deb': `MM3A-Studio-${tag}-arm64.deb`,
      'linux-arm64-pacman': `MM3A-Studio-${tag}-aarch64.pkg.tar.zst`,
      'linux-arm64-rpm': `MM3A-Studio-${tag}-aarch64.rpm`,
      'android-arm64-apk': `MM3A-Studio-${tag}-arm64-v8a.apk`,
      'ios-arm64-ipa': `MM3A-Studio-${tag}-ios.ipa`,
      'cli-macos-arm64': `mm3a-cli-${tag}-macos-aarch64.tar.gz`,
      'cli-windows-x64': `mm3a-cli-${tag}-windows-x64.zip`,
      'cli-linux-x64': `mm3a-cli-${tag}-linux-x86_64.tar.gz`,
      'cli-linux-arm64': `mm3a-cli-${tag}-linux-aarch64.tar.gz`,
      checksums: 'SHA256SUMS.txt',
    };

    for (const slotId of ALL_ASSET_SLOT_IDS) {
      const slot = manifest.assets[slotId];
      assert.equal(slot.available, true, `slot ${slotId} should be available`);
      assert.equal(slot.fileName, expectedNames[slotId], `slot ${slotId} fileName mismatch`);
      assert.ok(
        !slot.fileName.endsWith('.sig'),
        `slot ${slotId} must never match a .sig signature`,
      );
      assert.ok(slot.sizeBytes && slot.sizeBytes > 0);
    }

    assert.equal(manifest.assets['macos-arm64-dmg'].sha256, digest);
  });

  it('never cross-matches x86_64 and arm64 Linux or CLI packages when one architecture is absent', () => {
    const tag = 'v1.1.0';
    const manifest = hydrateReleaseManifestFromPayload({
      tag_name: tag,
      html_url: `https://github.com/awsl1414/mm3a-studio/releases/tag/${tag}`,
      assets: [
        makeAsset(`MM3A-Studio-${tag}-amd64.AppImage`, 20_000_000),
        makeAsset(`MM3A-Studio-${tag}-x86_64.pkg.tar.zst`, 13_000_000),
        makeAsset(`MM3A-Studio-${tag}-arm64.deb`, 12_500_000),
        makeAsset(`MM3A-Studio-${tag}-aarch64.rpm`, 12_800_000),
        makeAsset(`mm3a-cli-${tag}-linux-x86_64.tar.gz`, 5_000_000),
        makeAsset(`MM3A-Studio-${tag}-ios-unsigned.ipa`, 16_000_000),
      ],
    });

    assert.equal(manifest.assets['linux-x64-appimage'].available, true);
    assert.equal(manifest.assets['linux-arm64-appimage'].available, false);
    assert.equal(
      manifest.assets['linux-arm64-appimage'].fileName,
      `MM3A-Studio-${tag}-arm64.AppImage`,
    );

    assert.equal(manifest.assets['linux-x64-pacman'].available, true);
    assert.equal(manifest.assets['linux-arm64-pacman'].available, false);

    assert.equal(manifest.assets['linux-arm64-deb'].available, true);
    assert.equal(manifest.assets['linux-x64-deb'].available, false);

    assert.equal(manifest.assets['linux-arm64-rpm'].available, true);
    assert.equal(manifest.assets['linux-x64-rpm'].available, false);

    assert.equal(manifest.assets['cli-linux-x64'].available, true);
    assert.equal(manifest.assets['cli-linux-arm64'].available, false);

    // 仅存在 unsigned IPA 时正确回退匹配
    assert.equal(manifest.assets['ios-arm64-ipa'].available, true);
    assert.equal(manifest.assets['ios-arm64-ipa'].fileName, `MM3A-Studio-${tag}-ios-unsigned.ipa`);
  });

  it('resolves recommended platform, Linux, Windows, and CLI slot IDs deterministically', () => {
    assert.equal(resolveRecommendedSlotId('macos', 'arm64'), 'macos-arm64-dmg');
    assert.equal(resolveRecommendedSlotId('windows', 'x64'), 'windows-x64-exe');
    assert.equal(resolveRecommendedSlotId('linux', 'x64'), 'linux-x64-appimage');
    assert.equal(resolveRecommendedSlotId('linux', 'arm64'), 'linux-arm64-appimage');
    assert.equal(resolveRecommendedSlotId('android', 'arm64'), 'android-arm64-apk');
    assert.equal(resolveRecommendedSlotId('ios', 'arm64'), 'ios-arm64-ipa');

    assert.equal(resolveWindowsSlotId('exe'), 'windows-x64-exe');
    assert.equal(resolveWindowsSlotId('msi'), 'windows-x64-msi');

    assert.equal(resolveLinuxSlotId('x64', 'pacman'), 'linux-x64-pacman');
    assert.equal(resolveLinuxSlotId('arm64', 'pacman'), 'linux-arm64-pacman');
    assert.equal(resolveLinuxSlotId('arm64', 'rpm'), 'linux-arm64-rpm');

    assert.equal(resolveDefaultCliArch('linux', 'arm64'), 'linux-arm64');
    assert.equal(resolveDefaultCliArch('linux', 'x64'), 'linux-x64');
    assert.equal(resolveDefaultCliArch('windows', 'x64'), 'windows-x64');
    assert.equal(resolveDefaultCliArch('macos', 'arm64'), 'macos-arm64');
    assert.equal(resolveCliSlotId('linux-arm64'), 'cli-linux-arm64');

    assert.equal(formatBytes(null), null);
    assert.equal(formatBytes(512 * 1024), '512 KB');
    assert.equal(formatBytes(18 * 1024 * 1024), '18.0 MB');
  });
});

describe('dual-channel SemVer & release state resolver', () => {
  it('orders strict SemVer prerelease and stable versions accurately', () => {
    const ordered = ['1.0.0-rc.1', '1.0.0-rc.2', '1.0.0-rc.10', '1.0.0', '1.1.0-rc.1'];
    const shuffled = ['1.1.0-rc.1', '1.0.0-rc.10', '1.0.0', '1.0.0-rc.1', '1.0.0-rc.2'];
    assert.deepEqual([...shuffled].sort(compareSemver), ordered);

    for (let i = 0; i < ordered.length - 1; i++) {
      const a = ordered[i] ?? '';
      const b = ordered[i + 1] ?? '';
      assert.equal(compareSemver(a, b), -1, `${a} should be < ${b}`);
      assert.equal(compareSemver(`v${a}`, `v${b}`), -1, `v${a} should be < v${b}`);
      assert.equal(compareSemver(b, a), 1, `${b} should be > ${a}`);
    }

    assert.equal(compareSemver('v1.0.0+build.1', '1.0.0+build.2'), 0);
    assert.equal(parseSemver('v1.0.0-rc.01'), null);
    assert.equal(parseSemver('invalid'), null);
  });

  it('strictly accepts only vX.Y.Z for stable and vX.Y.Z-rc.N for preview', () => {
    assert.equal(isStableReleaseTag('v1.0.0'), true);
    assert.equal(isStableReleaseTag('v2.10.3'), true);
    assert.equal(isStableReleaseTag('1.0.0'), false);
    assert.equal(isStableReleaseTag('v1.0.0-rc.1'), false);

    assert.equal(isPreviewReleaseTag('v1.0.0-rc.1'), true);
    assert.equal(isPreviewReleaseTag('v1.0.0-rc.10'), true);
    assert.equal(isPreviewReleaseTag('v1.1.0-rc.2'), true);
    assert.equal(isPreviewReleaseTag('v1.0.0-rc.0'), false);
    assert.equal(isPreviewReleaseTag('v1.0.0-rc.01'), false);
    assert.equal(isPreviewReleaseTag('v1.0.0'), false);
    assert.equal(isPreviewReleaseTag('v1.0.0-alpha.1'), false);
    assert.equal(isPreviewReleaseTag('v1.0.0-beta.1'), false);
  });

  it('handles Scenario 1: stable + newer preview enables toggle capsule and defaults to stable', () => {
    const state = resolveDualChannelReleases([
      makeReleasePayload('v2.0.0', { draft: true }),
      makeReleasePayload('v1.0.0-rc.2', { prerelease: true }),
      makeReleasePayload('v1.0.0', { prerelease: false }),
      makeReleasePayload('v1.1.0-rc.1', { prerelease: true }),
      makeReleasePayload('v1.0.0-rc.10', { prerelease: true }),
    ]);

    assert.equal(state.source, 'github-api');
    assert.equal(state.defaultChannel, 'stable');
    assert.equal(state.hasNewerPreview, true);
    assert.equal(state.stable?.tagName, 'v1.0.0');
    assert.equal(state.stable?.channel, 'stable');
    assert.equal(state.preview?.tagName, 'v1.1.0-rc.1');
    assert.equal(state.preview?.channel, 'preview');

    assert.equal(getActiveReleaseManifest(state, 'stable').tagName, 'v1.0.0');
    assert.equal(getActiveReleaseManifest(state, 'preview').tagName, 'v1.1.0-rc.1');
  });

  it('handles Scenario 2: stable ahead of preview hides toggle capsule', () => {
    const state = resolveDualChannelReleases([
      makeReleasePayload('v1.0.0', { prerelease: false }),
      makeReleasePayload('v1.0.0-rc.10', { prerelease: true }),
      makeReleasePayload('v1.0.0-rc.2', { prerelease: true }),
      makeReleasePayload('v1.0.0-rc.1', { prerelease: true }),
    ]);

    assert.equal(state.source, 'github-api');
    assert.equal(state.defaultChannel, 'stable');
    assert.equal(state.hasNewerPreview, false);
    assert.equal(state.stable?.tagName, 'v1.0.0');
    assert.equal(state.preview?.tagName, 'v1.0.0-rc.10');
  });

  it('handles Scenario 3: preview-only v1.0.0-rc.1 activates preview and hydrates all 18 slots', () => {
    const digest = 'b'.repeat(64);
    const state = resolveDualChannelReleases([
      makeReleasePayload('v1.0.0-rc.1', {
        prerelease: true,
        assets: makeFullAssetSet('v1.0.0-rc.1', digest),
      }),
    ]);

    assert.equal(state.source, 'github-api');
    assert.equal(state.stable, null);
    assert.equal(state.defaultChannel, 'preview');
    assert.equal(state.hasNewerPreview, false);
    assert.equal(state.preview?.tagName, 'v1.0.0-rc.1');
    assert.equal(state.preview?.channel, 'preview');

    const active = getActiveReleaseManifest(state, state.defaultChannel);
    assert.equal(active.tagName, 'v1.0.0-rc.1');
    assert.equal(active.channel, 'preview');
    assert.equal(active.assets['macos-arm64-dmg'].sha256, digest);

    for (const slotId of ALL_ASSET_SLOT_IDS) {
      const slot = active.assets[slotId];
      assert.equal(slot.available, true, `slot ${slotId} should be hydrated for v1.0.0-rc.1`);
      assert.ok(
        slot.downloadUrl.includes('/releases/download/v1.0.0-rc.1/'),
        `slot ${slotId} URL should point to v1.0.0-rc.1`,
      );
    }
  });

  it('handles Scenario 4: empty, draft, or non-rc tags remain on fallback state', () => {
    const fallback = createFallbackDualChannelState();
    assert.equal(fallback.source, 'fallback');
    assert.equal(fallback.defaultChannel, 'stable');
    assert.equal(fallback.hasNewerPreview, false);

    const empty = resolveDualChannelReleases([]);
    assert.deepEqual(empty, fallback);

    const filtered = resolveDualChannelReleases([
      makeReleasePayload('v1.0.0', { draft: true }),
      makeReleasePayload('v1.0.0-alpha.1', { prerelease: true }),
      makeReleasePayload('v1.0.0-beta.2', { prerelease: true }),
      makeReleasePayload('v1.0.0-rc.1', { prerelease: false }),
    ]);
    assert.deepEqual(filtered, fallback);
  });

  it('fetches dual-channel releases in a single list call and fails silently when offline', async () => {
    const originalFetch = globalThis.fetch;
    const requestedUrls: string[] = [];

    try {
      globalThis.fetch = (async (input: string | URL | Request) => {
        requestedUrls.push(String(input));
        return new Response(
          JSON.stringify([makeReleasePayload('v1.0.0-rc.1', { prerelease: true })]),
          { status: 200, headers: { 'content-type': 'application/json' } },
        );
      }) as typeof fetch;

      const result = await fetchDualChannelReleases();
      assert.equal(requestedUrls.length, 1);
      assert.ok(requestedUrls[0]?.includes('per_page=20'));
      assert.equal(result?.defaultChannel, 'preview');
      assert.equal(result?.preview?.tagName, 'v1.0.0-rc.1');

      // 模拟离线 / 限流：静默返回 null，零异常抛出
      globalThis.fetch = (async () => {
        throw new TypeError('network down');
      }) as typeof fetch;
      assert.equal(await fetchDualChannelReleases(), null);

      globalThis.fetch = (async () => new Response('rate limit', { status: 403 })) as typeof fetch;
      assert.equal(await fetchDualChannelReleases(), null);

      // 模拟前 20 条均为预览版时回退 /releases/latest 合并稳定版
      requestedUrls.length = 0;
      const twentyPreviews = Array.from({ length: 20 }, (_, i) =>
        makeReleasePayload(`v1.1.0-rc.${i + 1}`, { prerelease: true }),
      );
      globalThis.fetch = (async (input: string | URL | Request) => {
        const url = String(input);
        requestedUrls.push(url);
        if (url.includes('per_page=20')) {
          return new Response(JSON.stringify(twentyPreviews), { status: 200 });
        }
        return new Response(JSON.stringify(makeReleasePayload('v1.0.0')), { status: 200 });
      }) as typeof fetch;

      const merged = await fetchDualChannelReleases();
      assert.equal(requestedUrls.length, 2);
      assert.equal(merged?.defaultChannel, 'stable');
      assert.equal(merged?.hasNewerPreview, true);
      assert.equal(merged?.stable?.tagName, 'v1.0.0');
      assert.equal(merged?.preview?.tagName, 'v1.1.0-rc.20');
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});
