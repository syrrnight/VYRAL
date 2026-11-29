import { copyFile, mkdir } from 'node:fs/promises';

const site = new URL('./', import.meta.url);
const output = new URL('./dist/', site);
const files = {
  'index.html': 'index.html',
  'styles.css': 'styles.css',
  'theme-init.js': 'theme-init.js',
  'site.js': 'site.js',
  'LICENSE': '../LICENSE',
  'THIRD_PARTY_NOTICES.md': '../THIRD_PARTY_NOTICES.md',
  'assets/mark.svg': '../core/brand/icons/aveu-mark-black.svg',
  'assets/icon.svg': '../core/brand/icons/aveu-appicon-black-on-white.svg',
  'assets/bricolage.woff2': 'assets/bricolage.woff2',
  'assets/phone.webp': '../core/brand/screenshots/phone.webp',
  'assets/tv.webp': '../core/brand/screenshots/tv.webp',
};

await mkdir(new URL('assets/', output), { recursive: true });
await Promise.all(Object.entries(files).map(([target, source]) => copyFile(new URL(source, site), new URL(target, output))));
