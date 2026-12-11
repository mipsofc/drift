(() => {
  // WebView2 has no tab association for extension popups: chrome.tabs.query
  // sees the popup webview itself as the active tab. Drift knows which tab
  // the popup was opened from, so answer tabs queries from that snapshot
  // (window.__driftExtensionTabs, injected by Rust at popup creation).
  // Supports both MV2 callback and MV3 promise styles.
  if (window.__driftTabsShimInstalled) {
    window.__driftTabsCurrent = window.__driftExtensionTabs || window.__driftTabsCurrent;
    return;
  }

  const matchPattern = (pattern, url) => {
    if (typeof pattern !== "string" || !url) return false;
    try {
      const match = pattern.match(/^(\*|https?|file):\/\/([^/]+)(\/.*)?$/);
      if (match) {
        const parsed = new URL(url);
        if (match[1] !== "*" && parsed.protocol !== match[1] + ":") return false;
        const hostPattern = match[2];
        const host = parsed.hostname;
        const hostOk = hostPattern === "*"
          || host === hostPattern
          || (hostPattern.startsWith("*.") && (host === hostPattern.slice(2) || host.endsWith(hostPattern.slice(1))));
        if (!hostOk) return false;
        const pathPattern = match[3] || "/*";
        const regex = new RegExp("^" + pathPattern.replace(/[.*+?^${}()|[\]\\]/g, "\\$&").replace(/\\\*/g, ".*") + "$");
        return regex.test(parsed.pathname + (parsed.search || ""));
      }
      if (pattern.includes("*")) {
        const regex = new RegExp("^" + pattern.replace(/[.*+?^${}()|[\]\\]/g, "\\$&").replace(/\\\*/g, ".*") + "$");
        return regex.test(url);
      }
    } catch { /* fall through to exact match */ }
    return url === pattern;
  };

  const matches = (tab, query) => {
    if (!query || typeof query !== "object") return true;
    const data = window.__driftTabsCurrent;
    if (query.active !== undefined && tab.active !== query.active) return false;
    if (query.currentWindow && data && tab.windowId !== data.windowId) return false;
    if (query.windowId !== undefined && tab.windowId !== query.windowId) return false;
    if (query.index !== undefined && tab.index !== query.index) return false;
    if (query.pinned !== undefined && tab.pinned !== query.pinned) return false;
    if (query.discarded !== undefined && tab.discarded !== query.discarded) return false;
    if (query.audible !== undefined && tab.audible !== query.audible) return false;
    if (query.muted !== undefined && tab.muted !== query.muted) return false;
    if (query.highlighted !== undefined && tab.highlighted !== query.highlighted) return false;
    if (query.title !== undefined && !(tab.title || "").includes(query.title)) return false;
    if (query.status !== undefined && tab.status !== query.status) return false;
    if (query.url !== undefined) {
      const patterns = Array.isArray(query.url) ? query.url : [query.url];
      if (!patterns.some(pattern => matchPattern(pattern, tab.url))) return false;
    }
    return true;
  };

  const clone = tab => JSON.parse(JSON.stringify(tab));

  const install = () => {
    const data = window.__driftExtensionTabs;
    if (!data || !Array.isArray(data.tabs)) return false;
    window.__driftTabsCurrent = data;
    const chromeApi = window.chrome;
    if (!chromeApi?.tabs?.query || chromeApi.tabs.query.__driftWrapped) return !!chromeApi?.tabs?.query;
    const originalQuery = chromeApi.tabs.query;

    chromeApi.tabs.query = function (queryInfo, ...rest) {
      const current = window.__driftTabsCurrent;
      const results = (current?.tabs || []).filter(tab => matches(tab, queryInfo)).map(clone);
      const callback = rest.find(arg => typeof arg === "function");
      if (callback) {
        callback(results);
        return undefined;
      }
      return Promise.resolve(results);
    };
    chromeApi.tabs.query.__driftWrapped = true;
    chromeApi.tabs.query.__driftOriginal = originalQuery;

    if (!chromeApi.tabs.getCurrent) {
      chromeApi.tabs.getCurrent = function (...rest) {
        const current = window.__driftTabsCurrent;
        const tab = (current?.tabs || []).find(candidate => candidate.active);
        const callback = rest.find(arg => typeof arg === "function");
        if (callback) {
          callback(tab ? clone(tab) : undefined);
          return undefined;
        }
        return Promise.resolve(tab ? clone(tab) : undefined);
      };
    }

    const originalGet = chromeApi.tabs.get;
    if (!originalGet?.__driftWrapped) {
      chromeApi.tabs.get = function (tabId, ...rest) {
        const current = window.__driftTabsCurrent;
        const tab = (current?.tabs || []).find(candidate => candidate.id === tabId);
        if (!tab && originalGet) return originalGet.apply(this, arguments);
        const callback = rest.find(arg => typeof arg === "function");
        if (tab) {
          if (callback) {
            callback(clone(tab));
            return undefined;
          }
          return Promise.resolve(clone(tab));
        }
        const error = { message: `No tab with id: ${tabId}` };
        if (callback) {
          if (chromeApi.runtime) chromeApi.runtime.lastError = error;
          try { callback(undefined); } finally {
            if (chromeApi.runtime) chromeApi.runtime.lastError = null;
          }
          return undefined;
        }
        return Promise.reject(new Error(error.message));
      };
      chromeApi.tabs.get.__driftWrapped = true;
    }

    if (chromeApi.windows && !chromeApi.windows.getCurrent?.__driftWrapped) {
      const originalGetCurrent = chromeApi.windows.getCurrent;
      chromeApi.windows.getCurrent = function (...rest) {
        const current = window.__driftTabsCurrent;
        if (!current) return originalGetCurrent?.apply(this, rest);
        const win = { id: current.windowId, focused: true, type: "normal", incognito: false, alwaysOnTop: false };
        const callback = rest.find(arg => typeof arg === "function");
        if (callback) {
          callback(win);
          return undefined;
        }
        return Promise.resolve(win);
      };
      chromeApi.windows.getCurrent.__driftWrapped = true;
    }
    return true;
  };

  Object.defineProperty(window, "__driftTabsShimInstalled", { value: true });
  window.__driftReinstallTabsShim = install;
  if (!install()) {
    // chrome.* may not be injected yet when this runs; retry briefly.
    let attempts = 0;
    const timer = setInterval(() => {
      attempts += 1;
      if (install() || attempts > 200) clearInterval(timer);
    }, 10);
  }
})();
