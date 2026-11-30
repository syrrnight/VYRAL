const root = document.documentElement;
const toggle = document.querySelector('#theme-toggle');
const themeColor = document.querySelector('meta[name="theme-color"]');

function syncTheme() {
  const dark = root.dataset.theme === 'dark';
  themeColor.content = dark ? '#09090b' : '#f6f5f2';
  toggle.setAttribute('aria-label', `Switch to ${dark ? 'light' : 'dark'} mode`);
}

toggle.addEventListener('click', () => {
  root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark';
  try {
    localStorage.setItem('aveu-site-theme', root.dataset.theme);
  } catch {}
  syncTheme();
});
syncTheme();

if (['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
  for (const link of document.querySelectorAll('[data-local-download]')) {
    fetch(link.href, { method: 'HEAD' }).then((response) => {
      if (!response.ok || !response.headers.get('content-type')?.includes('android.package-archive')) return;
      link.hidden = false;
      link.parentElement.querySelector('[data-public-download]').hidden = true;
    }).catch(() => {});
  }
}

const countFormat = new Intl.NumberFormat(document.documentElement.lang);
const packageAsset = /^aveu-.+\.(?:apk|dmg|msi|tar\.gz|zip)$/;

function showCount(id, value) {
  const output = document.getElementById(id);
  if (Number.isSafeInteger(value) && value >= 0) {
    output.textContent = countFormat.format(value);
    output.removeAttribute('aria-label');
  } else {
    output.textContent = '—';
    output.setAttribute('aria-label', 'Unavailable');
  }
}

async function loadDownloadCount() {
  const url = new URL('https://api.github.com/repos/syrrnight/aveu/releases?per_page=100');
  let count = 0;
  for (let page = 1; ; page += 1) {
    url.searchParams.set('page', page);
    const response = await fetch(url, { signal: AbortSignal.timeout(8_000) });
    if (!response.ok) throw new Error('GitHub releases unavailable');
    for (const release of await response.json()) {
      if (release.draft) continue;
      for (const asset of release.assets) {
        if (!packageAsset.test(asset.name)) continue;
        if (!Number.isSafeInteger(asset.download_count) || asset.download_count < 0) throw new Error('Invalid download count');
        count += asset.download_count;
      }
    }
    if (!response.headers.get('link')?.includes('rel="next"')) return count;
  }
}

async function loadPartyStats() {
  try {
    const response = await fetch('https://aveu.syrrnight.workers.dev/api/stats', { signal: AbortSignal.timeout(8_000) });
    if (!response.ok) throw new Error('Listen Together stats unavailable');
    const { connectedListeners, activeRooms } = await response.json();
    showCount('listener-count', connectedListeners);
    showCount('room-count', activeRooms);
  } catch {
    showCount('listener-count', null);
    showCount('room-count', null);
  }
}

loadDownloadCount().then((count) => showCount('download-count', count)).catch(() => showCount('download-count', null));
loadPartyStats();
setInterval(() => {
  if (!document.hidden) loadPartyStats();
}, 30_000);
