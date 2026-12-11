(() => {
  const out = document.getElementById('result');
  const describe = tabs => (tabs || []).map(tab => ({
    id: tab.id, windowId: tab.windowId, active: tab.active, url: tab.url, title: tab.title
  }));
  const report = value => { out.textContent = JSON.stringify(value); };
  try {
    if (!window.chrome?.tabs?.query) {
      report({ error: 'chrome.tabs.query is not available', hasChrome: !!window.chrome, hasTabs: !!window.chrome?.tabs });
      return;
    }
    const active = chrome.tabs.query({ active: true, currentWindow: true }, tabs => {
      const first = {
        kind: 'active-currentWindow-callback',
        lastError: chrome.runtime?.lastError?.message || null,
        tabs: describe(tabs)
      };
      let allPromise = null;
      try {
        allPromise = chrome.tabs.query({}, all => {
          report({ ...first, allTabs: describe(all), allLastError: chrome.runtime?.lastError?.message || null });
        });
        if (allPromise && typeof allPromise.then === 'function') {
          allPromise.catch(error => report({ ...first, allError: String(error) }));
        }
      } catch (error) {
        report({ ...first, allError: String(error) });
      }
    });
    if (active && typeof active.then === 'function') {
      active.then(tabs => {
        if (out.textContent === 'pending') report({ kind: 'active-currentWindow-promise', tabs: describe(tabs) });
      }).catch(error => report({ kind: 'active-currentWindow-promise', error: String(error) }));
    }
  } catch (error) {
    report({ error: String(error) });
  }
})();
