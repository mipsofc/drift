<script lang="ts">
  import {onMount} from 'svelte';

  export let enabled = true;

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

<div class="greeting">
  {#if enabled}<time datetime={now.toISOString()}>{dateFormat.format(now)} · {timeFormat.format(now)}</time>{/if}
  <h1>{enabled ? greeting : 'Drift'}</h1>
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
  h1 {
    margin: 0;
    font: 600 1.6875rem/1.15 'Segoe UI Variable Display', 'Segoe UI', sans-serif;
    letter-spacing: -.025em;
  }
</style>
