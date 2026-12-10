// Code mode badge: visible while every dictated phrase is typed as code, so
// a line that came out as code (or not) is never a surprise. The DEV and code
// mode badges also name the language the last phrase was written in
// (DEV · PY). Loaded after dom.js (shared invoke/listen).

(function () {
  const badge = document.getElementById('code-mode-badge');
  if (!badge) return;
  const devBadge = document.getElementById('dev-mode-badge');

  function setBadge(active) {
    badge.hidden = !active;
  }

  // Only on a change, since the code mode badge is a live region.
  function setText(element, text) {
    if (element && element.textContent !== text) element.textContent = text;
  }

  function setLanguage(language) {
    const suffix = language && language.label ? ` · ${language.label}` : '';
    setText(badge, `Code mode${suffix}`);
    setText(devBadge, `DEV${suffix}`);
  }

  // Initial state covers a webview reload while code mode is on.
  invoke('get_status')
    .then((status) => setBadge(!!(status && status.code_mode)))
    .catch(() => setBadge(false));

  const unlistenMode = listen('code-mode-changed', (event) => {
    setBadge(!!(event.payload && event.payload.active));
  });
  const unlistenLanguage = listen('code-language', (event) => setLanguage(event.payload));

  window.addEventListener('beforeunload', () => {
    unlistenMode.then((off) => off()).catch(() => {});
    unlistenLanguage.then((off) => off()).catch(() => {});
  });
})();
