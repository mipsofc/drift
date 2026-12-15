<script lang="ts">
import {tick,onDestroy} from 'svelte';
import {invoke} from '@tauri-apps/api/core';
import About from './About.svelte';
import christmasPreview from './christmas-2026.png';
import SiteIcon from './SiteIcon.svelte';
import {siteKey} from './page-cache';
import {filterHistoryEntries,groupHistoryEntries,type HistoryEntry} from './history';

type ExtensionInfo={id:string;name:string;enabled:boolean;description?:string;icon?:string|null;builtIn?:boolean;popup?:string|null;optionsPage?:string|null};
type ExtensionPageResult={kind:string;id:string;page:string;url:string;open:boolean};
export type ExtensionTabInfo={id:number;url:string;title:string;active:boolean;index:number;muted:boolean;sleeping:boolean};
const native=typeof window!=='undefined'&&'__TAURI_INTERNALS__' in window;
let extensions:ExtensionInfo[]=[];
let extensionsState:'idle'|'loading'|'ready'|'error'='idle';
let extensionsNotice='';
let extensionsNoticeError=false;
let extensionBusy='';
let extensionRemoveId='';
let webstoreInput='';
let webstoreBusy=false;
let openMenuId='';
let leavingMenuId='';
let menuCloseTimer:ReturnType<typeof setTimeout>;
onDestroy(()=>clearTimeout(menuCloseTimer));

export let historyEntries:HistoryEntry[]=[];
export let clearHistory:()=>boolean;
export let deleteHistoryEntry:(url:string)=>void;
export let openHistoryEntry:(url:string)=>void;
export let pageIcons=new Map<string,string>();
let confirmClear=false;
let historyQuery='';
let clearButton:HTMLButtonElement;
let cancelButton:HTMLButtonElement;
let emptyMessage:HTMLParagraphElement;
let historySearchInput:HTMLInputElement;
let avatarInput:HTMLInputElement;
let bannerInput:HTMLInputElement;
let avatarEdit:HTMLButtonElement;
let bannerEdit:HTMLButtonElement;
const visitTime=new Intl.DateTimeFormat(undefined,{hour:'numeric',minute:'2-digit'});

function setClearConfirmation(show:boolean){
  confirmClear=show;
  void tick().then(()=> (show?cancelButton:clearButton)?.focus());
}

function eraseHistory(){
  if(!clearHistory())return;
  confirmClear=false;
  historyQuery='';
  void tick().then(()=>emptyMessage?.focus());
}

function eraseHistoryEntry(url:string){
  deleteHistoryEntry(url);
  void tick().then(()=> (historySearchInput?.isConnected?historySearchInput:emptyMessage)?.focus());
}

$: filteredHistoryEntries=filterHistoryEntries(historyEntries,historyQuery);
$: historyGroups=groupHistoryEntries(filteredHistoryEntries);

function historyHost(url:string){
  return new URL(url).hostname.replace(/^www\./,'');
}

function extensionMessage(error:unknown){
  return typeof error==='string'?error:error instanceof Error?error.message:'Something went wrong.';
}

type CookiePreview={sites:number;cookies:number;skipped:number};
type CookieResult={imported:number;skipped:number;failed:number};
let cookieImportPassword='', cookiePasteOpen=false, cookiePasteText='';
let cookiePreview:CookiePreview|null=null;
let cookieBusy='', cookieNotice='', cookieNoticeError=false;
let browsingLoaded=false, defaultBrowser:boolean|null=null, defaultBusy=false;
let extChoices:{scheme:string;origin:string}[]=[];
async function loadBrowsingExtras(){
  if(!native)return;
  try{defaultBrowser=await invoke<boolean>('is_default_browser');}catch{defaultBrowser=false;}
  try{extChoices=await invoke<{scheme:string;origin:string}[]>('ext_proto_list');}catch{extChoices=[];}
}
async function setDefaultBrowser(){
  if(!native||defaultBusy)return;
  defaultBusy=true;
  try{
    const note=await invoke<string>('set_default_browser');
    setCookieNotice(note);
    defaultBrowser=await invoke<boolean>('is_default_browser').catch(()=>defaultBrowser);
  }catch(error){setCookieNotice(extensionMessage(error),true);}
  finally{defaultBusy=false;}
}
async function openDefaultAppsSettings(){
  if(!native)return;
  try{await invoke('open_default_apps_settings');}catch(error){setCookieNotice(extensionMessage(error),true);}
}
async function forgetExtChoice(choice:{scheme:string;origin:string}){
  try{extChoices=await invoke<{scheme:string;origin:string}[]>('ext_proto_forget',{scheme:choice.scheme,origin:choice.origin});}
  catch(error){setCookieNotice(extensionMessage(error),true);}
}
let backupPassword='', backupConfirmPassword='';

function setCookieNotice(text:string,error=false){cookieNotice=text;cookieNoticeError=error;}
async function importCookiesFromFile(){
  if(!native||cookieBusy)return;
  if(!cookieImportPassword.trim()){setCookieNotice('Enter the .ckz password first.',true);return;}
  cookieBusy='file';setCookieNotice('');
  try{
    const preview=await invoke<CookiePreview|null>('cookie_import_file',{password:cookieImportPassword});
    if(preview)cookiePreview=preview;
  }catch(error){setCookieNotice(extensionMessage(error),true);}
  finally{cookieBusy='';}
}
async function importCookiesFromPaste(){
  if(!native||cookieBusy)return;
  if(!cookieImportPassword.trim()){setCookieNotice('Enter the .ckz password first.',true);return;}
  if(!cookiePasteText.trim()){setCookieNotice('Paste the contents of a .ckz file first.',true);return;}
  cookieBusy='paste';setCookieNotice('');
  try{cookiePreview=await invoke<CookiePreview>('cookie_import_paste',{text:cookiePasteText,password:cookieImportPassword});}
  catch(error){setCookieNotice(extensionMessage(error),true);}
  finally{cookieBusy='';}
}
async function confirmCookieImport(){
  if(!native||cookieBusy)return;
  cookieBusy='confirm';setCookieNotice('');
  try{
    const result=await invoke<CookieResult>('cookie_import_confirm');
    cookiePreview=null;cookiePasteText='';cookieImportPassword='';
    const parts=[`Imported ${result.imported} of ${result.imported+result.skipped+result.failed} cookies.`];
    if(result.skipped)parts.push(`${result.skipped} skipped.`);
    if(result.failed)parts.push(`${result.failed} failed.`);
    setCookieNotice(parts.join(' '),result.failed>0);
  }catch(error){setCookieNotice(extensionMessage(error),true);}
  finally{cookieBusy='';}
}
async function cancelCookieImport(){
  cookiePreview=null;
  if(native)await invoke('cookie_import_cancel').catch(()=>{});
}
async function backupCookies(){
  if(!native||cookieBusy)return;
  if(backupPassword.trim().length<8){setCookieNotice('Backup password must be at least 8 characters.',true);return;}
  if(backupPassword.trim()!==backupConfirmPassword.trim()){setCookieNotice('Passwords do not match.',true);return;}
  cookieBusy='backup';setCookieNotice('');
  try{
    const name=await invoke<string|null>('cookie_backup',{password:backupPassword,confirmPassword:backupConfirmPassword});
    backupPassword='';backupConfirmPassword='';
    if(name)setCookieNotice(`Backup saved to ${name}.`);
  }catch(error){setCookieNotice(extensionMessage(error),true);}
  finally{cookieBusy='';}
}

async function loadExtensions(){
  if(!native||extensionsState==='loading')return;
  extensionsState='loading';
  extensionsNoticeError=false;
  try{
    extensions=await invoke<ExtensionInfo[]>('extensions_list');
    extensionsState='ready';
  }catch(error){
    extensionsState='error';
    extensionsNoticeError=true;
    extensionsNotice=extensionMessage(error);
  }
}

async function addExtension(){
  if(!native||extensionBusy||webstoreBusy)return;
  extensionBusy='add';
  extensionsNoticeError=false;
  extensionsNotice='';
  try{
    const list=await invoke<ExtensionInfo[]|null>('extensions_install');
    if(list){
      extensions=list;
      extensionsState='ready';
      extensionsNotice='Extension loaded. Reload an open page to apply it.';
    }
  }catch(error){
    extensionsNoticeError=true;
    extensionsNotice=extensionMessage(error);
  }finally{
    extensionBusy='';
  }
}

