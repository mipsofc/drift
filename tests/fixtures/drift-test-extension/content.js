(() => {
  const id = 'drift-extension-test-badge';
  if (document.getElementById(id)) return;

  const badge = document.createElement('div');
  badge.id = id;
  badge.textContent = 'Drift extension active';
  badge.setAttribute('role', 'status');
  badge.style.cssText = [
    'position:fixed',
    'right:16px',
    'bottom:16px',
    'z-index:2147483647',
    'padding:8px 12px',
    'border-radius:999px',
    'background:#202225',
    'color:#eff0f2',
    'border:1px solid #4a4f57',
    'box-shadow:0 6px 20px rgba(0,0,0,.35)',
    'font:600 12px/1.2 "Segoe UI",system-ui,sans-serif',
    'letter-spacing:.01em',
    'pointer-events:none'
  ].join(';');

  const show = () => document.documentElement.append(badge);
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', show, { once: true });
  } else {
    show();
  }
})();
