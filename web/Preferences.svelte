<script lang="ts">
import {tick} from 'svelte';
import About from './About.svelte';
import type {HistoryEntry} from './history';

export let historyEntries:HistoryEntry[]=[];
export let clearHistory:()=>boolean;
export let openHistoryEntry:(url:string)=>void;
let confirmClear=false;
let clearButton:HTMLButtonElement;
let cancelButton:HTMLButtonElement;
let emptyMessage:HTMLParagraphElement;
let avatarInput:HTMLInputElement;
let bannerInput:HTMLInputElement;
let avatarEdit:HTMLButtonElement;
let bannerEdit:HTMLButtonElement;
const visitDate=new Intl.DateTimeFormat(undefined,{month:'short',day:'numeric',year:'numeric'});
const visitTime=new Intl.DateTimeFormat(undefined,{hour:'numeric',minute:'2-digit'});

function setClearConfirmation(show:boolean){
  confirmClear=show;
  void tick().then(()=> (show?cancelButton:clearButton)?.focus());
}

function eraseHistory(){
  if(!clearHistory())return;
  confirmClear=false;
  void tick().then(()=>emptyMessage?.focus());
}

function historyHost(url:string){
  return new URL(url).hostname.replace(/^www\./,'');
}

$: if(section!=='History')confirmClear=false;
export let section='Appearance';
export let layout:'side'|'top'='side';
export let background='wallpaper';
export let blurBackground=false;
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
export let importPins:()=>void;
export let dismiss:()=>void;
export let updateImage:(event:Event,kind:'wallpaper'|'avatar'|'banner'|'shortcut')=>void;
export let pinCount=0;
const sections=[{name:'Appearance',icon:'appearance'},{name:'Shortcuts',icon:'grid'},{name:'Search',icon:'search'},{name:'Browsing',icon:'globe'},{name:'History',icon:'history'},{name:'Profile',icon:'profile'},{name:'About',icon:'info'}];
const variations=[{key:'wallpaper',title:'Default wallpaper',hint:'Courtyard photo'},{key:'custom',title:'Custom image',hint:'Choose a photo from your computer.'},{key:'plain',title:'Plain',hint:'Solid dark background'}];
</script>

