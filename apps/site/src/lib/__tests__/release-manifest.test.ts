import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  ALL_ASSET_SLOT_IDS,
  createFallbackReleaseManifest,
  formatBytes,
  type GithubReleaseAsset,
  hydrateReleaseManifestFromPayload,
  type ReleaseAssetSlotId,
  resolveCliSlotId,
  resolveDefaultCliArch,
  resolveLinuxSlotId,
  resolveRecommendedSlotId,
  resolveWindowsSlotId,
} from '../release-manifest.ts';

function makeAsset(name: string, size = 12_345_678, digest?: string): GithubReleaseAsset {
  return {
    name,
    browser_download_url: `https://github.com/awsl1414/mm3a-studio/releases/download/v1.0.0/${name}`,
    size,
    digest: digest ?? null,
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