function validStoreInput(value:string){
  const input=value.trim();
  if(/^[a-p]{32}$/.test(input))return true;
  try{
    const url=new URL(input);
    if(!['http:','https:'].includes(url.protocol))return false;
    if(!['chromewebstore.google.com','chrome.google.com'].includes(url.hostname.toLowerCase()))return false;
    const last=url.pathname.split('/').filter(Boolean).pop()??'';
    return /^[a-p]{32}$/.test(last);
  }catch{return false;}
}

$: webstoreValid=validStoreInput(webstoreInput);
$: userExtensions=extensions.filter(extension=>!extension.builtIn);
$: builtinExtensions=extensions.filter(extension=>extension.builtIn);
$: if(section!=='Extensions')requestCloseExtensionMenu();

function clearInstallError(){
  if(extensionsNoticeError){extensionsNotice='';extensionsNoticeError=false;}
}

async function installFromWebstore(){
  if(!native||webstoreBusy)return;
  const input=webstoreInput.trim();
  if(!input||!validStoreInput(input))return;
  webstoreBusy=true;
  extensionsNoticeError=false;
  extensionsNotice='';
  try{
    extensions=await invoke<ExtensionInfo[]>('extensions_install_webstore',{input});
    extensionsState='ready';
    webstoreInput='';
    extensionsNotice='Extension installed. Reload an open page to apply it.';
  }catch(error){
    extensionsNoticeError=true;
    extensionsNotice=extensionMessage(error);
  }finally{
    webstoreBusy=false;
  }
}

async function toggleExtension(extension:ExtensionInfo){
  if(!native||extensionBusy)return;
  extensionBusy=extension.id;
  extensionsNotice='';
  extensionsNoticeError=false;
  try{extensions=await invoke<ExtensionInfo[]>('extensions_set_enabled',{id:extension.id,enabled:!extension.enabled});}
  catch(error){extensionsNoticeError=true;extensionsNotice=extensionMessage(error);}
  finally{extensionBusy='';}
}

async function removeExtension(extension:ExtensionInfo){
  if(!native||extensionBusy)return;
  extensionBusy=extension.id;
  extensionsNotice='';
  extensionsNoticeError=false;
  try{extensions=await invoke<ExtensionInfo[]>('extensions_remove',{id:extension.id});extensionRemoveId='';}
  catch(error){extensionsNoticeError=true;extensionsNotice=extensionMessage(error);}
  finally{extensionBusy='';}
}

function requestCloseExtensionMenu(){
  if(!openMenuId)return;
  leavingMenuId=openMenuId;openMenuId='';
  clearTimeout(menuCloseTimer);
  menuCloseTimer=setTimeout(()=>{leavingMenuId='';},140);
}

async function toggleMenu(id:string){
  if(openMenuId===id){requestCloseExtensionMenu();return;}
  clearTimeout(menuCloseTimer);leavingMenuId='';openMenuId=id;
  await tick();
  document.getElementById(`extension-menu-${id}`)?.querySelector<HTMLElement>('button')?.focus();
}

async function openExtensionPage(extension:ExtensionInfo,kind:'popup'|'options'){
  requestCloseExtensionMenu();
  if(!native)return;
  extensionsNoticeError=false;
  extensionsNotice='';
  try{
    const result=await invoke<ExtensionPageResult>('extensions_open_page',{id:extension.id,kind,tabs:extensionTabs});
    window.dispatchEvent(new CustomEvent('drift-extension-page',{detail:{open:result.open,kind:result.kind}}));
  }catch(error){
    extensionsNoticeError=true;
    extensionsNotice=extensionMessage(error);
  }
}

async function copyExtensionId(extension:ExtensionInfo){
  requestCloseExtensionMenu();
  try{
    await navigator.clipboard.writeText(extension.id);
    extensionsNoticeError=false;
    extensionsNotice='Extension ID copied.';
  }catch{
    extensionsNoticeError=true;
    extensionsNotice='Could not copy the extension ID.';
  }
}

function closeMenuOnOutsideClick(event:MouseEvent){
  if(openMenuId&&!(event.target as Element).closest('.extension-menu-wrap'))requestCloseExtensionMenu();
}

