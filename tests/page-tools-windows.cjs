const http = require('node:http');
const { spawn } = require('node:child_process');
const { mkdtempSync, existsSync } = require('node:fs');
const { tmpdir } = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
const sockets = [];
let app;
const fixtures=["<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 37 37\" shape-rendering=\"crispEdges\"><path fill=\"#ffffff\" d=\"M0 0h37v37H0z\"/><path stroke=\"#000000\" d=\"M4 4.5h7m3 0h1m2 0h3m1 0h4m1 0h7M4 5.5h1m5 0h1m2 0h1m3 0h4m1 0h1m3 0h1m5 0h1M4 6.5h1m1 0h3m1 0h1m1 0h2m2 0h2m1 0h1m3 0h1m2 0h1m1 0h3m1 0h1M4 7.5h1m1 0h3m1 0h1m1 0h2m1 0h2m1 0h2m1 0h1m2 0h1m1 0h1m1 0h3m1 0h1M4 8.5h1m1 0h3m1 0h1m1 0h1m1 0h1m1 0h1m2 0h2m1 0h3m1 0h1m1 0h3m1 0h1M4 9.5h1m5 0h1m1 0h1m2 0h2m4 0h1m4 0h1m5 0h1M4 10.5h7m1 0h1m1 0h1m1 0h1m1 0h1m1 0h1m1 0h1m1 0h1m1 0h7M12 11.5h1m2 0h2m1 0h1m1 0h1m1 0h1m1 0h1M4 12.5h1m1 0h5m2 0h1m2 0h1m3 0h2m4 0h5M6 13.5h1m1 0h1m6 0h5m3 0h2m1 0h3m3 0h1M4 14.5h2m1 0h1m1 0h4m1 0h7m3 0h2m1 0h2M5 15.5h1m1 0h1m3 0h2m1 0h4m1 0h1m2 0h4m1 0h1m1 0h1m1 0h1M4 16.5h1m3 0h4m3 0h2m1 0h2m1 0h3m5 0h2M6 17.5h1m2 0h1m3 0h3m3 0h3m1 0h1m1 0h4m3 0h1M4 18.5h7m5 0h1m4 0h1m2 0h1m1 0h5M5 19.5h3m3 0h1m1 0h1m1 0h2m1 0h1m1 0h1m3 0h2m2 0h1m2 0h1M4 20.5h1m2 0h1m1 0h4m2 0h1m5 0h1m1 0h1m5 0h2M4 21.5h1m6 0h1m1 0h2m2 0h3m3 0h6m1 0h1m1 0h1M4 22.5h1m1 0h2m2 0h2m1 0h1m2 0h5m3 0h1m3 0h1m1 0h1M4 23.5h1m2 0h2m3 0h1m1 0h2m1 0h1m1 0h1m2 0h3m6 0h1M4 24.5h1m1 0h2m1 0h8m1 0h4m1 0h6m1 0h3M12 25.5h1m9 0h1m1 0h1m3 0h5M4 26.5h7m2 0h2m1 0h1m2 0h2m2 0h2m1 0h1m1 0h3M4 27.5h1m5 0h1m1 0h2m2 0h1m1 0h3m2 0h2m3 0h1m2 0h1M4 28.5h1m1 0h3m1 0h1m1 0h1m1 0h2m4 0h2m2 0h5m1 0h2M4 29.5h1m1 0h3m1 0h1m1 0h1m2 0h1m1 0h2m4 0h3m1 0h1m1 0h4M4 30.5h1m1 0h3m1 0h1m1 0h1m2 0h1m2 0h2m1 0h2m2 0h7M4 31.5h1m5 0h1m4 0h6m3 0h1m1 0h4m1 0h1M4 32.5h7m1 0h2m1 0h3m1 0h3m1 0h1m1 0h4m1 0h1\"/></svg>\n","<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 33 33\" shape-rendering=\"crispEdges\"><path fill=\"#ffffff\" d=\"M0 0h33v33H0z\"/><path stroke=\"#000000\" d=\"M4 4.5h7m1 0h1m1 0h4m2 0h1m1 0h7M4 5.5h1m5 0h1m2 0h2m7 0h1m5 0h1M4 6.5h1m1 0h3m1 0h1m1 0h4m1 0h1m1 0h2m1 0h1m1 0h3m1 0h1M4 7.5h1m1 0h3m1 0h1m3 0h4m1 0h1m2 0h1m1 0h3m1 0h1M4 8.5h1m1 0h3m1 0h1m3 0h3m1 0h1m1 0h1m1 0h1m1 0h3m1 0h1M4 9.5h1m5 0h1m1 0h2m8 0h1m5 0h1M4 10.5h7m1 0h1m1 0h1m1 0h1m1 0h1m1 0h1m1 0h7M16 11.5h1m1 0h1m1 0h1M4 12.5h1m1 0h1m3 0h2m2 0h2m1 0h3m3 0h1m2 0h1m1 0h1M4 13.5h2m1 0h3m3 0h3m1 0h1m1 0h5m1 0h1m1 0h2M4 14.5h2m1 0h1m1 0h2m2 0h2m1 0h1m2 0h2m1 0h4m2 0h1M5 15.5h2m5 0h1m4 0h1m1 0h1m5 0h1m1 0h1M4 16.5h1m3 0h1m1 0h1m1 0h1m2 0h3m1 0h1m1 0h2m2 0h1m1 0h2M6 17.5h1m1 0h1m3 0h2m2 0h1m2 0h5m4 0h1M4 18.5h3m1 0h3m2 0h1m2 0h4m1 0h1m2 0h1m1 0h1m1 0h1M8 19.5h1m2 0h1m1 0h4m1 0h1m1 0h1m1 0h1m1 0h2m2 0h1M4 20.5h4m2 0h1m1 0h2m3 0h8m2 0h1M12 21.5h1m1 0h1m2 0h2m1 0h1m3 0h1m3 0h1M4 22.5h7m1 0h1m2 0h1m4 0h1m1 0h1m1 0h1m3 0h1M4 23.5h1m5 0h1m3 0h1m2 0h1m1 0h2m3 0h2m1 0h2M4 24.5h1m1 0h3m1 0h1m3 0h4m1 0h7m1 0h2M4 25.5h1m1 0h3m1 0h1m2 0h1m2 0h1m4 0h1m2 0h1m2 0h1M4 26.5h1m1 0h3m1 0h1m1 0h3m1 0h3m2 0h1m2 0h1m2 0h2M4 27.5h1m5 0h1m3 0h3m1 0h1m1 0h1m3 0h2M4 28.5h7m1 0h1m4 0h2m1 0h1m1 0h3m3 0h1\"/></svg>\n","<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 33 33\" shape-rendering=\"crispEdges\"><path fill=\"#ffffff\" d=\"M0 0h33v33H0z\"/><path stroke=\"#000000\" d=\"M4 4.5h7m1 0h1m1 0h2m2 0h3m1 0h7M4 5.5h1m5 0h1m2 0h1m1 0h1m4 0h1m1 0h1m5 0h1M4 6.5h1m1 0h3m1 0h1m2 0h4m2 0h2m1 0h1m1 0h3m1 0h1M4 7.5h1m1 0h3m1 0h1m1 0h5m2 0h2m1 0h1m1 0h3m1 0h1M4 8.5h1m1 0h3m1 0h1m1 0h1m1 0h3m1 0h3m1 0h1m1 0h3m1 0h1M4 9.5h1m5 0h1m1 0h1m3 0h1m3 0h1m1 0h1m5 0h1M4 10.5h7m1 0h1m1 0h1m1 0h1m1 0h1m1 0h1m1 0h7M12 11.5h2m1 0h3m2 0h1M4 12.5h1m3 0h1m1 0h3m3 0h2m3 0h5m2 0h1M4 13.5h1m1 0h2m1 0h1m7 0h4m3 0h1m1 0h1M8 14.5h5m2 0h1m3 0h1m2 0h1m1 0h1m1 0h1M7 15.5h1m1 0h1m2 0h1m3 0h1m1 0h1m1 0h2m1 0h1m2 0h3M4 16.5h2m1 0h1m2 0h1m1 0h2m1 0h1m1 0h2m1 0h4m2 0h1m1 0h1M4 17.5h4m3 0h4m1 0h1m2 0h2m3 0h2m1 0h1M6 18.5h2m1 0h2m3 0h9m1 0h2M7 19.5h2m2 0h1m3 0h1m1 0h1m1 0h2m2 0h1m2 0h2M4 20.5h2m2 0h3m1 0h2m2 0h2m2 0h9M12 21.5h3m2 0h2m1 0h1m3 0h2m2 0h1M4 22.5h7m1 0h1m1 0h1m5 0h1m1 0h1m1 0h3M4 23.5h1m5 0h1m2 0h1m2 0h1m1 0h3m3 0h5M4 24.5h1m1 0h3m1 0h1m1 0h1m1 0h2m1 0h2m1 0h5m1 0h1m1 0h1M4 25.5h1m1 0h3m1 0h1m2 0h1m2 0h1m2 0h1m1 0h3m3 0h2M4 26.5h1m1 0h3m1 0h1m3 0h5m1 0h4m1 0h3M4 27.5h1m5 0h1m2 0h1m1 0h1m1 0h1m1 0h1m2 0h3m1 0h2M4 28.5h7m1 0h3m1 0h2m1 0h1m6 0h3\"/></svg>\n"];
const server=http.createServer((req,res)=>{
 const pathname=new URL(req.url,'http://localhost').pathname;
 const index=['/link','/non-web','/text'].indexOf(pathname);
 res.writeHead(200,{'Content-Type':'text/html','Cache-Control':'no-store'});
 res.end('<!doctype html><title>Drift test fixture</title><style>body{background:#fff;margin:0}svg{position:absolute;top:5%;left:5%;width:220px;height:220px;image-rendering:pixelated}</style>'+(index>=0?fixtures[index]:'<p>No code here.</p>'));
});

