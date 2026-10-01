// Runs before first paint. Mirrors parseAppearance/resolveTheme/applyAppearance in
// src/lib/appearance.ts; keep the storage key, options and defaults in sync with that file.
(function () {
  var a = { style: 'graphite', theme: 'dark', accent: 'default', width: 'narrow', textSize: 'default' };
  var options = {
    style: ['graphite', 'paper', 'soft'],
    theme: ['dark', 'light', 'system'],
    accent: ['default', 'blue', 'violet', 'green', 'teal', 'orange', 'rose'],
    width: ['narrow', 'wide'],
    textSize: ['small', 'default', 'large'],
  };
  try {
    var saved = JSON.parse(localStorage.getItem('folio.appearance') || '{}') || {};
    for (var key in options) {
      if (options[key].indexOf(saved[key]) !== -1) a[key] = saved[key];
    }
  } catch (e) {}
  var theme = a.theme;
  if (theme === 'system') {
    theme = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
  }
  var root = document.documentElement;
  root.setAttribute('data-style', a.style);
  root.setAttribute('data-theme', theme);
  if (a.accent !== 'default') root.setAttribute('data-accent', a.accent);
  if (a.width !== 'narrow') root.setAttribute('data-width', a.width);
  if (a.textSize !== 'default') root.setAttribute('data-text', a.textSize);
})();
