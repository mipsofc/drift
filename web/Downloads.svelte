<script lang="ts">
  type Download = {
    id: number;
    name: string;
    state: 'in_progress' | 'completed' | 'interrupted' | 'cancelled';
    received_bytes: number;
    total_bytes: number | null;
  };

  export let entries: Download[] = [];
  export let onDismiss: () => void;

  function size(bytes: number) {
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let n = Math.max(0, bytes);
    let unit = 0;
    while (n >= 1024 && unit < units.length - 1) {
      n /= 1024;
      unit++;
    }
    return `${unit === 0 ? Math.round(n) : n.toFixed(n < 10 ? 1 : 0)} ${units[unit]}`;
  }

  function status(entry: Download) {
    const received = size(entry.received_bytes);
    switch (entry.state) {
      case 'completed': return `${received} · Complete`;
      case 'interrupted': return 'Interrupted';
      case 'cancelled': return 'Cancelled';
      default: return entry.total_bytes
        ? `${received} of ${size(entry.total_bytes)}`
        : `${received} downloaded`;
    }
  }
</script>

<section class="downloads" aria-labelledby="downloads-heading">
  <header>
    <h2 id="downloads-heading">Downloads</h2>
    <button class="close" type="button" aria-label="Close downloads" title="Close downloads" onclick={onDismiss}>×</button>
  </header>
  {#if entries.length}
    <ul>
      {#each entries as entry (entry.id)}
        <li>
          <div class="name" title={entry.name}>{entry.name}</div>
          <div class="status">{status(entry)}</div>
          {#if entry.state === 'in_progress'}
            {#if entry.total_bytes && entry.total_bytes > 0}
              <progress aria-label={`Downloading ${entry.name}`} max={entry.total_bytes} value={Math.min(entry.received_bytes, entry.total_bytes)}></progress>
            {:else}
              <progress aria-label={`Downloading ${entry.name}`}></progress>
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">No downloads yet.</p>
  {/if}
</section>

<style>
  .downloads { width: 100%; min-width: 0; color: inherit; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 9px 10px 9px 16px; }
  h2 { margin: 0; font-size: 14px; line-height: 1.3; font-weight: 650; letter-spacing: -.015em; }
  .close { display: grid; place-items: center; flex: none; width: 28px; height: 28px; padding: 0; border: 0; border-radius: 6px; background: transparent; color: var(--muted, #aab0b6); cursor: pointer; }
  .close:hover, .close:focus-visible { background: var(--raised, #303338); color: var(--ink, #eff0f2); }
  .close:focus-visible { outline:none;background:#454e59;color:#fff; }
  ul { list-style: none; margin: 0; padding: 3px 0 6px; border-top: 1px solid var(--line, #373a3f); max-block-size: min(350px, 55dvh); overflow-y: auto; overscroll-behavior: contain; scrollbar-color: #53585f transparent; scrollbar-width: thin; }
  li { padding: 10px 0; margin: 0 16px; }
  li + li { border-top: 1px solid var(--line-soft, #35383d); }
  li { animation: dl-item-in 160ms var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)) both; }
  @keyframes dl-item-in { from { opacity:0; transform:translateY(3px); } to { opacity:1; transform:none; } }
  .name { font-size: 13px; line-height: 1.4; font-weight: 550; overflow-wrap: anywhere; }
  .status, .empty { font-size: 12px; line-height: 1.45; color: var(--muted, #aab0b6); }
  .status { margin-top: 3px; font-variant-numeric: tabular-nums; }
  .empty { margin: 0; padding: 12px 16px 17px; border-top: 1px solid var(--line, #373a3f); }
  progress { display: block; appearance: none; width: 100%; height: 4px; margin-top: 9px; border: 0; border-radius: 4px; overflow: hidden; accent-color: var(--accent, #fff); }
  progress::-webkit-progress-bar { background: var(--raised, #303338); border-radius: 4px; }
  progress::-webkit-progress-value { background: var(--accent, #fff); border-radius: 4px; }
  progress:indeterminate { appearance: auto; }
  header{padding:7px 9px 7px 13px}
  .close{width:26px;height:26px;transition:background-color var(--ui-motion,130ms ease-out),color var(--ui-motion,130ms ease-out)}
  ul,.empty{border-color:var(--line-soft,#303236)}
  li{margin-inline:13px}
  .empty{padding:11px 13px 14px}

</style>
