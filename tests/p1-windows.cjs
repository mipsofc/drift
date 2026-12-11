const http = require('node:http');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
const sockets = [];
let app;
const profileRoot = path.join(process.env.LOCALAPPDATA || path.join(require('node:os').homedir(), 'AppData', 'Local'), 'com.mips.drift');
const portFiles = {
  shell: path.join(profileRoot, 'EBWebView', 'DevToolsActivePort'),
  profile: path.join(profileRoot, 'browsing-profile', 'EBWebView', 'DevToolsActivePort')
};
const TITLES = { '/a': 'Alpha', '/b': 'Beta', '/c': 'Gamma' };
const server = http.createServer((req, res) => {
  const pathname = new URL(req.url, 'http://x').pathname;
  res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
  const title = TITLES[pathname] || 'P1 Page';
  res.end(`<!doctype html><title>${title}</title>`
    + '<p>NeedleWord one and NeedleWord two and NeedleWord three.</p>'
    + '<a id="mail" href="mailto:someone@example.com">Mail link</a>');
});

async function until(fn, label, timeoutMs = 30000) {
  const deadline = Date.now() + timeoutMs;
  let why;
  while (Date.now() < deadline) {
    try { const result = await fn(); if (result) return result; }
    catch (e) { why = e; }
    await delay(200);
  }
  throw Error(label + (why ? ': ' + why.message : ''));
}
async function listAt(file) {
  let port;
  try { port = Number(fs.readFileSync(file, 'utf8').split(/\r?\n/)[0]); } catch { return null; }
  if (!port) return null;
  const response = await fetch('http://127.0.0.1:' + port + '/json/list', { signal: AbortSignal.timeout(1000) });
  return response.json();
}
async function connect(target) {
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  sockets.push(socket);
  await Promise.race([new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, { once: true });
    socket.addEventListener('error', reject, { once: true });
  }), delay(3000).then(() => { throw Error('CDP connect timeout'); })]);
  let next = 0;
  const call = (method, params) => new Promise((resolve, reject) => {
    const id = ++next;
    const stop = () => socket.removeEventListener('message', receive);
    const timer = setTimeout(() => { stop(); reject(Error(method + ' timeout')); }, 8000);
    function receive(e) {
      const m = JSON.parse(e.data);
      if (m.id !== id) return;
      clearTimeout(timer); stop();
      if (m.error || m.result?.exceptionDetails) reject(Error(JSON.stringify(m.error || m.result.exceptionDetails)));
      else resolve(m.result);
    }
    socket.addEventListener('message', receive);
    try { socket.send(JSON.stringify({ id, method, params })); }
    catch (e) { clearTimeout(timer); stop(); reject(e); }
  });
  return {
    call,
    run: async (fn, ...args) => (await call('Runtime.evaluate', {
      expression: '(' + fn + ')(...' + JSON.stringify(args) + ')',
      returnByValue: true, awaitPromise: true, userGesture: true
    })).result.value,
    evaluate: async (expression) => (await call('Runtime.evaluate', {
      expression, returnByValue: true, awaitPromise: true, userGesture: true
    })).result.value
  };
}
function listen(srv) { return new Promise((resolve, reject) => srv.once('error', reject).listen(0, '127.0.0.1', () => resolve('http://127.0.0.1:' + srv.address().port))); }

