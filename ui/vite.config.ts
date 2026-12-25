/// <reference types="vitest/config" />
import { copyFileSync, mkdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const host = process.env.TAURI_DEV_HOST;
const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const { version } = JSON.parse(readFileSync(here('package.json'), 'utf8')) as { version: string };

function installable(): Plugin {
  const icons = [
    { file: 'icon-512.png', from: 'icon.png', sizes: '512x512' },
    { file: 'icon-192.png', from: '128x128@2x.png', sizes: '256x256' },
  ];
  return {
    name: 'folio-installable',
    transformIndexHtml: () => [
      { tag: 'link', attrs: { rel: 'manifest', href: '/app.webmanifest' }, injectTo: 'head' },
      { tag: 'link', attrs: { rel: 'icon', type: 'image/png', href: '/icon-192.png' }, injectTo: 'head' },
      { tag: 'link', attrs: { rel: 'apple-touch-icon', href: '/icon-192.png' }, injectTo: 'head' },
      { tag: 'meta', attrs: { name: 'theme-color', content: '#161819' }, injectTo: 'head' },
    ],
    generateBundle(_, bundle) {
      const files = Object.keys(bundle).filter((name) => name !== 'index.html');
      const manifest = {
        name: 'Folio',
        short_name: 'Folio',
        description: 'Your notes, from any browser.',
        start_url: '/',
        scope: '/',
        display: 'standalone',
        background_color: '#161819',
        theme_color: '#161819',
        icons: icons.map(({ file, sizes }) => ({ src: `/${file}`, sizes, type: 'image/png' })),
      };
      this.emitFile({ type: 'asset', fileName: 'app.webmanifest', source: JSON.stringify(manifest) });
      const worker = readFileSync(here('src/lib/backend/web/offline.js'), 'utf8')
        .replace('__FILES__', JSON.stringify(['appearance-init.js', ...files]))
        .replace('__VERSION__', JSON.stringify(`${version}-${Date.now().toString(36)}`));
      this.emitFile({ type: 'asset', fileName: 'sw.js', source: worker });
    },
    writeBundle({ dir }) {
      mkdirSync(dir!, { recursive: true });
      for (const { file, from } of icons) copyFileSync(here(`../apps/desktop/src-tauri/icons/${from}`), `${dir}/${file}`);
    },
  };
}

export default defineConfig(({ mode }) => {
  const web = mode === 'web';
  return {
    plugins: [svelte(), ...(web ? [installable()] : [])],
    clearScreen: false,
    envPrefix: ['VITE_', 'TAURI_ENV_'],
    define: { __APP_VERSION__: JSON.stringify(version) },
    resolve: {
      alias: [
        { find: /^folio-core-wasm\/wasm/, replacement: here(web ? 'wasm/folio_web_bg.wasm' : 'src/lib/backend/web/none.ts') },
        { find: /^folio-core-wasm$/, replacement: here(web ? 'wasm/folio_web.js' : 'src/lib/backend/web/none.ts') },
      ],
    },
    server: {
      port: 5173,
      strictPort: true,
      host: host || false,
      hmr: host ? { protocol: 'ws', host, port: 5174 } : undefined,
      watch: { ignored: ['**/src-tauri/**'] },
    },
    worker: { format: 'es' as const },
    build: {
      target: 'es2022',
      outDir: web ? 'dist-web' : 'dist',
      sourcemap: !!process.env.TAURI_ENV_DEBUG,
      chunkSizeWarningLimit: 1500,
      assetsInlineLimit: web ? 0 : undefined,
    },
    test: {
      environment: 'jsdom',
      isolate: false,
      include: ['src/**/*.test.ts'],
    },
  };
});