async function until(fn, label) {
  let why;
  for (let i = 0; i < 65; i++) {
    try { const result = await fn(); if (result) return result; }
    catch (e) { why = e; }
    await delay(150);
  }
  throw Error(label + (why ? ': ' + why.message : ''));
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
    const timer = setTimeout(() => { stop(); reject(Error(method + ' timeout')); }, 2500);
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
    })).result.value
  };
}

async function main(){
 assert(process.argv[2],'Pass the path to a development Drift executable');
 const address=await listen(server);
 const portHandle=http.createServer();
 const _addr=await listen(portHandle);
 const port=portHandle.address().port;
 await new Promise(r=>portHandle.close(r));
 app=spawn(path.resolve(process.argv[2]),[],{stdio:'ignore',windowsHide:true,env:{...process.env,
  WEBVIEW2_USER_DATA_FOLDER:mkdtempSync(path.join(tmpdir(),'Drift-page-tools-qa-')),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port='+port+' --remote-debugging-address=127.0.0.1'}});
 const targets=async()=>await(await fetch('http://127.0.0.1:'+port+'/json/list',{signal:AbortSignal.timeout(1000)})).json();
 const target=(fn,label)=>until(async()=>(await targets()).find(x=>x.type==='page'&&fn(x)),label);
 const shell=await connect(await target(x=>x.url.includes('tauri.localhost'),'Missing Drift shell'));
 const expect=(fn,label,...args)=>until(()=>shell.run(fn,...args),label);
 await expect(()=>!!document.querySelector('.setup .primary'),'Missing setup');
 await shell.run(()=>document.querySelector('.setup .primary').click());
 const go=url=>shell.run(value=>{const el=document.querySelector('.address input');el.value=value;el.dispatchEvent(new Event('input',{bubbles:true}));el.form.requestSubmit()},url);
 const menu=async(label)=>{
  await shell.run(()=>{const t=document.querySelector('.tab.active .tab-title');const r=t.getBoundingClientRect();t.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,clientX:r.x+15,clientY:r.y+15}));});
  await expect(name=>{
   const button=[...document.querySelectorAll('.tab-menu button')].find(b=>b.textContent.trim()===name&&!b.disabled);
   if(!button)return false;
   button.click();
   return true;
  },'Could not activate '+label,label);
 };
 const scan=async(shortcut=false)=>{
  if(shortcut) await shell.run(()=>window.dispatchEvent(new KeyboardEvent('keydown',{key:'Y',ctrlKey:true,shiftKey:true,cancelable:true})));
  else await menu('Scan QR code');
  await expect(()=>document.querySelector('.qr-sheet img')?.naturalWidth>0,'Missing live page capture');
 };
 const whole=()=>shell.run(()=>[...document.querySelectorAll('.qr-sheet button')].find(b=>b.textContent==='Scan whole image').click());
 const result=()=>shell.run(()=>document.querySelector('.qr-sheet .payload')?.textContent||null);
 const openButton=()=>shell.run(()=>[...document.querySelectorAll('.qr-sheet button')].some(b=>b.textContent==='Open in new tab'));
 const dismiss=async()=>{await shell.run(()=>document.querySelector('[aria-label="Close QR scanner"]').click());await expect(()=>!document.querySelector('.qr-sheet'),'Scanner did not close');};
 if(process.argv.includes('--mute-only')){
  await go(address+'/empty');
  await target(x=>x.url===address+'/empty','Mute test fixture failed');
  await menu('Mute tab');
  await expect(()=>!!document.querySelector('.tab.active .tab-muted'),'Mute indicator did not appear');
  await menu('Sleep tab');
  await until(async()=>!(await targets()).some(x=>x.url===address+'/empty'),'Sleeping tab kept its webview');
  await menu('Wake tab');
  await target(x=>x.url===address+'/empty','Muted tab did not wake');
  await expect(()=>!!document.querySelector('.tab.active .tab-muted'),'Mute state did not survive wake');
  await menu('Unmute tab');
  await expect(()=>!document.querySelector('.tab.active .tab-muted'),'Mute indicator did not clear');
  console.log('Passed Windows tab mute, wake, and unmute.');
  return;
 }
 await go(address+'/link?keep=one&utm_source=test#sample');
 const initial=await connect(await target(x=>x.url.startsWith(address+'/link'),'Fixture did not load'));
 await until(()=>initial.run(()=>!!document.querySelector('svg')),'QR image not ready');
 await initial.run(()=>{window.driftQaMarker=42});
 await shell.run(()=>{window.driftQaCopied='';Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async value=>{window.driftQaCopied=value}}});});
 await menu('Copy clean link');
 await expect(url=>window.driftQaCopied===url,'Clean link did not preserve destination',address+'/link?keep=one#sample');
 const originalDpr=await initial.run(()=>devicePixelRatio);
 await shell.run(()=>window.dispatchEvent(new CustomEvent('drift-shortcut',{detail:'zoom-in'})));
 await until(()=>initial.run(before=>devicePixelRatio>before,originalDpr),'Zoom did not enlarge the live page');
 await shell.run(()=>window.dispatchEvent(new CustomEvent('drift-shortcut',{detail:'zoom-reset'})));
 await until(()=>initial.run(before=>Math.abs(devicePixelRatio-before)<.02,originalDpr),'Zoom reset did not restore scale');
 const viewport=await shell.run(()=>{const r=document.querySelector('main').getBoundingClientRect();return {left:r.left,top:r.top,width:r.width,height:r.height};});
 await scan(true);
 const scanImage=await shell.run(()=>{const r=document.querySelector('.qr-sheet img').getBoundingClientRect();return {left:r.left,top:r.top,width:r.width,height:r.height};});
 for(const key of Object.keys(viewport))assert.ok(Math.abs(viewport[key]-scanImage[key])<=2,'Page scan changed viewport '+key);
 for(const [type,mx,my] of [['mouseMoved',.70,.59],['mousePressed',.70,.59],['mouseMoved',.02,.02],['mouseReleased',.02,.02]]){
  const coords=await shell.run((x,y)=>{const r=document.querySelector('.qr-sheet img').getBoundingClientRect();return [r.x+r.width*x,r.y+r.height*y]},mx,my);
  await shell.call('Input.dispatchMouseEvent',{type,x:coords[0],y:coords[1],button:type==='mouseMoved'?'none':'left',buttons:type==='mousePressed'||type==='mouseMoved'&&mx===.02?1:0,clickCount:1});
 }
 assert.equal(await until(result,'Drag selection failed to decode live HTTPS QR'),'https://example.com/drift?test=1');
 assert.equal(await openButton(),true);
 assert.ok(await shell.run(()=>document.querySelector('.qr-sheet .result').getBoundingClientRect().top>=document.querySelector('.qr-sheet .selection').getBoundingClientRect().bottom),'QR result was not shown below the selection');
 assert.equal((await targets()).filter(x=>x.url.startsWith('https://example.com/drift')).length,0,'QR navigated automatically');
 await shell.run(()=>[...document.querySelectorAll('.qr-sheet button')].find(b=>b.textContent==="Don't open").click());
 await expect(()=>!document.querySelector('.qr-sheet'),'Declining did not close the scanner');
 assert.equal((await targets()).filter(x=>x.url.startsWith('https://example.com/drift')).length,0,'Declining opened the QR link');
 assert.equal(await initial.run(()=>window.driftQaMarker),42,'Capture reloaded the active tab');
 await scan(true);
 await whole();
 await until(result,'Second scan did not show the URL');
 await shell.run(()=>document.querySelector('.qr-sheet button.open').click());
 await expect(url=>document.querySelector('.address input')?.value===url,'Accepting did not open the decoded URL','https://example.com/drift?test=1');
 await go(address+'/non-web');
 await target(x=>x.url===address+'/non-web','Non-web QR fixture failed');
 await scan();await whole();
 assert.equal(await until(result,'Non-web QR not read'),'javascript:alert(1)');
 assert.equal(await openButton(),false,'Non-web QR was actionable');
 await dismiss();
 await go(address+'/text');
 await target(x=>x.url===address+'/text','Plain text fixture failed');
 await scan();await whole();
 assert.equal(await until(result,'Plain text QR not read'),'Drift offline scan');
 assert.equal(await openButton(),false);
 await dismiss();
 await go(address+'/empty');
 await target(x=>x.url===address+'/empty','Empty fixture failed');
 await scan();await whole();
 await expect(()=>document.querySelector('.qr-sheet').textContent.includes('No QR code found'),'No empty-image feedback');
 console.log('Passed Windows QR drag/whole image, safe link gating, clean link, zoom and no page reload.');
}
function listen(server){return new Promise((resolve,reject)=>server.once('error',reject).listen(0,'127.0.0.1',()=>resolve('http://127.0.0.1:'+server.address().port)));}
main().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>{sockets.forEach(s=>s.close());if(app)app.kill();server.close();});
