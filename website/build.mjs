import { copyFile, mkdir, rm } from 'node:fs/promises';

const site = new URL('./', import.meta.url);
const output = new URL('./dist/', site);
const files = {
  'index.html': 'index.html',
  'styles.css': 'styles.css',
  'theme-init.js': 'theme-init.js',
  'site.js': 'site.js',
  'robots.txt': 'robots.txt',
  'sitemap.xml': 'sitemap.xml',
  'indexnow-key.txt': 'indexnow-key.txt',
  'LICENSE': '../LICENSE',
  'THIRD_PARTY_NOTICES.md': '../THIRD_PARTY_NOTICES.md',
  'assets/mark.svg': '../core/brand/icons/aveu-mark-black.svg',
  'assets/icon.svg': '../core/brand/icons/aveu-appicon-black-on-white.svg',
  'assets/icon-dark.svg': '../core/brand/icons/aveu-appicon-white-on-black.svg',
  'assets/og-image.png': '../core/brand/banners/website-social-card.png',
  'assets/bricolage.woff2': 'assets/bricolage.woff2',
  'assets/wallpaper.css': '../core/brand/backgrounds/wallpaper.css',
  'assets/wallpaper.js': '../core/brand/backgrounds/wallpaper.js',
  'assets/website-wallpaper.webp': '../core/brand/backgrounds/website-wallpaper.webp',
  'assets/website-wallpaper.mp4': '../core/brand/backgrounds/website-wallpaper.mp4',
};

await rm(output, { recursive: true, force: true });
await mkdir(new URL('assets/', output), { recursive: true });
await Promise.all(Object.entries(files).map(([target, source]) => copyFile(new URL(source, site), new URL(target, output))));
