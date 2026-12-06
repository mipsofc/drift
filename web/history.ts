export type HistoryEntry = { url: string; title: string; visitedAt: number };
export const historyKey = 'drift-history-v1';
const limit = 1000;

export function readHistory(storage: Storage, valid: (value: unknown) => boolean): HistoryEntry[] {
  try {
    const entries: unknown = JSON.parse(storage.getItem(historyKey) ?? '[]');
    if (!Array.isArray(entries)) return [];
    const seen = new Set<string>();
    return entries.filter(entry => {
      if (!entry || !valid(entry.url) || typeof entry.title !== 'string' ||
          !Number.isFinite(entry.visitedAt) || Math.abs(entry.visitedAt) > 8.64e15 ||
          seen.has(entry.url)) return false;
      seen.add(entry.url);
      return true;
    }).slice(0, limit);
  } catch {
    return [];
  }
}

export function addVisit(entries: HistoryEntry[], entry: HistoryEntry): HistoryEntry[] {
  const previous = entries.find(item => item.url === entry.url);
  const title = entry.title || previous?.title || new URL(entry.url).hostname;
  return [{...entry, title}, ...entries.filter(item => item.url !== entry.url)].slice(0, limit);
}

export function searchTerm(address: string): string {
  const url = new URL(address);
  const host = url.hostname.replace(/^www\./, '');
  if ((host === 'duckduckgo.com' && url.pathname === '/') ||
      (['google.com', 'bing.com'].includes(host) && url.pathname === '/search')) {
    return url.searchParams.get('q')?.trim() ?? '';
  }
  return '';
}
