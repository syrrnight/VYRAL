/* aveu — Single signature dark theme ("Acoustic Noir") guardian. */
(function () {
  'use strict';

  var root = document.documentElement;

  function applyDark() {
    root.setAttribute('data-theme', 'dark');
    var meta = document.getElementById('theme-color-meta');
    if (meta) meta.setAttribute('content', '#09090b');
    try {
      localStorage.setItem('bc-theme', 'dark');
    } catch (e) {
      /* no storage */
    }
    if (window.aveuSpatial && typeof window.aveuSpatial.setTheme === 'function') {
      window.aveuSpatial.setTheme('dark');
    }
    return 'dark';
  }

  applyDark();

  window.aveuTheme = {
    get: function () { return 'dark'; },
    set: applyDark,
    sync: applyDark,
  };
})();
