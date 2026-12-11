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
function wavBytes() {
  const rate = 22050, seconds = 1, samples = rate * seconds;
  const data = Buffer.alloc(44 + samples * 2);
  data.write('RIFF', 0); data.writeUInt32LE(36 + samples * 2, 4); data.write('WAVEfmt ', 8);
  data.writeUInt32LE(16, 16); data.writeUInt16LE(1, 20); data.writeUInt16LE(1, 22);
  data.writeUInt32LE(rate, 24); data.writeUInt32LE(rate * 2, 28); data.writeUInt16LE(2, 32); data.writeUInt16LE(16, 34);
  data.write('data', 36); data.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i++) data.writeInt16LE(Math.round(Math.sin(2 * Math.PI * 440 * i / rate) * 8000), 44 + i * 2);
  return data;
}
const tone = wavBytes();
let crossOrigin = '';
function page(kind) {
  if (kind === 'frame') return '<!doctype html><title>frame</title><audio id="frame-audio" src="/tone.wav" preload="auto"></audio>';
  if (kind === 'blocked') return `<!doctype html><title>Blocked</title><audio id="blocked-audio" src="${crossOrigin}/tone.wav" preload="auto"></audio>`;
  return '<!doctype html><title>Audio Page</title>'
    + '<audio id="a" src="/tone.wav" preload="auto"></audio>'
    + '<video id="v" src="/tone.wav" preload="auto" muted></video>'
    + '<iframe id="f" src="/frame.html" width="100" height="40"></iframe>';
}
function handler(req, res) {
  const pathname = new URL(req.url, 'http://x').pathname;
  if (pathname === '/tone.wav') {
    res.writeHead(200, { 'Content-Type': 'audio/wav', 'Content-Length': tone.length, 'Cache-Control': 'no-store' });
    return res.end(tone);
  }
  res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
  res.end(pathname === '/frame.html' ? page('frame') : pathname === '/blocked' ? page('blocked') : page('audio'));
}
const server = http.createServer(handler);
const crossServer = http.createServer(handler);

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
  crossOrigin = await listen(crossServer);
  for (const file of Object.values(portFiles)) { try { fs.unlinkSync(file); } catch {} }
  app = spawn(exe, [], { stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true, env: { ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0 --remote-debugging-address=127.0.0.1' } });
  app.stderr.on('data', d => { if (process.env.QA_DEBUG) process.stderr.write('APP: ' + d); });
  const targetIn = (browser, fn, label, timeoutMs) =>
    until(async () => (await listAt(portFiles[browser]))?.find(x => x.type === 'page' && fn(x)), label, timeoutMs);
  const shell = await connect(await targetIn('shell', x => x.url.includes('tauri.localhost'), 'Missing Drift shell'));
  await until(() => shell.run(() => !!document.querySelector('.setup .primary') || !!document.querySelector('.address input')), 'Missing shell UI');
  await shell.run(() => document.querySelector('.setup .primary')?.click());
  const go = async url => {
    await until(() => shell.run(() => !!document.querySelector('.address input')), 'Missing address bar');
    await shell.run(value => {
      const el = document.querySelector('.address input');
      el.value = value;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.form.requestSubmit();
    }, url);
    return connect(await targetIn('profile', x => x.url === url, 'Page did not load: ' + url, 20000));
  };
  const openMenu = async () => {
    await shell.run(() => {
      const t = document.querySelector('.tab.active .tab-title');
      const r = t.getBoundingClientRect();
      t.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 15, clientY: r.y + 15 }));
    });
    await until(() => shell.run(() => !!document.querySelector('.volume-controls input')), 'Volume slider missing from tab menu');
    // Give the Rust-side status probe a moment to land.
    await until(() => shell.run(() => !!document.querySelector('.volume-controls')), 'Volume controls missing');
    await delay(600);
  };
  const setSlider = async value => {
    await shell.run(v => {
      const input = document.querySelector('.volume-controls input');
      input.focus();
      input.value = String(v);
      input.dispatchEvent(new Event('input', { bubbles: true }));
      input.dispatchEvent(new Event('change', { bubbles: true }));
    }, value);
    await delay(600);
  };
  const status = pageCdp => pageCdp.evaluate(`window.__driftVolumeBoost ? window.__driftVolumeBoost('status') : null`);
  const waitStatus = async (pageCdp, predicate, label) => until(async () => {
    const s = await status(pageCdp);
    return s && predicate(s) ? s : null;
  }, label, 15000);

  // The restored tab may carry a volume from an earlier run; reset it to
  // 100% first, then load a fresh document for the untouched-at-100 check.
  let pageCdp = await go(address + '/audio');
  await openMenu();
  await setSlider(100);
  await shell.run(() => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
  await delay(300);
  // Fresh page at 100%: audio must be untouched. The fixture page itself
  // creates no AudioContext, so a null gain/ctxState in the boost status
  // proves the boost created neither an AudioContext nor a GainNode.
  pageCdp = await go(address + '/audio');
  await until(() => pageCdp.run(() => document.querySelector('#a') && window.__driftVolumeBoost), 'Boost script missing');
  await delay(500);
  const fresh = await status(pageCdp);
  console.log('FRESH_100=' + JSON.stringify(fresh));
  assert.equal(fresh.percent, 100);
  assert.equal(fresh.active, false);
  assert.equal(fresh.gain, null, 'no gain node was created');
  assert.equal(fresh.ctxState, null, 'no AudioContext was created at 100% on a fresh page');
  const afterExplicit100 = await pageCdp.evaluate(`window.__driftVolumeBoost(100)`);
  assert.equal(afterExplicit100.gain, null, 'applying 100% still touched nothing');
  assert.equal(afterExplicit100.ctxState, null);

  // Cross-origin-only media without CORS: boost unavailable and slider disabled.
  const blockedCdp = await go(address + '/blocked');
  await until(() => blockedCdp.run(() => window.__driftVolumeBoost && document.querySelector('#blocked-audio')), 'Blocked fixture missing');
  const blockedStatus = await waitStatus(blockedCdp, s => s.blocked >= 1, 'Blocked media was not counted');
  console.log('BLOCKED_STATUS=' + JSON.stringify(blockedStatus));
  assert.equal(blockedStatus.routed, 0);
  await openMenu();
  const blockedUi = await shell.run(() => ({
    text: document.querySelector('.volume-controls')?.textContent,
    disabled: document.querySelector('.volume-controls input')?.disabled
  }));
  console.log('BLOCKED_UI=' + JSON.stringify(blockedUi));
  assert.match(blockedUi.text, /Volume boost isn't available for this media\./);
  assert.equal(blockedUi.disabled, true, 'slider disabled when boost is unavailable at 100%');
  await shell.run(() => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
  await delay(300);

  // Boost a page with top-level media plus an iframe media element.
  pageCdp = await go(address + '/audio');
  await until(() => pageCdp.run(() => window.__driftVolumeBoost && document.querySelector('#f')?.contentWindow?.document.querySelector('#frame-audio')), 'Audio fixture missing');
  await openMenu();
  await setSlider(250);
  const boosted = await waitStatus(pageCdp, s => s.routed >= 3, 'Media (including iframe) was not routed');
  console.log('BOOSTED_250=' + JSON.stringify(boosted));
  assert.ok(Math.abs(boosted.gain - 2.5) < 0.05, 'top-frame gain is 2.5, got ' + boosted.gain);
  await shell.run(() => document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))).catch(() => {});
  await delay(300);

  // Media added after load is routed; cross-origin media is not.
  await pageCdp.run(() => {
    const a = document.createElement('audio');
    a.id = 'late'; a.src = '/tone.wav'; a.preload = 'auto';
    document.body.append(a);
  });
  const withLate = await waitStatus(pageCdp, s => s.routed >= 4, 'Late-added media was not routed');
  console.log('WITH_LATE=' + JSON.stringify(withLate));
  await pageCdp.run(origin => {
    const a = document.createElement('audio');
    a.id = 'late-cross'; a.src = origin + '/tone.wav'; a.preload = 'auto';
    document.body.append(a);
  }, crossOrigin);
  const withCross = await waitStatus(pageCdp, s => s.blocked >= 1 && s.routed >= 4, 'Late cross-origin media mismatch');
  console.log('WITH_CROSS=' + JSON.stringify(withCross));
  assert.equal(withCross.routed, withLate.routed, 'cross-origin media was not routed');

  // The stored level is re-applied to a fresh document after reload.
  await openMenu();
  await setSlider(200);
  await pageCdp.run(() => location.reload());
  pageCdp = await connect(await targetIn('profile', x => x.url === address + '/audio', 'Audio page did not reload for reapply'));
  // Wait until this is really the fresh document (late-added nodes gone).
  await until(async () => await pageCdp.run(() => !document.querySelector('#late') && !!window.__driftVolumeBoost), 'Reloaded document never arrived');
  const reapplied = await waitStatus(pageCdp, s => s.active && s.percent === 200 && s.routed >= 3, 'Volume was not re-applied after reload');
  console.log('REAPPLIED=' + JSON.stringify(reapplied));

  await openMenu();
  await setSlider(100);
  await shell.run(() => document.querySelector('.wordmark')?.click()).catch(() => {});
  await delay(1000);
  console.log('Passed Windows volume boost: fresh-100 untouched, CORS-blocked unavailable, iframe/late media routing, reload reapply.');
}
function listen(srv) { return new Promise((resolve, reject) => srv.once('error', reject).listen(0, '127.0.0.1', () => resolve('http://127.0.0.1:' + srv.address().port))); }
main().catch(e => { console.error(e); process.exitCode = 1; }).finally(() => { sockets.forEach(s => s.close()); if (app) app.kill(); server.close(); crossServer.close(); });
