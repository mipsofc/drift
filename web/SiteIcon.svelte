<script lang="ts">
  import {siteKey} from './page-cache';

  export let url: string;
  export let icon = '';
  export let lookup = false;
  let failedIcon = '';
  let failedDefault = '';

  $: origin = siteKey(url);
  $: defaultIcon = origin + '/favicon.ico';
  $: src = icon && failedIcon !== icon ? icon : lookup && failedDefault !== defaultIcon ? defaultIcon : '';
</script>

{#if src}
  {#key src}
    <img {src} alt="" draggable="false" referrerpolicy="no-referrer" on:error={(event)=>{
      const failed = event.currentTarget.getAttribute('src');
      if (failed === defaultIcon) failedDefault = defaultIcon;
      else if (failed === icon) failedIcon = icon;
    }} />
  {/key}
{:else}
  {new URL(url).hostname.replace(/^www\./,'').slice(0,1).toUpperCase()}
{/if}

<style>
  img {width:100%;height:100%;object-fit:contain;display:block}
</style>
