<script lang="ts">
import {onMount,tick} from 'svelte';
import {invoke} from '@tauri-apps/api/core';
import {getCurrentWindow} from '@tauri-apps/api/window';
import './icons.css';
import ShortcutDrop from './ShortcutDrop.svelte';
import GlassLens from './GlassLens.svelte';
import Preferences from './Preferences.svelte';
import Downloads from './Downloads.svelte';
import QrScanner from './QrScanner.svelte';
import {cleanPageLink,scanLink} from './page-tools.mjs';
import {addVisit,canonicalHistoryUrl,historyKey,readHistory,removeHistoryEntry,renameVisit,searchTerm,updateHistoryTitle,type HistoryEntry} from './history';
import {highlightParts,localMatches,mergeSuggestions,remoteAllowed} from './suggestions.mjs';
import SiteIcon from './SiteIcon.svelte';
import NewTabGreeting from './NewTabGreeting.svelte';
import GlyphPlayer from './GlyphPlayer.svelte';
import {smoothWheel} from './smooth-wheel.js';
import Setup from './Setup.svelte';
import ReleaseNotesDialog from './ReleaseNotes.svelte';
import {notesForLaunch,previewRelease,type ReleaseNotes} from './release-notes';
import {cacheFavicon,cachePageTitle,loadPageCache,pageKey,siteKey} from './page-cache';
import appIcon from './drift-icon.png';
import christmasBackground from './christmas-2026.png';
import courtyardBackground from './courtyard.png';
import {dominantFromPixels,tintPalette} from './tint.mjs';
import {readSession,writeSession,rememberClosed,reopenTab,nextTabId,type ClosedTab,type SessionTab as Tab} from './session';
type UiBar={id:string;edge:string;items:UiItem[]};
type Pin={url:string;title:string;folder?:string[];icon?:string;defaultIcon?:string};
type PinMetadata={title:string;icon:string};
type Layout='side'|'top';
type Theme='off'|'christmas';
const native=typeof window!=='undefined'&&'__TAURI_INTERNALS__' in window;
const releaseNotesPreview=import.meta.env.DEV&&!native&&new URLSearchParams(window.location.search).get('release-notes')==='preview';
const canMute=native&&/Win|Linux/i.test(navigator.platform);
// Drift has no private-window mode yet; suggestions must stay off if one is
// ever launched in private context (the ?private marker mirrors the preview
// flags above).
const privateWindow=new URLSearchParams(window.location.search).has('private');
const chromeWindow=native?getCurrentWindow():null;
let maximized=false;
function refreshCaption(){if(chromeWindow)void chromeWindow.isMaximized().then(value=>{maximized=value;}).catch(()=>{});}
async function captionAction(action:'minimize'|'maximize'|'close'){
 if(!chromeWindow)return;
 try{
  if(action==='minimize')await chromeWindow.minimize();
  else if(action==='close'){flushSession();await chromeWindow.close();}
  else {await chromeWindow.toggleMaximize();refreshCaption();}
 }catch(error){report(error);}
}
let tabs:Tab[]=[{id:1,url:'',title:'New tab'}], current=1, next=2; let closed:ClosedTab[]=[];
let layout:Layout='side', pins:Pin[]=[], address='', query='', panel='welcome', ready=false;
let releaseNotes:ReleaseNotes|null=null;
let settingsSection='Appearance', background='wallpaper', blurBackground=false, liquidGlass=false, backgroundTint=true, wallpaper='', profileName='', avatar='', banner='', engine='google', density='comfortable', toolbar='standard', iconStyle='outline', showHome=true, closeButtons:'hover'|'always'='hover', reduceMotion=false, linkTarget:'tab'|'same'='tab', rememberHistory=true, searchSuggestions=true, addressOpen=false, sleepMinutes=0, hydrated=false;
let theme:Theme='off';
let bgTint:ReturnType<typeof tintPalette>=null, tintSeq=0, tintFor='', tintStyle:string|undefined=undefined;
$: sceneImage=theme==='christmas'?christmasBackground:background==='custom'&&wallpaper?wallpaper:background==='plain'?'':courtyardBackground;
$: effectiveBackground=backgroundTint?sceneImage:'';
$: glassImage=liquidGlass&&!blurBackground?sceneImage:'';
$: if(hydrated)void updateTint(effectiveBackground);
$: tintStyle=backgroundTint&&bgTint?Object.entries(bgTint).map(([name,value])=>`--${name}:${value}`).join(';'):undefined;
async function updateTint(source:string){
  if(!source){++tintSeq;tintFor='';bgTint=null;return;}
  if(source===tintFor)return;
  tintFor=source;
  const seq=++tintSeq;
  try{
    const image=new Image();
    await new Promise((resolve,reject)=>{image.onload=resolve;image.onerror=reject;image.src=source;});
    if(seq!==tintSeq)return;
    const canvas=document.createElement('canvas');canvas.width=canvas.height=64;
    const context=canvas.getContext('2d',{willReadFrequently:true});
    if(!context){bgTint=null;return;}
    context.drawImage(image,0,0,64,64);
    bgTint=tintPalette(dominantFromPixels(context.getImageData(0,0,64,64).data));
  }catch{if(seq===tintSeq)bgTint=null;}
}
let showNewTabGreeting=true;
let glyphLayout:'off'|'island'|'card'='island';
let message='', busy=false, surface:HTMLElement, settingsSheet:HTMLElement, field:HTMLInputElement, pinTitle='',pinUrl='',pinIcon='';
let pinLookupTimer:ReturnType<typeof setTimeout>;
let pinLookup: {url:string; task:Promise<PinMetadata>}|undefined;
let pinDetails: {url:string; metadata:PinMetadata}|undefined;
let pinSaving=false;
let pinFormVersion=0;
let historyEntries:HistoryEntry[]=[];
let historyRevision=0;
let historyNavigation=new Map<number,string>();
let pageIcons=new Map<string,string>(), pageTitles=new Map<string,string>();
type SuggestWhich='home'|'address';
type SuggestItem={kind:'local'|'search';text:string;url?:string;icon?:string};
let suggestState:Record<SuggestWhich,{items:SuggestItem[];open:boolean;index:number}>={home:{items:[],open:false,index:-1},address:{items:[],open:false,index:-1}};
let suggestTimers:Record<SuggestWhich,ReturnType<typeof setTimeout>|undefined>={home:undefined,address:undefined};
let suggestSeq:Record<SuggestWhich,number>={home:0,address:0};
let homeListHeight=0, addressListHeight=0;
let homeSuggestEl:HTMLElement|undefined, addressSuggestEl:HTMLElement|undefined;
function setSuggest(which:SuggestWhich,patch:Partial<{items:SuggestItem[];open:boolean;index:number}>){
  suggestState={...suggestState,[which]:{...suggestState[which],...patch}};
  if(which==='address')updateGeometry();
}
function closeSuggest(which:SuggestWhich){
  ++suggestSeq[which];clearTimeout(suggestTimers[which]);
  if(suggestState[which].open||suggestState[which].items.length)setSuggest(which,{items:[],open:false,index:-1});
}
function closeAllSuggest(){closeSuggest('home');closeSuggest('address');}
function scheduleSuggestions(which:SuggestWhich,typed?:string){
  const text=typed??(which==='home'?query:address);
  const seq=++suggestSeq[which];clearTimeout(suggestTimers[which]);
  const local=localMatches(text,historyEntries,pins,3) as SuggestItem[];
  if(!text.trim()){setSuggest(which,{items:[],open:false,index:-1});return;}
  setSuggest(which,{items:local,open:local.length>0,index:-1});
  if(!native||!remoteAllowed(text,searchSuggestions,privateWindow))return;
  suggestTimers[which]=setTimeout(async()=>{
    if(seq!==suggestSeq[which])return;
    try{
      const remote=await invoke<string[]>('search_suggestions',{engine,query:text.trim()});
      if(seq!==suggestSeq[which])return;
      const items=mergeSuggestions(text,local,remote,8) as SuggestItem[];
      setSuggest(which,{items,open:items.length>0,index:-1});
    }catch{/* offline or failed: local matches already shown */}
  },150);
}
function openSuggestion(item:SuggestItem){closeAllSuggest();go(item.kind==='local'?(item.url??item.text):item.text);}
function fillSuggestion(which:SuggestWhich,item:SuggestItem){
  const value=item.kind==='local'?(item.url??item.text):item.text;
  if(which==='home')query=value;else address=value;
  setSuggest(which,{index:-1});
  scheduleSuggestions(which);
}
function suggestKeys(which:SuggestWhich,e:KeyboardEvent){
  const st=suggestState[which];
  if(e.key==='ArrowDown'||e.key==='ArrowUp'){
    if(!st.open){if(st.items.length){e.preventDefault();setSuggest(which,{open:true,index:e.key==='ArrowDown'?0:st.items.length-1});}return;}
    e.preventDefault();
    let index=st.index+(e.key==='ArrowDown'?1:-1);
    if(index>st.items.length-1)index=-1;
    if(index<-1)index=st.items.length-1;
    setSuggest(which,{index});
  }else if(e.key==='Enter'){
    if(st.open&&st.index>=0&&st.items[st.index]){e.preventDefault();openSuggestion(st.items[st.index]);}
  }else if(e.key==='Escape'){
    if(st.open){e.preventDefault();e.stopPropagation();closeSuggest(which);}
  }else if(e.key==='Tab'){
    if(st.open&&st.index>=0&&st.items[st.index]){e.preventDefault();fillSuggestion(which,st.items[st.index]);}
  }
}
let knownFavicon:number|undefined;
let revealedPin='';
let pinHoverTimer:ReturnType<typeof setTimeout>;
let pendingRemoval:Pin|null=null;
let removalTrigger:HTMLButtonElement, cancelRemovalButton:HTMLButtonElement, confirmRemovalButton:HTMLButtonElement, addPinButton:HTMLButtonElement;
let queue=Promise.resolve(), version=0, observer:ResizeObserver, timer:ReturnType<typeof setInterval>;
$: active=tabs.find(tab=>tab.id===current) ?? tabs[0];
$: searchLabel=engine==='duckduckgo'?'DuckDuckGo':engine==='bing'?'Bing':'Google';
$: pinAddress=pinUrl.includes('://')?pinUrl.trim():'https://'+pinUrl.trim();
$: pinHost=valid(pinAddress)?host(pinAddress):'';
$: pinSuggestion=valid(pinAddress)
  ? (pinDetails?.url===pinAddress&&pinDetails.metadata.title)||pageTitles.get(pageKey(pinAddress))||pinHost
  : '';
