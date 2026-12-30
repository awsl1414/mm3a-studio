import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import { createStudioDevDebugPlugin } from './vite-dev-debug.ts';

const host = process.env.TAURI_DEV_HOST;

export default defineConfig(({ command }) => ({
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
    target: process.env.TAURI_ENV_PLATFORM === 'windows' ? 'chrome111' : 'safari16.4',
    minify: !process.env.TAURI_ENV_DEBUG,
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
    rolldownOptions: {
      input: {
        main: resolve(import.meta.dirname, 'index.html'),
        tray: resolve(import.meta.dirname, 'tray.html'),
        mascot: resolve(import.meta.dirname, 'mascot.html'),
      },
      output: {
        codeSplitting: {
          groups: [
            {
              name: 'lucide-icons',
              test: /node_modules[\\/]@lucide[\\/]svelte/,
              priority: 30,
            },
            {
              name: 'vendor',
              test: /node_modules/,
              priority: 25,
            },
            {
              name: 'studio-locales',
              test: /src[\\/]lib[\\/]i18n[\\/]locales/,
              priority: 20,
            },
            {
              name: 'studio-stores',
              test: /src[\\/]lib[\\/]stores[\\/]/,
              priority: 15,
            },
            {
              name: 'eq-community',
              test: /src[\\/]components[\\/](?:eq[\\/]|EqCommunityView\.svelte)/,
              priority: 10,
            },
          ],
        },
      },
    },
  },
}));
