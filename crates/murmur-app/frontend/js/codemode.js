// Code mode badge: visible while every dictated phrase is typed as code, so
// a line that came out as code (or not) is never a surprise. Loaded after
// dom.js (shared invoke/listen).

(function () {
  const badge = document.getElementById('code-mode-badge');
  if (!badge) return;

  function setBadge(active) {
    badge.hidden = !active;
  }

  // Initial state covers a webview reload while code mode is on.
  invoke('get_status')
    .then((status) => setBadge(!!(status && status.code_mode)))
    .catch(() => setBadge(false));

  const unlistenMode = listen('code-mode-changed', (event) => {
    setBadge(!!(event.payload && event.payload.active));
  });

  window.addEventListener('beforeunload', () => {
    unlistenMode.then((off) => off()).catch(() => {});
  });
})();
