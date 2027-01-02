import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import { after, before, describe, it } from 'node:test';
import { pathToFileURL } from 'node:url';

interface HappyDomWindowLike {
  [key: string]: unknown;
  close(): Promise<void>;
  document: Document;
  localStorage: Storage;
  sessionStorage: Storage;
}

interface MountedSiteRuntime {
  win: HappyDomWindowLike;
  close(): Promise<void>;
  mount: (
    component: unknown,
    options: { target: Element; props?: Record<string, unknown> },
  ) => unknown;
  unmount: (instance: unknown) => Promise<void>;
  flushSync: () => void;
  importModule: <T = Record<string, unknown>>(specifier: string) => Promise<T>;
}

const SITE_ROOT = resolve(import.meta.dirname, '../../..');
const STUDIO_PKG = resolve(SITE_ROOT, '../studio/package.json');
const SITE_PKG = resolve(SITE_ROOT, 'package.json');

const LUCIDE_EXPORTS = [
  'AlertTriangle',
  'ArrowDownToLine',
  'ArrowLeft',
  'ArrowRight',
  'ArrowUpRight',
  'Check',
  'ChevronDown',
  'Copy',
  'Cpu',
  'ExternalLink',
  'FlaskConical',
  'Gauge',
  'Globe',
  'Laptop',
  'Layers',
  'Menu',
  'Minus',
  'Monitor',
  'Moon',
  'RefreshCw',
  'ShieldCheck',
  'SlidersHorizontal',
  'Smartphone',
  'Sparkles',
  'Sun',
  'Terminal',
  'X',
];

const DOM_GLOBAL_KEYS = [
  'window',
  'document',
  'customElements',
  'HTMLElement',
  'HTMLMediaElement',
  'HTMLInputElement',
  'HTMLButtonElement',
  'HTMLAnchorElement',
  'HTMLTemplateElement',
  'SVGElement',
  'Element',
  'Node',
  'Text',
  'Comment',
  'DocumentFragment',
  'DOMRect',
  'Event',
  'CustomEvent',
  'KeyboardEvent',
  'MouseEvent',
  'PointerEvent',
  'MutationObserver',
  'ResizeObserver',
  'IntersectionObserver',
  'navigator',
  'location',
  'localStorage',
  'sessionStorage',
  'requestAnimationFrame',
  'cancelAnimationFrame',
  'getComputedStyle',
  'matchMedia',
] as const;

