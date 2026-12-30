import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import { createStudioDevDebugPlugin } from './vite-dev-debug.ts';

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
              test: /src[\\/]components[\\/]ui[\\/]/,
              priority: 22,
            },
            {
              name: 'eq-community',
              test: /src[\\/]components[\\/](?:eq[\\/]|EqCommunityView\.svelte)/,
              priority: 10,
            },
            ...(!isMobileBuild
              ? [
                  {
                    name: 'desktop-mascot-art',
                    test: /src[\\/](?:components[\\/]mascot[\\/](?:MascotPetArt|MascotPortraitArt|MascotCharacter|mia-sprites|mascot-art-palettes)|assets[\\/]mascot[\\/])/,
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
