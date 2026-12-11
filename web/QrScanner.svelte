<script lang="ts">
 import {onDestroy,onMount} from 'svelte';
 import {cropRegion,scanLink} from './page-tools.mjs';
 export let snapshot:Blob|null=null;
 export let page:{width:number;height:number}|null=null;
 export let onOpen:(url:string)=>void;
 export let onClose:()=>void;
 let url='', image:HTMLImageElement, error='', result:string|null=null, copied=false, working=false;
 let revision=0, loadError='', width=0, height=0;
 let previewHeight=0, closeButton:HTMLButtonElement;
 type Point={x:number;y:number};
 let start:Point|null=null,end:Point|null=null,pointer:number|null=null;
 $: if(snapshot) loadImage(snapshot);
 $: area=start&&end?cropRegion(start,end,width,height):null;
 $: link=scanLink(result);
 $: feedbackAbove=!!area&&previewHeight*(1-(area.y+area.height)/height)<145;
 function loadImage(blob:Blob){
  revision++;working=false;result=null;error='';loadError='';copied=false;start=null;end=null;pointer=null;
  width=0;height=0;
  if(url)URL.revokeObjectURL(url);
  url=URL.createObjectURL(blob);
 }
 onDestroy(()=>{revision++;if(url)URL.revokeObjectURL(url);});
 onMount(()=>closeButton?.focus({preventScroll:true}));
 function choose(e:Event){
  const input=e.currentTarget as HTMLInputElement;
  const file=input.files?.[0];input.value='';
  if(!file)return;
  if(!/^image\/(png|jpeg|webp|gif|bmp)$/.test(file.type)||file.size>16*1024*1024){
   error='Choose a PNG, JPEG, WebP, GIF or BMP image under 16 MB.';return;
  }
  loadImage(file);
 }
 function loaded(e:Event){
  const img=e.currentTarget as HTMLImageElement;width=img.naturalWidth;height=img.naturalHeight;
  if(!width||!height||width*height>35_000_000){loadError='Choose a smaller image (under 35 megapixels).';width=0;height=0;}
 }
 function point(e:PointerEvent){
  const r=image.getBoundingClientRect();
  return {x:(e.clientX-r.x)/r.width*width,y:(e.clientY-r.y)/r.height*height};
 }
 function begin(e:PointerEvent){
  if(e.button!==0||pointer!==null||working||!width)return;
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  result=null;error='';copied=false;
  pointer=e.pointerId;start=point(e);end=start;
 }
 function move(e:PointerEvent){if(pointer===e.pointerId)end=point(e);}
 function finishSelection(e:PointerEvent){
  if(pointer!==e.pointerId)return;
  end=point(e);pointer=null;
  const box=start&&end?cropRegion(start,end,width,height):null;
  if(box&&box.width>=12&&box.height>=12)void decode(box);else{start=null;end=null;}
 }
 function cancelSelection(){if(pointer!==null){pointer=null;start=null;end=null;}}
 async function decode(box:{x:number;y:number;width:number;height:number}|null){
  if(!width||!height||working||loadError)return;
  if(!box){start=null;end=null;}
  const request=++revision;working=true;result=null;error='';copied=false;
  try{
   const {default:jsQR}=await import('jsqr');
   if(request!==revision)return;
   const source=box??{x:0,y:0,width,height};
   const scale=Math.min(1,1800/Math.max(source.width,source.height));
   const canvas=document.createElement('canvas');
   canvas.width=Math.max(1,Math.round(source.width*scale));
   canvas.height=Math.max(1,Math.round(source.height*scale));
   const ctx=canvas.getContext('2d',{willReadFrequently:true});
   if(!ctx)throw Error();
   ctx.fillStyle='#fff';ctx.fillRect(0,0,canvas.width,canvas.height);
   ctx.drawImage(image,source.x,source.y,source.width,source.height,0,0,canvas.width,canvas.height);
   const pixels=ctx.getImageData(0,0,canvas.width,canvas.height);
   const code=jsQR(pixels.data,pixels.width,pixels.height,{inversionAttempts:'attemptBoth'});
   if(code?.data)result=code.data;
   else error='No QR code found. Try selecting just the code and a little space around it.';
  }catch{if(request===revision)error='Could not scan that image.';}
  finally{if(request===revision)working=false;}
 }
 async function copyResult(){
  if(result===null)return;
  try{await navigator.clipboard.writeText(result);copied=true;}
  catch{error='Could not copy automatically. Select the result to copy it.';}
 }
</script>

