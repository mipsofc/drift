const http = require('node:http');
const { spawn, execFile } = require('node:child_process');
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
const LOGIN_FORM = '<form id="login"><input id="u" name="username" autocomplete="username" placeholder="Username">'
  + '<input id="p" type="password" name="password" autocomplete="current-password" placeholder="Password">'
  + '<button id="go" type="submit">Log in</button></form>'
  + '<script>document.getElementById("login").addEventListener("submit",e=>e.preventDefault())</script>';
function handler(req, res) {
  const pathname = new URL(req.url, 'http://x').pathname;
  res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
  if (pathname === '/dynamic') {
    return res.end('<!doctype html><title>Dynamic Login</title><button id="show">Show login</button><div id="slot"></div>'
      + '<script>document.getElementById("show").onclick=()=>{document.getElementById("slot").innerHTML='
      + JSON.stringify(LOGIN_FORM).replace(/<\/script>/g, '<\\/script>') + '}</script>');
  }
  res.end('<!doctype html><title>Login</title>' + LOGIN_FORM);
}
const server = http.createServer(handler);
const otherServer = http.createServer(handler);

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
  const otherAddress = await listen(otherServer);
  for (const file of Object.values(portFiles)) { try { fs.unlinkSync(file); } catch {} }
  app = spawn(exe, [], { stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true, env: { ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --remote-debugging-address=127.0.0.1' } });
  app.stderr.on('data', d => { if (process.env.QA_DEBUG) process.stderr.write('APP: ' + d); });
  const targetIn = (browser, fn, label, timeoutMs) =>
    until(async () => (await listAt(portFiles[browser]))?.find(x => x.type === 'page' && fn(x)), label, timeoutMs);
  const shell = await connect(await targetIn('shell', x => x.url.includes('tauri.localhost'), 'Missing Drift shell'));
  const invoke = (command, args = {}) => shell.evaluate(
    `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  await until(() => shell.run(() => !!document.querySelector('.setup .primary') || !!document.querySelector('.address input')), 'Missing shell UI');
  await shell.run(() => document.querySelector('.setup .primary')?.click());
  // --- Cookies: wrong password first, then preview + confirm + verify ---
  await shell.run(() => document.querySelector('button[aria-label="Open profile settings"]')?.click());
  await until(() => shell.run(() => [...document.querySelectorAll('.pref-nav button')].some(b => b.textContent.trim() === 'Cookies')), 'Cookies nav missing');
  await shell.run(() => [...document.querySelectorAll('.pref-nav button')].find(b => b.textContent.trim() === 'Cookies')?.click());
  const ckz = fs.readFileSync(path.join(__dirname, 'fixtures', 'sample-cookies.ckz'), 'utf8');
  const setShellField = (selector, value) => shell.run((sel, v) => {
    const el = document.querySelector(sel);
    el.focus();
    el.value = v;
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }, selector, value);
  const cookieNotice = () => shell.run(() => document.querySelector('.extensions-message')?.textContent || '');
  await shell.run(() => [...document.querySelectorAll('.cookie-fallback')].find(b => b.textContent.includes("Can't upload a CKZ File?"))?.click());
  await until(() => shell.run(() => !!document.querySelector('textarea')), 'Paste box did not appear');
  await setShellField('textarea', ckz);
  await setShellField('input[type="password"]', 'wrong-password');
  await shell.run(() => [...document.querySelectorAll('.cookie-actions button')].find(b => b.textContent.includes('Import pasted'))?.click());
  await until(async () => (await cookieNotice()).includes('Password incorrect'), 'Wrong-password error missing');
  console.log('WRONG_PASSWORD_NOTICE=' + await cookieNotice());
  assert.ok(!await shell.run(() => !!document.querySelector('.cookie-confirm')), 'no preview after wrong password');

  await shell.run(() => {
    const el = document.querySelector('input[type="password"]');
    el.focus(); el.value = 'test-password-1'; el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await shell.run(() => [...document.querySelectorAll('.cookie-actions button')].find(b => b.textContent.includes('Import pasted'))?.click());
  const confirmText = await until(() => shell.run(() => document.querySelector('.cookie-confirm')?.textContent || null), 'Import preview did not appear', 10000);
  console.log('PREVIEW=' + confirmText.replace(/\s+/g, ' '));
  assert.ok(confirmText.includes('3 sites') && confirmText.includes('3 cookies') && confirmText.includes('1 skipped'), 'preview counts');
  await shell.run(() => [...document.querySelectorAll('.cookie-confirm button')].find(b => b.textContent.includes('Import cookies'))?.click());
  await until(async () => (await cookieNotice()).includes('Imported 3'), 'Import did not report imported count', 15000);
  console.log('IMPORT_NOTICE=' + await cookieNotice());
  assert.ok((await cookieNotice()).includes('1 skipped'));

  await shell.run(() => document.querySelector('.pref-close')?.click());
  await delay(400);
  await shell.run(value => {
    const el = document.querySelector('.address input');
    el.value = value;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.form.requestSubmit();
  }, address + '/login');
  await targetIn('profile', x => x.url === address + '/login', 'Login page did not load for cookie check', 20000);
  const anyPage = await connect(await targetIn('profile', x => x.type === 'page' && x.url.startsWith('http'), 'No page target for cookie check'));
  let cookies = [];
  try {
    const storageResult = await anyPage.call('Storage.getCookies', {});
    cookies = storageResult.cookies || [];
  } catch {}
  if (!cookies.length) {
    await anyPage.call('Network.enable', {});
    const cookiesResult = await anyPage.call('Network.getCookies', {
      urls: ['https://example.com/', 'http://app.example.org/settings', 'https://ads.test/']
    });
    cookies = cookiesResult.cookies || [];
  }
  const byName = Object.fromEntries(cookies.map(c => [c.name, c]));
  console.log('COOKIES=' + JSON.stringify(cookies.filter(c => ['sessionid', 'pref', 'tracker'].includes(c.name)).map(c => ({ name: c.name, domain: c.domain, path: c.path, secure: c.secure, httpOnly: c.httpOnly, expires: c.expires, session: c.session }))));
  assert.equal(byName.sessionid?.value, 'abc123');
  assert.equal(byName.sessionid?.secure, true);
  assert.equal(byName.sessionid?.httpOnly, true);
  assert.ok(Math.abs((byName.sessionid?.expires || 0) - 1810000000) < 2, 'expiry preserved');
  assert.equal(byName.pref?.value, 'dark');
  assert.equal(byName.tracker?.value, 'xyz');
  assert.ok(!byName.old, 'expired cookie was skipped');

  // Cleanup: remove imported cookies and clear the test clipboard.
  for (const c of cookies) {
    await anyPage.call('Network.deleteCookies', { name: c.name, domain: c.domain, path: c.path }).catch(() => {});
  }
  await new Promise(resolve => execFile('powershell', ['-NoProfile', '-Command', "Set-Clipboard -Value ''"], () => resolve()));
  await shell.run(() => document.querySelector('.wordmark')?.click()).catch(() => {});
  await delay(700);
  console.log('Passed Windows cookies: CKZ paste import with preview and confirmation.');
}
main().catch(e => { console.error(e); process.exitCode = 1; }).finally(() => {
  sockets.forEach(s => s.close());
  if (app) app.kill();
  server.close();
  otherServer.close();
});
