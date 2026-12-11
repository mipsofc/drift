export type HistoryEntry = { url: string; title: string; visitedAt: number };
export type HistoryGroup = { label: string; key: string; entries: HistoryEntry[] };
export const historyKey = 'drift-history-v1';
const limit = 1000;

export function canonicalHistoryUrl(url: string): string {
  try {
    return new URL(url).href;
  } catch {
    return url;
  }
}

function hostnameOf(url: string): string {
  try {
    return new URL(url).hostname;
  } catch {
    return url;
  }
}

export function readHistory(storage: Storage, valid: (value: unknown) => boolean): HistoryEntry[] {
  try {
    const entries: unknown = JSON.parse(storage.getItem(historyKey) ?? '[]');
    if (!Array.isArray(entries)) return [];
    const seen = new Set<string>();
    return entries.filter(entry => {
      if (!entry || !valid(entry.url) || typeof entry.title !== 'string' ||
          !Number.isFinite(entry.visitedAt) || Math.abs(entry.visitedAt) > 8.64e15) return false;
      const key = canonicalHistoryUrl(entry.url);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    }).slice(0, limit);
  } catch {
    return [];
  }
}

export function addVisit(entries: HistoryEntry[], entry: HistoryEntry): HistoryEntry[] {
  const url = canonicalHistoryUrl(entry.url);
  const previous = entries.find(item => canonicalHistoryUrl(item.url) === url);
  const title = entry.title || previous?.title || hostnameOf(url);
  return [{...entry, url, title}, ...entries.filter(item => canonicalHistoryUrl(item.url) !== url)].slice(0, limit);
}

export function updateHistoryTitle(entries: HistoryEntry[], url: string, title: string): HistoryEntry[] {
  if (!title) return entries;
  const key = canonicalHistoryUrl(url);
  const index = entries.findIndex(item => canonicalHistoryUrl(item.url) === key);
  if (index < 0 || entries[index].title === title) return entries;
  return entries.map((item, i) => i === index ? {...item, title} : item);
}

export function renameVisit(entries: HistoryEntry[], previousUrl: string, entry: HistoryEntry): HistoryEntry[] {
  const previousKey = canonicalHistoryUrl(previousUrl);
  const url = canonicalHistoryUrl(entry.url);
  const index = entries.findIndex(item => canonicalHistoryUrl(item.url) === previousKey);
  if (index < 0) return entries;
  const previous = entries[index];
  const target = entries.find(item => canonicalHistoryUrl(item.url) === url);
  const title = entry.title || target?.title || previous.title || hostnameOf(url);
  const renamed = {...entry, url, title, visitedAt: previous.visitedAt};
  return entries
    .map((item, i) => i === index ? renamed : item)
    .filter((item, i) => i === index || canonicalHistoryUrl(item.url) !== url);
}

export function removeHistoryEntry(entries: HistoryEntry[], url: string): HistoryEntry[] {
  const key = canonicalHistoryUrl(url);
  return entries.filter(item => canonicalHistoryUrl(item.url) !== key);
}

export function filterHistoryEntries(entries: HistoryEntry[], query: string): HistoryEntry[] {
  const q = query.trim().toLowerCase();
  if (!q) return entries;
  return entries.filter(entry =>
    entry.title.toLowerCase().includes(q) || entry.url.toLowerCase().includes(q));
}

function dayKey(date: Date): string {
  return `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;
}

export function groupHistoryEntries(entries: HistoryEntry[], now = Date.now()): HistoryGroup[] {
  const today = new Date(now);
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  const todayKey = dayKey(today);
  const yesterdayKey = dayKey(yesterday);
  const fullDate = new Intl.DateTimeFormat(undefined, {month: 'short', day: 'numeric', year: 'numeric'});
  const groups = new Map<string, HistoryGroup>();
  for (const entry of [...entries].sort((a, b) => b.visitedAt - a.visitedAt)) {
    const key = dayKey(new Date(entry.visitedAt));
    let group = groups.get(key);
    if (!group) {
      const label = key === todayKey ? 'Today' : key === yesterdayKey ? 'Yesterday' : fullDate.format(entry.visitedAt);
      group = {label, key, entries: []};
      groups.set(key, group);
    }
    group.entries.push(entry);
  }
  return [...groups.values()];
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
