<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';

  type Source = { kind: 'web'; id: number } | { kind: 'desktop'; id: string };
  type Playback = {
    source: Source;
    title: string;
    artist: string;
    album?: string;
    playing: boolean;
    previous: boolean;
    next: boolean;
    volume: number | null;
    artwork?: string;
    artworkKey?: string;
  };
  type Action = 'play' | 'pause' | 'previous' | 'next' | 'volume';

  export let layout: 'island' | 'card';
  export let tabIds: number[];
  export let reduceMotion: boolean;

  let playback: Playback | null = null;
  let expanded = false;
  let pending = false;
  let queuedVolume: number | undefined;
  let volumeDraft: number | null = null;
  let error = '';
  let revision = 0;
  let failedArtwork = '';
  let trackChange: { artwork?: string; until: number } | null = null;
  let artworkTrack: Playback | null = null;
  let cover: string | undefined;
  let refreshNow = () => {};
  let trigger: HTMLButtonElement;
  let player: HTMLDivElement;

  function artworkForTrack(next: Playback) {
    const known = artworkTrack;
    const sameArtist = known?.artist === next.artist;
    const sameTrack = sameArtist && known?.title === next.title;
    const sameAlbum = sameArtist && !!next.album && known?.album === next.album;
    const image = next.artwork ?? (next.artworkKey === known?.artworkKey ? known?.artwork : undefined);
    // Glyph can publish the next song's metadata before replacing the old thumbnail.
    if (image && (image !== known?.artwork || sameTrack || sameAlbum)) {
      artworkTrack = { ...next, artwork: image };
      return image;
    }
    return sameTrack ? known?.artwork : undefined;
  }

  onMount(() => {
    let stopped = false;
    let refreshing = false;
    let refreshRequested = false;
    let timer: ReturnType<typeof setTimeout>;
    async function refresh() {
      if (stopped) return;
      if (refreshing) {
        refreshRequested = true;
        return;
      }
      refreshing = true;
      const snapshot = revision;
      if (!document.hidden && !pending) {
        try {
          const current = playback;
          const previous = current?.source;
          // Keep the current tab first when multiple Glyph tabs are playing.
          const ordered = previous?.kind === 'web' && tabIds.includes(previous.id)
            ? [previous.id, ...tabIds.filter(id => id !== previous.id)] : tabIds;
          const knownArtwork = artworkTrack?.artworkKey ?? null;
          const next = await invoke<Playback | null>('glyph_now_playing', { tabIds: ordered, previous, knownArtwork });
          if (stopped) return;
          if (snapshot === revision) {
            const sameSource = previous?.id === next?.source.id && previous?.kind === next?.source.kind;
            if (!sameSource) {
              volumeDraft = null;
              error = '';
              if (next) artworkTrack = null;
            }
            // A playback poll can briefly miss the audio session for the current source.
            if (next && sameSource && next.volume === null && current) {
              next.volume = current.volume;
            }
            const nextCover = next ? artworkForTrack(next) : undefined;
            if (trackChange && (performance.now() >= trackChange.until ||
                (nextCover && nextCover !== trackChange.artwork))) {
              trackChange = null;
            }
            if (next || !trackChange) {
              playback = next;
              cover = nextCover;
              if (!next) expanded = false;
            }
          }
        } catch {
          if (!stopped && snapshot === revision && (!trackChange || performance.now() >= trackChange.until)) {
            trackChange = null;
            playback = null;
            cover = undefined;
          }
        }
      }
      refreshing = false;
      if (!stopped) timer = setTimeout(refresh, refreshRequested ? 0 : 650);
      refreshRequested = false;
    }
    refreshNow = () => { clearTimeout(timer); void refresh(); };
    void refresh();
    return () => { stopped = true; queuedVolume = undefined; clearTimeout(timer); };
  });

  async function control(action: Action, volume?: number) {
    if (!playback) return;
    if (pending) {
      if (volume !== undefined) queuedVolume = volume;
      return;
    }
    revision++;
    pending = true;
    error = '';
    const current = playback;
    const changesTrack = action === 'previous' || action === 'next';
    try {
      await invoke('glyph_control', { source: current.source, action, volume });
      if (changesTrack) trackChange = { artwork: cover, until: performance.now() + 2500 };
      if (volume !== undefined) playback = { ...playback, volume };
      if (action === 'play' || action === 'pause') playback = { ...playback, playing: action === 'play' };
    } catch {
      error = 'Glyph couldn’t apply that control.';
    } finally {
      pending = false;
      const nextVolume = queuedVolume;
      queuedVolume = undefined;
      if (nextVolume === undefined) volumeDraft = null;
      else void control('volume', nextVolume);
      if (changesTrack) refreshNow();
    }
  }

  function collapse(event: KeyboardEvent) {
    if (event.key !== 'Escape' || layout !== 'island' || !expanded || !player?.contains(document.activeElement)) return;
    event.stopPropagation();
    expanded = false;
    trigger.focus();
  }
