import os from 'node:os';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';
import { createLucideDirectImportsPlugin } from './vite-lucide-plugin.ts';

function resolveVitestMaxWorkers(): number {
  const envRaw = process.env.MM3A_VITEST_WORKERS;
  if (envRaw !== undefined && envRaw.trim() !== '') {
    const parsed = Number.parseInt(envRaw.trim(), 10);
    if (Number.isInteger(parsed) && parsed >= 1) {
      return parsed;
    }
  }
  return Math.min(6, Math.max(2, os.availableParallelism() - 2));
}

export default defineConfig({
  define: {
    __MM3A_MOBILE_BUILD__: JSON.stringify(false),
    __MM3A_DEV_BUNDLE__: JSON.stringify(false),
  },
  plugins: [createLucideDirectImportsPlugin(), svelte()],
  resolve: {
    conditions: ['browser'],
  },
  test: {
    environment: 'happy-dom',
    include: ['src/**/*.test.ts'],
    pool: 'threads',
    // 严格保持文件级 DOM / 模块隔离（NO-GO-2：关闭 isolate 会引发全局 mock 跨文件泄漏）
    isolate: true,
    maxWorkers: resolveVitestMaxWorkers(),
  },
});
