import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

export default defineConfig(({ command }) => ({
  base: process.env.VITE_BASE_PATH ?? './',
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
  ],
  build: {
    target: 'es2022',
    minify: true,
    sourcemap: false,
  },
}));
