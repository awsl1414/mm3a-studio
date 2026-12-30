import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  define: {
    __MM3A_MOBILE_BUILD__: JSON.stringify(false),
    __MM3A_DEV_BUNDLE__: JSON.stringify(false),
  },
  plugins: [svelte()],
  resolve: {
    conditions: ['browser'],
  },
  test: {
    environment: 'happy-dom',
    include: ['src/**/*.test.ts'],
  },
});
