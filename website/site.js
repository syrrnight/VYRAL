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

const topbar = document.querySelector('.topbar');
const menu = topbar.querySelector('.menu-toggle');
const narrow = matchMedia('(max-width: 675px)');

function syncTopbar() {
  const threshold = topbar.hasAttribute('data-compact') ? 8 : 20;
  topbar.toggleAttribute('data-compact', window.scrollY > threshold);
}
function setMenu(open) {
  topbar.toggleAttribute('data-menu-open', open);
  menu.setAttribute('aria-expanded', String(open));
}
syncTopbar();
window.addEventListener('scroll', syncTopbar, { passive: true });
window.addEventListener('pageshow', syncTopbar);
narrow.addEventListener('change', () => setMenu(false));
menu.addEventListener('click', () => setMenu(menu.getAttribute('aria-expanded') !== 'true'));
document.addEventListener('pointerdown', (event) => {
  if (!topbar.contains(event.target)) setMenu(false);
});
topbar.addEventListener('click', (event) => {
  if (event.target.closest('a')) setMenu(false);
});
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && topbar.hasAttribute('data-menu-open')) {
    setMenu(false);
    menu.focus();
  }
});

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
const packageAsset = /^aveu-.+\.(?:apk|dmg|exe|msi|tar\.gz|zip)$/;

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

async function loadActiveListeners() {
  try {
    const response = await fetch('https://aveu.syrrnight.workers.dev/api/listeners', { signal: AbortSignal.timeout(8_000) });
    if (!response.ok) throw new Error('Listening status unavailable');
    const { listeners } = await response.json();
    showCount('listener-count', listeners);
  } catch {
    showCount('listener-count', null);
  }
}

loadDownloadCount().then((count) => showCount('download-count', count)).catch(() => showCount('download-count', null));
loadActiveListeners();
setInterval(() => {
  if (!document.hidden) loadActiveListeners();
}, 30_000);
