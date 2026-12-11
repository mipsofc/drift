<script lang="ts">
  import appIcon from './drift-icon.png';
  import type { ReleaseNotes } from './release-notes';

  export let notes: ReleaseNotes;
  export let reduceMotion: boolean;
  export let onDismiss: () => void;

  function showModal(dialog: HTMLDialogElement) {
    dialog.showModal();
  }
</script>

<dialog use:showModal class:reduced={reduceMotion} aria-labelledby="release-title" on:close={onDismiss}>
  <header>
    <img src={appIcon} width="50" height="50" alt="" />
    <div>
      <p class="version">Drift {notes.version}{notes.preview ? ' · Preview' : ''}</p>
      <h1 id="release-title">What’s new</h1>
    </div>
  </header>

  <div class="notes">
    {#if notes.highlights.length}
      <ul>
        {#each notes.highlights as highlight}
          <li>
            {#if highlight.title}<strong>{highlight.title}</strong>{/if}
            <p>{highlight.text}</p>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="confirmation">Drift is up to date.</p>
    {/if}
  </div>

  <form method="dialog">
    <button>Continue to Drift</button>
  </form>
</dialog>

<style>
  dialog {
    position: fixed;
    width: min(464px, calc(100% - 32px));
    max-width: none;
    max-height: calc(100% - 32px);
    padding: 0;
    border: 0;
    border-radius: var(--radius-panel, 13px);
    background: #222427;
    color: var(--ink, #eff0f2);
    overflow: hidden;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
    animation: appear 190ms cubic-bezier(.2, .65, .3, 1) both;
  }
  dialog::backdrop {
    background: rgb(10 11 12 / 58%);
    backdrop-filter: blur(10px);
    animation: dim 150ms ease-out both;
  }
  header { display: flex; align-items: center; gap: 15px; padding: 24px 24px 19px; }
  header img { flex: none; object-fit: contain; }
  .version { margin: 0 0 2px; color: #aaafb6; font-size: 12px; font-weight: 600; }
  h1 { margin: 0; font-size: 28px; font-weight: 660; line-height: 1.12; letter-spacing: -.035em; }
  .notes { min-height: 0; margin: 0 24px; overflow: auto; overscroll-behavior: contain; border: 0; background: transparent; border-radius: var(--radius-control, 8px); }
  ul { margin: 0; padding: 0 16px 0 32px; }
  li { padding: 12px 0; }
  li + li { border-top: 1px solid #2b2e32; }
  li::marker { color: #9299a2; font-size: .75em; }
  li strong { display: block; margin-bottom: 3px; font-weight: 650; }
  li p, .confirmation { margin: 0; color: #c1c5cb; line-height: 1.5; }
  .confirmation { padding: 14px 16px; }
  form { display: flex; justify-content: flex-end; margin: 0; padding: 18px 24px 22px; }
  button { min-height: 36px; padding: 0 14px; border: 0; border-radius: var(--radius-control, 8px); background: #eff0f2; color: #17191b; font-weight: 650; transition: background-color 130ms ease-out; }
  button:hover { background: #d9dde2; }
  button:focus-visible { outline: none; background: #c7cdd6; color: #17191b; }
  button:active { background: #aeb6c1; }
  @keyframes appear { from { opacity: 0; transform: translateY(6px); } }
  @keyframes dim { from { opacity: 0; } }
  .reduced[open], .reduced::backdrop { animation: none; }
  .reduced button { transition: none; }
  @media (prefers-reduced-motion: reduce) {
    dialog[open], dialog::backdrop { animation: none; }
    button { transition: none; }
  }
  @media (prefers-reduced-transparency: reduce) {
    dialog::backdrop { background: rgb(10 11 12 / 88%); backdrop-filter: none; }
  }
  @media (forced-colors: active) {
    dialog { border: 1px solid CanvasText; }
    button:focus-visible { background: Highlight; color: HighlightText; }
  }
</style>
