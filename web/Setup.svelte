<script lang="ts">
  import appIcon from './drift-icon.png';
  import courtyard from './courtyard.png';
  import NewTabGreeting from './NewTabGreeting.svelte';

  export let layout: 'side' | 'top';
  export let engine: string;
  export let searchLabel: string;
  export let background: string;
  export let wallpaper: string;
  export let blurBackground: boolean;
  export let showNewTabGreeting: boolean;
  export let rememberHistory: boolean;
  export let finish: () => void;
  export let openImport: () => void;

  const engines = {google: 'Google', duckduckgo: 'DuckDuckGo', bing: 'Bing'};
</script>

<section class="setup" aria-labelledby="setup-heading">
  <div class="setup-content">
    <header>
      <img src={appIcon} alt="" width="40" height="40" />
      <h1 id="setup-heading">Set up Drift</h1>
      <p>Choose how you want to browse. You can change these choices in Settings anytime.</p>
    </header>

    <form on:submit|preventDefault={finish}>
      <fieldset>
        <legend>Tab position</legend>
        <div class="choices">
          <label><input type="radio" name="layout" value="side" bind:group={layout} /><span>Side</span></label>
          <label><input type="radio" name="layout" value="top" bind:group={layout} /><span>Top</span></label>
        </div>
      </fieldset>

      <fieldset>
        <legend>Search engine</legend>
        <div class="choices">
          {#each Object.entries(engines) as [value, label]}
            <label><input type="radio" name="engine" {value} bind:group={engine} /><span>{label}</span></label>
          {/each}
        </div>
      </fieldset>

      <fieldset>
        <legend>New tab background</legend>
        <div class="choices">
          <label><input type="radio" name="background" value="wallpaper" bind:group={background} /><span>Courtyard</span></label>
          <label><input type="radio" name="background" value="plain" bind:group={background} /><span>Plain</span></label>
          {#if wallpaper}
            <label><input type="radio" name="background" value="custom" bind:group={background} /><span>Custom</span></label>
          {/if}
        </div>
      </fieldset>

      <div class="toggles">
        <label><input type="checkbox" bind:checked={showNewTabGreeting} /> Show clock and greeting</label>
        <label><input type="checkbox" bind:checked={rememberHistory} /> Remember browsing history</label>
      </div>

      <div class="actions">
        <button class="primary" type="submit">Start browsing</button>
        <button class="import" type="button" on:click={openImport}>Import bookmarks</button>
      </div>
    </form>
  </div>

  <figure class="preview">
    <figcaption>New tab preview</figcaption>
    <div class="preview-window" class:top={layout === 'top'} aria-hidden="true">
      <div class="preview-tabs"><span><img src={appIcon} alt="" /> New tab</span></div>
      <div class="preview-toolbar"><span></span><span></span><span></span><i></i></div>
      <div class="preview-page" class:blurred={blurBackground}>
        {#if background !== 'plain'}
          <img class="wallpaper" src={background === 'custom' && wallpaper ? wallpaper : courtyard} alt="" />
        {/if}
        <div class="preview-page-content">
          {#key showNewTabGreeting}<NewTabGreeting enabled={showNewTabGreeting} preview />{/key}
          <div class="preview-search">
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round">
              <circle cx="8.5" cy="8.5" r="4.5" /><path d="m12 12 4 4" />
            </svg>
            Search {searchLabel} or enter a URL
          </div>
        </div>
      </div>
    </div>
  </figure>
</section>

<style>
  .setup {
    max-width: 1110px;
    min-height: 100%;
    margin-inline: auto;
    padding: clamp(20px, 4vh, 40px) clamp(24px, 5vw, 58px);
    display: grid;
    grid-template-columns: minmax(275px, .85fr) minmax(285px, 1.15fr);
    gap: clamp(30px, 5vw, 70px);
    align-items: center;
  }
  h1 {
    margin: 10px 0 7px;
    font-size: clamp(30px, 3.5vw, 42px);
    font-weight: 650;
    letter-spacing: -.035em;
    line-height: 1.1;
  }
  header p { margin: 0; max-width: 37ch; color: var(--muted); font-size: 14px; line-height: 1.5; }
  form { display: grid; gap: 13px; margin-top: 21px; }
  fieldset { min-width: 0; margin: 0; padding: 0; border: 0; }
  legend { margin-bottom: 6px; padding: 0; font-size: 13px; font-weight: 600; }
  .choices { display: inline-flex; gap: 2px; padding: 2px; border-radius: 7px; background: #232323; }
  .choices label { position: relative; display: grid; min-width: 0; cursor: pointer; }
  .choices input { position: absolute; inset: 0; opacity: 0; cursor: pointer; margin: 0; }
  .choices span {
    display: grid;
    place-items: center;
    min-width: 68px;
    min-height: 27px;
    padding: 3px 11px;
    border-radius: 5px;
    color: #c9c9c9;
    font-size: 13px;
    text-align: center;
    transition: background-color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)), color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1));
  }
  .choices label:hover span { background: #303030; color: #fff; }
  .choices input:checked + span { background: #d0d0d0; color: #171717; font-weight: 600; }
  .choices input:focus-visible + span { outline: 2px solid #fff; outline-offset: 2px; }
  .toggles { display: grid; gap: 5px; }
  .toggles label { display: flex; align-items: center; gap: 8px; min-height: 25px; cursor: pointer; font-size: 13px; }
  .toggles input { width: 14px; height: 14px; margin: 0; accent-color: #d0d0d0; }
  .toggles input:focus-visible { outline: 2px solid #fff; outline-offset: 2px; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px 15px; align-items: center; }
  .actions button { min-height: 32px; border: 0; border-radius: 7px; padding: 0 10px; font-size: 13px; transition: background-color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)), color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)); }
  .primary { background: #ddd; color: #161616; font-weight: 650; }
  .primary:hover { background: #d0d0d0; }
  .import { background: transparent; color: #d8d8d8; }
  .import:hover { background: #292929; color: #fff; }
  .actions button:focus-visible { outline: 2px solid #fff; outline-offset: 2px; }
  .primary:focus-visible { background: #ddd; color: #161616; }
  .preview { min-width: 0; margin: 0; }
  figcaption { margin-bottom: 10px; color: #c5c5c5; font-size: 13px; }
  .preview-window {
    display: grid;
    grid-template: "toolbar toolbar" 27px "tabs page" minmax(0, 1fr) / minmax(60px, 22%) minmax(0, 1fr);
    aspect-ratio: 1.36;
    padding: 6px;
    border-radius: 12px;
    background: #222225;
    box-shadow: 0 12px 35px #0005;
  }
  .preview-window.top { grid-template: "tabs" 29px "toolbar" 27px "page" minmax(0, 1fr) / minmax(0, 1fr); }
  .preview-tabs { grid-area: tabs; display: flex; align-items: start; padding: 0 5px 0 0; }
  .preview-tabs span {
    display: flex; align-items: center; gap: 4px; overflow: hidden; white-space: nowrap;
    width: 100%; padding: 5px; border-radius: 4px; background: #343437; color: #f7f7f7; font-size: 9px;
  }
  .preview-tabs img { width: 10px; height: 10px; }
  .top .preview-tabs span { width: 94px; }
  .preview-toolbar { grid-area: toolbar; display: flex; align-items: center; gap: 7px; padding: 0 5px 4px; }
  .preview-toolbar span { width: 5px; height: 5px; border-radius: 50%; background: #858585; }
  .preview-toolbar i { flex: 1; height: 13px; border-radius: 4px; margin-left: 4px; background: #303033; }
  .preview-page { grid-area: page; position: relative; isolation: isolate; display: grid; place-items: center; overflow: hidden; border-radius: 7px; background: #17191b; }
  .wallpaper { position: absolute; z-index: -1; inset: 0; width: 100%; height: 100%; object-fit: cover; filter: brightness(.66); }
  .blurred .wallpaper { filter: blur(5px) brightness(.66); scale: 1.05; }
  .preview-page-content { width: min(85%, 255px); }
  .preview-search {
    display: flex; align-items: center; gap: 6px; min-height: 30px; padding: 5px 8px;
    border-radius: 7px; background: #222428; color: #ddd; font-size: 10px;
  }
  .preview-search svg { width: 14px; flex: 0 0 auto; }
  @container (max-width: 699px) {
    .setup { grid-template-columns: minmax(0, 460px); justify-content: center; }
  }
  @media (max-width: 520px) {
    .setup { padding-inline: 14px; }
    .choices span { font-size: 12px; }
  }
</style>
