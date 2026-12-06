const iconKey = 'drift-favicons-v1';
const titleKey = 'drift-titles-v1';
const pngPrefix = 'data:image/png;base64,';

function readCache(storage: Storage, key: string, limit: number, valid: (value: string) => boolean) {
  const result = new Map<string, string>();
  try {
    const raw = storage.getItem(key);
    if (!raw || raw.length > 2_000_000) return result;
    const rows: unknown = JSON.parse(raw);
    if (!Array.isArray(rows)) return result;
    for (const row of rows.slice(-limit)) {
      if (Array.isArray(row) && typeof row[0] === 'string' && row[0].length <= 8192 &&
          typeof row[1] === 'string' && valid(row[1])) result.set(row[0], row[1]);
    }
  } catch {}
  return result;
}

export function pageKey(url: string) { return new URL(url).href; }
export function siteKey(url: string) { return new URL(url).origin; }

export function loadPageCache() {
  return {
    icons: readCache(localStorage, iconKey, 128, value =>
      value.startsWith(pngPrefix) && value.length <= 44_000 && /^[\w+/=]+$/.test(value.slice(pngPrefix.length))),
    titles: readCache(localStorage, titleKey, 512, value => !!value && value.length <= 256)
  };
}

function remember(cache: Map<string, string>, key: string, value: string, storageKey: string, limit: number) {
  if (!value || key.length > 8192 || cache.get(key) === value) return cache;
  const updated = new Map(cache);
  updated.delete(key);
  updated.set(key, value);
  while (updated.size > limit) updated.delete(updated.keys().next().value!);
  let serialized = JSON.stringify([...updated]);
  while (serialized.length > 1_100_000 && updated.size > 1) {
    updated.delete(updated.keys().next().value!);
    serialized = JSON.stringify([...updated]);
  }
  try { localStorage.setItem(storageKey, serialized); } catch {}
  return updated;
}

export function cachePageTitle(cache: Map<string, string>, url: string, title: string) {
  return remember(cache, pageKey(url), title.trim().slice(0, 256), titleKey, 512);
}

export function cacheFavicon(cache: Map<string, string>, url: string, png: number[]) {
  if (png.length < 8 || png.length > 32_768 || png.slice(0, 8).join(',') !== '137,80,78,71,13,10,26,10') return cache;
  return remember(cache, siteKey(url), pngPrefix + btoa(String.fromCharCode(...png)), iconKey, 128);
}
