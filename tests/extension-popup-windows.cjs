const http = require('node:http');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
const sockets = [];
let app;
const fixture = path.resolve(__dirname, 'fixtures', 'drift-popup-test-extension');
// Drift's shell webview and its browsing-profile webviews (pages, extension
// host, popups) are separate WebView2 browsers. With
// --remote-debugging-port=0 each publishes its own port in a
// DevToolsActivePort file inside its user-data folder, which is how the
// harness finds both. (Do not set WEBVIEW2_USER_DATA_FOLDER: the runtime
// honors it over every webview's data directory, and creating a second
// environment for the forced folder fails with 0x8007139F.)
const profileRoot = path.join(process.env.LOCALAPPDATA || path.join(require('node:os').homedir(), 'AppData', 'Local'), 'com.mips.drift');
const portFiles = {
  shell: path.join(profileRoot, 'EBWebView', 'DevToolsActivePort'),
  profile: path.join(profileRoot, 'browsing-profile', 'EBWebView', 'DevToolsActivePort')
};
const server = http.createServer((req, res) => {
  res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
  res.end('<!doctype html><title>User Page</title><h1>User page for popup test</h1>');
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
    const timer = setTimeout(() => { stop(); reject(Error(method + ' timeout')); }, 5000);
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
    DRIFT_TEST_EXTENSION: fixture,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --remote-debugging-address=127.0.0.1' } });
  app.stderr.on('data', d => { if (process.env.QA_DEBUG) process.stderr.write('APP: ' + d); });
  const targetIn = (browser, fn, label, timeoutMs) =>
    until(async () => (await listAt(portFiles[browser]))?.find(x => x.type === 'page' && fn(x)), label, timeoutMs);
  const shell = await connect(await targetIn('shell', x => x.url.includes('tauri.localhost'), 'Missing Drift shell'));
  const invoke = (command, args = {}) => shell.evaluate(
    `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  // The real profile may already be past first-run setup.
  await until(() => shell.run(() => !!document.querySelector('.setup .primary') || !!document.querySelector('.address input')), 'Missing shell UI');
  await shell.run(() => document.querySelector('.setup .primary')?.click());
  // Load the fixture before navigating, so there is a current tab to report
  // and the hidden extension host exists before the first page webview.
  // Edge registers the extension before flushing Secure Preferences (where
  // Drift reads the folder and manifest), so wait for the enriched fields.
  const extension = await until(async () => {
    const list = await invoke('extensions_list');
    return Array.isArray(list) && list.find(e => e.name === 'Drift Popup Test' && e.popup === 'popup.html') || null;
  }, 'Fixture extension did not load via DRIFT_TEST_EXTENSION', 45000);
  console.log('EXTENSION=' + JSON.stringify({ id: extension.id, enabled: extension.enabled, popup: extension.popup, optionsPage: extension.optionsPage }));
  assert.equal(extension.popup, 'popup.html', 'popup field');
  assert.equal(extension.optionsPage, 'options.html', 'optionsPage field');
  await until(() => shell.run(() => !!document.querySelector('.address input')), 'Missing address bar');
  await shell.run(value => {
    const el = document.querySelector('.address input');
    el.value = value;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.form.requestSubmit();
  }, address + '/user-page');
  await targetIn('profile', x => x.url === address + '/user-page', 'User page did not load', 15000);

  // Open the popup through the real Preferences ⋯ menu.
  await shell.run(() => document.querySelector('button[aria-label="Open profile settings"]')?.click());
  // The Interface group must toggle even while Appearance is the open section.
  await until(() => shell.run(() => !!document.querySelector('.nav-group-toggle')), 'Interface group header missing');
  await shell.run(() => document.querySelector('.nav-group-toggle')?.click());
  await until(() => shell.run(() => document.querySelector('.nav-group-items')?.classList.contains('collapsed')), 'Interface group did not collapse');
  await shell.run(() => document.querySelector('.nav-group-toggle')?.click());
  await until(() => shell.run(() => !document.querySelector('.nav-group-items')?.classList.contains('collapsed')), 'Interface group did not expand');
  // Every category is a toggleable group, including Browsing (which holds Extensions).
  const groupCount = await shell.run(() => document.querySelectorAll('.nav-group-toggle').length);
  assert.ok(groupCount >= 4, 'all settings categories are toggleable groups, got ' + groupCount);
  await shell.run(() => document.querySelectorAll('.nav-group-toggle')[1]?.click());
  await until(() => shell.run(() => document.querySelectorAll('.nav-group-items')[1]?.classList.contains('collapsed')), 'Browsing group did not collapse');
  await shell.run(() => document.querySelectorAll('.nav-group-toggle')[1]?.click());
  await until(() => shell.run(() => !document.querySelectorAll('.nav-group-items')[1]?.classList.contains('collapsed')), 'Browsing group did not expand');
  await until(() => shell.run(() => [...document.querySelectorAll('.pref-nav button')].some(b => b.textContent.trim() === 'Extensions')), 'Settings nav missing');
  await shell.run(() => [...document.querySelectorAll('.pref-nav button')].find(b => b.textContent.trim() === 'Extensions')?.click());
  await until(() => shell.run(id => !!document.querySelector('#extension-menu-button-' + id), extension.id), 'Extension overflow button missing');
  await shell.run(id => document.getElementById(`extension-menu-button-${id}`)?.click(), extension.id);
  const menuItems = await until(() => shell.run(() =>
    [...document.querySelectorAll('.extension-menu button')].map(b => b.textContent.trim())), 'Extension menu did not open');
  console.log('EXTENSION_MENU=' + JSON.stringify(menuItems));
  assert.ok(menuItems.includes('Config'), 'menu offers Config');
  assert.ok(menuItems.includes('Options'), 'menu offers Options');
  await shell.run(() => [...document.querySelectorAll('.extension-menu button')].find(b => b.textContent.trim() === 'Config')?.click());
  const popupUrl = `chrome-extension://${extension.id}/popup.html`;
  let popupTarget;
  try {
    popupTarget = await targetIn('profile', x => x.url === popupUrl, 'Popup target missing', 15000);
  } catch (e) {
    console.log('PROFILE_TARGETS=' + JSON.stringify((await listAt(portFiles.profile) || []).map(x => x.type + ' ' + x.url)));
    console.log('SHELL_NOTICE=' + JSON.stringify(await shell.run(() => document.querySelector('.notice')?.textContent || null)));
    throw e;
  }
  const popup = await connect(popupTarget);
  const resultText = await until(async () => {
    const text = await popup.run(() => document.getElementById('result')?.textContent || null);
    return text && text !== 'pending' ? text : null;
  }, 'Popup never reported its tabs.query result', 15000);
  console.log('POPUP_RESULT=' + resultText);
  let direct = null;
  try {
    direct = await popup.evaluate(`(async () => { try { const tabs = await chrome.tabs.query({active:true,currentWindow:true}); return {ok:true, tabs: tabs.map(t => ({id:t.id,windowId:t.windowId,active:t.active,url:t.url,title:t.title}))}; } catch (e) { return {ok:false, error:String(e)}; } })()`);
  } catch (e) { direct = { evaluateError: String(e) }; }
  console.log('POPUP_DIRECT_QUERY=' + JSON.stringify(direct));
  const report = JSON.parse(resultText);
  const activeTabs = report.tabs || [];
  const verdict = activeTabs.length && activeTabs[0].url === address + '/user-page'
    ? 'USER_PAGE'
    : activeTabs.length && String(activeTabs[0].url || '').startsWith('chrome-extension://')
      ? 'POPUP_ITSELF'
      : 'OTHER';
  console.log('TABS_QUERY_VERDICT=' + verdict + ' active=' + JSON.stringify(activeTabs) + ' all=' + JSON.stringify(report.allTabs || null));

  await invoke('extensions_close_page', { kind: 'popup' });
  const openedOptions = await invoke('extensions_open_page', { id: extension.id, kind: 'options' });
  console.log('OPTIONS_OPENED=' + JSON.stringify(openedOptions));
  const options = await connect(await targetIn('profile', x => x.url === `chrome-extension://${extension.id}/options.html`, 'Options target missing', 15000));
  const marker = await until(() => options.run(() => document.getElementById('options-marker')?.textContent || null), 'Options marker missing');
  console.log('OPTIONS_MARKER=' + marker);
  await invoke('extensions_close_page', { kind: 'options' });
  await invoke('extensions_remove', { id: extension.id }).catch(() => {});
  await shell.run(() => document.querySelector('.wordmark')?.click()).catch(() => {});
  await delay(700);
  console.log('Passed extension popup/options opening; tabs.query verdict: ' + verdict);
}
function listen(srv) { return new Promise((resolve, reject) => srv.once('error', reject).listen(0, '127.0.0.1', () => resolve('http://127.0.0.1:' + srv.address().port))); }
main().catch(e => { console.error(e); process.exitCode = 1; }).finally(() => { sockets.forEach(s => s.close()); if (app) app.kill(); server.close(); });
