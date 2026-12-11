(() => {
  // Chrome Web Store pages: overlay the store's own "Add to Chrome" button
  // (which cannot work in WebView2) with a Drift button that reflects the
  // real install state reported back by the native side.
  if (location.hostname !== 'chromewebstore.google.com' && location.hostname !== 'chrome.google.com') return;
  if (window.__driftStoreBridgeInstalled) return;
  Object.defineProperty(window, '__driftStoreBridgeInstalled', { value: true });

  const extensionId = () => (location.pathname.match(/[a-p]{32}/) || [])[0];
  const states = new Map();
  let button = null;

  const labelFor = state => state === 'downloading'
    ? 'Downloading to Drift…'
    : state === 'adding'
    ? 'Adding to Drift…'
    : state === 'added'
      ? '✓ Added to Drift'
      : state === 'error'
        ? "Couldn't add — try again"
        : 'Add to Drift';

  const paint = () => {
    if (!button) return;
    const id = extensionId();
    const state = (id && states.get(id)) || 'idle';
    button.textContent = labelFor(state);
    button.disabled = state === 'downloading' || state === 'adding' || state === 'added';
    button.dataset.driftState = state;
    button.setAttribute('aria-label', state === 'added'
      ? 'This extension is added to Drift'
      : state === 'adding'
        ? 'Adding this extension to Drift'
        : 'Add this extension to Drift');
    button.style.background = state === 'added' ? '#1e7a4c' : state === 'error' ? '#a9342c' : '#ffffff';
    button.style.color = state === 'added' || state === 'error' ? '#ffffff' : '#14181b';
    button.style.opacity = state === 'downloading' || state === 'adding' ? '0.75' : '1';
    button.style.cursor = state === 'idle' || state === 'error' ? 'pointer' : 'default';
  };

  const setState = (id, state) => {
    if (!id) return;
    states.set(id, state);
    if (state === 'error') {
      setTimeout(() => {
        if (states.get(id) === 'error') {
          states.delete(id);
          if (extensionId() === id) paint();
        }
      }, 3500);
    }
    paint();
  };

  addEventListener('drift-store-install-state', event => {
    const detail = event.detail || {};
    if (detail.id && detail.state) setState(detail.id, detail.state);
  });

  const install = () => {
    const id = extensionId();
    if (!id) return;
    setState(id, 'downloading');
    location.href = 'drift-ext:' + id;
  };

  addEventListener('click', (event) => {
    const id = extensionId();
    if (!id) return;
    const target = event.target instanceof Element ? event.target.closest('button, a, [role="button"]') : null;
    if (!target || target.id === 'drift-store-install') return;
    const label = (target.getAttribute('aria-label') || target.textContent || '').replace(/\s+/g, ' ').trim();
    if (!/add to chrome/i.test(label)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    install();
  }, true);

  const storeButton = () => {
    let best = null;
    let bestArea = 0;
    for (const element of document.querySelectorAll('button, [role="button"], a')) {
      const rect = element.getBoundingClientRect();
      if (rect.width < 40 || rect.height < 16) continue;
      const label = (element.getAttribute('aria-label') || element.textContent || '').replace(/\s+/g, ' ').trim();
      if (!/add to chrome/i.test(label)) continue;
      const area = rect.width * rect.height;
      if (area > bestArea) { best = element; bestArea = area; }
    }
    return best;
  };

  const place = () => {
    if (!button) return;
    const target = storeButton();
    if (target) {
      const rect = target.getBoundingClientRect();
      const width = Math.max(rect.width, 168);
      const height = Math.max(rect.height, 42);
      button.style.left = Math.round(rect.left - (width - rect.width) / 2) + 'px';
      button.style.top = Math.round(rect.top - (height - rect.height) / 2) + 'px';
      button.style.right = 'auto';
      button.style.bottom = 'auto';
      button.style.width = width + 'px';
      button.style.height = height + 'px';
    } else {
      button.style.left = 'auto';
      button.style.top = 'auto';
      button.style.right = '18px';
      button.style.bottom = '18px';
      button.style.width = 'auto';
      button.style.height = '44px';
    }
  };

  const mount = () => {
    const existing = document.getElementById('drift-store-install');
    button = existing;
    if (!extensionId()) { existing?.remove(); button = null; return; }
    if (!existing) {
      button = document.createElement('button');
      button.id = 'drift-store-install';
      button.type = 'button';
      button.style.cssText = 'position:fixed;z-index:2147483647;padding:0 22px;border:0;border-radius:999px;font:600 14px/1 system-ui,sans-serif;box-shadow:0 6px 20px rgba(0,0,0,.35);white-space:nowrap';
      button.addEventListener('click', (event) => { event.preventDefault(); event.stopPropagation(); install(); });
      document.documentElement.append(button);
    }
    paint();
    place();
  };

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount, { once: true });
  else mount();
  setInterval(mount, 600);
  addEventListener('scroll', () => place(), true);
  addEventListener('resize', place);
})();
