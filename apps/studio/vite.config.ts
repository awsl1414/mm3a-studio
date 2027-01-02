import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import { createStudioDevDebugPlugin } from './vite-dev-debug.ts';
import { createLucideDirectImportsPlugin } from './vite-lucide-plugin.ts';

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