{#snippet choices(label: string, options: Record<string, string>, value: string, choose: (key: string) => void)}
  <div class="segments" role="group" aria-label={label}>
    {#each Object.entries(options) as [key, text] (key)}
      <button type="button" aria-pressed={value===key} on:click={()=>choose(key)}>{text}</button>
    {/each}
  </div>
{/snippet}

{#snippet profileEdit()}
  <span class="profile-edit" aria-hidden="true">
    <svg viewBox="0 0 24 24"><path data-icon-fill="" d="m15 5 4 4M4 20l1-5L16 4a2.8 2.8 0 0 1 4 4L9 19z"/></svg>
  </span>
{/snippet}

{#snippet resetImage(label: string, reset: () => void)}
  <button class="image-reset" type="button" aria-label={label} title={label} on:click={reset}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 4v6h6M4 10a8 8 0 1 1 1.5 8"/></svg>
  </button>
{/snippet}

<section class="preferences" aria-label="Drift settings">
  <nav aria-label="Settings sections" class="pref-nav">
    <div class="pref-nav-title" aria-hidden="true">Settings</div>
    {#each sections as item}
      <button class:selected={section===item.name} aria-label={item.name} title={item.name} aria-current={section===item.name?'page':undefined} on:click={()=>section=item.name}>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          {#if item.icon==='appearance'}<rect x="4" y="5" width="16" height="14" rx="2.5"/><path data-icon-fill="" d="m4 15 5-5 4 4 3-2 4 4v.5a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 16.5z"/>
          {:else if item.icon==='grid'}<rect x="5" y="5" width="5" height="5" rx="1.25" data-icon-fill=""/><rect x="14" y="5" width="5" height="5" rx="1.25" data-icon-fill=""/><rect x="5" y="14" width="5" height="5" rx="1.25" data-icon-fill=""/><rect x="14" y="14" width="5" height="5" rx="1.25" data-icon-fill=""/>
          {:else if item.icon==='search'}<circle data-icon-fill="" cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4 4"/>
          {:else if item.icon==='globe'}<circle cx="12" cy="12" r="8"/><path d="M4 12h16"/><ellipse cx="12" cy="12" rx="3.4" ry="8"/>
          {:else if item.icon==='history'}<circle cx="12" cy="12" r="8"/><path d="M12 7.5V12l3 2"/>
          {:else if item.icon==="info"}<circle cx="12" cy="12" r="8"/><path d="M12 12v4m0-8h.01"/>{:else}<circle data-icon-fill="" cx="12" cy="9" r="3"/><path data-icon-outline-only d="M6 19v-1.5a6 5 0 0 1 12 0V19"/><path data-icon-filled-only d="M5 19a7 5.5 0 0 1 14 0 1 1 0 0 1-1 1H6a1 1 0 0 1-1-1z"/>
          {/if}
        </svg>
        <span>{item.name}</span>
      </button>
    {/each}
  </nav>
  <div class="pref-body">
    <header class="pref-header">
      <h1>{section}</h1>
      <button class="pref-close" on:click={dismiss} aria-label="Close settings" title="Close settings (Esc)">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18"/></svg>
      </button>
    </header>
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
      </div>
    {:else if section==='History'}
      {#if historyEntries.length}
        {#if confirmClear}
          <div class="history-clear">
            <div>
              <strong>Clear browsing history?</strong>
              <p>This removes all saved visits and searches from this list.</p>
            </div>
            <div class="history-actions">
              <button type="button" class="secondary" bind:this={cancelButton} on:click={()=>setClearConfirmation(false)}>Cancel</button>
              <button type="button" class="secondary clear-confirm" on:click={eraseHistory}>Clear history</button>
            </div>
          </div>
        {:else}
          <div class="history-toolbar">
            <span>{historyEntries.length} {historyEntries.length===1?'entry':'entries'}</span>
            <button type="button" class="secondary" bind:this={clearButton} on:click={()=>setClearConfirmation(true)}>Clear history</button>
          </div>
        {/if}
        <ul class="history-list" aria-label="Browsing history">
          {#each historyEntries as entry (entry.url)}
            <li>
              <button type="button" class="history-entry" title={entry.url} on:click={()=>openHistoryEntry(entry.url)}>
                <span class="history-detail"><strong>{entry.title}</strong><small>{historyHost(entry.url)}</small></span>
                <span class="history-date"><time datetime={new Date(entry.visitedAt).toISOString()}>{visitDate.format(entry.visitedAt)}<small>{visitTime.format(entry.visitedAt)}</small></time></span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="history-empty" tabindex="-1" bind:this={emptyMessage}><strong>No browsing history yet</strong><span>Sites and searches you open in Drift will appear here.</span></p>
      {/if}
    {:else if section==='About'}
      <About />
    {:else if section==='Search'}
      <div class="pref-group">
        <div class="setting-line search-setting">
          <span><strong>Default search engine</strong><small>Used in the address bar and on new tabs.</small></span>
          {@render choices('Default search engine', {google:'Google', duckduckgo:'DuckDuckGo', bing:'Bing'}, engine, (key)=>engine=key)}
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
/* A filled focus state stays distinct from the selected state. */
.preferences :is(button,input):focus-visible,.file-button:has(input:focus-visible) {
  outline:none;
  box-shadow:none;
  background:var(--settings-focus);
  color:#141619;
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
.history-toolbar,.history-actions,.history-clear {display:flex;align-items:center;gap:8px}
.history-toolbar {justify-content:space-between;padding:6px 0 8px;color:var(--settings-muted)}
.history-clear {flex-wrap:wrap;justify-content:space-between;padding:12px;margin:8px 0;background:#2c2525;border-radius:7px}
.history-clear p {margin:4px 0 0;color:var(--settings-muted);font-size:12px}
.clear-confirm {background:#724340}
.clear-confirm:hover {background:#88534e}
.history-list {list-style:none;margin:0;padding:0}
.history-list li+li {border-top:1px solid var(--settings-divider)}
.history-entry {
  display:flex;align-items:center;justify-content:space-between;gap:12px;
  width:100%;min-height:45px;padding:5px 9px;border:0;border-radius:6px;
  background:transparent;text-align:left;
}
.history-entry:hover:not(:focus-visible) {background:var(--settings-selected)}
.history-detail {display:grid;min-width:0;gap:2px}
.history-detail strong,.history-detail small {overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.history-detail small,.history-date,.history-empty span {color:var(--settings-muted);font-size:12px}
.history-entry:focus-visible :is(small,.history-date) {color:inherit}
.history-date {text-align:right;flex:none}
.history-date small {display:block;font-size:11px}
.history-empty {display:grid;gap:4px;border-radius:8px;background:#242527;padding:14px;margin:6px 0;outline:none}
.history-empty:focus-visible {background:#414244}
@container (max-width:460px) {
  .preferences {grid-template-columns:38px minmax(0,1fr)}
  .pref-body {padding-inline:12px}
  .pref-nav-title,.pref-nav button span {display:none}
  .pref-nav button {justify-content:center;padding:0}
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
</style>
