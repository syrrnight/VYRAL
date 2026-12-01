import { normalizeCode } from "./core.mjs";

const packages = ["app.aveu.night", "app.aveu.night.tv"];
const certificate = "EF:E4:61:3F:6F:DA:D1:D7:5A:55:07:7D:B6:7C:80:F9:80:F2:BE:7D:7C:91:CC:E6:D3:EB:D7:DC:36:57:E0:08";
const identifier = /^[A-Za-z0-9_-]{1,128}$/;
const kinds = new Set(["track", "album", "playlist", "artist"]);

export function shareResponse(pathname) {
  if (pathname === "/.well-known/assetlinks.json") {
    return new Response(JSON.stringify([{
      relation: ["delegate_permission/common.handle_all_urls"],
      target: {
        namespace: "android_app",
        package_name: packages[0],
        sha256_cert_fingerprints: [certificate],
      },
    }, {
      relation: ["delegate_permission/common.handle_all_urls"],
      target: {
        namespace: "android_app",
        package_name: packages[1],
        sha256_cert_fingerprints: [certificate],
      },
    }]), { headers: { "content-type": "application/json; charset=utf-8", "cache-control": "public, max-age=300" } });
  }

  const invite = pathname.match(/^\/invite\/([^/]+)\/?$/);
  if (invite) {
    const code = normalizeCode(invite[1]);
    if (!code) return new Response("Not found", { status: 404 });
    const appLink = `aveu://party/${code}`;
    const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="theme-color" content="#111"><title>Join aveu Listen Together</title></head><body><main><h1>Join in aveu</h1><p>Open aveu to join the listening party, or enter this code in the app.</p><strong>${code}</strong><p><a href="${appLink}">Open in aveu</a></p><button onclick="navigator.clipboard.writeText('${code}')">Copy code</button></main><script>window.location.href=${JSON.stringify(appLink)};</script></body></html>`;
    return new Response(html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=300", "x-content-type-options": "nosniff" } });
  }

  if (pathname === "/replay" || pathname === "/replay/") {
    const appLink = "aveu://replay";
    const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="theme-color" content="#111"><title>Open Replay in aveu</title></head><body><main><h1>Open in aveu</h1><p>See your Replay listening summary in aveu.</p><p><a href="${appLink}">Open Replay</a></p></main><script>window.location.href=${JSON.stringify(appLink)};</script></body></html>`;
    return new Response(html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=300", "x-content-type-options": "nosniff" } });
  }

  const match = pathname.match(/^\/music\/([^/]+)\/([^/]+)$/);
  if (!match) return null;
  const [, kind, id] = match;
  if (!kinds.has(kind) || !identifier.test(id)) return new Response("Not found", { status: 404 });

  const appLink = `aveu://music/${kind}/${id}`;
  const fallback = kind === "track"
    ? `https://music.youtube.com/watch?v=${id}`
    : kind === "playlist"
      ? `https://music.youtube.com/playlist?list=${id}`
      : kind === "album"
        ? `https://music.youtube.com/browse/${id}`
        : `https://music.youtube.com/channel/${id}`;
  const label = kind === "track" ? "song" : kind;
  const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="theme-color" content="#111"><title>Open ${label} in aveu</title></head><body><main><h1>Open in aveu</h1><p>Continue listening to this ${label}.</p><p><a href="${appLink}">Open in aveu</a></p><p><a href="${fallback}">Continue in YouTube Music</a></p></main><script>window.location.href=${JSON.stringify(appLink)};</script></body></html>`;
  return new Response(html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=300", "x-content-type-options": "nosniff" } });
}