{#snippet closeControl()}
 <button class="close" type="button" aria-label="Close QR scanner" title="Close (Esc)" bind:this={closeButton} on:click={onClose}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18"/></svg></button>
{/snippet}

{#snippet scanWhole()}
 <button type="button" disabled={!width||!!loadError||working} on:click={()=>decode(null)}>Scan whole image</button>
{/snippet}

{#snippet feedback()}
 {#if working}<p role="status">Scanning…</p>{/if}
 {#if error||loadError}<p role="status">{loadError||error}</p>{/if}
 {#if result!==null}
  <div class="result" aria-live="polite">
   <strong>{link?'Website link':'QR contents'}{link?' · '+link.host:''}</strong>
   <bdi class="payload" dir="ltr">{link?.url??result}</bdi>
   <div class="actions">
    <button type="button" on:click={copyResult}>{copied?'Copied':'Copy'}</button>
    <button type="button" on:click={onClose}>{link?"Don't open":'Done'}</button>
    {#if link}<button type="button" class="open" on:click={()=>link&&onOpen(link.url)}>Open in new tab</button>{/if}
   </div>
  </div>
 {/if}
{/snippet}

<section class="scan" class:live={!!page} aria-label="Scan QR code"
 style:--capture-width={page ? page.width+'px' : undefined}
 style:--capture-ratio={page ? page.width/page.height : undefined}>
 {#if page}
  <header class="live-tools">
   {#if !area}<span>Drag around the QR code</span>{/if}
   {@render scanWhole()}
   {@render closeControl()}
  </header>
 {:else}
  <header><h1>Scan QR code</h1>{@render closeControl()}</header>
  <p>{url?'Drag around a QR code, or scan the whole image.':'Choose an image containing a QR code.'} Images stay on this device.</p>
 {/if}
 {#if url}
  <div class="preview" bind:clientHeight={previewHeight}>
   <div class="image-frame" role="presentation" on:pointerdown={begin} on:pointermove={move} on:pointerup={finishSelection} on:pointercancel={cancelSelection} on:lostpointercapture={cancelSelection}>
    {#key url}<img src={url} bind:this={image} alt="QR scan source" draggable="false" on:load={loaded} on:error={()=>{loadError='Could not open this image.';}}/>{/key}
    {#if area&&width&&height}<div class="selection" aria-hidden="true" style:left={area.x/width*100+'%'} style:top={area.y/height*100+'%'} style:width={area.width/width*100+'%'} style:height={area.height/height*100+'%'}></div>{/if}
   </div>
   {#if page&&(working||error||loadError||result!==null)}
    <div class="live-feedback" class:above={feedbackAbove}
      style:--result-left={area ? area.x/width*100+'%' : '12px'}
      style:--selection-top={area ? area.y/height*100+'%' : '0%'}
      style:--selection-bottom={area ? (area.y+area.height)/height*100+'%' : '0%'}>
     {@render feedback()}
    </div>
   {/if}
  </div>
 {/if}
 {#if !page}
  <div class="actions">
   <label class="file">Choose image<input aria-label="Choose image" type="file" accept="image/png,image/jpeg,image/webp,image/gif,image/bmp" on:change={choose}/></label>
   {#if url}{@render scanWhole()}{/if}
  </div>
  {@render feedback()}
 {/if}
</section>
<style>
 .scan{padding:16px 18px 18px}
 .scan.live{position:relative;width:100%;height:100%;padding:0;container-type:size}
 header{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:5px}
 h1{margin:0;font-size:19px;line-height:1.3;letter-spacing:-.02em}
 p{margin:0 0 12px;color:var(--muted);font-size:12px}
 svg{width:15px;height:15px;fill:none;stroke:currentColor;stroke-width:1.6;stroke-linecap:round}
 button,.file{position:relative;display:inline-flex;align-items:center;justify-content:center;height:30px;padding:0 10px;border:0;border-radius:6px;background:var(--raised);color:var(--ink);font-size:12px;cursor:pointer}
 button:not(:disabled):hover,.file:hover{background:#45484d}
 button,.file{transition:background-color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)),color var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1)),filter var(--drift-hover,130ms) var(--drift-ease-out,cubic-bezier(.2,.8,.2,1))}
 .close{width:28px;height:28px;padding:0;background:transparent}
 .file input{position:absolute;inset:0;width:100%;opacity:0;cursor:pointer}
 .file:focus-within{background:#454e59;color:#fff}
 .preview{display:grid;justify-items:center;margin-bottom:12px;background:#17191b;border-radius:8px;overflow:hidden}
 .image-frame{position:relative;max-width:100%;width:fit-content;line-height:0;cursor:crosshair;touch-action:none;user-select:none}
 img{display:block;max-width:100%;max-height:min(44vh,360px);width:auto;height:auto}
 .selection{position:absolute;pointer-events:none;border:2px solid white;box-shadow:0 0 0 1px black inset}
 .actions{display:flex;flex-wrap:wrap;gap:6px}
 .actions+p{margin-top:10px}
 .result{margin-top:13px;padding-top:11px;border-top:1px solid var(--edge);min-width:0}
 .result strong{display:block;overflow-wrap:anywhere}
 .payload{display:block;max-height:88px;overflow:auto;overflow-wrap:anywhere;white-space:pre-wrap;margin:5px 0 9px;color:var(--muted);user-select:text;unicode-bidi:isolate}
 .open{background:var(--accent);color:#14181b}
 .open:hover:not(:disabled){background:var(--accent);filter:brightness(1.08)}
 .live-tools{position:absolute;z-index:2;left:10px;bottom:10px;flex-wrap:wrap;gap:6px;max-width:calc(100% - 20px);margin:0;padding:5px 6px 5px 10px;border-radius:9px;background:var(--frame);box-shadow:0 3px 12px #0006;pointer-events:none}
 .live-tools span{font-size:12px;margin-right:3px}
 .live-tools button{height:27px;pointer-events:auto}
 .live .preview{position:relative;display:block;width:min(100%,var(--capture-width),calc(100cqh * var(--capture-ratio)));aspect-ratio:var(--capture-ratio);margin:0;border-radius:0}
 .live .image-frame{width:100%}
 .live img{width:100%;max-height:none}
 .live-feedback{position:absolute;z-index:1;width:min(365px,calc(100% - 16px));max-height:min(145px,calc(100% - 16px));overflow:auto;padding:10px 12px;border-radius:8px;background:var(--frame);box-shadow:0 5px 18px #0007;
  left:clamp(8px,var(--result-left),max(8px,calc(100% - 373px)));top:clamp(8px,calc(var(--selection-bottom) + 8px),max(8px,calc(100% - 145px)))}
 .live-feedback.above{top:auto;bottom:clamp(8px,calc(100% - var(--selection-top) + 8px),max(8px,calc(100% - 145px)))}
 .live-feedback p,.live-feedback .result{margin:0}
 .live-feedback p+.result{margin-top:8px}
 .live-feedback .result{padding:0;border:0}
 .live-feedback .payload{max-height:46px}
</style>
