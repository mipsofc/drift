<script lang="ts">
  import {onMount} from 'svelte';

  export let enabled = true;
  export let preview = false;

  const dateFormat = new Intl.DateTimeFormat(undefined, {weekday:'long', day:'numeric', month:'long'});
  const timeFormat = new Intl.DateTimeFormat(undefined, {hour:'2-digit', minute:'2-digit', hourCycle:'h23'});
  let now = new Date();
  $: hour = now.getHours();
  $: greeting = hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening';

  onMount(() => {
    if (!enabled) return;
    let timer: ReturnType<typeof setTimeout>;
    function refresh() {
      clearTimeout(timer);
      now = new Date();
      timer = setTimeout(refresh, 60_000 - now.getTime() % 60_000);
    }
    refresh();
    window.addEventListener('focus', refresh);
    document.addEventListener('visibilitychange', refresh);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('focus', refresh);
      document.removeEventListener('visibilitychange', refresh);
    };
  });
</script>

<div class="greeting" class:preview>
  {#if enabled}<time datetime={now.toISOString()}>{dateFormat.format(now)} · {timeFormat.format(now)}</time>{/if}
  <svelte:element this={preview ? 'p' : 'h1'} class="title">{enabled ? greeting : 'Drift'}</svelte:element>
</div>

<style>
  .greeting {
    display: grid;
    gap: 3px;
    margin-bottom: 17px;
    text-align: center;
    color: #f3f6f8;
    text-shadow: 0 1px 4px rgb(0 0 0 / .72);
    animation: greeting-in 140ms ease-out both;
  }
  @keyframes greeting-in { from {opacity:0} to {opacity:1} }
  time {
    color: #d4d7db;
    font-size: .8125rem;
    font-variant-numeric: tabular-nums;
  }
  .title {
    margin: 0;
    font: 600 1.6875rem/1.15 'Segoe UI Variable Display', 'Segoe UI', sans-serif;
    letter-spacing: -.025em;
  }
  .preview .title { font-size: clamp(1rem, 2.3vw, 1.5rem); }
</style>
