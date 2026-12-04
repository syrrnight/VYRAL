import { createReadStream } from 'node:fs';
import { stat } from 'node:fs/promises';
import { createServer } from 'node:http';

const routes = new Map([
  ['/', ['./index.html', 'text/html; charset=utf-8']],
  ['/index.html', ['./index.html', 'text/html; charset=utf-8']],
  ['/styles.css', ['./styles.css', 'text/css; charset=utf-8']],
  ['/theme-init.js', ['./theme-init.js', 'text/javascript; charset=utf-8']],
  ['/site.js', ['./site.js', 'text/javascript; charset=utf-8']],
  ['/robots.txt', ['./robots.txt', 'text/plain; charset=utf-8']],
  ['/sitemap.xml', ['./sitemap.xml', 'application/xml; charset=utf-8']],
  ['/indexnow-key.txt', ['./indexnow-key.txt', 'text/plain; charset=utf-8']],
  ['/assets/mark.svg', ['../core/brand/icons/aveu-mark-black.svg', 'image/svg+xml']],
  ['/assets/icon.svg', ['../core/brand/icons/aveu-appicon-black-on-white.svg', 'image/svg+xml']],
  ['/assets/icon-dark.svg', ['../core/brand/icons/aveu-appicon-white-on-black.svg', 'image/svg+xml']],
  ['/assets/og-image.png', ['../core/brand/banners/website-social-card.png', 'image/png']],
  ['/assets/bricolage.woff2', ['./assets/bricolage.woff2', 'font/woff2']],
  ['/assets/wallpaper.css', ['../core/brand/backgrounds/wallpaper.css', 'text/css; charset=utf-8']],
  ['/assets/wallpaper.js', ['../core/brand/backgrounds/wallpaper.js', 'text/javascript; charset=utf-8']],
  ['/assets/website-wallpaper.webp', ['../core/brand/backgrounds/website-wallpaper.webp', 'image/webp']],
  ['/assets/website-wallpaper.mp4', ['../core/brand/backgrounds/website-wallpaper.mp4', 'video/mp4']],
  ['/downloads/aveu-mobile.apk', ['../app/android/mobile/build/outputs/apk/dev/debug/app-dev-universal-debug.apk', 'application/vnd.android.package-archive', 'aveu-mobile-debug.apk']],
  ['/downloads/aveu-tv.apk', ['../app/android/tv/build/outputs/apk/dev/debug/tv-dev-universal-debug.apk', 'application/vnd.android.package-archive', 'aveu-tv-debug.apk']],
]);

const server = createServer(async (request, response) => {
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    response.writeHead(405, { Allow: 'GET, HEAD' }).end();
    return;
  }
  const target = routes.get(request.url.split('?')[0]);
  if (!target) {
    response.writeHead(404).end('Not found');
    return;
  }
  const [path, type, downloadName] = target;
  const file = new URL(path, import.meta.url);
  const info = await stat(file).catch(() => null);
  if (!info?.isFile()) {
    response.writeHead(404).end('File not available');
    return;
  }
  const headers = {
    'Content-Type': type,
    'Content-Length': info.size,
    'X-Content-Type-Options': 'nosniff',
  };
  if (downloadName) headers['Content-Disposition'] = `attachment; filename="${downloadName}"`;
  response.writeHead(200, headers);
  if (request.method === 'HEAD') response.end();
  else {
    const stream = createReadStream(file);
    response.on('close', () => stream.destroy());
    stream.on('error', () => response.destroy()).pipe(response);
  }
});

const port = Number(process.env.AVEU_SITE_PORT ?? 4174);
server.listen(port, '127.0.0.1', () => console.log(`aveu · http://127.0.0.1:${port}`));
