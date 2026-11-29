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
