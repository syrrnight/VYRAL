(() => {
  const systemTheme = matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
  let theme;
  try {
    theme = localStorage.getItem('aveu-site-theme');
  } catch {}
  document.documentElement.dataset.theme = theme === 'light' || theme === 'dark' ? theme : systemTheme;
})();
