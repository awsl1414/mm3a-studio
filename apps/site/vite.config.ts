import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig, type Plugin } from 'vite';

/**
 * 将 `@lucide/svelte` 桶导入自动重写为单图标子路径，避免 dev/build 扫描全量 2,500+ 图标模块。
 */
function createLucideDirectImportsPlugin(): Plugin {
  const iconMap = new Map<string, string>();
  const slugToSveltePath = new Map<string, string>();
  const rawLucideDistDir = resolve(
    import.meta.dirname,
    'node_modules',
    '@lucide',
    'svelte',
    'dist',
  );
  const lucideDistDir = existsSync(rawLucideDistDir)
    ? realpathSync(rawLucideDistDir)
    : rawLucideDistDir;
  const lucideIconsDir = resolve(lucideDistDir, 'icons');

  const resolveSlugToSvelte = (slug: string): string | null => {
    const cached = slugToSveltePath.get(slug);
    if (cached) return cached;
    const direct = resolve(lucideIconsDir, `${slug}.svelte`);
    if (existsSync(direct)) {
      slugToSveltePath.set(slug, direct);
      return direct;
    }
    const wrapper = resolve(lucideIconsDir, `${slug}.js`);
    if (existsSync(wrapper)) {
      const targetMatch = /from\s*['"]\.\/([a-z0-9-]+\.svelte)['"]/.exec(
        readFileSync(wrapper, 'utf8'),
      );
      if (targetMatch) {
        const resolved = resolve(lucideIconsDir, targetMatch[1]);
        if (existsSync(resolved)) {
          slugToSveltePath.set(slug, resolved);
          return resolved;
        }
      }
    }
    return null;
  };

  const registerFromFile = (filePath: string) => {
    if (!existsSync(filePath)) return;
    const text = readFileSync(filePath, 'utf8');
    const pattern =
      /export\s*\{[\s\S]*?\bdefault\s+as\s+([A-Za-z0-9_]+)\s*\}\s*from\s*['"](?:\.\/|\.\.\/icons\/)([a-z0-9-]+)\.(?:svelte|js)['"]/g;
    for (const match of text.matchAll(pattern)) {
      const exportName = match[1];
      const slug = match[2];
      if (!iconMap.has(exportName)) {
        iconMap.set(exportName, `@lucide/svelte/icons/${slug}`);
      }
    }
  };

  registerFromFile(resolve(lucideIconsDir, 'index.js'));
  registerFromFile(resolve(lucideDistDir, 'aliases', 'aliases.js'));
  registerFromFile(resolve(lucideDistDir, 'aliases', 'prefixed.js'));
  registerFromFile(resolve(lucideDistDir, 'aliases', 'suffixed.js'));

  const importBlockPattern = /import\s*\{([^}]+)\}\s*from\s*['"]@lucide\/svelte['"]\s*;?/g;

  return {
    name: 'mm3a-site-lucide-direct-imports',
    enforce: 'pre',
    resolveId(source) {
      if (!source.startsWith('@lucide/svelte/icons/')) return null;
      const slug = source.slice('@lucide/svelte/icons/'.length).replace(/\.(?:js|svelte)$/, '');
      return resolveSlugToSvelte(slug);
    },
    transform(code, id) {
      if (iconMap.size === 0) return null;
      if (id.includes('node_modules') || !code.includes('@lucide/svelte')) return null;
      const cleanId = id.split('?')[0];
      if (!/\.(?:svelte|ts|mts|js|mjs)$/.test(cleanId)) return null;

      let changed = false;
      const rewritten = code.replace(importBlockPattern, (fullMatch, specifiersRaw: string) => {
        const directLines: string[] = [];
        const fallbackSpecifiers: string[] = [];
        for (const rawPart of specifiersRaw.split(',')) {
          const part = rawPart.trim();
          if (!part) continue;
          if (/^type\s+/.test(part)) {
            fallbackSpecifiers.push(part);
            continue;
          }
          const aliasMatch = /^([A-Za-z0-9_]+)(?:\s+as\s+([A-Za-z0-9_]+))?$/.exec(part);
          if (!aliasMatch) {
            fallbackSpecifiers.push(part);
            continue;
          }
          const importedName = aliasMatch[1];
          const localName = aliasMatch[2] ?? importedName;
          const target = iconMap.get(importedName);
          if (target) {
            directLines.push(`import ${localName} from '${target}';`);
          } else {
            fallbackSpecifiers.push(part);
          }
        }
        if (directLines.length === 0) return fullMatch;
        changed = true;
        if (fallbackSpecifiers.length > 0) {
          directLines.push(`import { ${fallbackSpecifiers.join(', ')} } from '@lucide/svelte';`);
        }
        return directLines.join('\n');
      });

      return changed ? { code: rewritten, map: null } : null;
    },
  };
}

const STUDIO_ROOT = resolve(import.meta.dirname, '..', 'studio');

const SHARED_STUDIO_ASSETS: ReadonlyArray<{ dest: string; src: string; contentType: string }> = [
  {
    dest: 'favicon.svg',
    src: resolve(STUDIO_ROOT, 'public/favicon.svg'),
    contentType: 'image/svg+xml; charset=utf-8',
  },
  {
    dest: 'media/haru-portrait-happy.webp',
    src: resolve(STUDIO_ROOT, 'src/assets/mascot/haru/portrait-happy.webp'),
    contentType: 'image/webp',
  },
  {
    dest: 'media/haru-portrait-idle.webp',
    src: resolve(STUDIO_ROOT, 'src/assets/mascot/haru/portrait-idle.webp'),
    contentType: 'image/webp',
  },
  {
    dest: 'media/luna-portrait-happy.webp',
    src: resolve(STUDIO_ROOT, 'src/assets/mascot/luna/portrait-happy.webp'),
    contentType: 'image/webp',
  },
  {
    dest: 'media/luna-portrait-idle.webp',
    src: resolve(STUDIO_ROOT, 'src/assets/mascot/luna/portrait-idle.webp'),
    contentType: 'image/webp',
  },
  {
    dest: 'media/mia-portrait-happy.webp',
    src: resolve(STUDIO_ROOT, 'src/assets/mascot/mia/portrait-happy.webp'),
    contentType: 'image/webp',
  },
  {
    dest: 'media/mia-portrait-idle.webp',
    src: resolve(STUDIO_ROOT, 'src/assets/mascot/mia/portrait-idle.webp'),
    contentType: 'image/webp',
  },
];

/**
 * 构建与开发期直接复用 apps/studio 内的图标与角色立绘，消除双份静态资产入库。
 */
function createSharedStudioAssetsPlugin(): Plugin {
  const assetByDest = new Map(SHARED_STUDIO_ASSETS.map((asset) => [asset.dest, asset]));

  return {
    name: 'mm3a-site-shared-studio-assets',
    buildStart() {
      for (const asset of SHARED_STUDIO_ASSETS) {
        if (!existsSync(asset.src)) {
          this.error(`[shared-studio-assets] 缺少源静态资产: ${asset.src} (目标: ${asset.dest})`);
        }
      }
    },
    configureServer(server) {
      const normalizedBase = server.config.base.startsWith('/')
        ? server.config.base.replace(/\/+$/, '')
        : '';
      server.middlewares.use((req, res, next) => {
        const rawUrl = req.url?.split('?')[0];
        if (!rawUrl) {
          next();
          return;
        }
        const stripped =
          normalizedBase && rawUrl.startsWith(`${normalizedBase}/`)
            ? rawUrl.slice(normalizedBase.length)
            : rawUrl;
        const dest = stripped.replace(/^\/+/, '');
        const asset = assetByDest.get(dest);
        if (!asset || !existsSync(asset.src)) {
          next();
          return;
        }
        res.statusCode = 200;
        res.setHeader('Content-Type', asset.contentType);
        res.end(readFileSync(asset.src));
      });
    },
    generateBundle() {
      for (const asset of SHARED_STUDIO_ASSETS) {
        this.emitFile({
          type: 'asset',
          fileName: asset.dest,
          source: readFileSync(asset.src),
        });
      }
    },
  };
}

/**
 * 构建与开发期同步 package.json 版本号到 index.html 的 JSON-LD softwareVersion，防止发版后静态版本漂移。
 */
function createSiteVersionInjectPlugin(): Plugin {
  const pkgPath = resolve(import.meta.dirname, 'package.json');
  const pkg = JSON.parse(readFileSync(pkgPath, 'utf8')) as { version?: string };
  const siteVersion =
    typeof pkg.version === 'string' && pkg.version.trim() ? pkg.version.trim() : null;

  return {
    name: 'mm3a-site-version-inject',
    transformIndexHtml(html) {
      if (!siteVersion) {
        return html;
      }
      return html.replace(/("softwareVersion"\s*:\s*")[^"]+(")/, `$1${siteVersion}$2`);
    },
  };
}

export default defineConfig(({ command }) => ({
  base: process.env.VITE_BASE_PATH ?? './',
  plugins: [
    createSiteVersionInjectPlugin(),
    createSharedStudioAssetsPlugin(),
    createLucideDirectImportsPlugin(),
    tailwindcss(),
    svelte({
      onwarn(warning, defaultHandler) {
        defaultHandler(warning);
        const filename = warning.filename ?? '';
        const isDependency = /(?:^|[\\/])node_modules(?:[\\/]|$)/.test(filename);
        if (command === 'build' && !isDependency) {
          throw new Error(
            `[svelte-warning-gate] ${warning.code}: ${warning.message} (${filename || 'unknown'})`,
          );
        }
      },
    }),
  ],
  build: {
    target: 'es2022',
    minify: true,
    sourcemap: false,
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, 'index.html'),
        compare: resolve(import.meta.dirname, 'compare.html'),
      },
    },
  },
}));
