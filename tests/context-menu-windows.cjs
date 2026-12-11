const http = require('node:http');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
const sockets = [];
let app;
// See extension-popup-windows.cjs for why ports are discovered from files.
const profileRoot = path.join(process.env.LOCALAPPDATA || path.join(require('node:os').homedir(), 'AppData', 'Local'), 'com.mips.drift');
const portFiles = {
  shell: path.join(profileRoot, 'EBWebView', 'DevToolsActivePort'),
  profile: path.join(profileRoot, 'browsing-profile', 'EBWebView', 'DevToolsActivePort')
};
const PNG_1PX = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8Xw8AAwMCAO+ip1sAAAAASUVORK5CYII=', 'base64');
const server = http.createServer((req, res) => {
  const pathname = new URL(req.url, 'http://x').pathname;
  if (pathname === '/img.png') {
    res.writeHead(200, { 'Content-Type': 'image/png', 'Content-Length': PNG_1PX.length });
    return res.end(PNG_1PX);
  }
  if (pathname === '/slow') {
    console.log('REQ /slow at', Date.now());
    return setTimeout(() => {
      console.log('RESP /slow at', Date.now());
      res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
      res.end('<!doctype html><title>Slow Page</title><p>slow</p>');
    }, 2500);
  }
  res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
  res.end(`<!doctype html><title>Menu Page</title>
    <a id="link" href="/target">A link</a>
    <img id="img" src="/img.png" alt="dot">
    <p id="text">Selectable paragraph text</p>
    <input id="field" value="hello field">`);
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
  await until(() => shell.run(() => !!document.querySelector('.address input')), 'Missing address bar');
  await shell.run(value => {
    const el = document.querySelector('.address input');
    el.value = value;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.form.requestSubmit();
  }, address + '/menu');
  let page = await connect(await targetIn('profile', x => x.url === address + '/menu', 'Menu page did not load', 20000));
  await until(() => page.run(() => !!document.querySelector('#link')), 'Menu fixture missing');
  const rightClick = (selector, setup) => page.run((sel, code) => {
    const el = document.querySelector(sel);
    if (code) new Function(code)();
    el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 70 }));
  }, selector, setup || '');
  const menuItems = () => page.run(() => [...document.querySelectorAll('#drift-context-menu button')].map(b => b.textContent.trim()));

  // Link target.
  await page.run(() => { window.__marker = 42; });
  await rightClick('#link');
  let items = await until(async () => {
    const list = await menuItems();
    return list.length ? list : null;
  }, 'Page context menu did not open');
  console.log('LINK_MENU=' + JSON.stringify(items));
  assert.ok(items.some(t => t.startsWith('Open link in new tab')));
  assert.ok(items.some(t => t.startsWith('Copy link address')));
  assert.ok(items.some(t => t.startsWith('Save page as')));
  assert.ok(items.some(t => t.startsWith('Print')));
  // Refresh reloads the page (marker cleared) and the menu closes.
  await page.run(() => [...document.querySelectorAll('#drift-context-menu button')].find(b => b.textContent.startsWith('Refresh'))?.click());
  await until(async () => {
    const found = (await listAt(portFiles.profile))?.find(x => x.type === 'page' && x.url === address + '/menu');
    if (!found) return null;
    const fresh = await connect(found);
    const marker = await fresh.run(() => window.__marker);
    const menuGone = await fresh.run(() => !document.querySelector('#drift-context-menu'));
    return marker === undefined && menuGone ? fresh : null;
  }, 'Refresh from the custom menu did not reload the page');
  page = await connect(await targetIn('profile', x => x.url === address + '/menu', 'Menu page target missing after reload'));
  await until(() => page.run(() => !!document.querySelector('#link')), 'Menu fixture missing after reload');

  // Image target.
  await rightClick('#img');
  items = await until(async () => { const list = await menuItems(); return list.length ? list : null; }, 'Image menu did not open');
  console.log('IMAGE_MENU=' + JSON.stringify(items));
  assert.ok(items.some(t => t.startsWith('Open image in new tab')));
  await page.run(() => document.querySelector('#drift-context-menu button')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
  await until(() => page.run(() => !document.querySelector('#drift-context-menu')), 'Escape did not close the page menu');

  // Text selection.
  await rightClick('#text', `const p=document.querySelector('#text');const r=document.createRange();r.selectNodeContents(p);const s=getSelection();s.removeAllRanges();s.addRange(r);`);
  items = await until(async () => { const list = await menuItems(); return list.length ? list : null; }, 'Selection menu did not open');
  console.log('SELECTION_MENU=' + JSON.stringify(items));
  assert.ok(items.some(t => t === 'Copy'));
  await page.run(() => window.getSelection()?.removeAllRanges());

  // Editable field.
  await rightClick('#field', `const f=document.querySelector('#field');f.focus();f.setSelectionRange(0,5);`);
  items = await until(async () => { const list = await menuItems(); return list.length ? list : null; }, 'Field menu did not open');
  console.log('FIELD_MENU=' + JSON.stringify(items));
  assert.ok(items.some(t => t === 'Cut') && items.some(t => t === 'Paste') && items.some(t => t === 'Select all'));
  await page.run(() => document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
  await until(() => page.run(() => !document.querySelector('#drift-context-menu')), 'Outside pointerdown did not close the page menu');

  // A slow page shows the loading line under its tab, then clears it.
  await shell.evaluate(`window.__loadEvents=[];window.__sawLoadingClass=false;window.addEventListener('drift-page-loading',e=>window.__loadEvents.push({at:Date.now(),...e.detail}));setInterval(()=>{if(document.querySelector('.tab.loading'))window.__sawLoadingClass=true},40)`);
  await shell.run(value => {
    const el = document.querySelector('.address input');
    el.value = value;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.form.requestSubmit();
  }, address + '/slow');
  const sawLoading = await until(() => shell.run(() => !!document.querySelector('.tab.loading .tab-loading')), 'Loading line never appeared', 4000)
    .then(() => true).catch(() => false);
  console.log('SAW_LOADING_LINE=' + sawLoading);
  const loadEvents = await shell.evaluate(`window.__loadEvents`);
  console.log('LOAD_EVENTS=' + JSON.stringify(loadEvents));
  const intervalSaw = await shell.evaluate(`window.__sawLoadingClass`);
  console.log('SAW_LOADING_CLASS_INTERVAL=' + intervalSaw);
  assert.ok(sawLoading || intervalSaw, 'loading line appeared under the loading tab');
  await targetIn('profile', x => x.url === address + '/slow', 'Slow page did not load', 15000);
  await until(() => shell.run(() => !document.querySelector('.tab.loading')), 'Loading line did not clear after load', 10000);

  // Drift chrome (main webview) gets the same styled menu.
  await shell.run(() => {
    const el = document.querySelector('.tab-zone');
    el?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 120 }));
  });
  const chromeItems = await until(() => shell.run(() =>
    [...document.querySelectorAll('.chrome-context-menu button')].map(b => b.textContent.trim())), 'Chrome context menu did not open');
  console.log('CHROME_MENU=' + JSON.stringify(chromeItems));
  assert.ok(chromeItems.some(t => t.startsWith('Back')));
  assert.ok(chromeItems.some(t => t.startsWith('Refresh')));
  assert.ok(chromeItems.some(t => t.startsWith('Print')));
  await shell.run(() => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
  await until(() => shell.run(() => !document.querySelector('.chrome-context-menu')), 'Escape did not close the chrome menu');

  await shell.run(() => document.querySelector('.wordmark')?.click()).catch(() => {});
  await delay(700);
  console.log('Passed Windows styled context menus: page link/image/selection/field, refresh action, chrome menu.');
}
function listen(srv) { return new Promise((resolve, reject) => srv.once('error', reject).listen(0, '127.0.0.1', () => resolve('http://127.0.0.1:' + srv.address().port))); }
main().catch(e => { console.error(e); process.exitCode = 1; }).finally(() => { sockets.forEach(s => s.close()); if (app) app.kill(); server.close(); });