$: schedulePinLookup(panel,pinAddress);
$: inlineAddressMode=toolbar==='minimal'&&density==='compact';
$: inlineAddress=inlineAddressMode&&addressOpen;
$: floatingAddress=toolbar==='minimal'&&addressOpen&&!inlineAddressMode;
$: if(layout==='top'&&current&&tabsEl){
  const id=current, el=tabsEl;
  void tick().then(()=>{
    if(!el.isConnected||current!==id)return;
    const tabEl=el.querySelector<HTMLElement>(`[data-tab="${id}"]`);if(!tabEl)return;
    const rect=tabEl.getBoundingClientRect(), view=el.getBoundingClientRect();
    if(rect.left<view.left)el.scrollLeft-=view.left-rect.left+8;
    else if(rect.right>view.right)el.scrollLeft+=rect.right-view.right+8;
  });
}
$: if(hydrated) persist({layout,pins,setup:ready,background,blurBackground,liquidGlass,backgroundTint,showNewTabGreeting,glyphLayout,wallpaper,profileName,avatar,banner,engine,density,toolbar,iconStyle,showHome,closeButtons,reduceMotion,linkTarget,rememberHistory,searchSuggestions,theme,sleepMinutes,zoomSites});
$: if(hydrated) saveSession(tabs,current,closed);
function saveSession(snapshot:Tab[],selected:number,recent:ClosedTab[]){try{writeSession(localStorage,snapshot,selected,recent);}catch{}}
function flushSession(){if(hydrated)saveSession(tabs,current,closed);}
function persist(prefs:object){try{localStorage.setItem("drift-settings-v1",JSON.stringify(prefs));}catch{message="There is not enough storage to save these settings.";}}
onMount(()=>{
 const pageCache=loadPageCache();
 pageIcons=pageCache.icons;pageTitles=pageCache.titles;
 historyEntries=readHistory(localStorage,valid);
 try{const raw=localStorage.getItem('drift-settings-v1');if(raw){const s=JSON.parse(raw);layout=s.layout==='top'?'top':'side';pins=Array.isArray(s.pins)?s.pins.filter((p:Pin)=>typeof p.title==='string'&&valid(p.url)):[];ready=s.setup===true;panel=ready?'':'welcome';
   if(['wallpaper','custom','plain'].includes(s.background)) background=s.background;
   liquidGlass=s.liquidGlass===true;
   blurBackground=s.blurBackground===true;
   backgroundTint=s.backgroundTint!==false;
   showNewTabGreeting=s.showNewTabGreeting!==false;
   glyphLayout=s.glyphLayout==='off'||s.glyphLayout==='card'?s.glyphLayout:'island';
   wallpaper=typeof s.wallpaper==='string'&&s.wallpaper.startsWith('data:image/')?s.wallpaper:'';
   avatar=typeof s.avatar==='string'&&s.avatar.startsWith('data:image/')?s.avatar:'';
   banner=typeof s.banner==='string'&&s.banner.startsWith('data:image/')?s.banner:'';
   profileName=typeof s.profileName==='string'?s.profileName.slice(0,40):'';
   engine=['google','duckduckgo','bing'].includes(s.engine)?s.engine:'google';
   density=s.density==='compact'?'compact':'comfortable';
   toolbar=s.toolbar==='minimal'?'minimal':'standard';
   iconStyle=s.iconStyle==='filled'?'filled':'outline';
   showHome=s.showHome!==false;
   closeButtons=s.closeButtons==='always'?'always':'hover';
   reduceMotion=s.reduceMotion===true;
   linkTarget=s.linkTarget==='same'?'same':'tab';
   rememberHistory=s.rememberHistory!==false;
   searchSuggestions=s.searchSuggestions!==false;
   theme=s.theme==='christmas'?'christmas':'off';
   sleepMinutes=[0,5,15,30,60].includes(s.sleepMinutes)?s.sleepMinutes:0;
   zoomSites=(s.zoomSites&&typeof s.zoomSites==='object')?Object.fromEntries(Object.entries(s.zoomSites).filter(([k,v])=>typeof k==='string'&&k.length<=512&&typeof v==='number'&&v>=25&&v<=500)) as Record<string,number>:{ };
 }}catch{}
 try{
   const restored=readSession(localStorage);
   tabs=restored.tabs;current=restored.current;next=restored.next;closed=restored.closed;
   address=tabs.find(t=>t.id===current)?.url??'';
 }catch{}
 if(releaseNotesPreview){
   releaseNotes=previewRelease;
   if(!ready)panel='';
 }else if(native){
   try{releaseNotes=notesForLaunch(localStorage,ready);}catch{}
 }
 hydrated=true;
 refreshCaption();
 observer=new ResizeObserver(updateGeometry);observer.observe(surface);
 if(native)void invoke('page_state').catch(report);
 if(native)timer=setInterval(async()=>{
   const a=active, v=version, revision=historyRevision;if(!a?.url||a.sleeping||releaseNotes||panel==='welcome'||busy||document.hidden)return;
   try{const s=await invoke<{url:string;title:string;favicon?:{revision:number;png:number[]}}>('page_state',{knownFavicon});if(version!==v||!valid(s.url))return;
     if(s.favicon){
       pageIcons=cacheFavicon(pageIcons,s.url,s.favicon.png);
       knownFavicon=s.favicon.revision;
     }
     if(s.title)pageTitles=cachePageTitle(pageTitles,s.url,s.title);
     if(revision===historyRevision){
       const pendingVisit=historyNavigation.get(a.id);
       if(pendingVisit){
         if(canonicalHistoryUrl(s.url)===pendingVisit){
           historyNavigation.delete(a.id);
           if(s.title&&!searchTerm(s.url)){const updated=updateHistoryTitle(historyEntries,s.url,s.title);if(updated!==historyEntries)saveHistory(updated);}
         }else{
           // Redirect before the requested page was confirmed: update the
           // entry recorded for this navigation instead of adding another.
           const renamed=renameVisit(historyEntries,pendingVisit,{url:s.url,title:searchTerm(s.url)||s.title,visitedAt:Date.now()});
           if(renamed!==historyEntries)saveHistory(renamed);
           historyNavigation.set(a.id,canonicalHistoryUrl(s.url));
         }
       }else if(s.url!==a.url)recordVisit(s.url,s.title);
       else if(s.title&&s.title!==a.title&&!searchTerm(s.url)){
         const updated=updateHistoryTitle(historyEntries,s.url,s.title);
         if(updated!==historyEntries)saveHistory(updated);
       }
     }
     if(s.url!==a.url||s.title&&s.title!==a.title){replaceTab(a.id,{url:s.url,title:s.title||pageTitles.get(pageKey(s.url))||host(s.url)});if(document.activeElement!==field)address=s.url;applyStoredZoom(a.id,s.url);}
   }catch{}
 },900);
 window.addEventListener('drift-shortcut',nativeShortcut);
 window.addEventListener('drift-page-focus',focusPage);
 window.addEventListener('drift-open-url',openRequestedUrl);
 window.addEventListener('drift-extension',extensionNotice);
 window.addEventListener('drift-extension-page',extensionPageNotice);
 window.addEventListener('drift-page-loading',pageLoadingNotice);
 window.addEventListener('drift-tab-crashed',tabCrashedNotice);
 window.addEventListener('drift-page-find',pageFindNotice);
 window.addEventListener('drift-ext-protocol',extProtoNotice);
 window.addEventListener('drift-cert-error',certErrorNotice);
  if(native)downloadTimer=setInterval(loadDownloads,550);
  sleepTimer=setInterval(()=>{void refreshPlaying();void checkSleep();},30000);
 window.addEventListener('pagehide',flushSession);
 if(ready&&address&&!releaseNotes)sync(address,current);
 return()=>{window.removeEventListener('drift-shortcut',nativeShortcut);window.removeEventListener('pagehide',flushSession);window.removeEventListener('drift-page-focus',focusPage);window.removeEventListener('drift-open-url',openRequestedUrl);window.removeEventListener('drift-extension',extensionNotice);window.removeEventListener('drift-extension-page',extensionPageNotice);window.removeEventListener('drift-page-loading',pageLoadingNotice);window.removeEventListener('drift-tab-crashed',tabCrashedNotice);window.removeEventListener('drift-page-find',pageFindNotice);window.removeEventListener('drift-ext-protocol',extProtoNotice);window.removeEventListener('drift-cert-error',certErrorNotice);observer.disconnect();cancelAnimationFrame(geometryFrame);clearTimeout(zoomTimer);clearTimeout(zoomHideTimer);clearTimeout(tabMenuCloseTimer);clearTimeout(chromeMenuCloseTimer);clearTimeout(sheetCloseTimer);clearTimeout(pinHoverTimer);clearTimeout(pinLookupTimer);if(timer)clearInterval(timer);if(downloadTimer)clearInterval(downloadTimer);if(sleepTimer)clearInterval(sleepTimer);};
});
function dismissReleaseNotes(){
 releaseNotes=null;
 if(releaseNotesPreview&&!ready)panel='welcome';
 if(native&&ready&&active.url)sync(active.url);
}
function valid(url:unknown):url is string{try{if(typeof url!=='string')return false;const u=new URL(url);return /^https?:$/.test(u.protocol)&&!!u.hostname&&!u.username&&!u.password;}catch{return false}}
function host(url:string){try{return new URL(url).hostname.replace(/^www\./,'');}catch{return url;}}
function target(text:string){const input=text.trim();if(!input)return '';
 if(valid(input))return input;
 if(/^[a-z][a-z0-9+.-]*:\/\//i.test(input))return '';
 if(!/\s/.test(input)&&(/[.]/.test(input)||/^localhost(?::\d+)?(?:\/|$)/.test(input))&&valid('https://'+input))return 'https://'+input;
 if(/^(?:file|javascript|data|blob|about|tauri):/i.test(input))return '';
 return (engine==='duckduckgo'?'https://duckduckgo.com/?q=':engine==='bing'?'https://www.bing.com/search?q=':'https://www.google.com/search?q=')+encodeURIComponent(input);
}
type Clip={x:number;y:number;width:number;height:number};
type ViewRect=Clip&{viewportRadius:number;clip:(Clip&{radius:number})|null};
type DownloadEntry={id:number;name:string;state:'in_progress'|'completed'|'interrupted'|'cancelled';received_bytes:number;total_bytes:number|null};
type VolumeStatus={percent:number;active:boolean;routed:number;eligible:number;blocked:number;pending:number;media:number;crossOriginFrames:number;gain:number|null;ctxState:string|null};
let split:[number,number]|null=null, splitRatio=.5, spotMenu:{id:number;x:number;y:number}|null=null;
let extensionPageKind='', volumeDraft:number|null=null, volumeStatus:VolumeStatus|null=null;
let chromeMenu:{x:number;y:number;link:string|null;image:string|null;editable:boolean;selection:string;hasFieldSelection:boolean}|null=null;
let chromeMenuEl:HTMLElement, chromeMenuTarget:EventTarget|null=null;
let loadingTabs=new Set<number>();
let crashedTabs=new Set<number>();
let playingTabs=new Set<number>();
let crashSheet:HTMLElement;
let findOpen=false, findText='', findCount={current:0,total:0}, findInput:HTMLInputElement;
let findTimer:ReturnType<typeof setTimeout>;
let tabSearchOpen=false, tabSearchQuery='', tabSearchInput:HTMLInputElement;
let dragTabId:number|null=null;
let lastActive=new Map<number,number>();
let sleepTimer:ReturnType<typeof setInterval>|undefined;
let extPrompt:{scheme:string;url:string;origin:string;known:boolean}|null=null;
let windowFullscreen=false;
$: displayTabs=[...tabs.filter(t=>t.pinned),...tabs.filter(t=>!t.pinned)];
let tabMenuClosing=false, chromeMenuClosing=false, sheetClosing:string|null=null;
let tabMenuCloseTimer:ReturnType<typeof setTimeout>, chromeMenuCloseTimer:ReturnType<typeof setTimeout>, sheetCloseTimer:ReturnType<typeof setTimeout>;
let downloadEntries:DownloadEntry[]=[], downloadTimer:ReturnType<typeof setInterval>|undefined, geometryFrame=0;
let downloadsSheet:HTMLElement, tabMenu:HTMLElement, tabsEl:HTMLElement|undefined;
let downloadPosition={x:0,y:0};
function placeDownloads(){
 const button=document.querySelector('.downloads-button'), r=button?.getBoundingClientRect();
 const width=Math.min(324,window.innerWidth-24);
 downloadPosition={x:Math.max(12,Math.min(window.innerWidth-width-12,(r?.right??window.innerWidth-12)-width+26)),
                   y:Math.round((r?.bottom??43)+10)};
}
function resizeChrome(){refreshCaption();if(panel==='downloads'){placeDownloads();void tick().then(updateGeometry);}else updateGeometry();}
function focusOverlay(node:HTMLElement|undefined){
 if(node?.isConnected)node.focus({preventScroll:true});
}
function bounds(id=current){
 if(!surface)return null;
 const r=surface.getBoundingClientRect();
 const viewportRadius=parseFloat(getComputedStyle(surface).borderTopLeftRadius)||0;
 const overlay=panel==='settings'||sheetClosing==='settings'?settingsSheet:panel==='downloads'||sheetClosing==='downloads'?downloadsSheet:spotMenu?tabMenu:chromeMenu?chromeMenuEl:crashedTabs.has(current)?crashSheet:certError?.tabId===current?certEl:suggestState.address.open&&addressSuggestEl?addressSuggestEl:suggestState.home.open&&homeSuggestEl?homeSuggestEl:null;
 const s=overlay?.getBoundingClientRect(),radius=overlay?parseFloat(getComputedStyle(overlay).borderTopLeftRadius)||0:0;
 function slot(side:number):ViewRect {
   const cut=split?Math.round(r.width*splitRatio):r.width, gap=split?8:0;
   const off=side===1?cut+gap:0, width=side===1?r.width-off:Math.max(1,cut-gap);
   const x=Math.round(r.x+off),y=Math.round(r.y);
   return {x,y,width:Math.max(1,Math.round(width)),height:Math.max(1,Math.round(r.height)),
     viewportRadius,clip:s?{x:s.x-x,y:s.y-y,width:s.width,height:s.height,radius}:null};
 }
 const side=split?.[1]===id?1:0, mate=split?.includes(id)?tabs.find(t=>t.id===split?.[1-side]):undefined;
 return {...slot(side),companion:mate?.url?{...slot(1-side),tabId:mate.id,address:mate.url,navigate:pendingNavigation.get(mate.id)===mate.url,muted:canMute&&!!mate.muted}:null};
}
function updateGeometry(){
 cancelAnimationFrame(geometryFrame);
 geometryFrame=requestAnimationFrame(()=>{const size=bounds();if(native&&active?.url&&!active.sleeping&&!releaseNotes&&panel!=='welcome'&&!busy&&size)void invoke('page_rect',size).catch(()=>{});});
}
function clearSplit(){if(split)split=null;}
function closeTabMenu(){
 if(!spotMenu||tabMenuClosing)return;
 tabMenuClosing=true;
 tabMenuCloseTimer=setTimeout(()=>{spotMenu=null;tabMenuClosing=false;void tick().then(updateGeometry);},140);
}
function showTabMenu(e:MouseEvent|KeyboardEvent,tab:Tab){
 e.preventDefault();
 if(!tab.url||!ready||panel)return;
 const r=(e.currentTarget as HTMLElement).getBoundingClientRect();
 const menu={id:tab.id,x:Math.max(8,Math.min(window.innerWidth-228,e instanceof MouseEvent?e.clientX:r.left)),y:Math.max(8,e instanceof MouseEvent?e.clientY:r.bottom)};
 spotMenu=menu;
 clearTimeout(tabMenuCloseTimer);tabMenuClosing=false;
 closeChromeMenu(true);
 volumeDraft=null;volumeStatus=null;void probeVolume(tab.id);
 void tick().then(()=>{
   if(!spotMenu||spotMenu.id!==menu.id||!tabMenu)return;
   spotMenu={...spotMenu,x:Math.min(spotMenu.x,Math.max(8,window.innerWidth-tabMenu.offsetWidth-8)),y:Math.min(spotMenu.y,Math.max(8,window.innerHeight-tabMenu.offsetHeight-8))};
   focusOverlay(tabMenu);updateGeometry();
 });
}
function fitTabMenu(node:HTMLElement){
  const clamp=()=>{
    if(!spotMenu||tabMenuClosing)return;
    const x=Math.min(spotMenu.x,Math.max(8,window.innerWidth-node.offsetWidth-8));
    const y=Math.min(spotMenu.y,Math.max(8,window.innerHeight-node.offsetHeight-8));
    if(x!==spotMenu.x||y!==spotMenu.y)spotMenu={...spotMenu,x,y};
    // Always re-sync: when the menu grows (e.g. the volume note loads in) the
    // native page clip must grow too, or the page paints over the new rows.
    void tick().then(updateGeometry);
  };
  const resize=new ResizeObserver(clamp);resize.observe(node);
  // The entrance animation scales the menu; re-sync once it settles at full size.
  node.addEventListener('animationend',clamp);
  window.addEventListener('resize',clamp);
  return{destroy:()=>{resize.disconnect();node.removeEventListener('animationend',clamp);window.removeEventListener('resize',clamp);}};
}
function applySplit(id:number){
 if(split?.includes(id)){clearSplit();sync(active.url);return;}
 if(id===current||!active.url||active.sleeping||!tabs.find(t=>t.id===id)?.url)return;
 if(tabs.find(t=>t.id===id)?.sleeping)replaceTab(id,{sleeping:undefined});
 split=[current,id];splitRatio=.5;sync(active.url);
}
function resizeSplit(e:PointerEvent){
 const el=e.currentTarget as HTMLElement;
 if(e.type==='pointerdown'){e.preventDefault();el.setPointerCapture(e.pointerId);}
 if(!el.hasPointerCapture(e.pointerId)||!surface)return;
 const r=surface.getBoundingClientRect();
 splitRatio=Math.min(.75,Math.max(.25,(e.clientX-r.x)/r.width));
 updateGeometry();
}
function resizeByKey(e:KeyboardEvent){
 if(e.key!=='ArrowLeft'&&e.key!=='ArrowRight')return;
 e.preventDefault();splitRatio=Math.min(.75,Math.max(.25,splitRatio+(e.key==='ArrowRight'?.04:-.04)));updateGeometry();
}
function focusPage(e:Event){
 if(releaseNotes)return;
 const id=(e as CustomEvent<number>).detail;
 lastActive.set(id,Date.now());
 if(panel==='settings'||panel==='downloads'){dismiss();return;}
 if(spotMenu){closeTabMenu();return;}
 if(!split?.includes(id)||id===current||panel)return;
 const tab=tabs.find(t=>t.id===id);if(tab)selectTab(tab);
}
let pollingDownloads=false;
async function loadDownloads(){
 if(!native||pollingDownloads||panel!=='downloads'||document.hidden)return;
 pollingDownloads=true;
 try{downloadEntries=await invoke<DownloadEntry[]>('downloads_list');}catch{}finally{pollingDownloads=false;}
}
let scanSnapshot:{ image:Blob; width:number; height:number; left:number }|null=null, capturePending=false;
async function scanQr(){
 if(!ready||capturePending||panel)return;
 const id=current, request=version;
 if(!native||!active.url||active.sleeping){scanSnapshot=null;openPanel('scan');return;}
 closeTabMenu();
 addressOpen=false;
 capturePending=true;
 try{
   await queue;
   if(current!==id||request!==version||panel)return;
   await tick();
   const viewport=bounds();
   if(!viewport)throw Error('Page viewport is unavailable.');
   // Clear the overlay clip (and the menu backdrop blur it enables) before
   // capturing, or the snapshot itself comes out blurred.
   await invoke('page_rect',{...viewport,clip:null,companion:viewport.companion?{...viewport.companion,clip:null}:null});
   if(current!==id||request!==version||panel)return;
   await new Promise(resolve=>setTimeout(resolve,80));
   if(current!==id||request!==version||panel)return;
   const raw=await invoke<ArrayBuffer|number[]>('page_capture');
   if(current!==id||request!==version||panel)return;
   scanSnapshot={
    image:new Blob([Array.isArray(raw)?Uint8Array.from(raw):raw],{type:'image/png'}),
    width:viewport.width,height:viewport.height,
    left:Math.max(0,viewport.x-surface.getBoundingClientRect().x)
   };
   openPanel('scan');
 }catch{
   if(current===id&&request===version&&!panel){scanSnapshot=null;openPanel('scan');message='Could not capture the page. You can still choose an image.';}
 }finally{capturePending=false;}
}
async function copyCleanLink(id:number){
 const tab=tabs.find(t=>t.id===id);
 let url=tab?.url||'';
 // Use the browser's current URL when address changes have already reached the chrome.
 if(id===current&&address===active.url)url=active.url;
 const cleaned=cleanPageLink(url);
 if(!cleaned){message='No website link to copy.';return;}
 try{await navigator.clipboard.writeText(cleaned);message=cleaned===url?'Link copied.':'Link copied without tracking tags.';}
 catch{message='Could not write to the clipboard.';}
}
function openScannedLink(url:string){
 if(!scanLink(url))return;
 scanSnapshot=null;newTab();go(url);
}
function openRequestedUrl(event:Event){
 const url=(event as CustomEvent<string>).detail;
 if(!valid(url))return;
 if(linkTarget==='same'){go(url);return;}
 newTab();
 go(url);
}

function toggleDownloads(){if(!ready)return;if(panel==='downloads'){dismiss();return;}openPanel('downloads');void loadDownloads();}

function observeSheet(node:HTMLElement){
 const resize=new ResizeObserver(updateGeometry);resize.observe(node);
 return {destroy:()=>resize.disconnect()};
}
function report(e:unknown){message=typeof e==='string'?e:e instanceof Error?e.message:'The page could not be opened.';}
function extensionNotice(event:Event){const detail=(event as CustomEvent).detail as {message?:unknown}|undefined;if(detail&&typeof detail.message==='string')message=detail.message;}
function isEditableElement(el:Element){
 if(el instanceof HTMLInputElement)return !el.disabled&&!el.readOnly&&!['button','checkbox','radio','file','range','color'].includes(el.type.toLowerCase());
 if(el instanceof HTMLTextAreaElement)return !el.disabled&&!el.readOnly;
 return el instanceof HTMLElement&&el.isContentEditable;
}
function closeChromeMenu(instant=false){
 if(!chromeMenu){chromeMenuTarget=null;return;}
 if(instant||chromeMenuClosing){
   clearTimeout(chromeMenuCloseTimer);chromeMenu=null;chromeMenuTarget=null;chromeMenuClosing=false;
   void tick().then(updateGeometry);return;
 }
 chromeMenuClosing=true;
 chromeMenuCloseTimer=setTimeout(()=>{chromeMenu=null;chromeMenuTarget=null;chromeMenuClosing=false;void tick().then(updateGeometry);},140);
}
function chromeContextMenu(e:MouseEvent){
 if(releaseNotes)return;
 const el=e.target instanceof Element?e.target:null;
 if(!el||el.closest('.tab-menu,.chrome-context-menu,.extension-menu')||el.closest('.tab-title,.tab .close'))return;
 e.preventDefault();
 closeTabMenu();
 clearTimeout(chromeMenuCloseTimer);chromeMenuClosing=false;
 const linkEl=el.closest('a[href]') as HTMLAnchorElement|null;
 const imageEl=(el.tagName==='IMG'?el:el.closest('img')) as HTMLImageElement|null;
 const editable=isEditableElement(el);
 let selection='';
 if(editable&&(el instanceof HTMLInputElement||el instanceof HTMLTextAreaElement)){
   selection=el.value.slice(el.selectionStart??0,el.selectionEnd??0);
 }else{
   selection=String(window.getSelection()||'');
 }
 chromeMenuTarget=e.target;
 chromeMenu={
  x:Math.max(8,Math.min(window.innerWidth-228,e.clientX)),
  y:Math.max(8,e.clientY),
  link:linkEl?.href||null,
  image:imageEl?(imageEl.currentSrc||imageEl.src||null):null,
  editable,
  selection,
  hasFieldSelection:!!selection&&editable,
 };
 const menu=chromeMenu;
 void tick().then(()=>{
   if(chromeMenu!==menu||!chromeMenuEl)return;
   const y=Math.max(8,Math.min(menu.y,window.innerHeight-chromeMenuEl.offsetHeight-8));
   if(y!==menu.y)chromeMenu={...menu,y};
   chromeMenuEl.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
   updateGeometry();
 });
}
async function chromeCopyText(text:string){
 try{await navigator.clipboard.writeText(text);return;}catch{}
 const area=document.createElement('textarea');area.value=text;area.style.position='fixed';area.style.opacity='0';
 document.body.append(area);area.select();
 try{document.execCommand('copy');}catch{}
 area.remove();
}
function chromeFieldCommand(command:string){
 const t=chromeMenuTarget;
 closeChromeMenu();
 if(!(t instanceof HTMLElement))return;
 t.focus();
 if(command==='selectAll'&&t instanceof HTMLInputElement||command==='selectAll'&&t instanceof HTMLTextAreaElement)t.select();
 else document.execCommand(command);
}
async function chromePaste(){
 const t=chromeMenuTarget;
 closeChromeMenu();
 if(!(t instanceof HTMLElement))return;
 t.focus();
 try{
  const text=await navigator.clipboard.readText();
  if(text&&!document.execCommand('insertText',false,text)&&('value' in t)){
    const field=t as HTMLInputElement;
    field.value+=text;field.dispatchEvent(new Event('input',{bubbles:true}));
  }
 }catch{document.execCommand('paste');}
}
function chromeMenuKeys(e:KeyboardEvent){
 if(e.key!=='ArrowDown'&&e.key!=='ArrowUp')return;
 const items=Array.from(chromeMenuEl?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')??[]);
 if(!items.length)return;
 e.preventDefault();
 const at=items.indexOf(document.activeElement as HTMLButtonElement);
 items[(at<0?(e.key==='ArrowDown'?0:items.length-1):(at+(e.key==='ArrowDown'?1:-1)+items.length)%items.length)]?.focus();
}
function tabCrashedNotice(event:Event){
 const detail=(event as CustomEvent).detail as {tabId?:unknown}|undefined;
 if(typeof detail?.tabId!=='number'||crashedTabs.has(detail.tabId))return;
 const next=new Set(crashedTabs);next.add(detail.tabId);crashedTabs=next;
 void tick().then(updateGeometry);
}
function pageFindNotice(event:Event){
 const detail=(event as CustomEvent).detail as {tabId?:unknown;current?:unknown;total?:unknown}|undefined;
 if(typeof detail?.tabId!=='number'||detail.tabId!==current)return;
 findCount={
   current:typeof detail.current==='number'?detail.current:0,
   total:typeof detail.total==='number'?detail.total:0,
 };
}
function extProtoNotice(event:Event){
 const detail=(event as CustomEvent).detail as {scheme?:unknown;url?:unknown;origin?:unknown;known?:unknown}|undefined;
 if(typeof detail?.scheme==='string'&&typeof detail.url==='string'&&typeof detail.origin==='string'){
   extPrompt={scheme:detail.scheme,url:detail.url,origin:detail.origin,known:detail.known===true};
 }
}
async function respondExtProto(mode:'open'|'always'|'cancel'){
 extPrompt=null;
 if(!native)return;
 try{await invoke(mode==='open'?'ext_proto_open':mode==='always'?'ext_proto_remember_open':'ext_proto_cancel');}
 catch(e){report(e);}
}
function reloadCrashed(id:number){
 const tab=tabs.find(t=>t.id===id);if(!tab)return;
 if(crashedTabs.has(id)){const next=new Set(crashedTabs);next.delete(id);crashedTabs=next;}
 dropPage(id);
 if(id===current)sync(tab.url,id);
}
function openFind(){
 if(!active.url||active.sleeping)return;
 findOpen=true;
 void tick().then(()=>{findInput?.focus();findInput?.select();});
}
function closeFind(){
 if(!findOpen)return;
 findOpen=false;findCount={current:0,total:0};
 if(native)void invoke('page_find',{tabId:current,text:'',action:'stop'}).catch(()=>{});
}
function scheduleFind(){
 clearTimeout(findTimer);
 findTimer=setTimeout(()=>{
   if(!findText.trim()){findCount={current:0,total:0};if(native)void invoke('page_find',{tabId:current,text:'',action:'stop'}).catch(()=>{});return;}
   if(native)void invoke('page_find',{tabId:current,text:findText,action:'start'}).catch(()=>{});
 },150);
}
function findStep(action:'next'|'previous'){
 if(native)void invoke('page_find',{tabId:current,text:findText,action}).catch(()=>{});
}
async function toggleWindowFullscreen(){
 if(!chromeWindow)return;
 const next=!(windowFullscreen??false);
 try{await chromeWindow.setFullscreen(next);windowFullscreen=next;}
 catch(e){report(e);}
}
async function refreshPlaying(){
 if(!native)return;
 const next=new Set<number>();
 for(const tab of tabs){
   if(!tab.url||tab.sleeping)continue;
   try{if(await invoke<boolean>('page_is_playing',{tabId:tab.id}))next.add(tab.id);}catch{}
 }
 if(next.size!==playingTabs.size||[...next].some(id=>!playingTabs.has(id)))playingTabs=next;
}
async function checkSleep(){
 if(!sleepMinutes||!native)return;
 if(downloadEntries.some(d=>d.state==='in_progress'))return;
 const now=Date.now();
 for(const tab of [...tabs]){
   if(tab.id===current||tab.pinned||tab.sleeping||!tab.url||crashedTabs.has(tab.id))continue;
   const last=lastActive.get(tab.id)??now;
   if(now-last<sleepMinutes*60000)continue;
   let playing=false;
   try{playing=await invoke<boolean>('page_is_playing',{tabId:tab.id});}catch{}
   const fresh=tabs.find(t=>t.id===tab.id);
   if(!playing&&fresh&&!fresh.sleeping&&fresh.id!==current)sleepTab(tab.id);
 }
}
function pageLoadingNotice(event:Event){
 const detail=(event as CustomEvent).detail as {tabId?:unknown;loading?:unknown}|undefined;
 if(typeof detail?.tabId!=='number'||typeof detail.loading!=='boolean')return;
 if(detail.loading===loadingTabs.has(detail.tabId))return;
 const next=new Set(loadingTabs);
 if(detail.loading)next.add(detail.tabId);else next.delete(detail.tabId);
 loadingTabs=next;
}
function extensionPageNotice(event:Event){
 const detail=(event as CustomEvent).detail as {open?:unknown;kind?:unknown}|undefined;
 extensionPageKind=detail?.open===true&&typeof detail.kind==='string'?detail.kind:'';
}
function closeExtensionPages(){
 if(!extensionPageKind)return;
 const kind=extensionPageKind;extensionPageKind='';
 if(native)void invoke('extensions_close_page',{kind}).catch(()=>{});
}
async function probeVolume(id:number){
 volumeStatus=null;
 if(!native)return;
 const tab=tabs.find(t=>t.id===id);
 if(!tab?.url||tab.sleeping)return;
 try{
  const status=await invoke<VolumeStatus>('page_volume_state',{tabId:id});
  if(spotMenu?.id===id)volumeStatus=status;
 }catch{}
}
async function commitVolume(id:number,value:number){
 const v=Math.min(600,Math.max(0,Math.round(value)));
 volumeDraft=null;
 if(!native)return;
 try{
  const status=await invoke<VolumeStatus>('page_set_volume',{tabId:id,volume:v});
  if(spotMenu?.id===id)volumeStatus=status;
  if(tabs.find(t=>t.id===id)?.url)replaceTab(id,{volume:v===100?undefined:v});
 }catch(e){report(e);}
}
function replaceTab(id:number,change:Partial<Tab>){tabs=tabs.map(t=>t.id===id?{...t,...change}:t);}

function toggleTabMute(id:number){
 closeTabMenu();
 if(!canMute)return;
 queue=queue.catch(()=>{}).then(async()=>{
   const tab=tabs.find(t=>t.id===id);
   if(!tab?.url)return;
   const muted=!tab.muted;
   await invoke('page_set_muted',{tabId:id,muted});
   if(tabs.find(t=>t.id===id)?.url)replaceTab(id,{muted:muted?true:undefined});
 }).catch(report);
}

const pendingNavigation=new Map<number,string>();
function sync(addr='',id=current){
 const v=++version;busy=true;
 queue=queue.catch(()=>{}).then(async()=>{
   if(v!==version)return;await tick();if(v!==version)return;
   try{
     if(!native)return;
     closeExtensionPages();
     const size=bounds(id);
     if(addr&&size&&!releaseNotes&&!tabs.find(t=>t.id===id)?.sleeping){
       const navigate=pendingNavigation.get(id)===addr;
       await invoke('page_show',{address:addr,tabId:id,navigate,muted:canMute&&!!tabs.find(t=>t.id===id)?.muted,...size});
       await invoke('page_rect',size);
       for(const t of [tabs.find(t=>t.id===id),size.companion?tabs.find(t=>t.id===size.companion.tabId):undefined]){
         if(t?.url&&t.volume!==undefined&&t.volume!==100)void invoke('page_set_volume',{tabId:t.id,volume:t.volume}).catch(()=>{});
       }
       const mate=size.companion;if(mate?.navigate&&pendingNavigation.get(mate.tabId)===mate.address)pendingNavigation.delete(mate.tabId);
       if(navigate&&pendingNavigation.get(id)===addr)pendingNavigation.delete(id);
     }else await invoke('page_hide');
   }catch(e){if(v===version){await invoke('page_hide').catch(()=>{});if(v===version)report(e);}}
   finally{if(v===version)busy=false;}
 });
}
function dropPage(id:number){
 pendingNavigation.delete(id);
 if(native)queue=queue.catch(()=>{}).then(()=>invoke('page_drop',{tabId:id})).then(()=>{},report);
}
function selectTab(tab:Tab){lastActive.set(tab.id,Date.now());closeFind();if(certError&&certError.tabId!==tab.id)certError=null;if(tab.id===current&&!panel&&!tab.sleeping)return;if(tab.sleeping)replaceTab(tab.id,{sleeping:undefined});if(split&&!split.includes(tab.id))clearSplit();spotMenu=null;if(panel==="scan")scanSnapshot=null;current=tab.id;address=tab.url;panel='';message='';sync(tab.url,tab.id);}
function sleepTab(id:number){
 const tab=tabs.find(t=>t.id===id);if(!tab?.url||tab.sleeping||tab.pinned)return;
 const paired=!!split?.includes(id);if(paired)clearSplit();
 replaceTab(id,{sleeping:true});dropPage(id);
 if(id===current||paired)sync(active.url);
}
function wakeTab(id:number){const tab=tabs.find(t=>t.id===id);if(tab?.sleeping)selectTab(tab);}
function runTabMenuKeys(e:KeyboardEvent){
 if(e.key!=='ArrowDown'&&e.key!=='ArrowUp')return;
 const items=Array.from(tabMenu?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')??[]);
 if(!items.length)return;
 e.preventDefault();const at=items.indexOf(document.activeElement as HTMLButtonElement);
 items[(at<0?(e.key==='ArrowDown'?0:items.length-1):(at+(e.key==='ArrowDown'?1:-1)+items.length)%items.length)].focus();
}
function newTab(){const id=nextTabId(tabs,next);next=id+1;const tab={id,title:'New tab',url:''};tabs=[...tabs,tab];selectTab(tab);void tick().then(()=>field?.focus());}
function captureTabRects(){
 return new Map([...document.querySelectorAll('.tab[data-tab]')].map(el=>[el.getAttribute('data-tab'),el.getBoundingClientRect()]));
}
function flipTabs(before:Map<string|null,DOMRect>){
 for(const el of document.querySelectorAll<HTMLElement>('.tab[data-tab]')){
   const old=before.get(el.getAttribute('data-tab'));if(!old)continue;
   const now=el.getBoundingClientRect(),dx=old.x-now.x,dy=old.y-now.y;
   if(!dx&&!dy)continue;
   el.style.transition='none';el.style.transform=`translate(${dx}px,${dy}px)`;void el.offsetHeight;
   el.style.transition='transform 180ms var(--drift-ease-out,cubic-bezier(.2,.8,.2,1))';el.style.transform='';
   setTimeout(()=>{if(!el.style.transform){el.style.transition='';}},190);
 }
}
function closeTabsList(ids:number[],selectId?:number){
 if(!ids.length)return;
 const before=captureTabRects();
 const currentIndex=tabs.findIndex(t=>t.id===current);
 const paired=!!split?.some(id=>ids.includes(id));if(paired)clearSplit();
 for(const cid of [...ids].reverse()){
   const idx=tabs.findIndex(t=>t.id===cid);if(idx<0)continue;
   closed=rememberClosed(closed,tabs[idx],idx);dropPage(cid);
   if(loadingTabs.has(cid)){const next=new Set(loadingTabs);next.delete(cid);loadingTabs=next;}
   if(crashedTabs.has(cid)){const next=new Set(crashedTabs);next.delete(cid);crashedTabs=next;}
   historyNavigation.delete(cid);
 }
 tabs=tabs.filter(t=>!ids.includes(t.id));
 if(!tabs.length){newTab();return;}
 void tick().then(()=>flipTabs(before));
 if(ids.includes(current)){
   const target=(selectId!==undefined?t-tabs.find(t=>t.id===selectId):undefined)??tabs[Math.min(Math.max(currentIndex,0),tabs.length-1)];
   if(target)selectTab(target);
 }else if(paired)sync(active.url);
}
function closeTab(id:number){
 const tab=tabs.find(t=>t.id===id);if(!tab||tab.pinned)return;
 closeTabsList([id]);
}
function togglePinTab(id:number){
 const tab=tabs.find(t=>t.id===id);if(!tab?.url)return;
 replaceTab(id,{pinned:tab.pinned?undefined:true} as Partial<Tab>);
}
function duplicateTab(id:number){
 const src=tabs.find(t=>t.id===id);if(!src?.url)return;
 const at=tabs.findIndex(t=>t.id===id);
 const nid=nextTabId(tabs,next);next=nid+1;
 const copy:Tab={...src,id:nid,sleeping:undefined};
 tabs=[...tabs.slice(0,at+1),copy,...tabs.slice(at+1)];
 selectTab(copy);
}
function closeOthers(id:number){
 closeTabsList(tabs.filter(t=>t.id!==id&&!t.pinned).map(t=>t.id),id);
}
function closeToRight(id:number){
 const order=displayTabs.map(t=>t.id);
 const at=order.indexOf(id);if(at<0)return;
 closeTabsList(order.slice(at+1).filter(tid=>!tabs.find(t=>t.id===tid)?.pinned));
}
function reorderTab(dragId:number|null,targetId:number,after:boolean){
 if(dragId===null||dragId===targetId)return;
 const drag=tabs.find(t=>t.id===dragId),target=tabs.find(t=>t.id===targetId);
 if(!drag||!target||!!drag.pinned!==!!target.pinned)return;
 const order=displayTabs.map(t=>t.id).filter(x=>x!==dragId);
 const at=order.indexOf(targetId)+(after?1:0);order.splice(at,0,dragId);
 const byId=new Map(tabs.map(t=>[t.id,t]));
 tabs=order.map(x=>byId.get(x)!);
}
function reopenClosed(){
 const state=reopenTab(tabs,closed,next);if(!state)return;
 tabs=state.tabs;closed=state.closed;next=state.next;
 const tab=tabs.find(t=>t.id===state.current);if(tab)selectTab(tab);
}
function saveHistory(entries:HistoryEntry[]){
 try{localStorage.setItem(historyKey,JSON.stringify(entries));historyEntries=entries;}
 catch{message='Drift could not save browsing history.';}
}
function recordVisit(url:string,title=''){
 if(!rememberHistory)return;
 saveHistory(addVisit(historyEntries,{url,title:searchTerm(url)||title,visitedAt:Date.now()}));
}
function clearHistory(){
 try{
   localStorage.removeItem(historyKey);
   historyRevision++;
   historyNavigation.clear();
   historyEntries=[];
   return true;
 }catch{
   message='Drift could not clear browsing history.';
   return false;
 }
}
function deleteHistoryEntry(url:string){
  const entries=removeHistoryEntry(historyEntries,url);
  if(entries.length===historyEntries.length)return;
  const key=canonicalHistoryUrl(url);
  for(const [tabId,pending] of historyNavigation)if(pending===key)historyNavigation.delete(tabId);
  historyRevision++;
  saveHistory(entries);
}
function openHistoryEntry(url:string){
 if(!valid(url))return;
 newTab();
 go(url);
}
function go(text:string){closeAllSuggest();lastActive.set(current,Date.now());const u=target(text);if(!u){if(text.trim())message='Enter an HTTP or HTTPS address, or search the web.';return;}
 scanSnapshot=null;panel='';message='';query='';addressOpen=false;address=u;recordVisit(u);historyNavigation.set(current,canonicalHistoryUrl(u));pendingNavigation.set(current,u);replaceTab(current,{url:u,title:pageTitles.get(pageKey(u))||host(u),sleeping:undefined});sync(u);
}
function home(){closeAllSuggest();scanSnapshot=null;historyNavigation.delete(current);clearSplit();dropPage(current);panel='';message='';address='';replaceTab(current,{url:'',title:'New tab',sleeping:undefined,muted:undefined,volume:undefined});sync();}
function openPanel(name:string){
 spotMenu=null;tabMenuClosing=false;clearTimeout(tabMenuCloseTimer);sheetClosing=null;clearTimeout(sheetCloseTimer);if(name!=='scan')scanSnapshot=null;if(name==='pin'){pinFormVersion++;pinSaving=false;pinTitle='';pinUrl='';pinIcon='';pinDetails=undefined;}if(name==='downloads')placeDownloads();
 panel=name;message='';sync((name==='settings'||name==='downloads')&&ready?active.url:'');
 if(name==='settings'||name==='downloads')void tick().then(()=>{
   if(panel===name)focusOverlay(name==='settings'?settingsSheet:downloadsSheet);
 });
}
function dismiss(){
 if(panel==='scan')scanSnapshot=null;
 if(panel==='settings'||panel==='downloads'){
   sheetClosing=panel;clearTimeout(sheetCloseTimer);
   sheetCloseTimer=setTimeout(()=>{sheetClosing=null;void tick().then(()=>sync(active.url));},170);
 }
 panel='';message='';sync(active.url);
}

function finish(){ready=true;dismiss();}
async function nav(op:string){if(!active.url||panel||busy||!native)return;if(op==='page_reload')historyNavigation.set(current,canonicalHistoryUrl(active.url));try{await invoke(op);}catch(e){report(e);}}
function hidePinRemoval(){
 clearTimeout(pinHoverTimer);
 revealedPin='';
}
function revealPinRemoval(event:PointerEvent,url:string){
 hidePinRemoval();
 if(event.pointerType==='mouse'||event.pointerType==='pen'){
   pinHoverTimer=setTimeout(()=>{if(!panel)revealedPin=url;},500);
 }
}
function askToRemove(pin:Pin,trigger:HTMLButtonElement){
 hidePinRemoval();
 removalTrigger=trigger;
 pendingRemoval=pin;
 openPanel('unpin');
 void tick().then(()=>{if(panel==='unpin')cancelRemovalButton?.focus();});
}
function finishRemoval(remove:boolean){
 if(remove&&pendingRemoval)pins=pins.filter(pin=>pin.url!==pendingRemoval?.url);
 pendingRemoval=null;
 dismiss();
 void tick().then(()=>{(remove?addPinButton:removalTrigger)?.focus();});
}
function removalKeys(event:KeyboardEvent){
 if(event.key!=='Tab')return;
 event.preventDefault();
 (document.activeElement===cancelRemovalButton?confirmRemovalButton:cancelRemovalButton)?.focus();
}
function pinCurrent(){if(!active.url)return;if(!pins.some(p=>p.url===active.url))pins=[...pins,{url:active.url,title:active.title}];}
function lookupPin(url:string):Promise<PinMetadata>{
 if(pinLookup?.url===url)return pinLookup.task;
 const task=invoke<PinMetadata>('shortcut_metadata',{address:url}).catch(()=>({title:'',icon:''}));
 pinLookup={url,task};
 void task.then(metadata=>{
   if(pinLookup?.task===task&&panel==='pin'&&pinAddress===url)pinDetails={url,metadata};
 });
 return task;
}
function schedulePinLookup(currentPanel:string,url:string){
 clearTimeout(pinLookupTimer);
 if(currentPanel!=='pin'||!valid(url)){pinLookup=undefined;return;}
 if(!native||(!new URL(url).hostname.includes('.')&&!/^[a-z]+:\/\//i.test(pinUrl.trim())))return;
 pinLookupTimer=setTimeout(()=>{if(panel==='pin'&&pinAddress===url)void lookupPin(url);},650);
}
async function addPin(){
 if(pinSaving)return;
 const url=pinAddress;
 if(!valid(url)){message='Enter a valid website address.';return;}
 if(pins.some(pin=>valid(pin.url)&&pageKey(pin.url)===pageKey(url))){dismiss();return;}
 const formVersion=pinFormVersion;
 pinSaving=true;
 try{
   let details=pinDetails?.url===url?pinDetails.metadata:undefined;
   const cachedTitle=pageTitles.get(pageKey(url));
   const cachedIcon=pageIcons.get(siteKey(url));
   if(!details&&native&&(!(pinTitle.trim()||cachedTitle)||!(pinIcon||cachedIcon)))details=await lookupPin(url);
   if(panel!=='pin'||pinAddress!==url||pinFormVersion!==formVersion)return;
   pins=[...pins,{
     url:pageKey(url),title:pinTitle.trim()||details?.title||cachedTitle||host(url),
     ...(pinIcon?{icon:pinIcon}:details?.icon?{defaultIcon:details.icon}:{})
   }];
   dismiss();
 }finally{if(pinFormVersion===formVersion)pinSaving=false;}
}
async function importPins(){if(!native){message='Import is available in the Windows app.';return;}
 try{const imported=await invoke<Pin[]>('import_bookmarks');const have=new Set(pins.map(p=>p.url));const added=imported.filter(p=>valid(p.url)&&!have.has(p.url)&&(have.add(p.url),true));pins=[...pins,...added];message=added.length?'Added '+added.length+' bookmark'+(added.length===1?'':'s')+'.':'No new bookmarks imported.';}catch(e){report(e);}
}

async function updateImage(e:Event,kind:'wallpaper'|'avatar'|'banner'|'shortcut'){
 const input=e.currentTarget as HTMLInputElement, file=input.files?.[0];input.value='';
 if(!file)return;
 if(!/^image\/(png|jpeg|webp|gif)$/.test(file.type)||file.size>16*1024*1024){message='Choose a PNG, JPG, WebP or GIF under 16 MB.';return;}
 const link=URL.createObjectURL(file);
 try{
   const source=new Image();source.src=link;await source.decode();
   if(!source.naturalWidth||!source.naturalHeight||source.naturalWidth*source.naturalHeight>50_000_000)throw Error('Choose an image under 50 megapixels.');
   const max=kind==='wallpaper'?1600:kind==='banner'?1152:kind==='shortcut'?128:256;
   const scale=Math.min(1,max/Math.max(source.naturalWidth,source.naturalHeight)), canvas=document.createElement('canvas');
   canvas.width=Math.max(1,Math.round(source.naturalWidth*scale));canvas.height=Math.max(1,Math.round(source.naturalHeight*scale));
   const ctx=canvas.getContext('2d');if(!ctx)throw Error('Drift could not open that image.');
   ctx.drawImage(source,0,0,canvas.width,canvas.height);
   const data=canvas.toDataURL('image/webp',.84);
   if(data.length>1_500_000)throw Error('Choose a smaller image.');
   if(kind==='wallpaper'){wallpaper=data;background='custom';}
   else if(kind==='banner')banner=data;
   else if(kind==='shortcut')pinIcon=data;
   else avatar=data;
   message='';
 }catch(e){report(e);}finally{URL.revokeObjectURL(link);}
}

let zoomToast='', zoomLeaving=false, zoomTimer: ReturnType<typeof setTimeout>, zoomHideTimer: ReturnType<typeof setTimeout>;
let zoomSites:Record<string,number>={};
let lastZoomApplied=new Map<number,number>();
let certError:{tabId:number;host:string;url:string}|null=null;
let certEl:HTMLElement;
function originOf(url:string){try{return new URL(url).origin;}catch{return '';}}
function zoomFor(url:string){const origin=originOf(url);return origin?(zoomSites[origin]??100):100;}
function applyStoredZoom(tabId:number,url:string){
 const origin=originOf(url);const target=origin?zoomSites[origin]:undefined;
 if(!origin||!target||target===100)return;
 if(lastZoomApplied.get(tabId)===target)return;
 lastZoomApplied.set(tabId,target);
 if(native)void invoke('page_set_zoom',{tabId,percent:target}).catch(()=>{});
}
function certErrorNotice(event:Event){
 const detail=(event as CustomEvent).detail as {tabId?:unknown;host?:unknown;url?:unknown}|undefined;
 if(typeof detail?.tabId==='number'&&typeof detail.host==='string'&&typeof detail.url==='string'){
   certError={tabId:detail.tabId,host:detail.host,url:detail.url};
   void tick().then(updateGeometry);
 }
}
async function pageZoom(change:number){
 if(!native||!active.url||active.sleeping||panel)return;
 const id=current;
 try{
  const value=await invoke<number>('page_zoom',{change});
  if(id!==current)return;
  const origin=originOf(active.url);if(origin){zoomSites={...zoomSites,[origin]:value};lastZoomApplied.set(id,value);}
   clearTimeout(zoomTimer);clearTimeout(zoomHideTimer);zoomLeaving=false;
  zoomToast='Zoom '+value+'%';
  zoomTimer=setTimeout(()=>{zoomLeaving=true;zoomHideTimer=setTimeout(()=>{zoomToast='';zoomLeaving=false;},150);},1250);
 }catch(e){report(e);}
}
function runShortcut(action:string) {
 if(releaseNotes)return;
 switch(action) {
  case 'new': newTab(); break;
  case 'downloads': toggleDownloads(); break;
  case 'scan-qr': void scanQr(); break;
  case 'zoom-in':void pageZoom(1);break;case 'zoom-out':void pageZoom(-1);break;case 'zoom-reset':void pageZoom(0);break;
  case 'close': closeTab(current); break;
  case 'reopen': reopenClosed(); break;
  case 'next':
  case 'previous': {
   if(tabs.length<2)return;
   const at=tabs.findIndex(tab=>tab.id===current), step=action==='next'?1:-1;
   selectTab(tabs[(at+step+tabs.length)%tabs.length]); break;
  }
  case 'find': openFind(); break;
  case 'fullscreen': void toggleWindowFullscreen(); break;
  case 'address': void revealAddress(); break;
  case 'hide-address': addressOpen=false; break;
  case 'reload': if(active.url)void nav('page_reload'); break;
  default: {
   if(action.startsWith('tab-')){
     const n=Number(action.slice(4));
     const tab=n===9?tabs[tabs.length-1]:tabs[n-1];
     if(tab)selectTab(tab);
   }
  }
 }
}
async function revealAddress(){if(toolbar==='minimal')addressOpen=true;await tick();field?.focus();field?.select();}
function toggleAddress(){if(addressOpen)addressOpen=false;else void revealAddress();}
let keyboardFocus=false;
function addressClickAway(e:PointerEvent){
 keyboardFocus=false;
 if(releaseNotes)return;
 const el=e.target;if(!(el instanceof Element))return;
 if(!el.closest('.search-box'))closeAllSuggest();
 if(extensionPageKind&&!el.closest('.tab-menu'))closeExtensionPages();
 if(chromeMenu&&!el.closest('.chrome-context-menu'))closeChromeMenu();
 if(spotMenu&&!el.closest('.tab-menu'))closeTabMenu();
 if(panel==='downloads'&&!el.closest('.downloads-sheet,.downloads-button'))dismiss();
 else if(panel==='settings'&&!el.closest('.settings-sheet,.profile-button,.home-options')){if(ready)dismiss();else openPanel('welcome');}
 if(addressOpen&&!el.closest('.chrome,.address,.compact-address'))addressOpen=false;
}
function addressBlur(){if(addressOpen)addressOpen=false;}
function nativeShortcut(e:Event){runShortcut((e as CustomEvent<string>).detail);}
function middleTab(e:MouseEvent,id:number){if(e.button===1){e.preventDefault();closeTab(id);}}
function keys(e:KeyboardEvent){
 if(e.key==='Tab'||(e.ctrlKey&&e.key.toLowerCase()==='l'))keyboardFocus=true;
 if(releaseNotes)return;
  if(panel==='unpin'){
   if(e.key==='Escape'){e.preventDefault();finishRemoval(false);}
   return;
 }
 const k=e.key.toLowerCase();
 if(chromeMenu&&(k==='arrowdown'||k==='arrowup')){chromeMenuKeys(e);return;}
 if(spotMenu&&(k==='arrowdown'||k==='arrowup')){runTabMenuKeys(e);return;}
 if(k==='escape'&&chromeMenu){e.preventDefault();closeChromeMenu();return;}
 if(k==='escape'&&extensionPageKind){e.preventDefault();closeExtensionPages();return;}
 if(k==='escape'&&spotMenu){e.preventDefault();closeTabMenu();return;}
 if((e.ctrlKey||e.metaKey)&&!e.altKey){
  const action=k==='tab'?(e.shiftKey?'previous':'next'):k==='t'&&e.shiftKey?'reopen':k==='y'&&e.shiftKey?'scan-qr':k==='f'&&native&&active.url?'find':/^[1-9]$/.test(k)?'tab-'+k:native&&active.url&&(k==='='||k==='+')?'zoom-in':!e.shiftKey?({l:'address',t:'new',w:'close',r:'reload',j:'downloads',...(native&&active.url?{'-':'zoom-out','0':'zoom-reset'}:{})} as Record<string,string>)[k]:undefined;
  if(action){e.preventDefault();if(!e.repeat||k==='tab')runShortcut(action);}
 }else if(k==='f11'){e.preventDefault();void toggleWindowFullscreen();}else if(k==='f5'&&active.url){e.preventDefault();void nav('page_reload');}else if(e.altKey&&k==='arrowleft'){e.preventDefault();void nav('page_back');}else if(e.altKey&&k==='arrowright'){e.preventDefault();void nav('page_forward');}else if(k==='escape'&&findOpen){e.preventDefault();closeFind();}else if(k==='escape'&&addressOpen){addressOpen=false;}else if(k==='escape'&&panel&&panel!=='welcome'){dismiss();}
}

</script>
{#snippet caption(showProfile=false)}
  <div class="caption-drag" data-tauri-drag-region aria-hidden="true"></div>
  {#if showProfile}{@render profile()}{/if}
  <div class="caption-buttons" role="group" aria-label="Window controls">
    <button type="button" title="Minimize" aria-label="Minimize window" on:click={()=>captionAction('minimize')}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5h10"/></svg></button>
    <button type="button" title={maximized?'Restore down':'Maximize'} aria-label={maximized?'Restore window':'Maximize window'} on:click={()=>captionAction('maximize')}><svg viewBox="0 0 16 16" aria-hidden="true">{#if maximized}<path d="M6.5 5.5v-2h6v6h-2"/><rect x="3.5" y="5.5" width="7" height="7" rx=".6"/>{:else}<rect x="3.5" y="3.5" width="9" height="9" rx=".7"/>{/if}</svg></button>
    <button class="caption-close" type="button" title="Close" aria-label="Close window" on:click={()=>captionAction('close')}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8m0-8-8 8"/></svg></button>
  </div>
{/snippet}
<svelte:window on:keydown={keys} on:pointerdown|capture={addressClickAway} on:blur={addressBlur} on:resize={resizeChrome} on:contextmenu|capture={chromeContextMenu}/>
{#snippet homeButton()}
  <button type="button" class="tab-home" aria-label="Home" title="Home" on:click={home}>
    <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path data-icon-outline-only d="m3 11 9-7 9 7M5 10v9a1 1 0 0 0 1 1h4v-6h4v6h4a1 1 0 0 0 1-1v-9"/><path data-icon-filled-only d="M10.8 3.8a2 2 0 0 1 2.4 0l7.4 5.8a1 1 0 0 1-.6 1.8h-1v7.1a1.5 1.5 0 0 1-1.5 1.5H14v-5a1 1 0 0 0-1-1h-2a1 1 0 0 0-1 1v5H6.5A1.5 1.5 0 0 1 5 18.5v-7.1H4a1 1 0 0 1-.6-1.8z"/></svg>
  </button>
{/snippet}
{#snippet searchGlyph()}
  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><circle data-icon-fill="" cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/></svg>
{/snippet}
{#snippet speakerGlyph(muted:boolean)}
  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
    <path data-icon-fill="" d="M3 9h4l5-4v14l-5-4H3z"/>
    {#if muted}<path d="m16 9 6 6m0-6-6 6"/>{:else}<path d="M16 9a4 4 0 0 1 0 6m3-9a8 8 0 0 1 0 12"/>{/if}
  </svg>
{/snippet}
{#snippet suggestLabel(which:SuggestWhich,item:SuggestItem)}
  {#each highlightParts(item.text,which==='home'?query:address) as part}<span class:part-match={part.match}>{part.part}</span>{/each}
{/snippet}
{#snippet menuGlass()}
  {#if glassImage && !active.url && !panel}
    {#key glassImage}<GlassLens menu src={glassImage} dim={theme!=='christmas'}/>{/key}
  {/if}
{/snippet}
{#snippet addressField()}
  <div class="search-box address-box" style:--list-height={addressListHeight+'px'}>
    <form class="address" class:joined={suggestState.address.open} on:submit|preventDefault={()=>go(address)}>
      {#if active.url?.startsWith('https://')}<svg class="icon" viewBox="0 0 24 24" role="img" aria-label="Secure connection" title="Secure connection (HTTPS)"><rect x="5" y="10" width="14" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/></svg>{:else if active.url?.startsWith('http://')}<svg class="icon" viewBox="0 0 24 24" role="img" aria-label="Not secure" title="Not secure (HTTP)"><path d="M12 3 2.5 20h19L12 3z"/><path d="M12 10v4M12 17.2v.3"/></svg>{:else}{@render searchGlyph()}{/if}
      <input aria-label="Address and search" placeholder="Search or enter an address" autocomplete="off" spellcheck="false" aria-autocomplete="list" aria-expanded={suggestState.address.open} aria-controls="address-suggest-list" bind:value={address} bind:this={field} on:input={(e)=>scheduleSuggestions('address',e.currentTarget.value)} on:keydown={(e)=>suggestKeys('address',e)} on:blur={()=>closeSuggest('address')}/>
      <button type="button" class="pin-current" title="Pin this page" aria-label="Pin this page" disabled={!active.url||!!panel||pins.some(p=>p.url===active.url)} on:click={pinCurrent}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path data-icon-fill="" d="M12 3l2.7 5.45 6.02.88-4.36 4.24 1.03 5.99L12 16.73l-5.39 2.83 1.03-5.99L3.28 9.33l6.02-.88z"/></svg></button>
    </form>
    {#if suggestState.address.open}
      <div class="suggest" id="address-suggest-list" role="listbox" aria-label="Suggestions" bind:this={addressSuggestEl} bind:offsetHeight={addressListHeight}>
        {#each suggestState.address.items as item,i}
          <button type="button" class="suggest-item" class:selected={suggestState.address.index===i} role="option" aria-selected={suggestState.address.index===i} title={item.text} on:pointerdown|preventDefault={()=>openSuggestion(item)} on:mouseenter={()=>setSuggest('address',{index:i})}>
            <span class="suggest-icon">{#if item.kind==='local'}<SiteIcon url={item.url??''} icon={item.icon||pageIcons.get(siteKey(item.url??''))}/>{:else}{@render searchGlyph()}{/if}</span>
            <span class="suggest-text">{@render suggestLabel('address',item)}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}
{#snippet navigation()}
<div class="navigation"><button title="Go back" aria-label="Go back" disabled={!active.url||!!panel} on:click={()=>nav('page_back')}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="m15.25 18.5-6.5-6.5 6.5-6.5"/></svg></button><button title="Go forward" aria-label="Go forward" disabled={!active.url||!!panel} on:click={()=>nav('page_forward')}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="m8.75 18.5 6.5-6.5-6.5-6.5"/></svg></button><button title="Reload" aria-label="Reload" disabled={!active.url||!!panel} on:click={()=>nav('page_reload')}><svg class="icon reload-icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.34 6.34"/><path d="M20 4v7h-7"/></svg></button></div>
{/snippet}
{#snippet downloadsButton()}
<button class="downloads-button" aria-label="Downloads" aria-expanded={panel==='downloads'} title="Downloads (Ctrl+J)" on:click={toggleDownloads}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m-4-4 4 4 4-4M5 16v4h14v-4"/></svg></button>
{/snippet}
{#snippet profileButton()}
<button class="profile-button" aria-label="Open profile settings" title="Profile" on:click={()=>{settingsSection='Profile';openPanel('settings');}}>{#if avatar}<img src={avatar} alt=""/>{:else}{(profileName.trim().slice(0,1)||'D').toUpperCase()}{/if}</button>
{/snippet}
{#snippet wallpaperSettings()}
<button class="home-options" title="Customize new tab" aria-label="Customize new tab" on:click={()=>{settingsSection='Appearance';openPanel('settings');}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><circle data-icon-outline-only cx="12" cy="12" r="3"/><path data-icon-outline-only d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.09A1.7 1.7 0 0 0 8.98 19.4a1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.62 15a1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.6 8.98a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 8.96 4.62 1.7 1.7 0 0 0 10 3.06V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.38 9c.12.38.42.7.79.85.3.12.63.15.95.15H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1.03z"/>
    <path data-icon-filled-only fill-rule="evenodd" d="M10.8 2.5h2.4a1 1 0 0 1 1 .8l.4 2a7.2 7.2 0 0 1 1.5.9l2-.7a1 1 0 0 1 1.2.5l1.2 2.1a1 1 0 0 1-.2 1.2l-1.5 1.4a7.4 7.4 0 0 1 0 1.8l1.5 1.4a1 1 0 0 1 .2 1.2l-1.2 2.1a1 1 0 0 1-1.2.5l-2-.7a7.2 7.2 0 0 1-1.5.9l-.4 2a1 1 0 0 1-1 .8h-2.4a1 1 0 0 1-1-.8l-.4-2a7.2 7.2 0 0 1-1.5-.9l-2 .7a1 1 0 0 1-1.2-.5l-1.2-2.1a1 1 0 0 1 .2-1.2l1.5-1.4a7.4 7.4 0 0 1 0-1.8L3.7 9.3a1 1 0 0 1-.2-1.2L4.7 6a1 1 0 0 1 1.2-.5l2 .7a7.2 7.2 0 0 1 1.5-.9l.4-2a1 1 0 0 1 1-.8ZM12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z"/>
  </svg>
</button>
{/snippet}
{#snippet profile()}
<div class="profile-actions">{@render downloadsButton()}{@render profileButton()}</div>
{/snippet}

<div class="browser" class:liquid-glass={liquidGlass} class:keyboard-focus={keyboardFocus} style={tintStyle} use:smoothWheel={reduceMotion} class:top={layout==='top'&&panel!=='welcome'} class:compact={density==='compact'&&panel!=='welcome'} class:minimal={toolbar==='minimal'&&panel!=='welcome'} class:address-open={floatingAddress} class:inline-address={inlineAddress} class:native-frame={native} class:show-tab-close={closeButtons==='always'} class:reduce-motion={reduceMotion} data-icon-style={iconStyle}>
  
  {#if toolbar!=='minimal'||floatingAddress||panel==='welcome'}
  <header class="chrome" inert={panel==='unpin'}>
    {#if toolbar!=='minimal'||panel==='welcome'}
    <button class="wordmark" on:click={home} aria-label="Drift home" title="Drift home"><img src={appIcon} alt="" aria-hidden="true"/></button>
    {@render navigation()}
    {/if}
    {@render addressField()}
    {#if toolbar!=='minimal'||active.url||panel==='welcome'}{@render profile()}{/if}
    {#if native}{@render caption()}{/if}
  </header>
  {/if}
  <aside class="tab-zone" aria-label="Tabs" inert={panel==='unpin'}>
    {#if toolbar==='minimal'}
    <div class="compact-toolbar" class:crossfade={inlineAddressMode&&layout==='side'}>
    <div class="compact-actions" inert={inlineAddress&&layout==='side'}>
      {@render navigation()}
      <button class="compact-address" aria-label="Show address bar" title="Address (Ctrl+L)" on:click={toggleAddress}>{@render searchGlyph()}</button>
      {#if showHome&&layout==='side'}{@render homeButton()}{/if}
    </div>
    {#if inlineAddressMode&&layout==='side'}
      <div class="inline-address-slot" class:shown={inlineAddress} inert={!inlineAddress}>{@render addressField()}</div>
    {/if}
    </div>
    {/if}
    {#if layout==='side'}<div class="rail-head">{#if showHome&&toolbar!=='minimal'}{@render homeButton()}{/if}<span>Tabs</span><button aria-label="Search tabs" title="Search tabs" aria-expanded={tabSearchOpen} on:click={()=>{tabSearchOpen=!tabSearchOpen;if(tabSearchOpen)void tick().then(()=>tabSearchInput?.focus());}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/></svg></button><button aria-label="New tab" title="New tab (Ctrl+T)" on:click={newTab}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg></button>{#if toolbar==='minimal'&&!native&&!addressOpen&&(active.url||panel==='welcome')}{@render profile()}{/if}</div>{/if}
    {#if showHome&&layout==='top'}{@render homeButton()}{/if}
    {#if inlineAddressMode&&layout==='top'}
      <div class="inline-address-slot" class:shown={inlineAddress} inert={!inlineAddress}>{@render addressField()}</div>
    {/if}
    {#if tabSearchOpen&&layout==='side'}
    <div class="tab-search">
      <input bind:this={tabSearchInput} bind:value={tabSearchQuery} placeholder="Search tabs" aria-label="Search tabs" on:keydown={(e)=>{if(e.key==='Escape'){tabSearchOpen=false;tabSearchQuery='';}}} />
      <div class="tab-search-list">
        {#each displayTabs.filter(t=>!tabSearchQuery.trim()||`${t.title} ${t.url}`.toLowerCase().includes(tabSearchQuery.trim().toLowerCase())) as tab (tab.id)}
          <button type="button" class="tab-search-item" on:click={()=>{selectTab(tab);tabSearchOpen=false;tabSearchQuery='';}}>
            <span class="tab-icon" aria-hidden="true">{#if tab.url}<SiteIcon url={tab.url} icon={pageIcons.get(siteKey(tab.url))}/>{:else}<img class="tab-brand-icon" src={appIcon} alt="" draggable="false"/>{/if}</span>
            <span class="tab-search-title">{tab.title}</span>
            <small>{tab.url?host(tab.url):''}</small>
          </button>
        {/each}
      </div>
    </div>
    {/if}
    <div class="tabs" bind:this={tabsEl}>
      {#each displayTabs as tab (tab.id)}
        <div class="tab" data-tab={tab.id} draggable={true} class:active={current===tab.id} class:sleeping={!!tab.sleeping} class:loading={loadingTabs.has(tab.id)} class:pinned={!!tab.pinned}
          on:dragstart={(e)=>{dragTabId=tab.id;if(e.dataTransfer){e.dataTransfer.effectAllowed='move';try{e.dataTransfer.setData('text/plain',String(tab.id));}catch{}}}}
          on:dragend={()=>{dragTabId=null;}}
          on:dragover={(e)=>{if(dragTabId!==null&&dragTabId!==tab.id)e.preventDefault();}}
          on:drop={(e)=>{e.preventDefault();const rect=e.currentTarget.getBoundingClientRect();const after=layout==='top'?e.clientX>rect.left+rect.width/2:e.clientY>rect.top+rect.height/2;reorderTab(dragTabId,tab.id,after);dragTabId=null;}}>
          <button class="tab-title" on:contextmenu={(e)=>showTabMenu(e,tab)} on:keydown={(e)=>{if(e.key==="ContextMenu"||(e.shiftKey&&e.key==="F10"))showTabMenu(e,tab);}} on:auxclick={(e)=>middleTab(e,tab.id)} on:mousedown={(e)=>{if(e.button===1)e.preventDefault();}} aria-current={current===tab.id?'page':undefined} aria-label={canMute&&tab.muted?tab.title+' (muted)':undefined} title={tab.title+(tab.sleeping?' (asleep)':'')+(canMute&&tab.muted?' (muted)':'')} on:click={()=>selectTab(tab)}>
            <span class="tab-icon" aria-hidden="true">
              {#if crashedTabs.has(tab.id)}<svg class="icon" viewBox="0 0 24 24" role="img" aria-label="Tab crashed"><path d="M12 3 2.5 20h19L12 3z"/><path d="M12 10v4M12 17.2v.3"/></svg>
              {:else if tab.url&&pageIcons.has(siteKey(tab.url))}<SiteIcon url={tab.url} icon={pageIcons.get(siteKey(tab.url))}/>
              {:else if tab.sleeping}<svg class="icon" viewBox="0 0 24 24"><path data-icon-fill="" d="M19.7 15.8a8.2 8.2 0 0 1-11.5-11A8.3 8.3 0 1 0 19.7 15.8Z"/></svg>
              {:else if tab.url}<SiteIcon url={tab.url}/>
              {:else}<img class="tab-brand-icon" src={appIcon} alt="" draggable="false"/>{/if}
            </span>
            {#if canMute&&tab.muted}<span class="tab-muted" aria-hidden="true">{@render speakerGlyph(true)}</span>{:else if canMute&&playingTabs.has(tab.id)}<span class="tab-muted" aria-hidden="true">{@render speakerGlyph(false)}</span>{/if}
            <span>{tab.title}</span>
          </button>
          <button class="close" aria-label={'Close '+tab.title} on:click={()=>closeTab(tab.id)}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12"/></svg></button>
          <span class="tab-loading" aria-hidden="true"></span>
        </div>
      {/each}
    </div>
    {#if layout==='top'}<button class="new-top" title="New tab (Ctrl+T)" aria-label="New tab" on:click={newTab}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg></button>{/if}
    {#if !native&&layout==='top'&&toolbar==='minimal'&&!floatingAddress&&(active.url||panel==='welcome')}{@render profile()}{/if}
    {#if native&&layout==='top'&&toolbar==='minimal'&&!floatingAddress}{@render caption(!!active.url||panel==='welcome')}{/if}
  </aside>
  {#if native&&layout==='side'&&toolbar==='minimal'&&!floatingAddress&&panel!=='welcome'}
  <div class="side-caption">{@render caption(!!active.url||panel==='welcome')}</div>
  {/if}
  {#if zoomToast}<div class="zoom-note" class:zoom-leaving={zoomLeaving} role="status">{zoomToast}</div>{/if}
{#if spotMenu}
{@const muted=!!tabs.find(t=>t.id===spotMenu?.id)?.muted}
<div class="tab-menu" class:menu-exit={tabMenuClosing} role="group" aria-label="Tab actions" tabindex="-1" bind:this={tabMenu} use:fitTabMenu style:left={spotMenu.x+'px'} style:top={spotMenu.y+'px'}>
  {@render menuGlass()}
  {#if canMute}<button on:click={()=>{if(spotMenu)toggleTabMute(spotMenu.id);}}>{@render speakerGlyph(!muted)}{muted?'Unmute tab':'Mute tab'}</button>{/if}
  <button disabled={!tabs.find(t=>t.id===spotMenu.id)?.url} on:click={()=>{if(spotMenu){const id=spotMenu.id;closeTabMenu();togglePinTab(id);}}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v8M7 21h10M12 11l5 4v2H7v-2l5-4z"/></svg>{tabs.find(t=>t.id===spotMenu.id)?.pinned?'Unpin tab':'Pin tab'}</button>
  <button disabled={!tabs.find(t=>t.id===spotMenu.id)?.url} on:click={()=>{if(spotMenu){const id=spotMenu.id;closeTabMenu();duplicateTab(id);}}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><rect data-icon-fill="" x="8" y="8" width="11" height="11" rx="2"/><path d="M15 5H7a2 2 0 0 0-2 2v8"/></svg>Duplicate tab</button>
  <button disabled={!tabs.some(t=>t.id!==spotMenu.id&&!t.pinned)} on:click={()=>{if(spotMenu){const id=spotMenu.id;closeTabMenu();closeOthers(id);}}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>Close other tabs</button>
  <button disabled={!displayTabs.slice(displayTabs.findIndex(t=>t.id===spotMenu.id)+1).some(t=>!t.pinned)} on:click={()=>{if(spotMenu){const id=spotMenu.id;closeTabMenu();closeToRight(id);}}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg>Close tabs to the right</button>
  {#if native&&spotMenu.id&&tabs.find(t=>t.id===spotMenu.id)?.url}
  {@const vtab=tabs.find(t=>t.id===spotMenu.id)}
  {@const currentVolume=volumeDraft??vtab?.volume??100}
  {@const boostUnavailable=!!volumeStatus&&volumeStatus.blocked>0&&volumeStatus.routed===0&&volumeStatus.eligible===0}
  <div class="volume-controls" role="group" aria-label="Tab volume">
    <span>Volume</span><span class="volume-value">{currentVolume}%</span>
    <input type="range" min="0" max="600" step="10" value={currentVolume} disabled={boostUnavailable&&currentVolume===100} aria-label="Tab volume" aria-valuetext={currentVolume+' percent'}
      on:input={(e)=>{if(spotMenu)volumeDraft=e.currentTarget.valueAsNumber;}}
      on:change={(e)=>{if(spotMenu)void commitVolume(spotMenu.id,e.currentTarget.valueAsNumber);}}/>
    {#if boostUnavailable}<p class="volume-note">Volume boost isn't available for this media.</p>
    {:else if volumeStatus&&volumeStatus.blocked>0}<p class="volume-note">Some media can't be boosted (cross-origin without CORS) and keeps its own volume.</p>{/if}
  </div>
  {/if}
  <button disabled={!split?.includes(spotMenu.id)&&(spotMenu.id===current||!active.url||!!active.sleeping)} on:click={()=>{if(spotMenu){const id=spotMenu.id;closeTabMenu();applySplit(id);}}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><rect x="4" y="5" width="16" height="14" rx="2"/><path d="M12 5v14"/></svg>{split?.includes(spotMenu.id)?'Exit split view':'Open beside current tab'}</button>
  <button on:click={()=>{if(spotMenu){const id=spotMenu.id;closeTabMenu();if(tabs.find(t=>t.id===id)?.sleeping)wakeTab(id);else sleepTab(id);}}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path data-icon-fill="" d="M19.7 15.8a8.2 8.2 0 0 1-11.5-11A8.3 8.3 0 1 0 19.7 15.8Z"/></svg>{tabs.find(t=>t.id===spotMenu?.id)?.sleeping?'Wake tab':'Sleep tab'}</button>

  <button on:click={()=>{if(spotMenu){const id=spotMenu.id;closeTabMenu();void copyCleanLink(id);}}}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><rect data-icon-fill="" x="8" y="8" width="11" height="11" rx="2"/><path d="M15 5H7a2 2 0 0 0-2 2v8"/></svg>Copy clean link</button>
  {#if spotMenu.id===current}<button disabled={capturePending} title="Scan QR code (Ctrl+Shift+Y)" on:click={scanQr}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 4H4v5m11-5h5v5M4 15v5h5m11-5v5h-5"/><rect x="8" y="8" width="3" height="3" rx=".7" data-icon-fill=""/><path d="M15 8h1v3m-8 4h3v1m4-2v2h1"/></svg>Scan QR code</button>{/if}
  {#if native&&spotMenu.id===current}
  <div class="zoom-controls" role="group" aria-label="Page zoom"><span>Zoom</span><button type="button" aria-label="Zoom out" title="Zoom out (Ctrl+-)" on:click={()=>pageZoom(-1)}>−</button><button type="button" aria-label="Reset zoom" title="Reset zoom (Ctrl+0)" on:click={()=>pageZoom(0)}>{zoomFor(active.url)}%</button><button type="button" aria-label="Zoom in" title="Zoom in (Ctrl++)" on:click={()=>pageZoom(1)}>+</button></div>
  {/if}

</div>
{/if}

{#if chromeMenu}
<div class="tab-menu chrome-context-menu" class:menu-exit={chromeMenuClosing} role="menu" aria-label="Context menu" tabindex="-1" bind:this={chromeMenuEl} style:left={chromeMenu.x+'px'} style:top={chromeMenu.y+'px'}>
  {@render menuGlass()}
  <button disabled={!active.url||!!panel} on:click={()=>{closeChromeMenu();void nav('page_back');}}>Back<span class="menu-shortcut">Alt+Left arrow</span></button>
  <button disabled={!active.url||!!panel} on:click={()=>{closeChromeMenu();void nav('page_forward');}}>Forward<span class="menu-shortcut">Alt+Right arrow</span></button>
  <button disabled={!active.url||!!panel} on:click={()=>{closeChromeMenu();void nav('page_reload');}}>Refresh<span class="menu-shortcut">Ctrl+R</span></button>
  {#if chromeMenu.link&&valid(chromeMenu.link)}
  <button on:click={()=>{const url=chromeMenu?.link||'';closeChromeMenu();if(linkTarget==='same')go(url);else{newTab();go(url);}}}>Open link in new tab</button>
  <button on:click={()=>{const url=chromeMenu?.link||'';closeChromeMenu();void chromeCopyText(url);}}>Copy link address</button>
  {/if}
  {#if chromeMenu.image}
  <button on:click={()=>{const url=chromeMenu?.image||'';closeChromeMenu();if(valid(url)){if(linkTarget==='same')go(url);else{newTab();go(url);}}}}>Open image in new tab</button>
  <button on:click={()=>{const url=chromeMenu?.image||'';closeChromeMenu();void chromeCopyText(url);}}>Copy image address</button>
  {/if}
  {#if chromeMenu.editable}
  <button disabled={!chromeMenu.hasFieldSelection} on:click={()=>chromeFieldCommand('cut')}>Cut</button>
  <button disabled={!chromeMenu.hasFieldSelection} on:click={()=>chromeFieldCommand('copy')}>Copy</button>
  <button on:click={()=>void chromePaste()}>Paste</button>
  <button on:click={()=>chromeFieldCommand('selectAll')}>Select all</button>
  {:else if chromeMenu.selection}
  <button on:click={()=>{const text=chromeMenu?.selection||'';closeChromeMenu();void chromeCopyText(text);}}>Copy</button>
  {/if}
  <button disabled={!active.url||active.sleeping} on:click={()=>{closeChromeMenu();void invoke('page_print').catch(report);}}>Print…<span class="menu-shortcut">Ctrl+P</span></button>
</div>
{/if}

  <main bind:this={surface} class:website={!!active.url&&panel!=='welcome'} class:onboarding={panel==='welcome'}>
  {#if panel==='welcome'}
    <Setup bind:layout bind:engine bind:background bind:showNewTabGreeting bind:rememberHistory
      {searchLabel} {wallpaper} {blurBackground} {finish}
      openImport={()=>{settingsSection='Shortcuts';openPanel('settings');}} />
  {:else if !active.url}
    <section inert={panel==='unpin'} class="home scene" class:christmas={theme==='christmas'} class:fogline={background==='wallpaper'||background==='custom'&&!wallpaper} class:plain={background==='plain'} class:blurred={blurBackground&&background!=='plain'}>
      <div class="scene-background" aria-hidden="true"><div class="scene-wallpaper">{#if theme==='christmas'}<img class="christmas-wallpaper" src={christmasBackground} alt=""/>{:else if background==='custom'&&wallpaper}<img src={wallpaper} alt=""/>{/if}</div></div>
      {#if native&&glyphLayout!=='off'}
        <GlyphPlayer layout={glyphLayout} tabIds={tabs.filter(tab=>tab.url&&!tab.sleeping).map(tab=>tab.id)} {reduceMotion}/>
      {/if}
      {#if toolbar==='minimal'}
      <div class="wallpaper-actions" role="group" aria-label="New tab controls">
        {@render profileButton()}
        {@render wallpaperSettings()}
        {@render downloadsButton()}
      </div>
      {:else}
        {@render wallpaperSettings()}
      {/if}
      <div class="home-inner">
        {#if glassImage}
          {#key glassImage}<GlassLens src={glassImage} dim={theme!=='christmas'}/>{/key}
        {/if}
        {#key showNewTabGreeting}<NewTabGreeting enabled={showNewTabGreeting} />{/key}
        <div class="search-box home-box" style:--list-height={homeListHeight+'px'}>
          <form class="home-search" class:joined={suggestState.home.open} on:submit|preventDefault={()=>go(query)}>
            <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><circle data-icon-fill="" cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/></svg>
            <input aria-label="Search or go to a site" autocomplete="off" spellcheck="false" aria-autocomplete="list" aria-expanded={suggestState.home.open} aria-controls="home-suggest-list" bind:value={query} placeholder={'Search '+searchLabel+' or enter a URL'} on:input={(e)=>scheduleSuggestions('home',e.currentTarget.value)} on:keydown={(e)=>suggestKeys('home',e)} on:blur={()=>closeSuggest('home')}/>
            <button class:show-go={query.trim().length>0} title="Search" aria-label="Search"><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg></button>
          </form>
          {#if suggestState.home.open}
            <div class="suggest" id="home-suggest-list" role="listbox" aria-label="Suggestions" bind:this={homeSuggestEl} bind:offsetHeight={homeListHeight}>
              {#each suggestState.home.items as item,i}
                <button type="button" class="suggest-item" class:selected={suggestState.home.index===i} role="option" aria-selected={suggestState.home.index===i} title={item.text} on:pointerdown|preventDefault={()=>openSuggestion(item)} on:mouseenter={()=>setSuggest('home',{index:i})}>
                  <span class="suggest-icon">{#if item.kind==='local'}<SiteIcon url={item.url??''} icon={item.icon||pageIcons.get(siteKey(item.url??''))}/>{:else}{@render searchGlyph()}{/if}</span>
                  <span class="suggest-text">{@render suggestLabel('home',item)}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
        {#key current}
          <ShortcutDrop {reduceMotion}>
            <div class="quick-grid" aria-label="Pinned sites">
              {#each pins as pin (pin.url)}
                <div class="pin" role="group" on:pointerenter={(e)=>revealPinRemoval(e,pin.url)} on:pointerleave={hidePinRemoval}>
                  <button class="pin-main" title={(pin.folder?.join(' / ')||'')+' '+pin.url} on:click={()=>go(pin.url)}>
                    <b><SiteIcon url={pin.url} icon={pin.icon||pageIcons.get(siteKey(pin.url))||pin.defaultIcon} lookup/></b>
                    <span>{pin.title}</span>
                  </button>
                  <button type="button" class="remove-pin" class:revealed={revealedPin===pin.url}
                    title="Remove shortcut" aria-label={'Remove '+pin.title+' shortcut'} on:click={(e)=>askToRemove(pin,e.currentTarget)}>
                    <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path data-icon-outline-only d="M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13M10 10v6m4-6v6"/><path data-icon-filled-only fill-rule="evenodd" d="M10 3a2 2 0 0 0-2 2v1H5a1 1 0 0 0 0 2h1l1 11a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-11h1a1 1 0 0 0 0-2h-3V5a2 2 0 0 0-2-2zm0 2h4v1h-4zm1 6a1 1 0 1 0-2 0v5a1 1 0 1 0 2 0zm4 0a1 1 0 1 0-2 0v5a1 1 0 1 0 2 0z"/></svg>
                  </button>
                </div>
              {/each}
              <button class="quick-add" bind:this={addPinButton} aria-label="Pin a site" title="Pin a site" on:click={()=>openPanel('pin')}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg></button>
            </div>
          </ShortcutDrop>
        {/key}
      </div>
    </section>
  {:else if active.sleeping}
    <section class="sleep-empty"><h1>Tab asleep</h1><button class="text-button" on:click={()=>wakeTab(current)}>Wake tab</button></section>
  {:else if crashedTabs.has(current)}
    <section class="sleep-empty crash-empty" bind:this={crashSheet}><h1>This tab crashed</h1><p>The page stopped responding. Other tabs are unaffected.</p><button class="text-button" on:click={()=>reloadCrashed(current)}>Reload</button></section>
  {:else if certError&&certError.tabId===current}
    <section class="sleep-empty crash-empty" bind:this={certEl}><h1>Your connection is not private</h1><p>Drift couldn't verify the certificate for {certError.host}. The site's identity can't be trusted. Visiting anyway will remember this choice for this site in this profile.</p><div class="crash-actions"><button type="button" class="text-button" on:click={()=>{certError=null;void nav('page_back');}}>Go back</button><button type="button" class="text-button" on:click={()=>{const id=certError?.tabId??current;certError=null;if(native)void invoke('page_cert_proceed',{tabId:id}).catch(report);}}>Visit anyway</button></div></section>
  {:else if !native}
    <section class="sheet"><h1>{active.title}</h1><p>Web pages open in the installed Windows app.</p><button class="text-button" on:click={home}>Return to new tab</button></section>
  {/if}
{#if split&&active.url}
<button class="split-divider" style:left={(splitRatio*100)+'%'} aria-label="Resize split view; use left and right arrows" on:pointerdown={resizeSplit} on:pointermove={resizeSplit} on:keydown={resizeByKey}></button>
{/if}
  {#if findOpen}
  <div class="find-bar" role="search" aria-label="Find in page">
    <input bind:this={findInput} value={findText} placeholder="Find in page" aria-label="Find in page" on:input={(e)=>{findText=e.currentTarget.value;scheduleFind();}} on:keydown={(e)=>{if(e.key==='Enter'){e.preventDefault();findStep(e.shiftKey?'previous':'next');}else if(e.key==='Escape'){e.preventDefault();closeFind();}}} />
    <span class="find-count" role="status">{findText.trim()?(findCount.total?`${findCount.current}/${findCount.total}`:'0/0'):''}</span>
    <button type="button" aria-label="Previous match" title="Previous match (Shift+Enter)" on:click={()=>findStep('previous')}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="m15 18-6-6 6-6"/></svg></button>
    <button type="button" aria-label="Next match" title="Next match (Enter)" on:click={()=>findStep('next')}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 18 6-6-6-6"/></svg></button>
    <button type="button" aria-label="Close find" title="Close (Esc)" on:click={closeFind}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12"/></svg></button>
  </div>
  {/if}
  {#if panel==='settings'||sheetClosing==='settings'}
<div class="main-overlay settings-overlay" class:over-site={!!active.url}><div class="settings-sheet" class:sheet-exit={sheetClosing==='settings'&&panel!=='settings'} use:observeSheet bind:this={settingsSheet} tabindex="-1">
    <Preferences bind:section={settingsSection} bind:layout bind:background bind:blurBackground bind:liquidGlass bind:backgroundTint bind:showNewTabGreeting bind:glyphLayout bind:wallpaper bind:profileName bind:avatar bind:banner bind:engine bind:density bind:toolbar bind:iconStyle bind:showHome bind:closeButtons bind:reduceMotion bind:linkTarget bind:rememberHistory bind:searchSuggestions bind:sleepMinutes bind:theme extensionTabs={tabs.map((t,i)=>({id:t.id,url:t.url,title:t.title,active:t.id===current,index:i,muted:!!t.muted,sleeping:!!t.sleeping}))} {importPins} {updateImage} {historyEntries} {clearHistory} {deleteHistoryEntry} {openHistoryEntry} {pageIcons} pinCount={pins.length} dismiss={()=>ready?dismiss():openPanel('welcome')}/>
  </div></div>
{:else if panel==='pin'}
<div class="main-overlay shortcut-overlay" role="presentation" on:click={(e)=>{if(e.target===e.currentTarget)dismiss();}}>
    <section class="sheet shortcut-sheet add-shortcut-sheet">
      <header class="sheet-head"><button class="icon-button" on:click={dismiss} aria-label="Back"><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="m14 6-6 6 6 6"/></svg></button><h1>Add shortcut</h1></header>

      <form class="shortcut-form" on:submit|preventDefault={addPin}>
        <div class="shortcut-preview">
          <span class="shortcut-icon">{#if pinIcon}<img src={pinIcon} alt=""/>{:else if pinHost}<SiteIcon url={pinAddress} icon={(pinDetails?.url===pinAddress&&pinDetails.metadata.icon)||pageIcons.get(siteKey(pinAddress))} lookup={!native||pinDetails?.url===pinAddress}/>{:else}<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><ellipse cx="12" cy="12" rx="4" ry="9"/></svg>{/if}</span>
          <div class="shortcut-text"><strong>{pinTitle.trim()||pinSuggestion||'Shortcut preview'}</strong><span>{pinHost||'Enter a website address'}</span></div>
          <label class="select-icon"><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="2"/><circle data-icon-fill="" cx="8.5" cy="9.5" r="1.5"/><path d="m21 15-5-5L5 20"/></svg>Select icon<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" on:change={(e)=>updateImage(e,'shortcut')}/></label>
        </div>
        <label class="shortcut-field">Website address <input class="shortcut-input" bind:value={pinUrl} placeholder="example.com" required/></label>
        <label class="shortcut-field">Name (optional) <input class="shortcut-input" bind:value={pinTitle} maxlength="80" placeholder={pinSuggestion||'Use website name'}/></label>
        <button class="create-button" type="submit" disabled={pinSaving}>{pinSaving?'Creating…':'Create'}</button>
      </form>
    </section>
  </div>
{:else if panel==='unpin'&&pendingRemoval}
  <div class="main-overlay shortcut-overlay" role="presentation" on:click={(e)=>{if(e.target===e.currentTarget)finishRemoval(false);}}>
    <div class="sheet shortcut-sheet removal-sheet" role="alertdialog" tabindex="-1" aria-modal="true"
      aria-labelledby="remove-shortcut-title" aria-describedby="remove-shortcut-description" on:keydown={removalKeys}>
      <h1 id="remove-shortcut-title">Remove shortcut?</h1>
      <p id="remove-shortcut-description">“{pendingRemoval.title}” will be removed from your new tab page.</p>
      <div class="removal-actions">
        <button type="button" bind:this={cancelRemovalButton} on:click={()=>finishRemoval(false)}>Cancel</button>
        <button type="button" class="confirm-remove" bind:this={confirmRemovalButton} on:click={()=>finishRemoval(true)}>Remove</button>
      </div>
    </div>
  </div>
{:else if panel==='scan'}
<div class="main-overlay shortcut-overlay" on:click={(e)=>{if(e.target===e.currentTarget)dismiss();}} role="presentation">
  <section class="sheet shortcut-sheet qr-sheet" class:page-scan={!!scanSnapshot}
    style:left={scanSnapshot ? scanSnapshot.left+'px' : undefined}>
    {#if message}<p class="capture-message" role="status">{message}</p>{/if}
    <QrScanner snapshot={scanSnapshot?.image??null} page={scanSnapshot} onOpen={openScannedLink} onClose={dismiss}/>
  </section>
</div>
{/if}
  {#if message&&panel!=="scan"}<div class="notice" role="status">{message}<button class="text-button" aria-label="Dismiss message" on:click={()=>message=''}><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12"/></svg></button></div>{/if}
  </main>
  {#if panel==='downloads'||sheetClosing==='downloads'}
    <div class="downloads-sheet" class:sheet-exit={sheetClosing==='downloads'&&panel!=='downloads'} bind:this={downloadsSheet} use:observeSheet tabindex="-1" style:left={downloadPosition.x+'px'} style:top={downloadPosition.y+'px'} style:--available={(Math.max(90,window.innerHeight-downloadPosition.y-12))+'px'}>
      <Downloads entries={downloadEntries} onDismiss={dismiss}/>
    </div>
  {/if}
  {#if extPrompt}
  <section class="ext-prompt" role="alertdialog" aria-label="Open external app">
    <span class="ext-prompt-meta">
      <strong>Open {extPrompt.scheme} to continue?</strong>
      <small title={extPrompt.url}>{extPrompt.url}</small>
    </span>
    <span class="ext-prompt-actions">
      <button type="button" class="ext-ghost" on:click={()=>void respondExtProto('cancel')}>Cancel</button>
      <button type="button" class="ext-ghost" on:click={()=>void respondExtProto('always')}>Always allow this site</button>
      <button type="button" class="ext-primary" on:click={()=>void respondExtProto('open')}>Open</button>
    </span>
  </section>
  {/if}
  {#if releaseNotes}<ReleaseNotesDialog notes={releaseNotes} {reduceMotion} onDismiss={dismissReleaseNotes}/>{/if}
</div>
<style>
:global(*){box-sizing:border-box}
:global(html){color-scheme:dark;background:#111214;color:#e7e9ec;font:13px/1.45 'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif;-webkit-font-smoothing:antialiased}
.browser :global(input),.browser :global(textarea){user-select:text}
:global(body){margin:0;min-width:390px}
:global(button),:global(input),:global(select){font:inherit;color:inherit}
:global(button){cursor:pointer}
:global(button:disabled){cursor:default;opacity:.35}
:global(button:focus-visible),:global(input:focus-visible){outline:none;background-color:#444;color:#fff}
:global(::-webkit-scrollbar){width:10px;height:10px}
:global(::-webkit-scrollbar-thumb){background:#3a3d42;border:3px solid transparent;background-clip:content-box;border-radius:6px}
:global(::-webkit-scrollbar-track){background:transparent}
.browser{user-select:none;--bg:#15171a;--surface:#1c1e22;--surface-2:#25282d;--line:#30343a;--line-soft:#272a2f;--ink:#edf0f3;--muted:#a0a6ae;--accent:#fff;display:grid;grid-template-columns:200px minmax(0,1fr);grid-template-rows:44px minmax(0,1fr);height:100vh;height:100dvh;overflow:hidden;background:var(--bg)}
.browser.top{grid-template-columns:minmax(0,1fr);grid-template-rows:44px 38px minmax(0,1fr)}
.browser.compact{grid-template-rows:38px minmax(0,1fr)}
.browser.top.compact{grid-template-rows:38px 34px minmax(0,1fr)}
.chrome{grid-column:1/-1;display:flex;align-items:center;gap:8px;background:#1c1e22;border-bottom:1px solid #303238;padding:0 10px;z-index:2}
.chrome button,.tab-zone button,.text-button{background:none;border:0;border-radius:5px}
.chrome button:hover:not(:disabled){background:#25282c}
.rail-head button:hover,.new-top:hover{background:#25282c}
.icon{width:16px;height:16px;flex:none;fill:none;stroke:currentColor;stroke-width:1.6;stroke-linecap:round;stroke-linejoin:round}
.wordmark{display:grid;place-items:center;width:30px;height:30px;padding:0;color:var(--accent);flex:none}
.wordmark img{width:21px;height:18px}
.navigation{display:flex;gap:1px}
.navigation button,.address button{width:28px;height:28px;display:grid;place-items:center;color:#b2b6bd}
.navigation button:disabled{opacity:.3}
.address{display:flex;align-items:center;gap:7px;flex:1;min-width:0;height:30px;border:1px solid var(--line);border-radius:6px;padding:0 3px 0 9px;background:#141619;color:#9299a2;transition:border-color .12s,background-color .12s}
.address:focus-within{border-color:#4c5661;background:#17181b}
.address>svg{width:16px;height:16px;flex:none;opacity:.85}
.address input{border:0;background:none;outline:none;min-width:45px;flex:1;height:28px;color:var(--ink);font-size:12.5px;padding:0}
.address input::placeholder{color:#7d828a}
.address input:focus-visible{outline:none}
.address .pin-current{width:24px;height:24px;color:#9da2aa}
.address .pin-current:not(:disabled):hover{background:#25282c;color:#d7dae0}
.address .pin-current .icon{width:14px;height:14px}
.chrome .profile-button{width:26px;height:26px;border-radius:50%;display:grid;place-items:center;background:#25282d;border:1px solid #34373d;color:#cfd3d8;flex:none;overflow:hidden;font-size:11px;font-weight:600;padding:0}
.chrome .profile-button:hover{background:#2b2e34}
.profile-button img{width:100%;height:100%;min-width:0;min-height:0;object-fit:cover}
.tab-zone{display:flex;flex-direction:column;overflow:hidden;min-width:0;min-height:0;background:#191b1f;border-right:1px solid var(--line);padding:8px}
.rail-head{display:flex;justify-content:space-between;align-items:center;height:30px;color:#a1a7af;padding:0 1px 5px 8px;font-size:11.5px;font-weight:600}
.rail-head button,.new-top{width:24px;height:24px;padding:0;display:grid;place-items:center;color:#a7acb4}
.tabs{display:flex;flex-direction:column;gap:1px;min-height:0;min-width:0;overflow:auto}
.tab{position:relative;display:flex;align-items:center;min-width:0;border-radius:5px;height:32px;flex:none;color:#b6bac1;transition:color .1s}
.tab.active{background:#30343a;color:#f3f5f7}
.tab:hover:not(.active){background:#24272b}
.tab:hover:not(.active){color:#dfe2e5}
.tab-title{display:flex;flex:1;min-width:0;align-items:center;gap:7px;height:100%;text-align:left;padding:0 4px 0 8px;font-size:12.5px}
.tab-title>span:last-child{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.tab-muted{order:1;display:grid;place-items:center;flex:none;color:var(--muted);animation:drift-fade 140ms ease-out}
.tab-muted .icon{width:14px;height:14px}
.tab-icon{width:16px;height:16px;flex:none;display:grid;place-items:center;color:#aeb4bd;font-size:9.5px;font-weight:600;background:#2a2e34;border-radius:3px}
.tab-brand-icon{width:100%;height:100%;object-fit:contain;display:block}
.tab-icon:has(.tab-brand-icon){background:transparent}
.tab-icon .icon{width:12px;height:12px;stroke-width:1.5}
.close{width:22px;height:22px;display:grid;place-items:center;color:#a0a5ad;margin-right:3px;padding:0;opacity:0;pointer-events:none;transition:opacity .1s,color .1s}
.close .icon{width:12px;height:12px}
.tab:hover .close,.close:focus-visible,.browser.show-tab-close .tab .close{opacity:1;pointer-events:auto}
.close:hover{color:#f0f2f4}
.top .tab-zone{flex-direction:row;gap:4px;border-right:0;border-bottom:1px solid var(--line);padding:5px 6px;align-items:center;background:#191a1d}
.top .tabs{flex-direction:row;flex:0 1 auto}
.top .tab{width:clamp(112px,14vw,188px);height:28px}
.top .new-top{margin-top:0}
main{position:relative;min-height:0;min-width:0;overflow:auto;background:var(--bg)}
main.website{overflow:hidden}
main.onboarding{grid-column:1/-1;grid-row:2;z-index:1;margin-inline:8px;container-type:inline-size}
.text-button{display:inline-flex;align-items:center;gap:6px;color:#a8adb5;padding:5px 7px;font-size:12.5px;transition:color .12s}
.text-button:hover{color:#e6e8eb}
.text-button .icon{width:14px;height:14px}
.home{display:grid;align-items:start;justify-items:center;min-height:100%;padding:clamp(72px,17vh,160px) 28px 40px}
.home-inner{width:min(100%,520px)}
.home-search{display:flex;align-items:center;height:44px;background:#1b1d21;border:1px solid #454a52;border-radius:7px;padding:0 5px 0 13px;transition:border-color .12s,background-color .12s}
.home-search:focus-within{border-color:var(--accent)}
.home-search>svg{opacity:.6;flex:none}
.home-search input{min-width:0;flex:1;background:none;border:0;outline:none;height:42px;font-size:13px;padding:0 10px}
.home-search input::placeholder{color:#8f949c}
.home-search input:focus-visible{outline:none}
.home-search button{width:30px;height:30px;border:0;border-radius:5px;display:grid;place-items:center;background:transparent;color:#a7adb5;transition:background-color .12s,color .12s}
.home-search button:hover{background:#2a2d32;color:#e6e8eb}
.quick-grid{display:flex;flex-wrap:wrap;justify-content:center;gap:6px;margin-top:18px}
.pin{position:relative;display:flex;min-width:0;width:76px}
.quick-add{flex:0 0 76px}
.pin-main,.quick-add{display:flex;flex-direction:column;align-items:center;gap:6px;width:100%;min-width:0;padding:8px 4px;border:0;background:transparent;border-radius:5px;color:#d9dce1;font-size:11px}
.pin-main b{display:grid;place-items:center;width:42px;height:42px;border-radius:7px;background:#25282e;border:1px solid #33373d;color:#dfe3e8;font-size:15px;font-weight:600;transition:background-color .12s,border-color .12s;overflow:hidden}
.pin-main:hover b{background:#2c3036;border-color:#3d4249}
.pin-main span{max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.sheet{width:min(460px,calc(100% - 40px));margin:clamp(40px,10vh,92px) auto}
.sheet h1{font:600 22px/1.2 'Segoe UI Variable Display','Segoe UI',sans-serif;letter-spacing:-.015em;margin:0 0 18px}
.sheet p{color:var(--muted);margin:0 0 14px}
.shortcut-sheet{background:#1b1d20;border:1px solid var(--line);border-radius:9px;padding:24px;margin:clamp(34px,8vh,76px) auto}
.sheet-head{display:flex;align-items:center;gap:4px;margin:0 0 7px}
.sheet-head .icon-button{width:26px;height:26px;display:grid;place-items:center;color:#cfd3d8;margin-left:-6px;padding:0}
.sheet-head .icon-button:hover{color:#f0f2f4}
.sheet-head h1{font-size:17px;font-weight:600;letter-spacing:-.01em;margin:0}
.shortcut-form{display:flex;flex-direction:column;gap:10px}
.shortcut-preview{display:flex;align-items:center;gap:11px;background:#222428;border:1px solid #2c2f34;border-radius:7px;padding:10px 11px;margin-bottom:2px}
.shortcut-icon{width:38px;height:38px;flex:none;display:grid;place-items:center;border-radius:50%;background:#2b2f35;color:#e3e6ea;overflow:hidden}
.shortcut-icon img{width:100%;height:100%;object-fit:cover;display:block}
.shortcut-icon .icon{width:19px;height:19px}
.shortcut-text{display:grid;gap:1px;min-width:0;flex:1}
.shortcut-text strong{font-size:12.5px;font-weight:600;color:#eef0f2;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.shortcut-text span{font-size:11.5px;color:#8f949c;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.select-icon{position:relative;display:inline-flex;align-items:center;gap:6px;height:30px;padding:0 10px;border:1px solid #3a3e45;border-radius:6px;background:#26292e;color:#dfe2e6;font-size:12px;white-space:nowrap;cursor:pointer;transition:background-color .12s,border-color .12s}
.select-icon:hover{background:#2d3036;border-color:#454a52}
.select-icon .icon{width:14px;height:14px}
.select-icon input{position:absolute;inset:0;width:100%;opacity:0;cursor:pointer}

.shortcut-input{width:100%;height:38px;background:#232529;border:1px solid #2d3035;border-radius:7px;padding:0 12px;font-size:12.5px;color:#eef0f2}
.shortcut-input::placeholder{color:#8b9098}
.shortcut-input:focus{border-color:#4b5660;outline:none}
.create-button{width:100%;height:36px;margin-top:2px;border:1px solid #e9eaec;border-radius:7px;background:#ececee;color:#15171a;font-size:12.5px;font-weight:600;transition:background-color .12s}
.create-button:hover{background:#f6f6f7}
.notice{display:flex;align-items:center;justify-content:space-between;gap:12px;position:sticky;bottom:0;background:#22252a;border-top:1px solid #363a40;color:#e6e8eb;padding:6px 8px 6px 14px;font-size:12px;overflow-wrap:anywhere;z-index:3}
.notice .text-button{width:22px;height:22px;padding:0;justify-content:center;color:#aab0b8}
.notice .text-button:hover{color:#fff}
.home.scene{position:relative;isolation:isolate;background:#191b1e;color:#eef0f3;align-items:start}
.scene.plain{background:#131416}
.scene.fogline{background:var(--canvas)}
.scene.fogline .scene-wallpaper{background:url('./courtyard.png') center/cover no-repeat}
.scene-background{position:absolute;z-index:-1;inset:0;pointer-events:none;background:rgba(10,12,15,.28)}
.scene-background::after{content:"";position:absolute;inset:0;background:rgba(11,13,16,.28)}
.scene-background{overflow:hidden}
.scene-wallpaper{position:absolute;inset:0;transition:filter 200ms ease-out,transform 200ms ease-out}
.scene-wallpaper img{width:100%;height:100%;object-fit:cover;display:block}
.scene.blurred .scene-wallpaper{filter:blur(14px);transform:scale(1.09)}
.scene.plain .scene-background{display:none}
.scene .home-options{position:absolute;top:10px;right:10px;width:26px;height:26px;border:0;border-radius:5px;background:rgba(18,20,24,.62);color:#c8cdd4;opacity:.75;display:grid;place-items:center;transition:opacity .12s,background-color .12s}
.scene .home-options:hover{opacity:1;background:rgba(30,33,38,.9)}
.scene .home-options .icon{width:14px;height:14px}
.scene .home-search{background:rgba(20,22,26,.94);border-color:rgba(255,255,255,.15)}
.scene .home-search:focus-within{border-color:rgba(255,255,255,.34)}
.scene .home-search input::placeholder{color:#b1b7bf}
.scene .quick-grid{margin-top:20px}
.scene .pin-main,.scene .quick-add{color:#e4e7eb}
.scene .pin-main b{background:rgba(24,27,32,.82);border-color:rgba(255,255,255,.09);color:#eff2f5}
.scene .pin-main:hover b{background:rgba(39,43,50,.9);border-color:rgba(255,255,255,.16)}
@media(max-width:680px){.browser{grid-template-columns:160px minmax(0,1fr)}.chrome{gap:4px;padding:0 6px}.wordmark{width:28px}.navigation button{width:26px}.home{padding-left:18px;padding-right:18px}.sheet{width:calc(100% - 30px)}}
@media (prefers-reduced-motion:reduce){:global(*){transition:none!important;animation:none!important;scroll-behavior:auto}}
.browser.reduce-motion :global(*){transition:none!important;animation:none!important;scroll-behavior:auto}

/* Drift chrome: a single graphite frame around the active canvas. */
.browser{--frame:#202225;--canvas:#17191b;--control:#282b2f;--raised:#303338;--edge:#373a3f;--quiet:#aaafb6;--radius-control:8px;--radius-panel:13px;--bg:var(--canvas);--surface:var(--frame);--surface-2:var(--control);--line:var(--edge);--ink:#eff0f2;--muted:var(--quiet);grid-template-columns:178px minmax(0,1fr);grid-template-rows:50px minmax(0,1fr);background:var(--frame)}
.browser.top{grid-template-rows:50px 38px minmax(0,1fr)}
.browser.compact{grid-template-rows:42px minmax(0,1fr)}
.browser.top.compact{grid-template-rows:42px 34px minmax(0,1fr)}
.chrome{gap:9px;padding:0 12px 0 10px;background:var(--frame);border:0}
.chrome button,.tab-zone button,.text-button{border-radius:var(--radius-control)}
.chrome button:hover:not(:disabled),.rail-head button:hover,.new-top:hover{background:var(--raised)}
.chrome .wordmark{width:32px;color:var(--ink)}
.chrome .wordmark img{width:20px;height:17px}
.navigation{gap:2px}
.navigation button{width:30px;height:30px}
.address{height:33px;gap:8px;background:#17191b;border:1px solid transparent;border-radius:9px;padding-left:10px}
.address:focus-within{border-color:transparent;background:#222428}
.address input{font-size:13px}
.address input::placeholder{color:#a1a6ad}
.chrome .profile-button{border:0;background:var(--raised);width:28px;height:28px}
.chrome .profile-button:hover{background:#41454b}
.tab-zone,.top .tab-zone{background:var(--frame);border:0}
.tab-zone{padding:2px 8px 8px 9px}
.rail-head{height:34px;padding:0 2px 5px 8px;color:var(--quiet);font-size:12px}
.tabs{gap:3px}
.tab{height:34px;border-radius:8px;color:var(--quiet)}
.tab.active{background:var(--raised);color:var(--ink);box-shadow:none}
.tab:hover:not(.active){background:transparent;color:var(--ink)}
.tab-title{gap:8px;font-size:13px}
.tab-icon{border-radius:5px;background:#3a3d42;color:#d5d7db}
.tab:not(.active) .tab-icon{background:transparent}
.close:hover{background:#41444a}
.top .tab-zone{gap:6px;padding:0 10px 6px}
.top .tab{height:30px}
main{background:var(--canvas);margin:0 8px 8px 0;border-radius:var(--radius-panel)}
.top main{margin-left:8px}
.home.scene{padding:clamp(84px,23vh,199px) 22px 32px;background-color:var(--canvas)}
.scene-background{background:rgb(10 14 18 / .36)}
.scene-background::after{display:none}
.home-inner{width:min(100%,510px)}
.scene .home-search{height:46px;border-radius:12px;background:#202225;border-color:#3d4146;padding-left:15px}
.scene .home-search:focus-within{border-color:var(--accent)}
.scene .home-search button{border-radius:7px}
.scene .quick-grid{gap:7px;margin-top:17px}
.scene .pin-main b{width:40px;height:40px;border-radius:10px;background:#24272b;border-color:#43474b}
.scene .pin-main:hover b{background:#373a3f}
.scene .home-options{top:13px;right:13px;width:32px;height:32px;border-radius:8px;background:#24272b;color:var(--ink);opacity:1}
.scene .home-options:hover{background:#373a3f}
.scene .home-options .icon{width:17px;height:17px}
.create-button{height:34px;border:0;border-radius:8px;background:var(--accent);color:#14181b}
.create-button:hover{background:var(--accent);filter:brightness(1.06)}
.shortcut-sheet{max-width:390px;border-radius:14px;border:0;background:#222427;padding:22px 16px 16px}
.add-shortcut-sheet{padding-top:14px}
.add-shortcut-sheet .sheet-head{gap:5px;margin-bottom:9px}
.add-shortcut-sheet .sheet-head h1{font-size:17px;letter-spacing:-.01em}
.sheet-head h1{font-size:21px;letter-spacing:-.02em}
.sheet-head .icon-button{border:0;background:transparent;border-radius:8px}
.sheet-head .icon-button:hover{background:var(--raised)}
.shortcut-preview{border:0;border-radius:9px;background:var(--control)}
.shortcut-icon{border-radius:var(--radius-control);background:var(--raised)}
.shortcut-text span{color:var(--quiet)}
.shortcut-form label.shortcut-field{display:grid;gap:4px;color:var(--quiet);font-size:12px}
.shortcut-input{height:34px;border-radius:8px;background:#181a1c;border-color:var(--edge)}
.shortcut-input:focus{background:var(--raised)}
.select-icon{border-radius:7px;background:var(--raised);border-color:transparent}
.create-button{width:auto;min-width:88px;align-self:flex-end;padding:0 14px}
.notice{background:var(--control);border-color:var(--edge)}
@media(max-width:820px){.browser:not(.top){grid-template-columns:150px minmax(0,1fr)}}
.browser:has(>main.onboarding){grid-template-columns:minmax(0,1fr)}
.browser:has(>main.onboarding)>.tab-zone{display:none}

.navigation button{color:#bdc1c6}
.home-inner{width:min(100%,450px)}
.scene .home-search{height:42px;border-radius:10px;background:#191b1e;border:1px solid #46494e;padding:0 6px 0 13px}
.scene .home-search:focus-within{border-color:#878b90}
.scene .home-search>svg{opacity:.8;color:#c5c7ca}
.scene .home-search input{height:38px;padding:0 9px}
.scene .home-search button{width:27px;height:27px;color:#afb3b8;visibility:hidden;opacity:0;pointer-events:none;transition:opacity 150ms ease-out,visibility 150ms,background-color 120ms ease-out}
.scene .home-search:focus-within button,.scene .home-search button.show-go{visibility:visible;opacity:1;pointer-events:auto}
.scene .quick-grid{margin-top:19px;gap:5px}
.scene .pin,.scene .quick-add{width:70px;flex-basis:70px}
.scene .pin-main,.scene .quick-add{gap:5px;padding-top:7px;padding-bottom:7px;font-weight:500}
.scene .pin-main b{width:38px;height:38px;border-radius:9px}
.scene .pin-main b{background:#292b2e;border-color:#42454a;color:#f1f2f3;font-weight:500}
.scene .pin-main:hover b{background:#35383c;border-color:#696c71}

/* In-window sheets leave the active website alive and visible. */
.main-overlay{position:absolute;z-index:4;inset:0;display:grid;place-items:center;pointer-events:none}
.shortcut-overlay{background:rgb(11 13 15 / .50);pointer-events:auto}
.shortcut-overlay .shortcut-sheet{pointer-events:auto;margin:0;max-height:calc(100% - 26px);overflow:auto;box-shadow:0 12px 34px rgb(0 0 0 / .32)}
main>.notice{z-index:5}


.browser{--drift-ease:cubic-bezier(.2,.8,.2,1)}
.settings-overlay{justify-items:center;align-items:center}
.settings-sheet,main.website .settings-sheet{
 width:min(688px,calc(100% - 30px));height:min(524px,calc(100% - 28px));
 pointer-events:auto;container-type:inline-size;
 border:0;border-radius:14px;box-shadow:0 15px 44px rgb(0 0 0/.30);
 overflow:hidden;animation:drift-panel-in 210ms var(--drift-ease) both
}
main.website .settings-sheet{box-shadow:none;animation:drift-panel-cover 180ms var(--drift-ease) both}
.settings-overlay:not(.over-site){background:rgb(10 12 14/.36);animation:drift-fade 180ms ease-out both}
.shortcut-overlay .shortcut-sheet{animation:drift-panel-in 220ms var(--drift-ease) both}
.tab{border-radius:9px;transition:background-color 155ms var(--drift-ease),color 130ms ease-out;animation:drift-tab-in 175ms var(--drift-ease) both}
.tab.active{background:#34373c}
.tab.active .tab-icon{background:transparent;color:var(--accent)}
.chrome button,.rail-head button,.new-top{transition:background-color 130ms ease-out,color 130ms ease-out,transform 150ms var(--drift-ease)}
.chrome button:not(:disabled):active,.new-top:active,.rail-head button:active{transform:scale(.94)}
.home-inner{animation:drift-reveal 200ms var(--drift-ease) both}
.scene .pin-main b{transition:background-color 140ms ease-out,border-color 140ms ease-out,transform 160ms var(--drift-ease)}
.scene .pin-main:active b{transform:scale(.93)}
.notice{animation:drift-reveal 170ms var(--drift-ease) both}
@keyframes drift-panel-in{from{opacity:.38;transform:translateY(7px) scale(.985)}to{opacity:1;transform:none}}
@keyframes drift-panel-cover{from{opacity:.61}to{opacity:1}}
@keyframes drift-fade{from{opacity:0}to{opacity:1}}
@keyframes drift-tab-in{from{opacity:.45;transform:translateY(3px)}to{opacity:1;transform:none}}
@keyframes drift-reveal{from{opacity:.65;transform:translateY(3px)}to{opacity:1;transform:none}}


/* Minimal toolbar: live navigation lives with the tabs; the address field is on demand. */
.browser.minimal:not(.address-open){grid-template-rows:minmax(0,1fr)}
.browser.minimal.top:not(.address-open){grid-template-rows:38px minmax(0,1fr)}
.browser.minimal.top.compact:not(.address-open){grid-template-rows:34px minmax(0,1fr)}
.browser.minimal .chrome{animation:drift-reveal 165ms var(--drift-ease) both}
.browser.minimal:not(.top) main,.browser.minimal:not(.top) .tab-zone{margin-top:8px}
.browser.minimal:not(.top).address-open main,.browser.minimal:not(.top).address-open .tab-zone{margin-top:0}
.compact-actions{display:flex;align-items:center;gap:2px;flex:none}
.compact-actions .navigation button,.compact-address{height:28px;width:27px;display:grid;place-items:center;padding:0;color:var(--quiet)}
.compact-actions button:hover:not(:disabled){background:var(--raised)}
.tab-zone .tab-home{display:grid;place-items:center;flex:none;width:27px;height:28px;padding:0;color:var(--quiet)}
.tab-zone .tab-home:hover{background:var(--raised);color:var(--ink)}
.tab-zone .tab-home:focus-visible{background:#454e59;color:#fff}
.rail-head:has(.tab-home){gap:6px;padding-left:0}
.rail-head:has(.tab-home) > span{flex:1}
.browser.minimal .rail-head{gap:4px;padding-left:6px;margin:3px 0 1px}
.browser.minimal .rail-head span:not(.mini-profile-label){flex:1}
.tab-zone .profile-button{width:26px;height:26px;flex:none;border-radius:50%;display:grid;place-items:center;background:var(--raised);color:var(--ink);padding:0;overflow:hidden;font-size:11px;font-weight:600}
.tab-zone .profile-button:hover{background:#41454b}
.browser.minimal.top:not(.address-open) .tab-zone{padding-top:1px}
.browser.minimal.top .tab-zone .profile-button{margin-left:auto}

/* Keep the new-tab controls centered inside the inset wallpaper. */
main:has(.home.scene){margin-right:8px;margin-bottom:8px;border-radius:var(--radius-panel)}
.tab.active{box-shadow:none}
.home.scene{align-content:center;align-items:center;padding:28px 20px 46px}
.home-inner{width:min(100%,410px)}
.scene .home-search{
 height:43px;border:0;border-radius:14px;
 background:#212327;padding:0 7px 0 14px;
}
.scene .home-search:focus-within{background:#2b2e32;box-shadow:none}
.scene .home-search input{height:39px;font-size:13px}
.scene .home-search input::placeholder{color:#c3c5c8}
.scene .quick-grid{gap:6px;margin-top:15px}
.scene .pin,.scene .quick-add{width:auto;flex-basis:auto}
.scene .pin{max-width:158px;border-radius:8px;background:#222428}
.scene .pin-main,.scene .quick-add{
 flex-direction:row;align-items:center;justify-content:flex-start;gap:7px;
 height:33px;padding:0 9px;border-radius:8px;font-size:12px;color:#eceef0
}
.scene .quick-add{background:#222428}
.scene .pin-main:hover,.scene .quick-add:hover{background:#313438}
.scene .pin-main b{
 width:20px;height:20px;border:0;border-radius:5px;background:#393c41;
 color:#f1f2f3;font-size:11px;flex:none
}
.scene .pin-main:hover b{background:#393c41}

.browser{padding-block-start:7px}
.browser.minimal.top:not(.address-open){padding-block-start:2px}
.wordmark img{object-fit:contain;aspect-ratio:1;height:auto;display:block}

.profile-actions{display:flex;align-items:center;gap:5px;flex:none}
.browser.minimal.top .tab-zone .profile-actions{margin-left:auto}
.downloads-button{width:28px;height:28px;display:grid;place-items:center;padding:0;border:0;background:transparent;border-radius:7px;color:var(--quiet);flex:none}
.downloads-button:hover,.downloads-button[aria-expanded=true]{background:var(--raised);color:var(--ink)}
.downloads-sheet{position:fixed;z-index:13;width:min(324px,calc(100vw - 24px));max-height:var(--available,70vh);background:var(--frame);color:var(--ink);border:1px solid var(--edge);border-radius:13px;overflow:auto}
.downloads-sheet:focus,.settings-sheet:focus,.tab-menu:focus{outline:none}
.downloads-button:focus,.tab-menu button:focus,.split-divider:focus{outline:none}
.downloads-button:focus-visible{background:#454e59;color:#fff}
.split-divider:focus-visible::after{background:#aab0b7}
.tab.sleeping .tab-title{color:var(--quiet)}
.sleep-empty{height:100%;display:grid;align-content:center;justify-items:center;gap:8px}
.sleep-empty h1{font-size:17px;margin:0;font-weight:600}
.split-divider{position:absolute;top:0;bottom:0;width:16px;transform:translateX(-50%);z-index:3;cursor:col-resize;touch-action:none;border:0;background:var(--canvas);padding:0;display:grid;place-items:center}
.split-divider::after{content:'';display:block;height:32px;width:3px;border-radius:2px;background:var(--raised)}
.split-divider:hover::after,.split-divider:focus-visible::after{background:var(--quiet)}
.tab-menu{position:fixed;z-index:12;width:220px;max-height:calc(100dvh - 16px);overflow:auto;display:grid;gap:2px;padding:6px;border-radius:10px;background:var(--frame);border:1px solid var(--edge)}
.tab-menu button{appearance:none;display:flex;align-items:center;gap:9px;text-align:left;width:100%;min-height:35px;padding:7px 10px;border:0;border-radius:6px;outline:none;box-shadow:none;background:transparent;color:var(--ink);font-size:12px}
.tab-menu button .icon{width:15px;height:15px;flex:none;color:var(--quiet)}
.tab-menu button:not(:disabled):hover{background:var(--raised)}
.tab-menu button:focus-visible{background:#41454a;color:#fff;outline:none;box-shadow:none}
@media(forced-colors:active){.tab-menu button:focus-visible{forced-color-adjust:none;background:Highlight;color:HighlightText}}
.tab-menu button:disabled{opacity:.5}

/* Windows caption controls share the existing browser chrome. */
.caption-buttons{display:flex;align-items:center;gap:2px;flex:none}
.caption-buttons button,.side-caption .caption-buttons button{appearance:none;width:35px;height:28px;display:grid;place-items:center;padding:0;border:0;border-radius:6px;color:var(--quiet);background:transparent}
.caption-buttons button svg{width:14px;height:14px;fill:none;stroke:currentColor;stroke-width:1.2;stroke-linecap:round;stroke-linejoin:round;pointer-events:none}
.caption-buttons button:hover,.side-caption .caption-buttons button:hover{background:var(--raised);color:var(--ink)}
.caption-buttons .caption-close:hover,.side-caption .caption-close:hover{background:#a62e39;color:#fff}
.caption-buttons button:focus-visible{background:#454e59;color:#fff}
.caption-drag{min-width:24px;align-self:stretch;flex:none;user-select:none}
.browser.minimal.top .tab-zone .profile-actions{margin-left:0}
.browser:not(.native-frame).minimal.top .tab-zone .profile-actions,.browser.minimal.top.address-open .tab-zone .profile-actions{margin-left:auto}
.browser.minimal.top .tab-zone .caption-drag,.side-caption .caption-drag{flex:1}
.side-caption{position:absolute;z-index:2;top:7px;left:178px;right:10px;height:31px;display:flex;align-items:center}
.browser.native-frame.minimal:not(.top):not(.address-open) main:not(.onboarding){margin-top:31px}
.wallpaper-actions{position:absolute;inset:13px 13px auto auto;z-index:1;display:grid;gap:6px}
.wallpaper-actions button,.scene .wallpaper-actions .home-options{position:static;width:32px;height:32px;display:grid;place-items:center;padding:0;border:0;border-radius:8px;background:#24272b;color:var(--ink)}
.wallpaper-actions .profile-button{border-radius:50%}
.scene .wallpaper-actions .home-options:hover,.wallpaper-actions button:hover{background:#373a3f}
.wallpaper-actions .profile-button,.side-caption .profile-button{border-radius:50%;display:grid;place-items:center;overflow:hidden;font-size:11px;font-weight:600}
.wallpaper-actions button:hover,.wallpaper-actions .downloads-button[aria-expanded=true]{background:#35383d;color:#fff}
.side-caption .profile-actions{margin-right:9px}
.side-caption .profile-button{width:26px;height:26px;padding:0;margin-bottom:4px;border:0;background:var(--raised);color:var(--ink)}
.side-caption .profile-button:hover{background:#41454b}
/* Shared chrome finishes. Geometry and native hit areas stay unchanged. */
.browser{
 --control:#282a2e;--raised:#34373b;--edge:#3a3d42;
 --hover:#292c30;--panel:#222427;--ui-motion:130ms ease-out;
 --drift-hover:130ms;--drift-panel:210ms;--drift-exit:150ms;
 --drift-ease-out:cubic-bezier(.2,.8,.2,1);--drift-ease-in:cubic-bezier(.5,0,.8,.35);
}
.chrome{gap:8px}
.navigation{gap:1px}
.navigation .icon,.compact-address .icon,.tab-home .icon{width:20px;height:20px}
/* Balance the larger circular glyphs within the same toolbar icon box. */
.navigation .reload-icon,.compact-address .icon{padding:1px}
.compact-actions .navigation button:disabled{opacity:.5}
@media(max-width:820px){
 .browser.minimal:not(.top) .compact-actions :is(.navigation button,.compact-address,.tab-home){width:25px}
}
.address{gap:7px;border-radius:8px;padding-inline-start:10px}
.address:hover:not(:focus-within){background:#1c1e21}
.address:has(input:focus-visible){background:#25282c}
.address input,.scene .home-search input{caret-color:var(--accent)}
.compact-toolbar {position:relative;flex:none;min-width:0}
.compact-toolbar.crossfade .compact-actions {transition:opacity 150ms ease-out}
.inline-address:not(.top) .compact-toolbar .compact-actions {opacity:0;pointer-events:none}
.inline-address-slot {
 display:flex;align-items:center;min-width:0;overflow:hidden;opacity:0;pointer-events:none;
 transition:opacity 150ms ease-out
}
.inline-address-slot.shown {opacity:1;pointer-events:auto}
.inline-address-slot .address {height:28px;min-width:0;gap:5px;padding-inline-start:7px}
.inline-address-slot .address input {min-width:0;height:100%}
.top .inline-address-slot {
 flex:0 1 0px;margin-inline-end:-6px;
 transition:flex-basis 190ms var(--drift-ease),margin-inline-end 190ms var(--drift-ease),opacity 150ms ease-out
}
.top .inline-address-slot.shown {flex-basis:clamp(145px,24vw,330px);margin-inline-end:0}
.compact-toolbar .inline-address-slot {position:absolute;inset:0}
.tab{height:32px;border-radius:7px;animation:drift-tab-in 170ms var(--drift-ease-out) both}
.top .tabs{flex:0 1 auto;min-width:0;overflow-x:auto;overflow-y:hidden;scrollbar-width:none}
.top .tabs::-webkit-scrollbar{display:none}
.top .tab{flex:0 1 auto;min-width:72px;width:clamp(112px,13.5vw,180px);height:28px}
.top .new-top{flex:none}
.tab.active{background:var(--raised);box-shadow:none}
.tab:hover:not(.active){background:var(--hover);color:var(--ink)}
.tab-title{gap:7px;padding-inline-start:8px;font-size:12.5px}
.tab.active .tab-title{font-weight:600}
.tab-title:focus-visible,.close:focus-visible{background:#454e59;color:#fff}
.tab-icon{width:15px;height:15px}
.close{margin-right:4px}
.chrome button:not(:disabled):active,.new-top:active,.rail-head button:active{transform:none}
.profile-actions{gap:5px}
.chrome .profile-button,.tab-zone .profile-button,.side-caption .profile-button{width:28px;height:28px;border:0;background:var(--control);color:var(--ink)}
.profile-actions .downloads-button{background:transparent;color:#c3c7cc}
.browser .profile-actions :is(.downloads-button,.profile-button):hover,.browser .profile-actions .downloads-button[aria-expanded=true]{background:var(--raised);color:var(--ink)}
.profile-actions .downloads-button .icon{width:20px;height:20px;display:block}
.scene-background{background:none}
.scene-background::after{display:block;background:rgb(10 14 18 / .28)}
.scene .home-search{height:44px;padding-inline:13px 7px;border-radius:12px;background:#222428;transition:background-color var(--ui-motion)}
.scene .home-search:hover{background:#27292d}
.scene .home-search:focus-within{background:#2d3034}
.scene .home-search input{height:100%;padding-inline:10px 5px;font-size:13.5px;letter-spacing:0}
.scene .home-search input::placeholder{color:#bdc2c8}
.scene .home-search>svg{width:20px;height:20px;opacity:1;color:#aeb5be}
.scene .quick-grid{
 --shortcut-height:36px;--shortcut-icon-size:21px;--shortcut-icon-inset:8px;
 gap:6px;margin-top:12px;align-items:center
}
.scene .pin{background:transparent}
.scene .pin-main,.scene .quick-add{height:var(--shortcut-height);border-radius:7px;gap:7px;background:#24262a;transition:background-color var(--ui-motion),color var(--ui-motion)}
.scene .pin-main{padding-inline:var(--shortcut-icon-inset) 11px;font-size:13px}
.scene .remove-pin{
 position:absolute;inset:50% auto auto var(--shortcut-icon-inset);transform:translateY(-50%);
 display:grid;place-items:center;width:var(--shortcut-icon-size);height:var(--shortcut-icon-size);padding:0;border:0;border-radius:4px;
 background:#593533;color:#ffe4df;opacity:0;pointer-events:none;
 transition:opacity 150ms ease-out,background-color 130ms ease-out
}
.scene .remove-pin.revealed,.scene .remove-pin:focus-visible{opacity:1;pointer-events:auto}
.scene .remove-pin:hover,.scene .remove-pin:focus-visible{background:#854945;color:#fff}
.scene .remove-pin .icon{width:16px;height:16px}
.scene .pin-main b{transition:opacity 150ms ease-out,background-color 130ms ease-out}
.scene .pin:has(.remove-pin:is(.revealed,:focus-visible)) .pin-main b{opacity:0}
.removal-sheet h1{font-size:19px;margin-bottom:8px}
.removal-sheet p{overflow-wrap:anywhere}
.removal-actions{display:flex;justify-content:flex-end;gap:7px}
.removal-actions button{min-height:32px;border:0;border-radius:6px;padding:0 12px;background:var(--raised)}
.removal-actions button:hover,.removal-actions button:focus-visible{background:#55575a}
.removal-actions .confirm-remove{background:#724340}
.removal-actions .confirm-remove:hover,.removal-actions .confirm-remove:focus-visible{background:#92544f}
.scene .pin-main:hover,.scene .quick-add:hover{background:#35383d}
.scene .pin-main b,.scene .pin-main:hover b{width:var(--shortcut-icon-size);height:var(--shortcut-icon-size);border-radius:4px;background:#393c41}
.scene .pin-main b:has(:global(img)),.shortcut-icon:has(:global(img)){background:transparent}
.scene .pin-main:active b{transform:none}
.scene .quick-add{display:grid;place-content:center;place-items:center;width:var(--shortcut-height);padding:0}
.scene .quick-add .icon{display:block;width:18px;height:18px}
.scene .home-options,.scene .wallpaper-actions button,.scene .wallpaper-actions .home-options{background:#272a2e;color:#dce0e4;transition:background-color var(--ui-motion),color var(--ui-motion)}
.scene .home-options:hover,.scene .wallpaper-actions button:hover,.scene .wallpaper-actions .downloads-button[aria-expanded=true]{background:#3b3e43;color:var(--ink)}
.scene .home-options .icon,.scene .wallpaper-actions .icon{width:16px;height:16px}
.settings-sheet,main.website .settings-sheet{box-shadow:none;border-radius:var(--radius-panel)}
.sheet-head h1{font-size:21px;letter-spacing:-.02em}
.downloads-sheet,.tab-menu{background:var(--panel);border:1px solid var(--edge)}
.shortcut-overlay .shortcut-sheet{background:var(--panel);border:0;box-shadow:none;border-radius:var(--radius-panel)}
.shortcut-preview{padding:5px 0;background:transparent;margin-bottom:2px}
.select-icon,.shortcut-input,.create-button{border:0;border-radius:var(--radius-control)}
.select-icon{background:var(--control)}
.select-icon:focus-within,.shortcut-input:focus-visible{background:#454e59;color:#fff}
.downloads-sheet,.tab-menu{border-radius:10px}
.tab-menu button{min-height:31px;transition:background-color var(--ui-motion),color var(--ui-motion)}
.split-divider::after{transition:background-color var(--ui-motion)}
@media(max-width:680px){.chrome{gap:4px;padding-inline:6px}.navigation button{width:26px}}
@media(forced-colors:active){.address:focus-within,.scene .home-search:focus-within,:global(button:focus-visible),:global(input:focus-visible){forced-color-adjust:none;background:Highlight;color:HighlightText}}

.shortcut-overlay .qr-sheet{max-width:690px;width:min(690px,calc(100% - 24px));padding:0;overscroll-behavior:contain;animation:drift-panel-cover 150ms ease-out both}
.shortcut-overlay .qr-sheet.page-scan{position:absolute;inset:0 0 0 auto;width:auto;max-width:none;max-height:none;overflow:hidden;border-radius:inherit;animation:none}
.capture-message{padding:10px 18px 0;margin:0;font-size:12px}
.volume-controls{display:grid;grid-template-columns:1fr auto;gap:2px 8px;align-items:center;margin:3px 2px 0;padding:7px 6px 5px;border-top:1px solid var(--edge);color:var(--muted);font-size:12px}
.volume-controls input{grid-column:1/-1;width:100%;min-width:0;height:22px;accent-color:var(--accent,#fff);cursor:pointer}
.volume-controls input:disabled{cursor:default}
.volume-value{font-variant-numeric:tabular-nums;color:var(--ink)}
.volume-note{grid-column:1/-1;margin:0;color:var(--muted);font-size:11.5px;line-height:1.4}
.zoom-controls{display:flex;align-items:center;gap:4px;margin:3px 2px 0;padding-top:5px;border-top:1px solid var(--edge);color:var(--muted);font-size:12px}
.zoom-controls span{margin-inline:6px auto}
.tab-menu .zoom-controls button{width:auto;min-width:27px;min-height:27px;padding:0 5px;justify-content:center;font-variant-numeric:tabular-nums}
.zoom-note{position:fixed;z-index:14;right:12px;bottom:12px;background:var(--panel);color:var(--ink);border:1px solid var(--edge);border-radius:7px;padding:6px 9px;font-size:12px;pointer-events:none;font-variant-numeric:tabular-nums;animation:drift-reveal 160ms var(--drift-ease-out) both}
.zoom-note.zoom-leaving{animation:drift-fade-out var(--drift-exit) var(--drift-ease-in) both}
.tab-menu{animation:drift-menu-in 140ms var(--drift-ease-out) both;transform-origin:top left}
.tab-menu.menu-exit{animation:drift-menu-out var(--drift-exit) var(--drift-ease-in) both;pointer-events:none}
.downloads-sheet{animation:drift-sheet-in 180ms var(--drift-ease-out) both;transform-origin:top right}
.sheet-exit{animation:drift-panel-out var(--drift-exit) var(--drift-ease-in) both!important;pointer-events:none!important}
.chrome button,.tab-zone button,.text-button,.downloads-button,.tab-title,.close,.icon-button,.pin-main,.quick-add,.caption-buttons button{transition:background-color var(--drift-hover) var(--drift-ease-out),color var(--drift-hover) var(--drift-ease-out),opacity var(--drift-hover) var(--drift-ease-out)}
@keyframes drift-menu-in{from{opacity:0;transform:translateY(-3px) scale(.97)}to{opacity:1;transform:none}}
@keyframes drift-menu-out{to{opacity:0;transform:translateY(-2px) scale(.98)}}
@keyframes drift-sheet-in{from{opacity:0;transform:translateY(-4px) scale(.98)}to{opacity:1;transform:none}}
@keyframes drift-panel-out{to{opacity:0;transform:translateY(4px) scale(.99)}}
@keyframes drift-fade-out{to{opacity:0;transform:translateY(2px)}}
.menu-shortcut{margin-left:auto;padding-left:18px;color:var(--muted);white-space:nowrap}
/* Context-menu items highlight on hover only, with no focus outline
   (opening the menu focuses its first enabled item). */
.chrome-context-menu button:focus-visible{background:transparent;outline:none}
.tab-loading{display:none;position:absolute;left:8px;right:8px;bottom:2px;height:2px;border-radius:2px;overflow:hidden}
.tab.loading .tab-loading{display:block}
.tab-loading::after{content:'';position:absolute;top:0;bottom:0;left:0;width:38%;border-radius:2px;background:var(--accent,#fff);animation:drift-tab-loading 1.15s ease-in-out infinite}
@keyframes drift-tab-loading{0%{transform:translateX(-110%)}100%{transform:translateX(272%)}}
.tab.pinned .tab-title>span:last-child{display:none}
.tab.pinned .close{display:none}
.tabs .tab[draggable=true]{cursor:grab}
.tab-search{margin:2px 0 6px;padding:6px;border-radius:10px;background:#222428;border:1px solid var(--edge)}
.tab-search input{width:100%;height:30px;border:0;border-radius:7px;background:#17191b;color:var(--ink);padding:0 9px;font-size:12.5px;outline:none}
.tab-search-list{display:grid;gap:1px;margin-top:6px;max-height:38vh;overflow:auto}
.tab-search-item{display:flex;align-items:center;gap:8px;width:100%;min-height:32px;padding:4px 8px;border:0;border-radius:7px;background:transparent;color:var(--ink);font-size:12px;text-align:left;cursor:pointer}
.tab-search-item:hover{background:var(--raised)}
.tab-search-item small{margin-left:auto;color:var(--quiet);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:38%}
.tab-search-title{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.find-bar{position:absolute;z-index:6;top:10px;right:10px;display:flex;align-items:center;gap:4px;padding:5px 6px 5px 10px;border-radius:10px;background:var(--panel);border:1px solid var(--edge);color:var(--ink);box-shadow:0 8px 24px rgb(0 0 0/.4);animation:drift-reveal 160ms var(--drift-ease-out) both}
.find-bar input{width:190px;height:28px;border:0;border-radius:6px;background:#17191b;color:var(--ink);padding:0 8px;font-size:12.5px;outline:none}
.find-bar button{display:grid;place-items:center;width:28px;height:28px;padding:0;border:0;border-radius:6px;background:transparent;color:var(--quiet);cursor:pointer}
.find-bar button:hover{background:var(--raised);color:var(--ink)}
.find-count{min-width:52px;text-align:center;color:var(--muted);font-size:11.5px;font-variant-numeric:tabular-nums}
.crash-empty{height:100%;display:grid;align-content:center;justify-items:center;gap:8px;text-align:center;padding:20px}
.crash-empty p{margin:0;color:var(--muted);font-size:12.5px;max-width:380px}
.crash-empty .text-button{background:var(--raised);border-radius:8px;padding:7px 14px;color:var(--ink)}
.crash-actions{display:flex;gap:8px}
.ext-prompt{position:fixed;z-index:14;right:12px;bottom:12px;width:min(360px,calc(100vw - 24px));display:flex;flex-direction:column;gap:9px;padding:12px;background:var(--panel);color:var(--ink);border:1px solid var(--edge);border-radius:13px;box-shadow:0 12px 32px rgb(0 0 0/.4);animation:drift-reveal 160ms var(--drift-ease-out) both}
.ext-prompt-meta{display:grid;gap:2px;min-width:0}
.ext-prompt-meta strong{font-size:12.5px}
.ext-prompt-meta small{color:var(--muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.ext-prompt-actions{display:flex;gap:6px;flex-wrap:wrap;justify-content:flex-end}
.ext-prompt-actions button{min-height:28px;padding:0 11px;border:0;border-radius:8px;font-size:12px;cursor:pointer}
.ext-ghost{background:var(--control);color:var(--ink)}
.ext-ghost:hover{background:var(--raised)}
.ext-primary{background:#ececee;color:#14181b;font-weight:600}
.ext-primary:hover{background:#fff}

/* Christmas 2026: swaps the new-tab wallpaper for a festive scene. */
.scene.christmas .scene-background{display:block;background:rgb(8 10 14 / .3)}
.scene.christmas .scene-background::after{display:none}
.scene.christmas .home-search:focus-within{border-color:#c5d9ea}

/* Chrome surfaces crossfade when the background tint changes. */
.browser,.chrome,.tab-zone,main{transition:background-color .35s ease}

/* Search suggestions: the dropdown joins the bottom of its search bar. */
.search-box{position:relative}
.address-box{flex:1;min-width:0}
.search-box>form{width:100%}
.address.joined,.home-search.joined{border-bottom-color:transparent;border-bottom-left-radius:0;border-bottom-right-radius:0}
.home-box{--suggest-bg:#1b1d21;--suggest-border:#454a52;--suggest-radius:7px}
.scene .home-box{--suggest-bg:#2d3034;--suggest-border:#454a52;--suggest-radius:12px}
.address-box{--suggest-bg:#222428;--suggest-border:#3d4146;--suggest-radius:8px}
.suggest{position:absolute;left:0;right:0;top:calc(100% - 1px);z-index:40;display:grid;gap:1px;padding:4px;background:var(--suggest-bg);border:0;border-radius:0 0 var(--suggest-radius) var(--suggest-radius);box-shadow:0 10px 28px rgb(0 0 0/.28);animation:suggest-in 120ms ease-out both}
@keyframes suggest-in{from{opacity:0}}
.suggest-item{display:flex;align-items:center;gap:10px;width:100%;min-height:30px;padding:4px 8px;border:0;border-radius:6px;background:transparent;color:var(--ink);font-size:12.5px;text-align:left;cursor:pointer;transition:background-color 120ms ease-out}
.suggest-item.selected{background:rgb(255 255 255/.09)}
.suggest-icon{display:grid;place-items:center;width:18px;height:18px;flex:none;color:#aeb3ba;overflow:hidden;font-size:10px;font-weight:650}
.suggest-icon img{width:100%;height:100%;object-fit:contain;display:block}
.suggest-icon .icon{width:15px;height:15px}
.suggest-text{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:#dfe3e8;font-weight:500}
.suggest-text .part-match{color:#8f96a0;font-weight:400}
.suggest-item.selected .suggest-text{color:#ffffff}

/* Shortcuts rest as squares; a held hover expands the pill to show the name,
   and leaving collapses it straight back (no delay on the way out). */
.scene .pin-main{gap:0;padding-inline:7.5px}
.scene .pin-main>span{min-width:0;max-width:0;opacity:0;margin-left:0;padding-right:0;overflow:hidden;transition:max-width 320ms ease-out,opacity 180ms ease-out,margin-left 320ms ease-out,padding-right 320ms ease-out}
.scene .pin:hover .pin-main>span{max-width:130px;opacity:1;margin-left:7px;padding-right:3.5px;transition:max-width 320ms ease-out 550ms,opacity 180ms ease-out 550ms,margin-left 320ms ease-out 550ms,padding-right 320ms ease-out 550ms}
.scene .pin:focus-within .pin-main>span{max-width:130px;opacity:1;margin-left:7px;padding-right:3.5px;transition:max-width 320ms ease-out,opacity 180ms ease-out,margin-left 320ms ease-out,padding-right 320ms ease-out}

.scene .quick-grid{margin:0 auto;gap:9px;position:relative}
.scene .quick-grid .pin-main,.scene .quick-grid .quick-add{border-radius:999px}

/* Keep the existing solid surfaces for high contrast and reduced transparency. */
@media (forced-colors:none) and (not (prefers-reduced-transparency:reduce)) and (not (prefers-contrast:more)){
  .browser.liquid-glass{
    --glass-edge:inset 0 1px 0 rgb(255 255 255/.29),inset 0 0 0 1px rgb(255 255 255/.12),inset 0 -2px 5px rgb(255 255 255/.05),0 6px 16px rgb(0 0 0/.16);
  }
  .liquid-glass .scene :is(.home-search,.quick-add,.pin-main){
    box-shadow:var(--glass-edge);
    color:#fff;
  }
  .liquid-glass .home-inner{position:relative;isolation:isolate}
  .liquid-glass .scene .home-inner :is(.home-search,.quick-add,.pin-main){
    border:0;
    background:rgb(22 26 32/.38);
    backdrop-filter:blur(6px) saturate(135%);
    text-shadow:0 1px 4px rgb(0 0 0/.65);
  }
  .liquid-glass .scene .home-inner :is(.home-search:not(.joined),.quick-add,.pin-main){border-radius:999px}
  .liquid-glass .scene .home-inner:where(:has(> :global(canvas.ready))) :is(.home-search:where(:not(.joined)),.quick-add,.pin-main){
    background:transparent;box-shadow:none;backdrop-filter:none;
  }
  .liquid-glass .scene .home-search input{color:white;text-shadow:inherit}
  .liquid-glass .scene .home-search input::placeholder{color:rgb(255 255 255/.94)}
  .liquid-glass .scene .home-search>svg,.liquid-glass .scene .home-search button,.liquid-glass .scene .quick-add .icon{
    color:white;filter:drop-shadow(0 1px 3px rgb(0 0 0/.55))
  }
  .liquid-glass .scene .home-inner :is(.pin-main,.quick-add):hover{background-color:rgb(255 255 255/.16)}
  .liquid-glass .scene .home-inner :is(.pin-main,.quick-add):active{background-color:rgb(255 255 255/.28)}
  .liquid-glass .address{
    background:rgb(255 255 255/.09);
    box-shadow:var(--glass-edge);
  }
  .liquid-glass .address:hover:not(:focus-within){background:rgb(65 70 78/.84)}
  .liquid-glass :is(.address,.home-search):focus-within{outline:none;border-color:transparent}
  .liquid-glass .scene .home-inner .home-search:focus-within{background-color:rgb(0 0 0/.12)}
  .liquid-glass .address:focus-within{background-color:rgb(255 255 255/.15)}
  .liquid-glass.keyboard-focus :is(.address,.home-search):focus-within{outline:2px solid var(--accent);outline-offset:2px}
  /* One surface around the field and list. The dropdown stays out of flow. */
  .liquid-glass .home-inner,.browser.liquid-glass.minimal .chrome{animation-fill-mode:backwards}
  .liquid-glass .search-box:has(>.joined){z-index:40;isolation:isolate}
  .liquid-glass .search-box:has(>.joined)::before{
    content:"";position:absolute;inset:0 0 calc(-1 * var(--list-height));z-index:-1;
    border-radius:var(--suggest-radius);pointer-events:none;
  }
  .liquid-glass .tab-menu,.liquid-glass .search-box:has(>.joined)::before{
    background:rgb(24 27 33/.73);
    backdrop-filter:blur(30px) saturate(135%);
    box-shadow:inset 0 1px rgb(255 255 255/.24),inset 0 0 0 1px rgb(255 255 255/.11),0 12px 32px rgb(0 0 0/.26);
  }
  .liquid-glass .tab-menu{
    --quiet:#c2c7cf;--muted:#c2c7cf;--edge:rgb(255 255 255/.13);
    border:0;padding:7px;border-radius:13px;
  }
  .liquid-glass .tab-menu:has(> :global(canvas.ready)){
    background:transparent;backdrop-filter:none;box-shadow:0 12px 32px rgb(0 0 0/.24);
    border-radius:17px;--quiet:#e0e5eb;--muted:#e0e5eb;
  }
  .liquid-glass .tab-menu:has(> :global(canvas.ready)) button{
    text-shadow:0 1px 4px rgb(0 0 0/.75);border-radius:10px
  }
  .liquid-glass .tab-menu button:disabled{opacity:.7}
  .liquid-glass .tab-menu button:not(:disabled):hover,
  .liquid-glass .tab-menu button:focus-visible,.liquid-glass .suggest-item.selected{background:rgb(255 255 255/.13)}
  /* A native site's pixels are in a separate webview behind the cutout. */
  .liquid-glass:has(main.website) .tab-menu,
  .liquid-glass:has(main.website) .address-box:has(>.joined)::before{
    background:color-mix(in srgb,var(--frame) 65%,#24272e);
    backdrop-filter:none;
  }
  .liquid-glass .tab-menu:not(.menu-exit){animation:drift-fade 120ms ease-out}
  .liquid-glass .scene .home-inner .home-search.joined,
  .liquid-glass .search-box .address.joined,.liquid-glass .search-box .suggest{
    background:transparent;box-shadow:none;backdrop-filter:none;transition:none;
  }
  .liquid-glass .search-box .suggest{top:100%;padding:5px 6px 6px}
  .liquid-glass .suggest::before{
    content:"";position:absolute;inset:0 12px auto;height:1px;background:rgb(255 255 255/.12)
  }
  .liquid-glass .home-box{--suggest-radius:17px}
  .liquid-glass .home-box .suggest-item{border-radius:11px;padding-inline:10px}
  .liquid-glass .suggest-text{color:white;text-shadow:0 1px 4px rgb(0 0 0/.72)}
  .liquid-glass .suggest-icon,.liquid-glass .suggest-text .part-match{color:#e0e5eb}
  .liquid-glass .home-inner:has(.home-search.joined) :global(.shortcut-drop){visibility:hidden}
  .liquid-glass .home-inner:has(> :global(canvas.ready)) .home-box:has(>.joined)::before{display:none}
  /* An opacity animation on the overlay isolates the sheet from its backdrop. */
  .liquid-glass .settings-overlay:not(.over-site){animation:none}
  .liquid-glass .settings-overlay:not(.over-site) .settings-sheet{
    backdrop-filter:blur(32px) saturate(135%);
    box-shadow:0 15px 44px rgb(0 0 0/.32);
  }
  .liquid-glass .over-site .settings-sheet{background:var(--frame)}
}
</style>