function menuKeydown(event:KeyboardEvent,extension:ExtensionInfo){
  if(event.key==='Escape'){
    event.preventDefault();
    requestCloseExtensionMenu();
    void tick().then(()=>document.getElementById(`extension-menu-button-${extension.id}`)?.focus());
  }else if(event.key==='ArrowDown'||event.key==='ArrowUp'){
    event.preventDefault();
    const items=[...(event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
    const index=items.indexOf(document.activeElement as HTMLButtonElement);
    const next=event.key==='ArrowDown'?(index+1)%items.length:(index-1+items.length)%items.length;
    items[next]?.focus();
  }
}

$: if(section==='Extensions'&&native&&extensionsState==='idle')void loadExtensions();
$: if(section==='Browsing'&&native&&!browsingLoaded){browsingLoaded=true;void loadBrowsingExtras();}
$: if(section!=='History'){confirmClear=false;historyQuery='';}
let lastNavSection='';
$: if(section!==lastNavSection){
  const arrived=section;lastNavSection=section;
  const group=navGroups.find(g=>g.items.includes(arrived));
  if(group&&!openNavGroups[group.label])openNavGroups={...openNavGroups,[group.label]:true};
}
export let section='Appearance';
export let layout:'side'|'top'='side';
export let background='wallpaper';
export let blurBackground=false;
export let liquidGlass=false;
export let backgroundTint=true;
export let showNewTabGreeting=true;
export let glyphLayout:'off'|'island'|'card'='island';
export let wallpaper='';
export let profileName='';
export let avatar='';
export let banner='';
export let engine='google';
export let density='comfortable';
export let toolbar='standard';
export let iconStyle='outline';
export let showHome=true;
export let closeButtons:'hover'|'always'='hover';
export let reduceMotion=false;
export let linkTarget:'tab'|'same'='tab';
export let rememberHistory=true;
export let searchSuggestions=true;
export let sleepMinutes=0;
export let extensionTabs:ExtensionTabInfo[]=[];
export let theme:'off'|'christmas'='off';
export let importPins:()=>void;
export let dismiss:()=>void;
export let updateImage:(event:Event,kind:'wallpaper'|'avatar'|'banner'|'shortcut')=>void;
export let pinCount=0;
// Settings sidebar: every category is a collapsible group with the same
// small toggle header.
const navGroups:{label:string;items:string[]}[]=[
  {label:'Interface',items:['Appearance','Themes']},
  {label:'Browsing',items:['Search','Browsing','Cookies']},
  {label:'Library & data',items:['Shortcuts','History']},
  {label:'General',items:['Profile','About']},
  {label:'Beta',items:['Extensions']},
];
let openNavGroups:Record<string,boolean>={'Interface':true,'Browsing':true,'Beta':false,'Library & data':true,'General':true};
function toggleNavGroup(label:string){openNavGroups={...openNavGroups,[label]:!openNavGroups[label]};}
const variations=[{key:'wallpaper',title:'Default wallpaper',hint:'Courtyard photo'},{key:'custom',title:'Custom image',hint:'Choose a photo from your computer.'},{key:'plain',title:'Plain',hint:'Solid dark background'}];
</script>

{#snippet choices(label: string, options: Record<string, string>, value: string, choose: (key: string) => void)}
  <div class="segments" role="group" aria-label={label}>
    {#each Object.entries(options) as [key, text] (key)}
      <button type="button" aria-pressed={value===key} on:click={()=>choose(key)}>{text}</button>
    {/each}
  </div>
{/snippet}

{#snippet extensionRow(extension: ExtensionInfo)}
  <li class="extension-row" class:disabled={!extension.enabled}>
    <span class="extension-icon" aria-hidden="true">
      {#if extension.icon}<img src={extension.icon} alt="" />{:else}{(extension.name.trim().slice(0,1)||'?').toUpperCase()}{/if}
    </span>
    <span class="extension-meta">
      <strong title={extension.name}>{extension.name||'Unnamed extension'}</strong>
      {#if extension.description}<small title={extension.description}>{extension.description}</small>{/if}
    </span>
    {#if extensionRemoveId===extension.id}
      <span class="extension-confirm">
        <button type="button" class="secondary" on:click={()=>extensionRemoveId=''}>Cancel</button>
        <button type="button" class="secondary clear-confirm" disabled={extensionBusy===extension.id} on:click={()=>removeExtension(extension)}>{extensionBusy===extension.id?'Removing…':'Remove'}</button>
      </span>
    {:else}
      <button type="button" class="extension-switch" role="switch" aria-checked={extension.enabled} aria-label={`${extension.name||'Unnamed extension'}: ${extension.enabled?'enabled':'disabled'}`} title={extension.enabled?'Disable extension':'Enable extension'} disabled={extensionBusy===extension.id||!native} on:click={()=>toggleExtension(extension)}><span aria-hidden="true"></span></button>
      <span class="extension-menu-wrap">
        <button type="button" id={`extension-menu-button-${extension.id}`} class="extension-overflow" aria-haspopup="menu" aria-expanded={openMenuId===extension.id} aria-label={`More actions for ${extension.name||'Unnamed extension'}`} on:click={()=>toggleMenu(extension.id)}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><circle data-icon-fill="" cx="5" cy="12" r="1.8"/><circle data-icon-fill="" cx="12" cy="12" r="1.8"/><circle data-icon-fill="" cx="19" cy="12" r="1.8"/></svg>
        </button>
        {#if openMenuId===extension.id||leavingMenuId===extension.id}
          <span class="extension-menu" class:menu-exit={leavingMenuId===extension.id&&openMenuId!==extension.id} role="menu" tabindex="-1" id={`extension-menu-${extension.id}`} aria-label={`More actions for ${extension.name||'Unnamed extension'}`} on:keydown={(event)=>menuKeydown(event,extension)}>
            {#if extension.popup}<button type="button" role="menuitem" disabled={!extension.enabled} title={extension.enabled?'':'Enable this extension first'} on:click={()=>openExtensionPage(extension,'popup')}>Config</button>{/if}
            {#if extension.optionsPage}<button type="button" role="menuitem" disabled={!extension.enabled} title={extension.enabled?'':'Enable this extension first'} on:click={()=>openExtensionPage(extension,'options')}>Options</button>{/if}
            <button type="button" role="menuitem" on:click={()=>copyExtensionId(extension)}>Copy ID</button>
            {#if !extension.builtIn}<button type="button" role="menuitem" on:click={()=>{requestCloseExtensionMenu();extensionRemoveId=extension.id;}}>Remove</button>{/if}
          </span>
        {/if}
      </span>
    {/if}
  </li>
{/snippet}

{#snippet profileEdit()}
  <span class="profile-edit" aria-hidden="true">
    <svg viewBox="0 0 24 24"><path data-icon-fill="" d="m15 5 4 4M4 20l1-5L16 4a2.8 2.8 0 0 1 4 4L9 19z"/></svg>
  </span>
{/snippet}

{#snippet navIcon(name: string)}
  <svg viewBox="0 0 24 24" aria-hidden="true">
    {#if name==='Appearance'}<rect x="4" y="5" width="16" height="14" rx="2.5"/><path data-icon-fill="" d="m4 15 5-5 4 4 3-2 4 4v.5a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 16.5z"/>
    {:else if name==='Themes'}<path d="M12 3.5 13.7 9l5.3 1.7-5.3 1.7L12 18l-1.7-5.6L5 10.7 10.3 9z"/><path d="M18.5 3.5v3M17 5h3M6 16v3M4.5 17.5h3"/>
    {:else if name==='Shortcuts'}<rect x="5" y="5" width="5" height="5" rx="1.25" data-icon-fill=""/><rect x="14" y="5" width="5" height="5" rx="1.25" data-icon-fill=""/><rect x="5" y="14" width="5" height="5" rx="1.25" data-icon-fill=""/><rect x="14" y="14" width="5" height="5" rx="1.25" data-icon-fill=""/>
    {:else if name==='Search'}<circle data-icon-fill="" cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4 4"/>
    {:else if name==='Browsing'}<circle cx="12" cy="12" r="8"/><path d="M4 12h16"/><ellipse cx="12" cy="12" rx="3.4" ry="8"/>
    {:else if name==='Extensions'}<path d="M9 5a2.5 2.5 0 0 1 5 0v1h2.5A1.5 1.5 0 0 1 18 7.5V10h-1a2.5 2.5 0 0 0 0 5h1v2.5a1.5 1.5 0 0 1-1.5 1.5H14v-1a2.5 2.5 0 0 0-5 0v1H6.5A1.5 1.5 0 0 1 5 17.5V15h1a2.5 2.5 0 0 0 0-5H5V7.5A1.5 1.5 0 0 1 6.5 6H9z"/>
    {:else if name==='Cookies'}<circle cx="12" cy="12" r="8"/><circle data-icon-fill="" cx="9" cy="9" r="1.1"/><circle data-icon-fill="" cx="15" cy="10" r="1.1"/><circle data-icon-fill="" cx="10.5" cy="15" r="1.1"/>
    {:else if name==='History'}<circle cx="12" cy="12" r="8"/><path d="M12 7.5V12l3 2"/>
    {:else if name==="About"}<circle cx="12" cy="12" r="8"/><path d="M12 12v4m0-8h.01"/>{:else}<circle data-icon-fill="" cx="12" cy="9" r="3"/><path data-icon-outline-only d="M6 19v-1.5a6 5 0 0 1 12 0V19"/><path data-icon-filled-only d="M5 19a7 5.5 0 0 1 14 0 1 1 0 0 1-1 1H6a1 1 0 0 1-1-1z"/>
    {/if}
  </svg>
{/snippet}

{#snippet resetImage(label: string, reset: () => void)}
  <button class="image-reset" type="button" aria-label={label} title={label} on:click={reset}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 4v6h6M4 10a8 8 0 1 1 1.5 8"/></svg>
  </button>
{/snippet}

<svelte:window on:click={closeMenuOnOutsideClick} />

<section class="preferences" aria-label="Drift settings">
  <nav aria-label="Settings sections" class="pref-nav">
    <div class="pref-nav-title" aria-hidden="true">Settings</div>
    {#each navGroups as group}
      <button type="button" class="nav-group-toggle" aria-expanded={!!openNavGroups[group.label]} aria-label={`${group.label} settings group`} on:click={()=>toggleNavGroup(group.label)}>
        <span>{group.label}</span>
        <svg class="nav-group-chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>
      </button>
      <div class="nav-group-items" class:collapsed={!openNavGroups[group.label]}>
        {#each group.items as name}
          <button class:selected={section===name} aria-label={name} title={name} aria-current={section===name?'page':undefined} on:click={()=>section=name}>
            {@render navIcon(name)}<span>{name}</span>
          </button>
        {/each}
      </div>
    {/each}
  </nav>
  <div class="pref-body">
    <header class="pref-header">
      <h1>{section}</h1>
      <button class="pref-close" on:click={dismiss} aria-label="Close settings" title="Close settings (Esc)">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18"/></svg>
      </button>
    </header>
    {#key section}<div class="pref-page">
    {#if section==='Appearance'}
      <section class="appearance-section" aria-labelledby="appearance-new-tab">
        <h2 id="appearance-new-tab">New tab</h2>
        <div class="background-options">
          {#each variations as v}
            <button class="option" on:click={()=>background=v.key} aria-pressed={background===v.key}>
              <span class={'sample '+v.key}>{#if v.key==='custom'&&wallpaper}<img src={wallpaper} alt="" />{/if}</span>
              <span class="option-text"><strong>{v.title}</strong><span>{v.hint}</span></span>
              <span class="choice-mark" aria-hidden="true"><svg viewBox="0 0 16 16"><path d="m4 8 2.5 2.5L12 5"/></svg></span>
            </button>
          {/each}
        </div>
        {#if background==='custom'}<label class="file-button">Choose background<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" on:change={(e)=>updateImage(e,'wallpaper')} /></label>{/if}
        <div class="setting-line wallpaper-blur">
          <span>Blur wallpaper</span>
          {@render choices('Blur wallpaper', {off:'Off', on:'On'}, blurBackground?'on':'off', value=>blurBackground=value==='on')}
        </div>
        <div class="setting-line">
          <span><strong>Tint browser to background</strong><small>Colours the toolbar and tabs from your background's main colour.</small></span>
          {@render choices('Tint browser to background', {off:'Off', on:'On'}, backgroundTint?'on':'off', value=>backgroundTint=value==='on')}
        </div>
        <div class="setting-line">
          <span>New tab greeting</span>
          {@render choices('New tab greeting', {off:'Off', on:'On'}, showNewTabGreeting?'on':'off', value=>showNewTabGreeting=value==='on')}
        </div>
        <div class="setting-line">
          <span>Glyph playback</span>
          {@render choices('Glyph playback', {off:'Off', island:'Island', card:'Corner card'}, glyphLayout, value=>glyphLayout=value==='card'||value==='off'?value:'island')}
        </div>
      </section>
      <section class="appearance-section" aria-labelledby="appearance-tabs">
        <h2 id="appearance-tabs">Tabs</h2>
        <div class="setting-line">
          <span>Tabs position</span>
          {@render choices('Tabs position', {side:'Side', top:'Top'}, layout, (key)=>layout=key==='top'?'top':'side')}
        </div>
        <div class="setting-line">
          <span>Tab close buttons</span>
          {@render choices('Tab close buttons', {hover:'On hover', always:'Always'}, closeButtons, (key)=>closeButtons=key==='always'?'always':'hover')}
        </div>
      </section>
      <section class="appearance-section" aria-labelledby="appearance-toolbar">
        <h2 id="appearance-toolbar">Toolbar</h2>
        <div class="setting-line">
          <span>Toolbar style</span>
          {@render choices('Toolbar style', {standard:'Standard', minimal:'Minimal'}, toolbar, (key)=>toolbar=key)}
        </div>
        <div class="setting-line">
          <span>Toolbar spacing</span>
          {@render choices('Toolbar spacing', {comfortable:'Comfortable', compact:'Compact'}, density, (key)=>density=key)}
        </div>
        <div class="setting-line">
          <span>Icon style</span>
          {@render choices('Icon style', {outline:'Outline', filled:'Filled'}, iconStyle, (key)=>iconStyle=key)}
        </div>
      </section>
      <section class="appearance-section" aria-labelledby="appearance-window">
        <h2 id="appearance-window">Window</h2>
        <div class="setting-line">
          <span>Home button</span>
          {@render choices('Home button', {show:'Show', hide:'Hide'}, showHome?'show':'hide', (key)=>showHome=key==='show')}
        </div>
      </section>
      <section class="appearance-section" aria-labelledby="appearance-accessibility">
        <h2 id="appearance-accessibility">Accessibility</h2>
        <div class="setting-line">
          <span>Motion</span>
          {@render choices('Motion', {full:'Full', reduced:'Reduced'}, reduceMotion?'reduced':'full', (key)=>reduceMotion=key==='reduced')}
        </div>
      </section>
    {:else if section==='Themes'}
      <section class="appearance-section" aria-labelledby="theme-heading">
        <h2 id="theme-heading">Browser theme</h2>
        <div class="background-options theme-options">
          {#each [false,true] as glass}
            <button class="option" aria-pressed={liquidGlass===glass} on:click={()=>liquidGlass=glass}>
              <span class="sample theme-sample browser-preview" class:glass aria-hidden="true"></span>
              <span class="option-text"><strong>{glass?'Liquid Glass':'Standard'}</strong></span>
              <span class="choice-mark" aria-hidden="true"><svg viewBox="0 0 16 16"><path d="m4 8 2.5 2.5L12 5"/></svg></span>
            </button>
          {/each}
        </div>
      </section>
      <section class="appearance-section" aria-labelledby="new-tab-theme">
        <h2 id="new-tab-theme">New tab theme</h2>
        <div class="background-options theme-options">
          <button class="option" aria-pressed={theme==='off'} on:click={()=>theme='off'}>
            <span class="sample theme-sample" aria-hidden="true"></span>
            <span class="option-text"><strong>Off</strong><span>Use your chosen background.</span></span>
            <span class="choice-mark" aria-hidden="true"><svg viewBox="0 0 16 16"><path d="m4 8 2.5 2.5L12 5"/></svg></span>
          </button>
          <button class="option" aria-pressed={theme==='christmas'} on:click={()=>theme='christmas'}>
            <span class="sample theme-sample christmas" aria-hidden="true" style={`background-image:url(${christmasPreview})`}></span>
            <span class="option-text"><strong>Christmas 2026</strong><span>A festive scene on the new tab.</span></span>
            <span class="choice-mark" aria-hidden="true"><svg viewBox="0 0 16 16"><path d="m4 8 2.5 2.5L12 5"/></svg></span>
          </button>
        </div>
        <p class="theme-note">Browser and new tab themes can be combined. Websites keep their own appearance.</p>
      </section>
    {:else if section==='Shortcuts'}
      <div class="pref-group">
        <div class="setting-line"><span><strong>Saved sites</strong><small>{pinCount} {pinCount===1?'shortcut':'shortcuts'} on your new-tab page</small></span></div>
        <div class="setting-line"><span><strong>Import bookmarks</strong><small>Choose an HTML export from another browser.</small></span><button class="secondary" on:click={importPins}>Import</button></div>
      </div>
    {:else if section==='Browsing'}
      <div class="pref-group">
        <div class="setting-line search-setting">
          <span><strong>Open links in</strong><small>For links that ask for a new window, like comment links.</small></span>
          {@render choices('Open links in', {tab:'New tab', same:'Current tab'}, linkTarget, (key)=>linkTarget=key==='same'?'same':'tab')}
        </div>
        <div class="setting-line search-setting">
          <span><strong>Remember browsing history</strong><small>Store visits and searches for the History section.</small></span>
          {@render choices('Remember browsing history', {on:'On', off:'Off'}, rememberHistory?'on':'off', (key)=>rememberHistory=key==='on')}
        </div>
        <div class="setting-line search-setting">
          <span><strong>Sleep inactive tabs</strong><small>Unload tabs you haven't used for this long. Pinned, playing, and downloading tabs stay awake.</small></span>
          {@render choices('Sleep inactive tabs', {off:'Never','5':'5 min','15':'15 min','30':'30 min','60':'1 hour'}, sleepMinutes?String(sleepMinutes):'off', (key)=>sleepMinutes=key==='off'?0:Number(key))}
        </div>
        <div class="setting-line search-setting">
          <span><strong>Default browser</strong><small>{defaultBrowser===null?'Checking…':defaultBrowser?'Drift is the default browser.':'Drift is not the default browser.'} Windows may ask you to confirm in Settings.</small></span>
          <span class="cookie-actions" style="margin:0">
            <button type="button" class="secondary" disabled={!native||defaultBusy} on:click={setDefaultBrowser}>{defaultBusy?'Working…':'Make default'}</button>
            <button type="button" class="secondary" disabled={!native} on:click={openDefaultAppsSettings}>Windows Settings</button>
          </span>
        </div>
        {#if extChoices.length}
        <div class="setting-line search-setting">
          <span><strong>External apps always allowed</strong><small>Sites allowed to open other apps without asking first.</small></span>
        </div>
        {#each extChoices as choice (choice.scheme+'|'+choice.origin)}
        <div class="setting-line">
          <span>{choice.scheme} · {choice.origin}</span>
          <button type="button" class="secondary" on:click={()=>forgetExtChoice(choice)}>Forget</button>
        </div>
        {/each}
        {/if}
      </div>
    {:else if section==='Extensions'}
      <p class="extensions-lead">Popups and options pages open in a small window. Drift gives them a snapshot of your tabs from when they were opened, so <code>chrome.tabs.query</code>, <code>chrome.tabs.get</code> and <code>chrome.tabs.getCurrent</code> report your pages instead of the popup itself; tab changes after a popup opens aren't reflected until it is reopened.</p>
      <form class="extensions-install" on:submit|preventDefault={installFromWebstore}>
        <input type="text" bind:value={webstoreInput} placeholder="Paste a Chrome Web Store link or ID" aria-label="Chrome Web Store link or ID" autocomplete="off" spellcheck="false" disabled={webstoreBusy||!native} on:input={clearInstallError} />
        <button type="submit" class="extensions-add" class:ready={webstoreValid} aria-busy={webstoreBusy||undefined} disabled={webstoreBusy||!webstoreValid||!native}>{#if webstoreBusy}<span class="extensions-spinner" aria-hidden="true"></span>Installing…{:else}Add{/if}</button>
      </form>
      <button type="button" class="extensions-folder-link" on:click={addExtension} disabled={extensionBusy==='add'||webstoreBusy||!native}>{extensionBusy==='add'?'Choosing…':'Load from folder'}</button>
      {#if extensionsNotice}<p class="extensions-message" class:error={extensionsNoticeError} role={extensionsNoticeError?'alert':'status'}>{extensionsNotice}</p>{/if}
      {#if !native}
        <p class="extensions-empty">Available in the Windows app. Extensions load through the WebView2 engine.</p>
      {:else if extensionsState==='loading'&&!extensions.length}
        <p class="extensions-status" role="status">Reading extensions…</p>
      {:else if extensionsState==='error'&&!extensions.length}
        <button type="button" class="secondary extensions-retry" on:click={loadExtensions}>Try again</button>
      {:else}
        {#if userExtensions.length}
          <ul class="extensions-list" aria-label="Extensions">
            {#each userExtensions as extension (extension.id)}
              {@render extensionRow(extension)}
            {/each}
          </ul>
        {:else}
          <p class="extensions-empty">No extensions yet. Paste a Web Store link above to add one.</p>
        {/if}
        {#if builtinExtensions.length}
          <h2 class="extensions-heading" id="extensions-builtin-heading">Built in</h2>
          <ul class="extensions-list" aria-labelledby="extensions-builtin-heading">
            {#each builtinExtensions as extension (extension.id)}
              {@render extensionRow(extension)}
            {/each}
          </ul>
        {/if}
      {/if}
    {:else if section==='Cookies'}
      <p class="extensions-lead">Import or back up cookies for all sites in one encrypted .ckz file, compatible with the “Cookie Backup and Restore” Chrome extension.</p>
      {#if cookieNotice}<p class="extensions-message" class:error={cookieNoticeError} role={cookieNoticeError?'alert':'status'}>{cookieNotice}</p>{/if}
      <section class="appearance-section" aria-labelledby="cookies-import-heading">
        <h2 id="cookies-import-heading">Import cookies</h2>
        <label class="cookie-field">.ckz password
          <input type="password" bind:value={cookieImportPassword} placeholder="Password" autocomplete="off" disabled={!native||!!cookieBusy} />
        </label>
        <div class="cookie-actions">
          <button type="button" class="secondary" disabled={!native||!!cookieBusy||!cookieImportPassword.trim()} on:click={importCookiesFromFile}>{cookieBusy==='file'?'Choosing…':'Choose .ckz file…'}</button>
        </div>
        <p class="cookie-fallback-line">
          <button type="button" class="cookie-fallback" aria-expanded={cookiePasteOpen} on:click={()=>cookiePasteOpen=!cookiePasteOpen}>{cookiePasteOpen?'Hide the paste box':"Can't upload a CKZ File?"}</button>
        </p>
        {#if cookiePasteOpen}
          <label class="cookie-field">Paste the contents of your .ckz file
            <textarea rows="6" spellcheck="false" bind:value={cookiePasteText} disabled={!native||!!cookieBusy} placeholder={'{"iv":"…","v":1,"iter":10000,"ks":256,"ts":64,"mode":"ccm","adata":"","cipher":"aes","salt":"…","ct":"…"}'}></textarea>
          </label>
          <div class="cookie-actions">
            <button type="button" class="secondary" disabled={!native||!!cookieBusy||!cookieImportPassword.trim()||!cookiePasteText.trim()} on:click={importCookiesFromPaste}>{cookieBusy==='paste'?'Reading…':'Import pasted cookies'}</button>
          </div>
        {/if}
        {#if cookiePreview}
          <div class="cookie-confirm" role="alertdialog" aria-labelledby="cookie-confirm-title">
            <strong id="cookie-confirm-title">Import these cookies?</strong>
            <p>This file contains cookies for {cookiePreview.sites} {cookiePreview.sites===1?'site':'sites'} ({cookiePreview.cookies} {cookiePreview.cookies===1?'cookie':'cookies'}{cookiePreview.skipped?`, ${cookiePreview.skipped} skipped`:''}). Import all of them?</p>
            <div class="cookie-confirm-actions">
              <button type="button" class="secondary" disabled={!!cookieBusy} on:click={cancelCookieImport}>Cancel</button>
              <button type="button" class="secondary clear-confirm" disabled={!!cookieBusy} on:click={confirmCookieImport}>{cookieBusy==='confirm'?'Importing…':'Import cookies'}</button>
            </div>
          </div>
        {/if}
      </section>
      <section class="appearance-section" aria-labelledby="cookies-backup-heading">
        <h2 id="cookies-backup-heading">Backup cookies</h2>
        <label class="cookie-field">Backup password
          <input type="password" bind:value={backupPassword} placeholder="At least 8 characters" autocomplete="new-password" disabled={!native||!!cookieBusy} />
        </label>
        <label class="cookie-field">Confirm backup password
          <input type="password" bind:value={backupConfirmPassword} placeholder="Confirm password" autocomplete="new-password" disabled={!native||!!cookieBusy} />
        </label>
        <div class="cookie-actions">
          <button type="button" class="secondary" disabled={!native||!!cookieBusy||backupPassword.trim().length<8||backupPassword.trim()!==backupConfirmPassword.trim()} on:click={backupCookies}>{cookieBusy==='backup'?'Backing up…':'Backup cookies'}</button>
        </div>
        <p class="cookie-note">You'll need this password to restore the backup. Confirming with Windows Hello or PIN is required before exporting.</p>
      </section>
    {:else if section==='History'}
      {#if historyEntries.length}
        <div class="history-toolbar">
          <label class="history-search">
            <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4 4"/></svg>
            <input type="text" bind:value={historyQuery} bind:this={historySearchInput} placeholder="Search history" aria-label="Search history" autocomplete="off" spellcheck="false" />
            {#if historyQuery}<button type="button" class="history-search-clear" aria-label="Clear search" title="Clear search" on:click={()=>historyQuery=''}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18"/></svg></button>{/if}
          </label>
          {#if confirmClear}
            <span class="history-clear-confirm">
              <strong>Clear all history?</strong>
              <button type="button" class="secondary" bind:this={cancelButton} on:click={()=>setClearConfirmation(false)}>Cancel</button>
              <button type="button" class="secondary clear-confirm" on:click={eraseHistory}>Clear history</button>
            </span>
          {:else}
            <button type="button" class="secondary" bind:this={clearButton} on:click={()=>setClearConfirmation(true)}>Clear history</button>
          {/if}
        </div>
        {#if filteredHistoryEntries.length}
          {#each historyGroups as group (group.key)}
            <section class="history-group" aria-label={group.label}>
              <h2 class="history-group-heading">{group.label}</h2>
              <ul class="history-list" aria-label="Browsing history">
                {#each group.entries as entry (entry.url)}
                  <li class="history-row">
                    <button type="button" class="history-entry" title={entry.url} aria-label={`Open ${entry.title}`} on:click={()=>openHistoryEntry(entry.url)}>
                      <span class="history-icon" aria-hidden="true"><SiteIcon url={entry.url} icon={pageIcons.get(siteKey(entry.url))} lookup/></span>
                      <span class="history-detail"><strong>{entry.title}</strong><span class="history-host">{historyHost(entry.url)}</span></span>
                      <time class="history-time" datetime={new Date(entry.visitedAt).toISOString()}>{visitTime.format(entry.visitedAt)}</time>
                    </button>
                    <button type="button" class="history-remove" title="Remove from history" aria-label={`Remove ${entry.title} from history`} on:click={()=>eraseHistoryEntry(entry.url)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18"/></svg></button>
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        {:else}
          <p class="history-empty">No matching results</p>
        {/if}
      {:else}
        <p class="history-empty" tabindex="-1" bind:this={emptyMessage}><strong>No history yet</strong><span>Sites and searches you open in Drift will appear here.</span></p>
      {/if}
    {:else if section==='About'}
      <About />
    {:else if section==='Search'}
      <div class="pref-group">
        <div class="setting-line search-setting">
          <span><strong>Default search engine</strong><small>Used in the address bar and on new tabs.</small></span>
          {@render choices('Default search engine', {google:'Google', duckduckgo:'DuckDuckGo', bing:'Bing'}, engine, (key)=>engine=key)}
        </div>
        <div class="setting-line search-setting">
          <span><strong>Search suggestions</strong><small>Asks {engine === 'duckduckgo' ? 'DuckDuckGo' : engine === 'bing' ? 'Bing' : 'Google'} for suggestions as you type. Your history and shortcuts still match locally when this is off.</small></span>
          {@render choices('Search suggestions', {on:'On', off:'Off'}, searchSuggestions?'on':'off', (key)=>searchSuggestions=key==='on')}
        </div>
      </div>
    {:else}
      <div class="profile-card">
        <div class="profile-media">
          <button class="banner profile-image" type="button" aria-label="Choose profile banner" title="Choose profile banner" bind:this={bannerEdit} on:click={()=>bannerInput.click()}>
            {#if banner}<img src={banner} alt="" draggable="false"/>{/if}
            {@render profileEdit()}
          </button>
          <input type="file" hidden accept="image/png,image/jpeg,image/webp,image/gif" bind:this={bannerInput} on:change={(e)=>updateImage(e,'banner')}/>
          {#if banner}{@render resetImage('Reset profile banner', ()=>{bannerEdit.focus();banner='';})}{/if}
        </div>
        <div class="profile-id">
          <div class="profile-media avatar-media">
            <button class="avatar profile-image" type="button" aria-label="Choose profile picture" title="Choose profile picture" bind:this={avatarEdit} on:click={()=>avatarInput.click()}>
              {#if avatar}<img src={avatar} alt="" draggable="false"/>{:else}{(profileName.trim().slice(0,1)||'D').toUpperCase()}{/if}
              {@render profileEdit()}
            </button>
            <input type="file" hidden accept="image/png,image/jpeg,image/webp,image/gif" bind:this={avatarInput} on:change={(e)=>updateImage(e,'avatar')}/>
            {#if avatar}{@render resetImage('Reset profile picture', ()=>{avatarEdit.focus();avatar='';})}{/if}
          </div>
          <strong>{profileName.trim()||'Drift profile'}</strong>
        </div>
      </div>
      <div class="pref-group profile-fields">
        <label class="setting-line"><span>Display name</span><input type="text" maxlength="40" placeholder="Drift profile" bind:value={profileName}/></label>
      </div>
    {/if}
    </div>{/key}
  </div>
</section>
<style>
.preferences {
  --settings-ink:#f0f1f3;
  --settings-muted:#aeb3ba;
  --settings-side:#202226;
  --settings-divider:#2e3238;
  --settings-hover:#393d43;
  --settings-selected:#30343b;
  --settings-focus:#c7c8c7;
  display:grid;
  grid-template-columns:146px minmax(0,1fr);
  grid-template-rows:minmax(0,1fr);
  height:100%;
  padding:7px;
  gap:6px;
  background:var(--settings-side);
  color:var(--settings-ink);
  color-scheme:dark;
}
.pref-nav {
  display:flex;
  flex-direction:column;
  gap:2px;
  min-height:0;
  overflow:auto;
  padding:8px 4px;
}
.pref-nav-title {padding:0 8px 7px;font-size:14px;font-weight:650}
.pref-nav button {
  display:flex;
  align-items:center;
  gap:9px;
  min-height:30px;
  padding:0 9px;
  text-align:left;
  border:0;
  border-radius:6px;
  background:transparent;
  color:var(--settings-muted);
}
.pref-nav button:hover,.pref-close:hover {background:var(--settings-hover);color:var(--settings-ink)}
.pref-nav button.selected {background:var(--settings-selected);color:var(--settings-ink);font-weight:600}
.pref-nav button.selected svg {color:var(--settings-focus)}
.pref-nav .nav-group-toggle {
  justify-content:space-between;min-height:27px;margin-bottom:2px;padding:0 8px;
  background:transparent;color:var(--settings-ink);font-size:12.5px;font-weight:600;
}
.pref-nav .nav-group-toggle:hover {background:var(--settings-hover)}
.pref-nav .nav-group-toggle:focus-visible {background:var(--settings-hover);color:var(--settings-ink)}
.nav-group-chevron {width:14px;height:14px;color:var(--settings-muted);transition:transform var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1))}
.nav-group-toggle[aria-expanded=false] .nav-group-chevron {transform:rotate(-90deg)}
.nav-group-items {
  display:flex;flex-direction:column;gap:1px;margin:0 0 6px 10px;padding-left:6px;
  border-left:1px solid var(--settings-divider);
}
.nav-group-items.collapsed {display:none}
.nav-group-items button {min-height:26px;padding:0 8px;font-size:12.5px}
.pref-nav svg,.pref-close svg,.choice-mark svg,.profile-edit svg,.image-reset svg {
  width:16px;
  height:16px;
  flex:none;
  fill:none;
  stroke:currentColor;
  stroke-linecap:round;
  stroke-linejoin:round;
  stroke-width:1.7;
}
.pref-body {
  min-width:0;
  overflow:auto;
  overscroll-behavior:contain;
  scrollbar-gutter:stable;
  padding:0 18px 16px 22px;
  border-radius:9px;
  background:#141619;
}
.pref-header {position:sticky;top:0;z-index:1;display:flex;align-items:center;justify-content:space-between;gap:10px;padding:11px 0 6px;background:#141619}
h1 {margin:0;font:650 23px/1.2 'Segoe UI Variable Display','Segoe UI',sans-serif;letter-spacing:-.025em}
.pref-close {
  display:grid;
  place-items:center;
  flex:none;
  width:29px;
  margin-right:-18px;
  height:29px;
  padding:0;
  border:0;
  border-radius:6px;
  background:transparent;
  color:var(--settings-muted);
}
.appearance-section:first-of-type {padding-top:12px}
.appearance-section + .appearance-section {margin-top:12px;padding-top:11px;border-top:1px solid rgb(255 255 255 / 8%)}
.appearance-section h2 {margin:0 0 6px;color:var(--settings-muted);font-size:12px;font-weight:600;letter-spacing:.035em}
.background-options {display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:7px}
.option {
  position:relative;
  display:grid;
  align-content:start;
  gap:5px;
  min-width:0;
  padding:6px;
  border:0;
  border-radius:8px;
  background:#202328;
  text-align:left;
  color:inherit;
}
.option:hover {background:#2b2e34}
.option[aria-pressed=true] {background:#353638}
.option-text {display:grid;gap:2px;padding:0 2px}
.option-text strong {font-size:12px;font-weight:600}
.option-text>span,.setting-line small {color:var(--settings-muted);font-size:11.5px;line-height:1.35}
.sample {display:block;height:43px;border-radius:4px;overflow:hidden;background:#323840}
.sample.wallpaper {background:#242424 url('./courtyard.png') center/cover}
.sample.plain {background:#121417}
.theme-options {grid-template-columns:repeat(2,minmax(0,1fr))}
.theme-sample {position:relative;height:52px;background:#17191b;border:1px solid rgb(255 255 255 / 6%)}
.browser-preview {display:grid;place-items:center;background:#242424 url('./courtyard.png') center 30%/cover}
.browser-preview::before {content:"";width:62%;height:18px;border-radius:5px;background:#222428}
.browser-preview.glass::before {border-radius:20px;background:rgb(22 26 32/.35);backdrop-filter:blur(3px) saturate(135%);box-shadow:inset 0 1px rgb(255 255 255/.4),inset 0 0 0 1px rgb(255 255 255/.18),0 3px 6px rgb(0 0 0/.2)}
.theme-sample.christmas {background:#17191b center/cover no-repeat}
.theme-note {margin:10px 0 0;color:var(--settings-muted);font-size:11.5px;line-height:1.4}
.sample img,.banner img,.avatar img {width:100%;height:100%;object-fit:cover;display:block}
.choice-mark {
  position:absolute;
  top:10px;
  right:10px;
  display:none;
  place-items:center;
  width:18px;
  height:18px;
  border-radius:50%;
  background:var(--settings-focus);
  color:#141619;
}
.option[aria-pressed=true] .choice-mark {display:grid}
.choice-mark svg {width:13px;height:13px;stroke-width:2}
.pref-group {border-top:1px solid var(--settings-divider)}
.setting-line {
  display:flex;
  align-items:center;
  justify-content:space-between;
  gap:12px;
  min-height:39px;
  padding:5px 0;
}
.setting-line+.setting-line {border-top:1px solid var(--settings-divider)}
.appearance-section .setting-line + .setting-line {border-top:0}
.setting-line small {display:block;margin-top:3px}
.setting-line input:not([type=file]),.file-button,.secondary {
  min-height:28px;
  background:var(--settings-selected);
  color:var(--settings-ink);
  border:0;
  border-radius:6px;
  padding:0 9px;
  font:inherit;
  font-size:12px;
}
.setting-line input:not([type=file]) {max-width:55%}
.file-button,.secondary {position:relative;display:inline-flex;align-items:center;cursor:pointer;white-space:nowrap}
.file-button:hover,.secondary:hover {background:var(--settings-hover)}
.background-options+.file-button {margin-top:8px}
.wallpaper-blur {margin-top:4px}
.file-button input {position:absolute;opacity:0;inset:0;width:100%;cursor:pointer}
/* Buttons get a filled focus state distinct from the selected state. */
.preferences button:focus-visible,.file-button:has(input:focus-visible) {
  outline:none;
  box-shadow:none;
  background:var(--settings-focus);
  color:#141619;
}
/* Text fields keep their dark fill and show focus with a ring instead. */
.preferences input:focus-visible {
  outline:none;
  background:var(--settings-selected);
  color:var(--settings-ink);
  box-shadow:0 0 0 1px var(--settings-focus) inset;
}
.pref-nav button:focus-visible svg {color:inherit}
.file-button input:focus-visible {outline:none}
.segments {
  display:flex;
  flex-wrap:wrap;
  gap:2px;
  max-width:100%;
  padding:2px;
  border-radius:7px;
  background:#202328;
}
.segments button {
  min-height:24px;
  padding:2px 8px;
  border:0;
  border-radius:5px;
  background:transparent;
  color:var(--settings-muted);
  font-size:12px;
}
.segments button:hover {background:var(--settings-hover);color:var(--settings-ink)}
.segments button[aria-pressed=true]:not(:focus-visible) {background:#414244;color:var(--settings-ink);font-weight:600}
.search-setting {flex-wrap:wrap}
.extensions-lead {margin:8px 0 16px;color:var(--settings-muted);font-size:12px;line-height:1.4}
.extensions-install {display:flex;gap:8px}
.extensions-install input {
  flex:1;min-width:0;height:32px;padding:0 8px;border:0;border-radius:var(--radius-control,8px);
  background:var(--settings-selected);color:var(--settings-ink);font:inherit;font-size:12px;
}
.extensions-install input::placeholder {color:var(--settings-muted)}
.extensions-install input:disabled {opacity:.6}
.extensions-add {
  display:inline-flex;align-items:center;justify-content:center;gap:8px;flex:none;height:32px;padding:0 16px;
  border:0;border-radius:var(--radius-control,8px);background:var(--settings-selected);color:var(--settings-muted);
  font:inherit;font-size:12px;font-weight:600;cursor:pointer;
}
.extensions-add:not(.ready):hover:not(:disabled) {background:var(--settings-hover);color:var(--settings-ink)}
.extensions-add.ready {background:var(--settings-focus);color:#141619}
.extensions-add.ready:hover:not(:disabled) {filter:brightness(1.06)}
.extensions-add:disabled {cursor:default}
.extensions-spinner {
  width:12px;height:12px;flex:none;border-radius:50%;
  border:2px solid rgb(20 22 25 / .3);border-top-color:#141619;
  animation:extensions-spin .7s linear infinite;
}
@keyframes extensions-spin {to {transform:rotate(360deg)}}
.extensions-folder-link {
  margin-top:8px;padding:4px 0;border:0;border-radius:4px;background:transparent;
  color:var(--settings-muted);font:inherit;font-size:12px;cursor:pointer;
}
.extensions-folder-link:hover:not(:disabled) {color:var(--settings-ink);text-decoration:underline}
.extensions-folder-link:disabled {opacity:.6;cursor:default}
.extensions-message {margin:8px 0 0;color:var(--settings-muted);font-size:12px;line-height:1.4}
.extensions-message.error {color:#f0c9c6}
.extensions-empty,.extensions-status {margin:16px 0 0;color:var(--settings-muted);font-size:12px;line-height:1.45}
.extensions-retry {margin-top:16px}
.extensions-heading {margin:16px 0 4px;color:var(--settings-muted);font-size:12px;font-weight:600;letter-spacing:.035em}
.extensions-list {list-style:none;margin:0;padding:0}
/* Rows bleed 8px past the text edge so the hover fill extends without shifting
   the icon or text away from the install row's left and right edges. No border,
   outline or shadow on the row itself: the only line that ever touched it was
   the li+li divider, whose rounded caps read as a box around each extension. */
.extension-row {
  display:flex;align-items:center;gap:8px;min-height:56px;margin-inline:-8px;padding:8px;
  border:0;border-radius:8px;outline:none;box-shadow:none;
}
.extension-row:hover {background:var(--settings-selected)}
.extension-icon {
  display:grid;place-items:center;flex:none;width:32px;height:32px;overflow:hidden;
  border-radius:6px;background:#24272c;color:#e3e6ea;font-size:13px;font-weight:600;
}
.extension-icon img {width:32px;height:32px;object-fit:contain;display:block}
.extension-meta {display:grid;gap:4px;flex:1;min-width:0}
.extension-meta strong,.extension-meta small {overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.extension-meta strong {font-size:13px;font-weight:600}
.extension-meta small {color:var(--settings-muted);font-size:12px}
.extension-row.disabled :is(.extension-icon,.extension-meta) {opacity:.45}
.extension-switch {
  position:relative;flex:none;width:36px;height:20px;padding:0;border:0;border-radius:999px;
  background:var(--settings-hover);cursor:pointer;transition:background-color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1));
}
.extension-switch span {
  position:absolute;top:2px;left:2px;width:16px;height:16px;border-radius:50%;
  background:#eff0f2;transition:transform var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)),background-color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1));
}
.extension-switch[aria-checked=true] {background:var(--settings-focus)}
.extension-switch[aria-checked=true] span {background:#141619;transform:translateX(16px)}
.extension-switch:disabled {cursor:default;opacity:.7}
/* The shared button focus fill would make an off switch look on, so the switch
   shows its accent ring instead and keeps its track colour. */
.preferences .extension-switch:focus-visible {
  outline:2px solid var(--settings-focus);outline-offset:2px;box-shadow:none;color:inherit;
}
.preferences .extension-switch[aria-checked=true]:focus-visible {background:var(--settings-focus)}
.preferences .extension-switch[aria-checked=false]:focus-visible {background:var(--settings-hover)}
.extension-menu-wrap {position:relative;flex:none;margin-left:-4px}
.extension-overflow {
  display:grid;place-items:center;width:28px;height:28px;padding:0;border:0;border-radius:6px;
  background:transparent;color:var(--settings-muted);cursor:pointer;
}
.extension-overflow:hover,.extension-overflow[aria-expanded=true] {background:var(--settings-hover);color:var(--settings-ink)}
.extension-overflow svg {width:18px;height:18px;fill:currentColor}
/* The row's entrance animation traps the menu's z-index inside the row, so
   the next row's switch painted over the open menu. Lift the open row. */
.extension-row:has(.extension-menu) {position:relative;z-index:5}
.extension-menu {
  position:absolute;top:calc(100% + 4px);right:0;z-index:30;display:grid;gap:2px;min-width:144px;
  padding:4px;border:1px solid var(--settings-divider);border-radius:8px;background:#202328;
}
.extension-menu button {
  display:flex;align-items:center;min-height:32px;padding:0 8px;border:0;border-radius:6px;
  background:transparent;color:var(--settings-ink);font:inherit;font-size:12px;text-align:left;cursor:pointer;
}
.extension-menu:focus {outline:none}
.extension-menu button:hover:not(:focus-visible) {background:var(--settings-hover)}
/* Opening the menu auto-focuses its first item; keep that on the quiet hover
   fill instead of the light --settings-focus box used for other buttons. */
.extension-menu button:focus-visible {background:var(--settings-hover);color:var(--settings-ink)}
.pref-nav button,.option,.segments button,.secondary,.history-remove,.extensions-add,.extension-overflow,.file-button,.cookie-fallback,.extension-row,.history-row{transition:background-color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)),color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)),filter var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)),opacity var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1))}
.extension-row,.history-row{animation:pref-item-in 160ms var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)) both}
.extension-menu{animation:pref-menu-in 140ms var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)) both;transform-origin:top right}
.extension-menu.menu-exit{animation:pref-menu-out var(--drift-exit,150ms) var(--drift-ease-in,cubic-bezier(.5,0,.8,.35)) both;pointer-events:none}
.pref-page{animation:pref-page-in 160ms var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)) both}
@keyframes pref-item-in{from{opacity:0;transform:translateY(3px)}to{opacity:1;transform:none}}
@keyframes pref-menu-in{from{opacity:0;transform:translateY(-3px) scale(.97)}to{opacity:1;transform:none}}
@keyframes pref-menu-out{to{opacity:0;transform:translateY(-2px) scale(.98)}}
@keyframes pref-page-in{from{opacity:.4;transform:translateY(4px)}to{opacity:1;transform:none}}
.cookie-field{display:grid;gap:5px;margin:0 0 10px;color:var(--settings-muted);font-size:12px}
.cookie-field input,.cookie-field textarea{width:100%;min-width:0;border:0;border-radius:8px;background:#181a1c;color:var(--settings-ink);font:inherit;font-size:12.5px;padding:8px 10px;resize:vertical}
.cookie-field input:focus-visible,.cookie-field textarea:focus-visible{outline:none;background:#222428;box-shadow:none;color:var(--settings-ink)}
.cookie-actions{display:flex;gap:8px;margin:2px 0 4px}
.cookie-fallback-line{margin:2px 0 10px}
.cookie-fallback{border:0;background:none;padding:0;color:var(--settings-muted);font-size:12px;text-decoration:underline;cursor:pointer}
.cookie-fallback:hover{color:var(--settings-ink)}
.cookie-note{margin:8px 0 0;color:var(--settings-muted);font-size:11.5px;line-height:1.45}
.cookie-confirm{margin-top:12px;padding:12px;border-radius:10px;background:#222428}
.cookie-confirm p{margin:6px 0 10px;color:var(--settings-muted);font-size:12.5px;line-height:1.5}
.cookie-confirm-actions{display:flex;gap:8px}
.extension-confirm {display:flex;gap:8px;flex:none}
@media (prefers-reduced-motion:reduce) {
  .extension-switch,.extension-switch span {transition:none}
  .extensions-spinner {animation:none}
}
.profile-card {background:#202328;border-radius:8px;overflow:hidden;margin-bottom:12px}
.profile-media {position:relative}
.profile-image {position:relative;display:grid;place-items:center;padding:0;border:0;cursor:pointer}
.banner {width:100%;height:74px;background:#2b2f35}
.profile-id {display:flex;align-items:center;gap:9px;padding:0 12px 10px;margin-top:-16px;pointer-events:none}
.profile-id strong {margin-top:16px;font-weight:600;overflow-wrap:anywhere}
.avatar-media {flex:none;pointer-events:auto}
.avatar {
  width:42px;
  height:42px;
  background:#343941;
  color:inherit;
  border-radius:50%;
  overflow:hidden;
  font-size:16px;
}
.profile-edit,.image-reset {
  position:absolute;
  display:grid;
  place-items:center;
  padding:0;
  border:0;
  opacity:0;
  transition:opacity 140ms ease,background-color 140ms ease;
}
.profile-edit {
  inset:0;
  background:rgb(20 22 25 / 72%);
  color:var(--settings-ink);
  pointer-events:none;
}
.profile-image:focus-visible .profile-edit {background:rgb(20 22 25 / 92%)}
.profile-image:active .profile-edit {background:#141619}
.image-reset {
  top:6px;
  right:6px;
  width:25px;
  height:25px;
  border-radius:var(--radius-control,8px);
  background:#202328;
  color:var(--settings-ink);
  cursor:pointer;
  pointer-events:none;
}
.avatar-media .image-reset {top:0;right:-23px;width:23px;height:23px}
.image-reset svg {width:13px;height:13px}
.image-reset:hover {background:var(--settings-hover)}
.profile-image:is(:hover,:focus-visible) .profile-edit {opacity:1}
.profile-media:is(:hover,:focus-within) .image-reset {opacity:1;pointer-events:auto}
@media (hover:none) {
  .profile-edit,.profile-media .image-reset {opacity:1}
  .profile-media .image-reset {pointer-events:auto}
}
.history-toolbar {display:flex;align-items:center;gap:8px;flex-wrap:wrap;margin:2px 0 2px}
.history-search {position:relative;display:flex;align-items:center;flex:1;min-width:160px}
.history-search>svg {
  position:absolute;left:9px;width:15px;height:15px;color:var(--settings-muted);pointer-events:none;
  fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round;
}
.history-search input {
  flex:1;min-width:0;height:32px;padding:0 30px 0 31px;border:0;border-radius:var(--radius-control,8px);
  background:var(--settings-selected);color:var(--settings-ink);font:inherit;font-size:12px;
}
.history-search input::placeholder {color:var(--settings-muted)}
.history-search-clear {
  position:absolute;right:4px;display:grid;place-items:center;width:24px;height:24px;padding:0;border:0;
  border-radius:6px;background:transparent;color:var(--settings-muted);cursor:pointer;
}
.history-search-clear:hover {background:var(--settings-hover);color:var(--settings-ink)}
.history-search-clear svg {width:12px;height:12px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round}
.history-clear-confirm {display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.history-clear-confirm strong {font-size:12px;font-weight:600}
.clear-confirm {background:#724340}
.clear-confirm:hover {background:#88534e}
.history-group {margin-top:18px}
.history-group:first-of-type {margin-top:10px}
.history-group-heading {margin:0 0 4px;color:var(--settings-muted);font-size:12px;font-weight:600;letter-spacing:.035em}
.history-list {list-style:none;margin:0;padding:0}
/* Rows bleed 8px past the text edge, like extension rows, so the hover fill
   extends without shifting the icon or time away from the edges above. */
.history-row {
  position:relative;display:flex;align-items:center;min-height:44px;margin-inline:-8px;padding-inline:8px;
  border-radius:8px;
}
.history-row:hover {background:var(--settings-selected)}
.history-entry {
  display:flex;align-items:center;gap:10px;flex:1;min-width:0;height:44px;padding:0 2px 0 0;border:0;
  background:transparent;color:inherit;font:inherit;text-align:left;cursor:pointer;
}
.history-icon {
  display:grid;place-items:center;flex:none;width:26px;height:26px;overflow:hidden;
  border-radius:6px;background:#24272c;color:#e3e6ea;font-size:11px;font-weight:600;
}
.history-detail {display:flex;align-items:baseline;gap:8px;flex:1;min-width:0}
.history-detail strong,.history-host {overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.history-detail strong {flex:0 1 auto;min-width:0;font-size:13px;font-weight:600}
.history-host {flex:0 1 auto;min-width:0;color:var(--settings-muted);font-size:12px}
.history-time {flex:none;color:var(--settings-muted);font-size:12px;font-variant-numeric:tabular-nums}
.history-entry:focus-visible :is(.history-host,.history-time) {color:inherit}
.history-remove {
  flex:none;display:grid;place-items:center;width:28px;height:28px;padding:0;border:0;border-radius:6px;
  background:transparent;color:var(--settings-muted);cursor:pointer;opacity:0;pointer-events:none;
}
.history-row:hover .history-remove,.history-row:focus-within .history-remove,.history-remove:focus-visible {
  opacity:1;pointer-events:auto;
}
.history-remove:hover:not(:focus-visible) {background:var(--settings-hover);color:var(--settings-ink)}
.history-remove svg {width:14px;height:14px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round}
@media (hover:none) {
  .history-remove {opacity:1;pointer-events:auto}
}
.history-empty {
  display:grid;gap:4px;border-radius:8px;background:#242527;padding:14px;margin:14px 0 6px;outline:none;
  color:var(--settings-muted);font-size:12px;line-height:1.4;
}
.history-empty strong {color:var(--settings-ink);font-size:13px}
.history-empty:focus-visible {background:#414244}
@container (max-width:460px) {
  .preferences {grid-template-columns:38px minmax(0,1fr)}
  .pref-body {padding-inline:12px}
  .pref-nav-title,.pref-nav button span {display:none}
  .pref-nav button {justify-content:center;padding:0}
  /* Rail mode: keep collapsed-group entries reachable as icons. */
  .nav-group-items.collapsed {display:flex}
}
@media (forced-colors:active) {
  .preferences :is(button,input):focus-visible,.file-button:has(input:focus-visible),.segments button[aria-pressed=true] {
    forced-color-adjust:none;background:Highlight;color:HighlightText;
  }
}
@container (max-width:320px) {
  .setting-line {flex-wrap:wrap}
  .background-options {grid-template-columns:1fr}
  .option {grid-template-columns:44px minmax(0,1fr);align-items:center;padding-right:28px}
  .sample {height:34px}
}
@media (forced-colors:none) and (not (prefers-reduced-transparency:reduce)) and (not (prefers-contrast:more)){
  :global(.liquid-glass) .preferences{
    --settings-muted:#c5c9d0;
    --settings-selected:rgb(255 255 255/.15);
    --settings-hover:rgb(255 255 255/.11);
    --settings-divider:rgb(255 255 255/.1);
    background:rgb(24 27 33/.72);
    border-radius:inherit;
    box-shadow:inset 0 1px rgb(255 255 255/.22),inset 0 0 0 1px rgb(255 255 255/.1);
  }
  :global(.liquid-glass) .pref-body{box-shadow:inset 0 0 0 1px rgb(255 255 255/.045)}
  :global(.liquid-glass) .pref-nav button.selected{box-shadow:inset 0 1px rgb(255 255 255/.09)}
}
</style>
