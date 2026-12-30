// Runs before the first paint, so that the page never flashes in the wrong colours.
(function () {
  var saved = null;
  try { saved = localStorage.getItem('togl-theme'); } catch (e) { /* storage is blocked */ }
  var dark = saved ? saved === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  document.documentElement.classList.add('has-js');
})();
