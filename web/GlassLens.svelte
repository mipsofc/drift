<script>
  import {onMount} from 'svelte';

  export let src;
  export let dim;
  export let menu = false;
  let canvas;
  let ready = false;

  onMount(() => {
    const parent = canvas.parentElement;
    const scene = menu ? parent.closest('.browser').querySelector('.scene') : parent.closest('.scene');
    let fuse = 0;
    let stopped = false;
    let context, resize, changes;
    const cache = {};
    const listeners = new AbortController();
    const image = new Image();
    image.src = src;

    function stop() {
      stopped = true;
      ready = false;
      resize?.disconnect();
      changes?.disconnect();
      listeners.abort();
      cache.texture?.destroy();
      context?.unconfigure();
    }

    async function start() {
      if (!navigator.gpu || !scene) return;
      const {renderer,drawGlass} = await import('./rust-glass/renderer.js');
      const [gpu] = await Promise.all([renderer(),image.decode()]);
      if (stopped || !gpu) return;
      context = canvas.getContext('webgpu');
      context.configure({device:gpu.device,format:gpu.format,alphaMode:'premultiplied'});
      const options = {signal:listeners.signal};
      gpu.signal.addEventListener('abort',stop,options);
      gpu.device.addEventListener('uncapturederror',stop,options);
      parent.addEventListener('animationend',draw,options);
      parent.addEventListener('shortcut-motion',event=>{
        fuse = event.detail;
        draw();
      },options);
      function draw() {
        if (stopped) return;
        try {
          if (menu) {
            const box = parent.getBoundingClientRect();
            const area = scene.getBoundingClientRect();
            // Keep the frosted CSS surface over chrome and scrolling menus.
            ready = box.left>=area.left && box.right<=area.right && box.bottom<=area.bottom &&
              box.bottom>area.top && parent.scrollHeight<=parent.clientHeight &&
              drawGlass(gpu,context,canvas,image,area,[box],dim,cache,0,true);
            return;
          }
          const grid = parent.querySelector('.quick-grid');
          if (!grid) return;
          const list = parent.querySelector('.suggest');
          const extra = list ? Math.max(0,list.getBoundingClientRect().bottom-parent.getBoundingClientRect().bottom)
            : grid.offsetHeight ? grid.offsetHeight + 9 : 0;
          canvas.style.height = 'calc(100% + '+(44+extra)+'px)';
          const controls = parent.querySelectorAll(list ? '.home-search' : extra
            ? '.home-search,.shortcut-toggle,.pin-main,.quick-add'
            : '.home-search,.shortcut-toggle');
          const rects = Array.from(controls)
            .filter(el=>!el.style.visibility && !el.parentElement.style.visibility)
            .map(el=>el.getBoundingClientRect());
          if (list) {
            // Replace both the search capsule and the shortcut lenses with one panel.
            const field = rects[0];
            rects[0] = new DOMRect(field.x,field.y,field.width,list.getBoundingClientRect().bottom-field.top);
          }
          ready = drawGlass(gpu,context,canvas,image,scene.getBoundingClientRect(),rects,dim,cache,fuse,!!list);
        } catch (err) {
          console.warn('Glass rendering unavailable',err);
          stop();
        }
      }
      resize = new ResizeObserver(draw);
      if (menu) {
        for (const el of [parent,canvas,scene]) resize.observe(el);
        changes = new MutationObserver(draw);
        changes.observe(parent,{attributes:true,attributeFilter:['style']});
        scene.parentElement.addEventListener('scroll',draw,options);
        return;
      }
      function observe() {
        resize.disconnect();
        for (const el of [canvas,scene,parent,...parent.querySelectorAll('.quick-grid,.pin-main,.suggest')]) resize.observe(el);
      }
      changes = new MutationObserver(records=>{
        if (records.some(r=>r.target===parent || r.target.matches('.quick-grid,.home-box'))) observe();
      });
      changes.observe(parent,{childList:true,subtree:true});
      observe();
    }
    start().catch(err=>{console.warn('Glass rendering unavailable',err);stop()});
    return stop;
  });
</script>

<canvas bind:this={canvas} class:menu class:ready aria-hidden="true"></canvas>

<style>
  canvas{position:absolute;inset:-22px;width:calc(100% + 44px);height:calc(100% + 44px);z-index:-1;pointer-events:none;display:none}
  canvas.menu{inset:0;width:100%;height:100%}
  @media (forced-colors:none) and (not (prefers-reduced-transparency:reduce)) and (not (prefers-contrast:more)){
    canvas{display:block;visibility:hidden}
    canvas.ready{visibility:visible}
  }
</style>