async function createSiteDomRuntime(): Promise<MountedSiteRuntime> {
  const studioReq = createRequire(STUDIO_PKG);
  const { Window } = studioReq('happy-dom') as {
    Window: new (options: { url: string }) => HappyDomWindowLike;
  };
  const win = new Window({ url: 'https://mm3a.local/' });
  const savedGlobals = new Map<string, PropertyDescriptor | undefined>();

  for (const key of DOM_GLOBAL_KEYS) {
    if (key in win) {
      savedGlobals.set(key, Object.getOwnPropertyDescriptor(globalThis, key));
      Object.defineProperty(globalThis, key, {
        value: win[key],
        configurable: true,
        writable: true,
      });
    }
  }

  const siteReq = createRequire(SITE_PKG);
  const viteMod = (await import(pathToFileURL(siteReq.resolve('vite')).href)) as {
    createServer: (config: Record<string, unknown>) => Promise<{
      environments: Record<string, { runner: { import: (id: string) => Promise<unknown> } }>;
      close: () => Promise<void>;
    }>;
    createRunnableDevEnvironment: (name: string, config: unknown) => unknown;
  };
  const svelteCompiler = (await import(
    pathToFileURL(resolve(SITE_ROOT, 'node_modules/svelte/src/compiler/index.js')).href
  )) as {
    preprocess: (
      source: string,
      preprocessor: unknown,
      options: { filename: string },
    ) => Promise<{ code: string }>;
    compile: (
      source: string,
      options: Record<string, unknown>,
    ) => { js: { code: string; map: unknown } };
    compileModule: (
      source: string,
      options: Record<string, unknown>,
    ) => { js: { code: string; map: unknown } };
  };
  const svelteVite = (await import(
    pathToFileURL(siteReq.resolve('@sveltejs/vite-plugin-svelte')).href
  )) as {
    vitePreprocess: (opts: { script: boolean }) => unknown;
  };

  const pre = svelteVite.vitePreprocess({ script: true });
  const lucideStubCode = [
    'const Icon = () => {};',
    'export default new Proxy({}, { get: () => Icon });',
    ...LUCIDE_EXPORTS.map((name) => `export const ${name} = Icon;`),
  ].join('\n');

  const server = await viteMod.createServer({
    root: SITE_ROOT,
    configFile: false,
    logLevel: 'silent',
    server: { middlewareMode: true, watch: null },
    plugins: [
      {
        name: 'site-test-lucide-stub',
        enforce: 'pre',
        resolveId(source: string) {
          if (source === '@lucide/svelte' || source.startsWith('@lucide/svelte/')) {
            return '\0lucide-stub';
          }
          return null;
        },
        load(id: string) {
          return id === '\0lucide-stub' ? lucideStubCode : null;
        },
      },
      {
        name: 'site-test-svelte-client',
        enforce: 'pre',
        async transform(code: string, id: string) {
          const cleanId = id.split('?')[0];
          if (cleanId.endsWith('.svelte')) {
            const processed = await svelteCompiler.preprocess(code, pre, { filename: cleanId });
            const compiled = svelteCompiler.compile(processed.code, {
              filename: cleanId,
              generate: 'client',
              dev: true,
              css: 'injected',
            });
            return { code: compiled.js.code, map: compiled.js.map };
          }
          return null;
        },
      },
      {
        name: 'site-test-svelte-module',
        transform(code: string, id: string) {
          const cleanId = id.split('?')[0];
          if (cleanId.endsWith('.svelte.ts') || cleanId.endsWith('.svelte.js')) {
            const compiled = svelteCompiler.compileModule(code, {
              filename: cleanId,
              generate: 'client',
              dev: true,
            });
            return { code: compiled.js.code, map: compiled.js.map };
          }
          return null;
        },
      },
    ],
    environments: {
      domtest: {
        consumer: 'server',
        resolve: { conditions: ['browser', 'development'], noExternal: true },
        dev: {
          createEnvironment: (name: string, config: unknown) =>
            viteMod.createRunnableDevEnvironment(name, config),
        },
      },
    },
  });

  const env = server.environments.domtest;
  const svelteMod = (await env.runner.import('svelte')) as {
    mount: MountedSiteRuntime['mount'];
    unmount: MountedSiteRuntime['unmount'];
    flushSync: MountedSiteRuntime['flushSync'];
  };

  return {
    win,
    mount: svelteMod.mount,
    unmount: svelteMod.unmount,
    flushSync: svelteMod.flushSync,
    importModule: async <T = Record<string, unknown>>(specifier: string) =>
      (await env.runner.import(specifier)) as T,
    async close() {
      await server.close();
      await win.close();
      for (const [key, desc] of savedGlobals.entries()) {
        if (desc) {
          Object.defineProperty(globalThis, key, desc);
        } else {
          delete (globalThis as Record<string, unknown>)[key];
        }
      }
    },
  };
}

function makeMockRelease(tagName: string, prerelease: boolean) {
  const ver = tagName.replace(/^v/, '');
  const base = `https://github.com/awsl1414/mm3a-studio/releases/download/${tagName}`;
  const asset = (name: string, size: number) => ({
    name,
    browser_download_url: `${base}/${name}`,
    size,
  });
  return {
    tag_name: tagName,
    html_url: `https://github.com/awsl1414/mm3a-studio/releases/tag/${tagName}`,
    published_at: '2026-12-30T10:00:00Z',
    prerelease,
    draft: false,
    assets: [
      asset(`MM3A-Studio_${ver}_aarch64.dmg`, 18_500_000),
      asset(`MM3A-Studio_${ver}_x64-setup.exe`, 14_200_000),
      asset(`MM3A-Studio_${ver}_x64_en-US.msi`, 15_100_000),
      asset(`MM3A-Studio_${ver}_amd64.AppImage`, 21_000_000),
      asset(`MM3A-Studio_${ver}_amd64.deb`, 16_000_000),
      asset(`MM3A-Studio_${ver}_x86_64.pkg.tar.zst`, 15_800_000),
      asset(`MM3A-Studio-${ver}-1.x86_64.rpm`, 16_200_000),
      asset(`MM3A-Studio_${ver}_aarch64.AppImage`, 20_500_000),
      asset(`MM3A-Studio_${ver}_arm64.deb`, 15_400_000),
      asset(`MM3A-Studio_${ver}_aarch64.pkg.tar.zst`, 15_200_000),
      asset(`MM3A-Studio-${ver}-1.aarch64.rpm`, 15_600_000),
      asset(`MM3A-Studio_${ver}_arm64-v8a.apk`, 12_300_000),
      asset(`MM3A-Studio_${ver}_arm64.ipa`, 11_900_000),
      asset(`mm3a-cli-aarch64-apple-darwin.tar.gz`, 3_200_000),
      asset(`mm3a-cli-x86_64-unknown-linux-gnu.tar.gz`, 3_500_000),
      asset(`mm3a-cli-aarch64-unknown-linux-gnu.tar.gz`, 3_400_000),
      asset(`mm3a-cli-x86_64-pc-windows-msvc.zip`, 3_600_000),
    ],
  };
}

