<script lang="ts">
 import {onMount,onDestroy} from 'svelte';
 import appIcon from './drift-icon.png';
 import {invoke} from '@tauri-apps/api/core';
 import {check,type Update} from '@tauri-apps/plugin-updater';
 type Info={version:string,configured:boolean};
 let info:Info|undefined, update:Update|null=null, alive=true;
 let phase:'idle'|'checking'|'ready'|'installing'|'current'|'failed'='idle';
 let message='';
 onMount(()=>{invoke<Info>('drift_update_info').then(value=>{if(alive)info=value;}).catch(()=>{
  if(alive)message='Version and updates are available in the installed app.';
 });});
 onDestroy(()=>{alive=false;if(update&&phase!=='installing')void update.close().catch(()=>{});});
 async function checkNow(){
  if(!info||phase==='checking'||phase==='installing')return;
  if(!info.configured){message='This build is not connected to a release channel yet.';return;}
  phase='checking';message='Checking for updates…';
  try{
   const found=await check({timeout:15000});
   if(!alive){if(found)await found.close();return;}
   update=found;
   phase=found?'ready':'current';
   message=found?`Drift ${found.version} is available.`:'You’re up to date.';
  }catch{if(alive){phase='failed';message='Couldn’t check for updates. Try again in a moment.';}}
 }
 async function install(){
  if(!update||phase!=='ready')return;
  phase='installing';message='Downloading and verifying the update…';
  try{await update.downloadAndInstall(event=>{if(event.event==='Finished')message='Verifying and installing the update…';});
   if(alive)message='Update installed. Reopen Drift if it doesn’t restart on its own.';
  }catch{if(alive){phase='ready';message='Update could not be installed. Please try again.';}else await update.close().catch(()=>{});}
 }
</script>
<div class="about-panel">
<div class="about-info">
 <img class="drift-mark" src={appIcon} alt="" aria-hidden="true" />
 <div class="identity"><h1>Drift</h1>{#if info}<span class="version">v{info.version}</span>{/if}</div>
</div>
<div class="about-updates">
 {#if update}
 <button on:click={install} disabled={phase==='installing'}>{phase==='installing'?'Updating…':'Install update'}</button>
 {:else}
 <button on:click={checkNow} disabled={!info||phase==='checking'}>
 <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 4v6h-6M4 20v-6h6M5 10a7 7 0 0 1 11-5l4 5M4 14l4 5a7 7 0 0 0 11-5"/></svg>
 {phase==='checking'?'Checking…':'Check for updates'}
 </button>
 {/if}
 <small role="status">{message||'Not checked yet'}</small>
</div>
</div>
<style>
 .about-panel{background:#202123;border-radius:11px;margin:6px 0 10px;padding-bottom:17px}
 .about-info{display:flex;flex-direction:column;align-items:center;padding:20px 8px 12px;gap:12px}
 .drift-mark{width:76px;height:76px;object-fit:contain;display:block}
 .identity{display:flex;gap:9px;align-items:center;justify-content:center}
 h1{margin:0;color:var(--settings-ink);font-size:23px;font-weight:650;letter-spacing:-.035em}
 .version{color:var(--settings-muted);font:11px/1.3 ui-monospace,monospace;padding:3px 6px;border-radius:5px;background:var(--settings-selected)}
 .about-updates{display:flex;align-items:center;flex-direction:column;gap:8px;padding:0 8px;text-align:center}
 small{font-size:12px;color:var(--settings-muted);line-height:1.4}
 button{display:inline-flex;align-items:center;gap:7px;min-height:28px;padding:0 10px;border:0;border-radius:8px;background:var(--settings-selected);color:var(--settings-ink);white-space:nowrap;font-size:12px;cursor:pointer}
 button svg{width:13px;height:13px;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}
 button:hover:not(:disabled){background:var(--settings-hover)}
 button:focus-visible{outline:none;box-shadow:none;background:var(--settings-focus);color:#141619}
 @media(forced-colors:active){button:focus-visible{forced-color-adjust:none;background:Highlight;color:HighlightText}}
 button:disabled{opacity:.6;cursor:default}
 .about-panel{background:var(--settings-side);border-radius:9px}
 h1{font-size:21px;letter-spacing:-.025em}
 button{border-radius:6px;transition:background-color var(--ui-motion,130ms ease-out)}
 button:hover:not(:disabled):not(:focus-visible){background:#42454a}

</style>