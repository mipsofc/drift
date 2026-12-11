// Pure helpers for search/address suggestions. Local matches come from the
// user's own history and shortcuts; remote strings come from the selected
// search engine's suggestion service (fetched in native code).

function canonical(url) {
  try { return new URL(url).href; } catch { return String(url).toLowerCase(); }
}

// Same destination seen as both a shortcut and a history entry often differs
// only by www, trailing slash or tracking query — treat title+host+path as
// the identity of a local result.
function localKey(text, url) {
  try {
    const parsed = new URL(url);
    const host = parsed.hostname.replace(/^www\./, '').toLowerCase();
    const path = parsed.pathname.length > 1 ? parsed.pathname.replace(/\/+$/, '') : parsed.pathname;
    return `${host}${path}|${String(text ?? '').trim().toLowerCase()}`;
  } catch {
    return 'text:' + String(text ?? '').trim().toLowerCase();
  }
}

function hostOf(url) {
  try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return url; }
}

function looksLikePassword(t) {
  if (t.length < 12 || /\s/.test(t)) return false;
  const hasLower = /[a-z]/.test(t), hasUpper = /[A-Z]/.test(t);
  const hasDigit = /\d/.test(t), hasSymbol = /[^A-Za-z0-9]/.test(t);
  const classes = [hasLower, hasUpper, hasDigit, hasSymbol].filter(Boolean).length;
  if (classes >= 3 && hasSymbol && hasDigit) return true;
  if (classes === 4) {
    const letters = t.replace(/[^A-Za-z]/g, '');
    const vowels = (letters.match(/[aeiou]/gi) || []).length;
    if (letters.length && vowels / letters.length <= 0.2) return true;
  }
  return false;
}

// Text that must never be sent to a suggestion service: URLs, file paths and
// password-looking strings.
export function looksSensitive(text) {
  const t = String(text ?? '').trim();
  if (!t) return true;
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(t)) return true;
  if (/^[a-z]:[\\/]/i.test(t) || t.includes('\\')) return true;
  if (t.startsWith('/') || t.startsWith('~')) return true;
  if (/^\.\.?([\\/]|$)/.test(t)) return true;
  if (t.includes('@')) return true;
  if (!/\s/.test(t)) {
    if (/^localhost(?::\d+)?([/?#]|$)/i.test(t)) return true;
    if(/^[^\s/:]+\.[a-z]{2,}([/:?#]|$)/i.test(t)) return true;
    if (looksLikePassword(t)) return true;
  }
  return false;
}

export function remoteAllowed(text, enabled, privateWindow) {
  if (!enabled || privateWindow) return false;
  const t = String(text ?? '').trim();
  return t.length > 0 && !looksSensitive(t);
}

// Up to `limit` local matches: shortcuts first, then history (most recent
// first, as stored). Each item is {kind:'local', text, url, icon?}.
export function localMatches(query, history, pins, limit = 3) {
  const q = String(query ?? '').trim().toLowerCase();
  if (!q) return [];
  const out = [];
  const seen = new Set();
  const push = (text, url, icon) => {
    if (out.length >= limit || !url) return;
    const key = localKey(text || hostOf(url), url);
    if (seen.has(key)) return;
    seen.add(key);
    out.push({ kind: 'local', text: text || hostOf(url), url, ...(icon ? { icon } : {}) });
  };
  for (const pin of pins ?? []) {
    if ((pin.title || '').toLowerCase().includes(q) || (pin.url || '').toLowerCase().includes(q)) {
      push(pin.title, pin.url, pin.icon || pin.defaultIcon);
    }
  }
  for (const entry of history ?? []) {
    if ((entry.title || '').toLowerCase().includes(q) || (entry.url || '').toLowerCase().includes(q)) {
      push(entry.title, entry.url);
    }
  }
  return out;
}

function dedupeKey(item) {
  return item.kind === 'local' && item.url
    ? 'local:' + localKey(item.text, item.url)
    : 'text:' + item.text.trim().toLowerCase();
}

// Local items first, then remote search strings, duplicates removed
// (by target URL for local items, by text otherwise), capped at `limit`.
export function mergeSuggestions(query, local, remote, limit = 8) {
  const out = [];
  const seen = new Set();
  const typed = String(query ?? '').trim().toLowerCase();
  for (const item of local ?? []) {
    const key = dedupeKey(item);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(item);
  }
  for (const text of remote ?? []) {
    if (out.length >= limit) break;
    const clean = String(text ?? '').trim();
    if (!clean || clean.toLowerCase() === typed) continue;
    const item = { kind: 'search', text: clean };
    const key = dedupeKey(item);
    if (seen.has(key)) continue;
    // A remote string that only restates a local result's title is a dup too.
    if (out.some(o => o.text.trim().toLowerCase() === clean.toLowerCase())) continue;
    seen.add(key);
    out.push(item);
  }
  return out.slice(0, limit);
}

// Split `text` around the first case-insensitive occurrence of `typed` so the
// parts that differ from what was typed can be emphasised.
export function highlightParts(text, typed) {
  const value = String(text ?? '');
  const q = String(typed ?? '').trim();
  if (!value) return [];
  if (!q) return [{ part: value, match: false }];
  const index = value.toLowerCase().indexOf(q.toLowerCase());
  if (index < 0) return [{ part: value, match: false }];
  const parts = [];
  if (index > 0) parts.push({ part: value.slice(0, index), match: false });
  parts.push({ part: value.slice(index, index + q.length), match: true });
  if (index + q.length < value.length) parts.push({ part: value.slice(index + q.length), match: false });
  return parts;
}
