import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig, type Plugin } from 'vite';
import { createStudioDevDebugPlugin } from './vite-dev-debug.ts';

/**
 * 将 `@lucide/svelte` 桶导入自动重写为官方单图标子路径 `@lucide/svelte/icons/<slug>`，
 * 避免开发态（`tauri dev`）与打包期解析全量 2,500+ 个 `.svelte` 图标模块导致冷启动白屏卡顿。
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
    name: 'mm3a-lucide-direct-imports',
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

const host = process.env.TAURI_DEV_HOST;
const platformEnv = (process.env.TAURI_ENV_PLATFORM ?? '').trim().toLowerCase();
const explicitTarget = (process.env.MM3A_BUILD_TARGET ?? '').trim().toLowerCase();
const isDevBundle = (process.env.MM3A_DEV_BUNDLE ?? '').trim() === '1';
const isMobileBuild =
  explicitTarget === 'mobile' || platformEnv === 'android' || platformEnv === 'ios';

const rolldownInput: Record<string, string> = isMobileBuild
  ? {
      main: resolve(import.meta.dirname, 'index.html'),
    }
  : {
      main: resolve(import.meta.dirname, 'index.html'),
      tray: resolve(import.meta.dirname, 'tray.html'),
      mascot: resolve(import.meta.dirname, 'mascot.html'),
    };

export default defineConfig(({ command }) => ({
  define: {
    __MM3A_MOBILE_BUILD__: JSON.stringify(isMobileBuild),
    __MM3A_DEV_BUNDLE__: JSON.stringify(isDevBundle),
  },
  plugins: [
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
    createStudioDevDebugPlugin(),
  ],
  clearScreen: false,
  optimizeDeps: {
    entries: ['index.html', 'tray.html', 'mascot.html'],
    include: ['@tauri-apps/api/core', '@tauri-apps/api/event'],
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    ws: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
    warmup: {
      clientFiles: [
        './index.html',
        './src/main.ts',
        './src/App.svelte',
        './src/components/ConsoleView.svelte',
      ],
    },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    target: platformEnv === 'windows' || platformEnv === 'android' ? 'chrome111' : 'safari16.4',
    minify: !process.env.TAURI_ENV_DEBUG,
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
    rolldownOptions: {
      input: rolldownInput,
      output: {
        codeSplitting: {
          groups: [
            {
              name: 'lucide-icons',
              test: /node_modules[\\/]@lucide[\\/]svelte/,
              priority: 35,
            },
            {
              name: 'vendor',
              test: /node_modules/,
              priority: 30,
            },
            {
              name: 'studio-locales',
              test: /src[\\/]lib[\\/]i18n[\\/]locales/,
              priority: 28,
            },
            {
              name: 'studio-stores',
              test: /src[\\/]lib[\\/]stores[\\/]/,
              priority: 25,
            },
            {
              name: 'studio-lib',
              test: /src[\\/]lib[\\/]/,
              priority: 24,
            },
            {
              name: 'studio-ui',
              test: /src[\\/]components[\\/](?:ui[\\/]|(?:BrandMark|FirmwareBadge|PersistencePolicyControl|StudioSwitch|VolumeStepControls|VuMeter)\.svelte)/,
              priority: 22,
            },
            {
              name: 'eq-community',
              test: /src[\\/]components[\\/](?:eq[\\/]|EqCommunityView\.svelte)/,
              priority: 10,
            },
            {
              name: 'view-settings',
              test: /src[\\/]components[\\/](?:SettingsView|CustomThemeEditor|GlassSurfaceCard|AiSettingsCard|RoomSweepPanel)\.svelte/,
              priority: 11,
            },
            {
              name: 'view-firmware',
              test: /src[\\/]components[\\/]FirmwareView\.svelte/,
              priority: 11,
            },
            {
              name: 'view-light-sleep',
              test: /src[\\/]components[\\/](?:LightSleepView|DangerPowerOffModal)\.svelte/,
              priority: 11,
            },
            {
              name: 'mobile-shell',
              test: /src[\\/]components[\\/]mobile[\\/]/,
              priority: 12,
            },
            ...(!isMobileBuild
              ? [
                  {
                    name: 'desktop-mascot-haru',
                    test: /src[\\/](?:components[\\/]mascot[\\/]haru-pet-sprites|assets[\\/]mascot[\\/]haru[\\/]pet-)/,
                    priority: 20,
                  },
                  {
                    name: 'desktop-mascot-luna',
                    test: /src[\\/](?:components[\\/]mascot[\\/]luna-pet-sprites|assets[\\/]mascot[\\/]luna[\\/]pet-)/,
                    priority: 20,
                  },
                  {
                    name: 'desktop-mascot-art',
                    test: /src[\\/](?:components[\\/]mascot[\\/](?:MascotPetArt|MascotPortraitArt|MascotCharacter|persona-sprites|mascot-art-palettes)|assets[\\/]mascot[\\/])/,
                    priority: 19,
                  },
                  {
                    name: 'desktop-mascot',
                    test: /src[\\/](?:components[\\/]mascot[\\/]|components[\\/]AcousticAssistantSlot)/,
                    priority: 18,
                  },
                  {
                    name: 'desktop-ambient',
                    test: /src[\\/](?:components[\\/]AmbientEffects|lib[\\/](?:ambient|easter-eggs)[\\/]|lib[\\/]ambient-effects-engine)/,
                    priority: 17,
                  },
                  {
                    name: 'desktop-tools',
                    test: /src[\\/]components[\\/](?:AutomationView|DebugView)\.svelte/,
                    priority: 16,
                  },
                ]
              : []),
          ],
        },
      },
    },
  },
}));