async function main() {
  assert(process.argv[2], 'Pass the path to a development Drift executable');
  const exe = path.resolve(process.argv[2]);
  const address = await listen(server);
  for (const file of Object.values(portFiles)) { try { fs.unlinkSync(file); } catch {} }
  app = spawn(exe, [], { stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true, env: { ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --remote-debugging-address=127.0.0.1' } });
  app.stderr.on('data', d => { if (process.env.QA_DEBUG) process.stderr.write('APP: ' + d); });
  const targetIn = (browser, fn, label, timeoutMs) =>
    until(async () => (await listAt(portFiles[browser]))?.find(x => x.type === 'page' && fn(x)), label, timeoutMs);
  const shell = await connect(await targetIn('shell', x => x.url.includes('tauri.localhost'), 'Missing Drift shell'));
  await until(() => shell.run(() => !!document.querySelector('.setup .primary') || !!document.querySelector('.address input')), 'Missing shell UI');
  await shell.run(() => document.querySelector('.setup .primary')?.click());
  // Drop tabs left over from previous failed runs of this harness (via UI,
  // since the shell rewrites its session on pagehide).
  for (let guard = 0; guard < 16; guard++) {
    const leftover = await shell.run(() => [...document.querySelectorAll('.tab')].find(x => /Alpha|Beta|Gamma|127\.0\.0\.1/.test(x.querySelector('.tab-title')?.textContent || ''))?.getAttribute('data-tab') || null);
    if (!leftover) break;
    const leftoverTitle = await shell.run(id => document.querySelector(`.tab[data-tab="${id}"] .tab-title`)?.textContent || '', leftover);
    await shell.run(t => {
      const btn = [...document.querySelectorAll('.tab-title')].find(x => x.textContent.includes(t));
      const r = btn.getBoundingClientRect();
      btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 12, clientY: r.y + 12 }));
    }, leftoverTitle.trim().slice(0, 24));
    await delay(400);
    const hasUnpin = await shell.run(() => [...document.querySelectorAll('.tab-menu button')].some(b => b.textContent.trim() === 'Unpin tab'));
    if (hasUnpin) {
      await shell.run(() => [...document.querySelectorAll('.tab-menu button')].find(b => b.textContent.trim() === 'Unpin tab')?.click());
      await delay(300);
    } else {
      await shell.evaluate(`window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))`);
      await delay(250);
    }
    await shell.run(id => document.querySelector(`.tab[data-tab="${id}"] .close`)?.click(), leftover);
    await delay(300);
  }
  // Force the side layout (tab search lives in the side rail head).
  await shell.run(() => document.querySelector('button[aria-label="Open profile settings"]')?.click());
  await until(() => shell.run(() => [...document.querySelectorAll('.pref-nav button')].some(b => b.textContent.trim() === 'Appearance')), 'Settings nav missing');
  await shell.run(() => [...document.querySelectorAll('.pref-nav button')].find(b => b.textContent.trim() === 'Appearance')?.click());
  await shell.run(() => [...document.querySelectorAll('.segments button')].find(b => b.textContent.trim() === 'Side')?.click());
  await shell.run(() => document.querySelector('.pref-close')?.click());
  await delay(400);
  const invoke = (command, args = {}) => shell.evaluate(
    `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  const go = async url => {
    await until(() => shell.run(() => !!document.querySelector('.address input')), 'Missing address bar');
    await shell.run(value => {
      const el = document.querySelector('.address input');
      el.value = value;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.form.requestSubmit();
    }, url);
    const page = await connect(await targetIn('profile', x => x.url === url, 'Page did not load: ' + url, 25000));
    return page;
  };
  const tabByTitle = title => shell.run(t => {
    const el = [...document.querySelectorAll('.tab')].find(x => x.querySelector('.tab-title')?.textContent.includes(t));
    return el ? el.getAttribute('data-tab') : null;
  }, title);
  const openTabMenuFor = async title => {
    await shell.run(t => {
      const btn = [...document.querySelectorAll('.tab-title')].find(x => x.textContent.includes(t));
      const r = btn.getBoundingClientRect();
      btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 12, clientY: r.y + 12 }));
    }, title);
    await until(() => shell.run(() => !!document.querySelector('.tab-menu')), 'Tab menu did not open', 8000);
  };
  const clickMenu = label => shell.run(l => {
    [...document.querySelectorAll('.tab-menu button')].find(b => b.textContent.trim() === l)?.click();
  }, label);
  const closeCreatedTab = title => shell.run(t => {
    const el = [...document.querySelectorAll('.tab')].find(x => x.querySelector('.tab-title')?.textContent.includes(t));
    el?.querySelector('.close')?.click();
  }, title);

  // HTTPS indicator (best-effort: needs internet for example.com).
  try {
    await go('https://example.com/');
    await delay(800);
    constlock: {
      const label = await shell.run(() => document.querySelector('.address svg[aria-label="Secure connection"]')?.getAttribute('aria-label') || null);
      console.log('HTTPS_INDICATOR=' + label);
      assert.equal(label, 'Secure connection');
    }
  } catch (e) {
    console.log('HTTPS_INDICATOR_UNVERIFIED=' + e.message);
  }

  // Create three owned tabs at the end of the strip.
  let page = await go(address + '/a');
  await until(() => tabByTitle('Alpha'), 'Alpha tab missing');
  for (const [route, title] of [['/b', 'Beta'], ['/c', 'Gamma']]) {
    await shell.run(() => document.querySelector('button[aria-label="New tab"]')?.click());
    await delay(300);
    await go(address + route);
    await until(() => tabByTitle(title), title + ' tab missing');
  }
  const orderOf = titles => shell.run(ts => [...document.querySelectorAll('.tab')].map(x => x.querySelector('.tab-title')?.textContent || '').filter(t => ts.some(x => t.includes(x))), titles);
  console.log('ORDER_BEFORE=' + JSON.stringify(await orderOf(['Alpha', 'Beta', 'Gamma'])));

  // Pin Alpha via its tab menu (cleanup: unpin at the end of this block).
  await openTabMenuFor('Alpha');
  await clickMenu('Pin tab');
  await delay(500);
  const pinnedState = await shell.run(() => {
    const session = JSON.parse(localStorage.getItem('drift-session-v1') || '{}');
    return session.tabs?.filter(t => t.pinned)?.map(t => t.title) || [];
  });
  console.log('PINNED_IN_SESSION=' + JSON.stringify(pinnedState));
  assert.ok(pinnedState.some(t => t.includes('Alpha')), 'pinned state persisted in session');
  assert.ok(await shell.run(() => !!document.querySelector('.tab.pinned')), 'pinned tab rendered in pinned segment');

  // Duplicate Alpha, then close the duplicate again.
  await openTabMenuFor('Alpha');
  await clickMenu('Duplicate tab');
  const alphaCount = await until(async () => {
    const n = await shell.run(() => [...document.querySelectorAll('.tab')].filter(x => x.querySelector('.tab-title')?.textContent.includes('Alpha')).length);
    return n >= 2 ? n : null;
  }, 'Duplicate tab did not appear', 10000);
  console.log('ALPHA_TABS_AFTER_DUPLICATE=' + alphaCount);
  assert.ok(alphaCount >= 2, 'duplicate created a second Alpha tab');
  // Close the duplicate (second Alpha in DOM order): unpin it first, then close.
  await shell.run(() => {
    const els = [...document.querySelectorAll('.tab')].filter(x => x.querySelector('.tab-title')?.textContent.includes('Alpha'));
    const dup = els[1] || els[0];
    const btn = dup.querySelector('.tab-title');
    const r = btn.getBoundingClientRect();
    btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 12, clientY: r.y + 12 }));
  });
  await until(() => shell.run(() => !!document.querySelector('.tab-menu')), 'Duplicate tab menu did not open', 8000);
  await clickMenu('Unpin tab');
  await delay(300);
  await shell.run(() => {
    const els = [...document.querySelectorAll('.tab')].filter(x => x.querySelector('.tab-title')?.textContent.includes('Alpha'));
    const dup = els.find(x => !x.classList.contains('pinned')) || els[1] || els[0];
    dup?.querySelector('.close')?.click();
  });
  await delay(400);

  // Drag Gamma before Beta via synthetic HTML5 drag events.
  await shell.run(() => {
    const tabs = [...document.querySelectorAll('.tab')];
    const gamma = tabs.find(x => x.querySelector('.tab-title')?.textContent.includes('Gamma'));
    const beta = tabs.find(x => x.querySelector('.tab-title')?.textContent.includes('Beta'));
    const dt = { setData() {}, effectAllowed: '' };
    const fire = (el, type, x, y) => {
      const ev = new DragEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y });
      Object.defineProperty(ev, 'dataTransfer', { value: dt });
      el.dispatchEvent(ev);
    };
    fire(gamma, 'dragstart', 0, 0);
    const r = beta.getBoundingClientRect();
    fire(beta, 'dragover', r.x + 5, r.y + 2);
    fire(beta, 'drop', r.x + 5, r.y + 2);
    fire(gamma, 'dragend', 0, 0);
  });
  await delay(500);
  const orderAfter = await orderOf(['Alpha', 'Beta', 'Gamma']);
  console.log('ORDER_AFTER_DRAG=' + JSON.stringify(orderAfter));
  assert.ok(orderAfter.indexOf(orderAfter.find(t => t.includes('Gamma'))) < orderAfter.indexOf(orderAfter.find(t => t.includes('Beta'))), 'Gamma moved before Beta');

  // Tab search: filter to Gamma and jump to it.
  await shell.run(() => [...document.querySelectorAll('.tab')].find(x => x.querySelector('.tab-title')?.textContent.includes('Alpha'))?.querySelector('.tab-title')?.click());
  await shell.run(() => document.querySelector('button[aria-label="Search tabs"]')?.click());
  await until(() => shell.run(() => !!document.querySelector('.tab-search input')), 'Tab search did not open');
  await shell.run(() => {
    const el = document.querySelector('.tab-search input');
    el.focus(); el.value = 'Gamma'; el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await delay(300);
  await shell.run(() => [...document.querySelectorAll('.tab-search-item')].find(b => b.textContent.includes('Gamma'))?.click());
  await delay(400);
  const activeTitle = await shell.run(() => document.querySelector('.tab.active .tab-title')?.textContent || '');
  console.log('TAB_SEARCH_ACTIVE=' + activeTitle);
  assert.ok(activeTitle.includes('Gamma'), 'tab search jumped to Gamma');

  // Find in page on the Gamma tab (serves the same fixture text).
  await shell.evaluate(`window.dispatchEvent(new CustomEvent('drift-shortcut',{detail:'find'}))`);
  await until(() => shell.run(() => !!document.querySelector('.find-bar input')), 'Find bar did not open');
  await shell.run(() => {
    const el = document.querySelector('.find-bar input');
    el.focus(); el.value = 'NeedleWord'; el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  const findCountText = await until(() => shell.run(() => document.querySelector('.find-count')?.textContent || null)
    .then(t => t && /\d+\/\d+/.test(t) && !t.startsWith('0/') ? t : null), 'Find count did not appear', 10000);
  console.log('FIND_COUNT=' + findCountText);
  await shell.run(() => document.querySelector('.find-bar button[aria-label="Close find"]')?.click());
  await delay(300);
  assert.ok(!(await shell.run(() => !!document.querySelector('.find-bar'))), 'find bar closed');

  // External protocol: trusted CDP click on the mailto link prompts; Cancel dismisses.
  page = await connect(await targetIn('profile', x => x.url === address + '/c', 'Gamma page target missing'));
  const linkRect = await page.run(() => { const r = document.querySelector('#mail').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; });
  await page.call('Input.dispatchMouseEvent', { type: 'mousePressed', x: linkRect.x, y: linkRect.y, button: 'left', clickCount: 1 });
  await page.call('Input.dispatchMouseEvent', { type: 'mouseReleased', x: linkRect.x, y: linkRect.y, button: 'left', clickCount: 1 });
  const extText = await until(() => shell.run(() => document.querySelector('.ext-prompt')?.textContent || null), 'External protocol prompt did not appear', 10000);
  console.log('EXT_PROMPT=' + extText.replace(/\s+/g, ' '));
  assert.ok(extText.includes('Open mailto to continue?'));
  await shell.run(() => [...document.querySelectorAll('.ext-prompt button')].find(b => b.textContent === 'Cancel')?.click());
  await delay(400);
  assert.ok(!(await shell.run(() => !!document.querySelector('.ext-prompt'))), 'external prompt dismissed');

  // Crash handling: try a real renderer crash, fall back to synthetic event.
  let nativeCrash = false;
  try {
    await page.call('Page.navigate', { url: 'chrome://crash' }).catch(() => {});
    await until(() => shell.run(() => !!document.querySelector('.crash-empty')), 'crash overlay', 6000);
    nativeCrash = true;
  } catch {}
  console.log('CRASH_NATIVE=' + nativeCrash);
  if (!nativeCrash) {
    const currentId = await shell.run(() => JSON.parse(localStorage.getItem('drift-session-v1') || '{}').current);
    await shell.evaluate(`window.dispatchEvent(new CustomEvent('drift-tab-crashed',{detail:{tabId:${currentId},kind:0}}))`);
    await until(() => shell.run(() => !!document.querySelector('.crash-empty')), 'Crash overlay did not appear (synthetic)', 8000);
  }
  assert.ok((await shell.run(() => document.querySelector('.crash-empty')?.textContent || '')).includes('This tab crashed'));
  await shell.run(() => [...document.querySelectorAll('.crash-empty button')].find(b => b.textContent === 'Reload')?.click());
  await until(() => shell.run(() => !document.querySelector('.crash-empty')), 'Crash overlay did not clear after Reload', 15000);
  console.log('CRASH_RELOADED=true');

  // Cleanup owned tabs (Alpha pinned: unpin first, then close Alpha/Beta/Gamma).
  await openTabMenuFor('Alpha');
  await clickMenu('Unpin tab');
  await delay(400);
  for (const title of ['Alpha', 'Beta', 'Gamma']) {
    await closeCreatedTab(title);
    await delay(300);
  }
  await shell.run(() => document.querySelector('.wordmark')?.click()).catch(() => {});
  await delay(700);
  console.log('Passed P1 harness: pin/duplicate/drag/tab-search/find/external-protocol/crash (native=' + nativeCrash + ').');
}
main().catch(e => { console.error(e); process.exitCode = 1; }).finally(() => { sockets.forEach(s => s.close()); if (app) app.kill(); server.close(); });