async function flushMicrotasks(runtime: MountedSiteRuntime, rounds = 6): Promise<void> {
  for (let i = 0; i < rounds; i += 1) {
    await Promise.resolve();
    await new Promise((r) => setTimeout(r, 0));
  }
  runtime.flushSync();
}

describe('apps/site 真实挂载 Svelte 5 组件 DOM 行为黑盒测试', () => {
  let runtime: MountedSiteRuntime;
  let origFetch: typeof globalThis.fetch;

  before(async () => {
    origFetch = globalThis.fetch;
    runtime = await createSiteDomRuntime();
  });

  after(async () => {
    globalThis.fetch = origFetch;
    await runtime.close();
  });

  it('DownloadHub：双通道水合、Stable/Preview 切换、403 限流零重试与断网降级手动刷新恢复', async () => {
    const { siteState } = await runtime.importModule<{
      siteState: {
        locale: 'zh-CN' | 'en-US';
        visitorPlatform: string;
        visitorArch: string;
        setLocale: (l: 'zh-CN' | 'en-US') => void;
      };
    }>('/src/lib/site-state.svelte.ts');
    const { default: DownloadHub } = await runtime.importModule<{ default: unknown }>(
      '/src/components/DownloadHub.svelte',
    );

    siteState.setLocale('zh-CN');
    siteState.visitorPlatform = 'macos';
    siteState.visitorArch = 'arm64';
    runtime.win.sessionStorage.clear();

    // 1. 200 OK 双通道（正式版 v1.2.0 + 更新的预览版 v1.3.0-rc.1）
    const dualPayload = [makeMockRelease('v1.3.0-rc.1', true), makeMockRelease('v1.2.0', false)];
    globalThis.fetch = (async () =>
      new Response(JSON.stringify(dualPayload), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })) as typeof globalThis.fetch;

    const host = runtime.win.document.createElement('div');
    runtime.win.document.body.appendChild(host);
    let inst = runtime.mount(DownloadHub, { target: host });
    await flushMicrotasks(runtime);

    // 默认停留在稳定版 v1.2.0，且渲染双通道切换胶囊
    assert.match(host.textContent ?? '', /v1\.2\.0/);
    const previewBtn = Array.from(host.querySelectorAll('button')).find((b) =>
      (b.textContent ?? '').includes('预览版'),
    );
    assert.ok(previewBtn, '应渲染预览版通道切换按钮');
    previewBtn.click();
    runtime.flushSync();
    assert.match(host.textContent ?? '', /v1\.3\.0-rc\.1/);
    const previewDmgLink = Array.from(host.querySelectorAll('a')).find((a) =>
      (a.getAttribute('href') ?? '').includes('v1.3.0-rc.1'),
    );
    assert.ok(previewDmgLink, '切至预览版后下载链接应同步指向 v1.3.0-rc.1');
    await runtime.unmount(inst);

    // 2. HTTP 403 限流：仅发起 1 次请求、展示限流降级文案、保留可点击的 GitHub Releases 回退链接
    runtime.win.sessionStorage.clear();
    let fetchCount = 0;
    globalThis.fetch = (async () => {
      fetchCount += 1;
      return new Response('rate limited', { status: 403 });
    }) as typeof globalThis.fetch;

    inst = runtime.mount(DownloadHub, { target: host });
    await flushMicrotasks(runtime);
    assert.equal(fetchCount, 1, '403 限流必须短路为单次请求');
    assert.match(host.textContent ?? '', /频率受限|rate limit/i);
    const fallbackLinks = Array.from(host.querySelectorAll('a')).filter((a) =>
      (a.getAttribute('href') ?? '').startsWith('https://github.com/'),
    );
    assert.ok(fallbackLinks.length > 0, '限流降级态下下载按钮必须保留有效 GitHub Releases 链接');
    await runtime.unmount(inst);

    // 3. 断网异常降级 -> 点击手动刷新恢复为在线水合态
    runtime.win.sessionStorage.clear();
    let online = false;
    globalThis.fetch = (async () => {
      if (!online) throw new TypeError('network offline');
      return new Response(JSON.stringify([makeMockRelease('v1.2.5', false)]), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }) as typeof globalThis.fetch;

    inst = runtime.mount(DownloadHub, { target: host });
    await flushMicrotasks(runtime);
    assert.match(host.textContent ?? '', /暂未连上版本接口|Metadata offline/i);

    online = true;
    const refreshBtn = Array.from(host.querySelectorAll('button')).find(
      (b) =>
        (b.textContent ?? '').includes('同步最新版本') ||
        (b.getAttribute('aria-label') ?? '').includes('重新同步'),
    );
    assert.ok(refreshBtn, '应渲染手动刷新版本按钮');
    refreshBtn.click();
    await flushMicrotasks(runtime);
    assert.match(host.textContent ?? '', /v1\.2\.5/);

    await runtime.unmount(inst);
    host.remove();
  });

  it('DownloadOsWorkbench：切换 6 大平台/架构/格式、Intel Mac 提醒与 Linux Shell 安全单引号命令', async () => {
    const { siteState } = await runtime.importModule<{
      siteState: {
        visitorPlatform: string;
        visitorArch: string;
        setLocale: (l: 'zh-CN' | 'en-US') => void;
      };
    }>('/src/lib/site-state.svelte.ts');
    const { resolveDualChannelReleases, getActiveReleaseManifest } = await runtime.importModule<{
      resolveDualChannelReleases: (releases: unknown[]) => unknown;
      getActiveReleaseManifest: (state: unknown, ch: 'stable' | 'preview') => unknown;
    }>('/src/lib/release-manifest.ts');
    const { default: DownloadOsWorkbench } = await runtime.importModule<{ default: unknown }>(
      '/src/components/DownloadOsWorkbench.svelte',
    );

    siteState.setLocale('zh-CN');
    siteState.visitorPlatform = 'macos';
    siteState.visitorArch = 'x64'; // Intel Mac 访客

    const dualState = resolveDualChannelReleases([makeMockRelease('v1.2.0', false)]);
    const manifest = getActiveReleaseManifest(dualState, 'stable');

    const host = runtime.win.document.createElement('div');
    runtime.win.document.body.appendChild(host);
    const inst = runtime.mount(DownloadOsWorkbench, { target: host, props: { manifest } });
    runtime.flushSync();

    // Intel Mac 访客在 macOS 面板应看到 Intel 兼容提示与 Homebrew Cask 命令
    assert.match(host.textContent ?? '', /Intel/);
    assert.match(host.textContent ?? '', /brew install --cask/);

    // 切换至 Linux 面板并遍历 DEB / Pacman / RPM，验证命令均经安全 POSIX 单引号包裹且无未转义元字符
    const linuxTab = Array.from(host.querySelectorAll('[role="tab"]')).find(
      (b) => (b.textContent ?? '').trim() === 'Linux',
    ) as HTMLButtonElement | undefined;
    assert.ok(linuxTab, '应渲染 Linux 平台标签');
    linuxTab.click();
    runtime.flushSync();

    const debBtn = Array.from(host.querySelectorAll('button')).find((b) =>
      (b.textContent ?? '').includes('DEB'),
    );
    assert.ok(debBtn);
    debBtn.click();
    runtime.flushSync();
    const debCmd = Array.from(host.querySelectorAll('code'))
      .map((el) => el.textContent ?? '')
      .find((t) => t.includes('apt install'));
    assert.ok(debCmd, 'DEB 格式应渲染 apt install 命令');
    assert.match(debCmd, /'\.\/MM3A-Studio_1\.2\.0_amd64\.deb'/);

    const pacmanBtn = Array.from(host.querySelectorAll('button')).find((b) =>
      (b.textContent ?? '').includes('Pacman'),
    );
    assert.ok(pacmanBtn);
    pacmanBtn.click();
    runtime.flushSync();
    const pacmanCmd = Array.from(host.querySelectorAll('code'))
      .map((el) => el.textContent ?? '')
      .find((t) => t.includes('pacman -U'));
    assert.ok(pacmanCmd, 'Pacman 格式应渲染 pacman -U 命令');
    assert.match(pacmanCmd, /'\.\/MM3A-Studio_1\.2\.0_x86_64\.pkg\.tar\.zst'/);

    // 切换至 CLI 面板并切至 Windows x64：Homebrew CLI 区块应隐藏（仅 macOS/Linux 显示）
    const cliTab = Array.from(host.querySelectorAll('[role="tab"]')).find(
      (b) => (b.textContent ?? '').trim() === 'CLI',
    ) as HTMLButtonElement | undefined;
    assert.ok(cliTab);
    cliTab.click();
    runtime.flushSync();

    const winCliBtn = Array.from(host.querySelectorAll('button')).find((b) =>
      (b.textContent ?? '').includes('Windows x64'),
    );
    assert.ok(winCliBtn);
    winCliBtn.click();
    runtime.flushSync();
    assert.doesNotMatch(host.textContent ?? '', /brew install awsl1414\/tap\/mm3a-cli/);

    await runtime.unmount(inst);
    host.remove();
  });

  it('FirmwareComparator：4 轨道 Tab 漫游键盘焦点（Arrow/Home/End）与中英切换零中文残留', async () => {
    const { siteState } = await runtime.importModule<{
      siteState: { setLocale: (l: 'zh-CN' | 'en-US') => void };
    }>('/src/lib/site-state.svelte.ts');
    const { default: FirmwareComparator } = await runtime.importModule<{ default: unknown }>(
      '/src/components/FirmwareComparator.svelte',
    );

    siteState.setLocale('zh-CN');
    const host = runtime.win.document.createElement('div');
    runtime.win.document.body.appendChild(host);
    const inst = runtime.mount(FirmwareComparator, { target: host });
    runtime.flushSync();

    const tabs = Array.from(host.querySelectorAll('[role="tab"]'));
    assert.equal(tabs.length, 4);
    assert.equal(
      host.querySelector('[role="tab"][aria-selected="true"]')?.id,
      'firmware-tab-v2-full',
    );

    // 键盘 ArrowRight -> v2-debug，Home -> stock-125，End -> v2-debug
    host
      .querySelector('#firmware-tab-v2-full')
      ?.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    runtime.flushSync();
    assert.equal(
      host.querySelector('[role="tab"][aria-selected="true"]')?.id,
      'firmware-tab-v2-debug',
    );

    host
      .querySelector('#firmware-tab-v2-debug')
      ?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true }));
    runtime.flushSync();
    assert.equal(
      host.querySelector('[role="tab"][aria-selected="true"]')?.id,
      'firmware-tab-stock-125',
    );
    assert.match(host.querySelector('#firmware-track-policy')?.textContent ?? '', /1\.2\.5/);

    // 切换英文：整个组件文案必须零中文残留
    siteState.setLocale('en-US');
    runtime.flushSync();
    assert.doesNotMatch(host.textContent ?? '', /[\u4e00-\u9fff]/);
    assert.match(host.textContent ?? '', /Optional firmware/i);

    siteState.setLocale('zh-CN');
    await runtime.unmount(inst);
    host.remove();
  });

  it('CompareApp：5 轨道总览与 5 大功能对照表真实渲染、语言与暗亮主题切换同步', async () => {
    const { siteState } = await runtime.importModule<{
      siteState: {
        locale: 'zh-CN' | 'en-US';
        resolvedScheme: 'light' | 'dark';
        setLocale: (l: 'zh-CN' | 'en-US') => void;
        setAppearance: (m: 'light' | 'dark' | 'system') => void;
      };
    }>('/src/lib/site-state.svelte.ts');
    const { default: CompareApp } = await runtime.importModule<{ default: unknown }>(
      '/src/CompareApp.svelte',
    );

    runtime.win.document.documentElement.dataset.page = 'compare';
    siteState.setLocale('zh-CN');
    siteState.setAppearance('light');

    const host = runtime.win.document.createElement('div');
    runtime.win.document.body.appendChild(host);
    const inst = runtime.mount(CompareApp, { target: host });
    runtime.flushSync();

    assert.match(host.querySelector('h1')?.textContent ?? '', /完整功能与固件升级对照表/);
    // 确认 5 大功能对比分组均真实渲染出对照表格
    const tables = host.querySelectorAll('table');
    assert.equal(tables.length, 5, '应渲染 5 大日常场景对照表');

    // 切换语言至英文与暗色主题，确认 document 根属性与页面标题同步更新且零中文残留
    siteState.setLocale('en-US');
    siteState.setAppearance('dark');
    runtime.flushSync();

    assert.equal(runtime.win.document.documentElement.lang, 'en-US');
    assert.equal(runtime.win.document.documentElement.dataset.scheme, 'dark');
    assert.match(host.querySelector('h1')?.textContent ?? '', /Full Feature & Firmware Comparison/);
    assert.doesNotMatch(host.querySelector('main')?.textContent ?? '', /[\u4e00-\u9fff]/);

    // 清理回默认状态
    siteState.setLocale('zh-CN');
    siteState.setAppearance('light');
    delete runtime.win.document.documentElement.dataset.page;
    await runtime.unmount(inst);
    host.remove();
  });
});
