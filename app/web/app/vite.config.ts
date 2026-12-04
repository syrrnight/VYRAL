import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath, URL } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig, searchForWorkspaceRoot } from 'vite';

// The development extension's id, pinned by its manifest `key`
// (web/extension/dev-key/). Read at build time so the page can message it.
function devExtensionId(): string {
  try {
    return readFileSync(new URL('../extension/dev-key/extension-id.txt', import.meta.url), 'utf8').trim();
  } catch {
    return '';
  }
}

export default defineConfig(() => {
  return {
    plugins: [
      react(),
      tailwindcss(),
      {
        name: 'local-display-font',
        transformIndexHtml() {
          return existsSync(new URL('./public/local-fonts/sf-pro.css', import.meta.url))
            ? [{ tag: 'link', attrs: { rel: 'stylesheet', href: '/local-fonts/sf-pro.css' }, injectTo: 'head' }]
            : [];
        },
      },
      {
        name: 'third-party-notices',
        apply: 'build',
        generateBundle() {
          for (const fileName of ['LICENSE', 'THIRD_PARTY_NOTICES.md']) {
            this.emitFile({
              type: 'asset',
              fileName,
              source: readFileSync(new URL(`../../../${fileName}`, import.meta.url)),
            });
          }
        },
      },
    ],
    define: {
      DEV_EXTENSION_ID: JSON.stringify(devExtensionId()),
    },
    resolve: {
      alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
    },
    // AutoMix's analysis worker (playback/automix): essentia.js's 2021-era
    // Emscripten glue breaks under dep pre-bundling, and the worker is a module.
    optimizeDeps: { exclude: ['essentia.js'] },
    worker: { format: 'es' },
    build: {
      rolldownOptions: {
        input: ['index.html', 'firefox-privacy.html'],
      },
    },
    server: {
      // The extension's externally_connectable and DNR rules name this origin
      // exactly, so the port must not drift to 5174 when 5173 is busy.
      port: 5173,
      strictPort: true,
      fs: {
        allow: [searchForWorkspaceRoot(process.cwd()), fileURLToPath(new URL('../../../core/brand/backgrounds/', import.meta.url))],
      },
    },
  };
});