</script>

<svelte:window on:keydown={collapse}/>

{#snippet track()}
  <span class="track">
    <strong title={playback?.title}>{playback?.title}</strong>
    <small title={playback?.artist}>{playback?.artist || 'Glyph'}</small>
  </span>
{/snippet}

{#snippet music()}
  <span class="music" aria-hidden="true">
    {#if cover && cover !== failedArtwork}
      {#key cover}
        <img src={cover} alt="" draggable="false"
          on:error={(event) => failedArtwork = event.currentTarget.getAttribute('src') ?? ''}/>
      {/key}
    {:else}
    <svg viewBox="0 0 24 24"><path d="M9 17V6l10-2v11M9 17c0 1.1-1.2 2-2.7 2S4 18.3 4 17.4c0-1.1 1.2-2 2.7-2S9 16 9 17Zm10-2c0 1.1-1.2 2-2.7 2S14 16.3 14 15.4c0-1.1 1.2-2 2.7-2S19 14 19 15Z"/></svg>
    {/if}
  </span>
{/snippet}

{#if playback}
  <div role="group" class="player" class:card={layout==='card'} class:expanded class:reduced={reduceMotion} aria-label="Glyph playback" bind:this={player}>
    {#if layout === 'island'}
      <button class="summary" aria-label="Glyph playback controls" aria-expanded={expanded} bind:this={trigger} on:click={() => expanded = !expanded}>
        {@render music()}
        {@render track()}
        <svg class="chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="m7 10 5 5 5-5"/></svg>
      </button>
    {:else}
      <div class="summary">{@render music()}{@render track()}</div>
    {/if}
    <div class="details" class:visible={layout === 'card' || expanded} inert={layout === 'island' && !expanded}>
      <div class="detail-inner">
        <div class="transport">
          <button title="Previous track" aria-label="Previous track" disabled={!playback.previous} on:click={() => control('previous')}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path class="filled" d="M18 5 7 12l11 7z"/><path d="M6 5v14"/></svg>
          </button>
          <button class="primary" title={playback.playing ? 'Pause' : 'Play'} aria-label={playback.playing ? 'Pause' : 'Play'} on:click={() => control(playback?.playing ? 'pause' : 'play')}>
            <svg viewBox="0 0 24 24" aria-hidden="true">{#if playback.playing}<path d="M9 6v12m6-12v12"/>{:else}<path class="filled" d="m9 5 11 7-11 7z"/>{/if}</svg>
          </button>
          <button title="Next track" aria-label="Next track" disabled={!playback.next} on:click={() => control('next')}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path class="filled" d="m6 5 11 7-11 7z"/><path d="M18 5v14"/></svg>
          </button>
        </div>
        {#if playback.volume !== null}
          <label class="volume">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 10v4h4l5 4V6l-5 4zm13-1a4 4 0 0 1 0 6m2-8a7 7 0 0 1 0 10"/></svg>
            <input aria-label="Glyph volume" type="range" min="0" max="100" value={Math.round((volumeDraft ?? playback.volume) * 100)}
              on:input={(event) => volumeDraft = event.currentTarget.valueAsNumber / 100}
              on:change={(event) => control('volume', event.currentTarget.valueAsNumber / 100)}/>
          </label>
        {/if}
        {#if error}<small class="error" role="status">{error}</small>{/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .player {
    position: absolute;
    z-index: 2;
    top: 12px;
    left: 50%;
    translate: -50% 0;
    width: min(240px, calc(100% - 104px));
    border-radius: 28px;
    background: #1d1f22;
    color: #eff0f2;
    box-shadow: 0 3px 14px #0004;
    transition: width var(--drift-panel,210ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)), border-radius var(--drift-panel,210ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1));
    animation: arrive 160ms var(--drift-ease-out,cubic-bezier(.2,.8,.2,1));
  }
  .player.expanded, .player.card { width: min(294px, calc(100% - 104px)); border-radius: 18px; }
  .player.card { inset: auto 14px 14px auto; translate: none; width: min(258px, calc(100% - 28px)); }
  .summary {
    display: flex; align-items: center; gap: 10px; text-align: left;
    padding: 7px 12px 7px 8px; width: 100%; height: 48px;
    background: transparent; color: inherit; border: 0; border-radius: inherit;
  }
  .card .summary { height: 54px; padding-inline: 13px; }
  button { cursor: pointer; }
  button:disabled { opacity: .4; cursor: default; }
  button.summary:focus-visible {
    background: transparent;
    color: inherit;
    outline: none;
  }
  button.summary:focus-visible .chevron { color: #fff; stroke-width: 2.8; }
  @media (forced-colors: active) {
    button.summary:focus-visible { color: CanvasText; }
    button.summary:focus-visible .chevron { color: Highlight; }
  }
  svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
  .music { display: grid; flex: 0 0 32px; height: 32px; place-items: center; overflow: hidden; border-radius: 11px; background: #30343b; color: #fff; }
  .music img { width: 100%; height: 100%; object-fit: cover; }
  .track { display: grid; flex: 1; min-width: 0; gap: 1px; }
  .track strong, .track small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .track strong { font-size: 12px; font-weight: 650; }
  .track small { color: #b9bec5; font-size: 11px; }
  .chevron { flex: 0 0 16px; color: #b9bec5; transition: transform var(--drift-panel,210ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)); }
  .expanded .chevron { transform: rotate(180deg); }
  .details { display: grid; grid-template-rows: 0fr; opacity: 0; transition: grid-template-rows var(--drift-panel,210ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)), opacity var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)); }
  .details.visible { grid-template-rows: 1fr; opacity: 1; }
  .detail-inner { min-height: 0; overflow: clip; display: grid; }
  .transport { display: flex; align-items: center; justify-content: center; gap: 12px; margin: 3px 0 8px; }
  .transport button { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; border: 0; background: transparent; color: inherit; transition: background-color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)), scale var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)); }
  .transport .primary { background: #373b42; }
  .transport button:focus-visible, .transport button:hover:not(:disabled) { background: #4b5058; }
  button:active:not(:disabled) { scale: .96; }
  .filled { fill: currentColor; }
  .volume { display: flex; align-items: center; gap: 8px; margin: 0 16px 10px; color: #b9bec5; }
  .volume input { width: 100%; min-width: 0; height: 22px; accent-color: var(--accent, #fff); cursor: pointer; }
  .error { text-align: center; margin: 0 8px 10px; color: #e6bab2; }
  @keyframes arrive { from { opacity: 0; transform: translateY(-4px); } }
  .reduced, .reduced .details, .reduced .chevron { animation: none; transition: none; }
  @media (prefers-reduced-motion: reduce) {
    .player, .details, .chevron { animation: none; transition: none; }
  }
</style>
