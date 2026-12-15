<script>
  import {onDestroy} from 'svelte';

  export let reduceMotion;
  let toggle, tray, open = false;
  let frame = 0, previous = 0;
  const springs = new Map();
  const systemMotion = matchMedia('(prefers-reduced-motion: reduce)');

  // SplitButton timing and fusion from MasterKPG/rust-glass, widgets/button.rs.
  // Preserve each drop's velocity when the user reverses the animation.
  function animate(now) {
    const dt = Math.max(0, Math.min(.05, (now - previous) / 1000));
    previous = now;
    const target = Number(open);
    const instant = reduceMotion || systemMotion.matches;
    const grid = tray.firstElementChild;
    const items = Array.from(grid.children);
    let moving = false, lead = 0, tail = 1;
    const positions = items.map((el, i) => {
      const state = springs.get(el) ?? {t:1-target, v:0};
      springs.set(el, state);
      const frequency = 2 * Math.PI / (.40 + .055 * Math.min(i, 6));
      for (let left = dt; left > 0; left -= 1/120) {
        const step = Math.min(left, 1/120);
        state.v += (frequency ** 2 * (target-state.t) - 1.44 * frequency * state.v) * step;
        state.t += state.v * step;
      }
      if (instant || (Math.abs(target-state.t)<.001 && Math.abs(state.v)<.03)) {
        state.t = target;
        state.v = 0;
      }
      const t = Math.max(0, Math.min(1, state.t));
      const dx = grid.clientWidth/2 - el.offsetLeft - el.offsetWidth/2;
      const dy = toggle.offsetHeight/2 - tray.offsetTop - el.offsetTop - el.offsetHeight/2;
      // Stop drawing the second lens once its rim is inside the arrow.
      // Waiting for the last spring oscillation leaves a visible inner ring.
      const scale = .45+.55*t;
      const inside = Math.hypot(dx,dy)*t + el.offsetWidth*scale/2 <= toggle.offsetWidth/2;
      if (!open && inside) {
        state.t = 0;
        state.v = 0;
      }
      if (state.t!==target || state.v!==0) moving = true;
      lead = Math.max(lead,t);
      tail = Math.min(tail,t);
      return {el, t, inside, scale, x:dx*(1-state.t), y:dy*(1-state.t)};
    });
    for (const {el,t,inside,scale,x,y} of positions) {
      el.style.visibility = inside ? 'hidden' : '';
      el.style.transform = moving ? 'translate('+x+'px,'+y+'px) scale('+scale+')' : '';
      el.style.setProperty('--drop-opacity',Math.max(0,Math.min(1,(t-.52)/.36)));
    }
    tray.hidden = !open && !moving;
    tray.inert = !open || (moving && tail<.6);
    tray.parentElement.classList.toggle('moving',moving);
    const smooth = x => {const t=Math.min(1,Math.max(0,x));return t*t*(3-2*t)};
    const fuse = 22*smooth(lead/.25)*(1-smooth((tail-.55)/.41));
    tray.dispatchEvent(new CustomEvent('shortcut-motion',{bubbles:true,detail:fuse}));
    frame = moving ? requestAnimationFrame(animate) : 0;
    if (!moving) springs.clear();
  }

  function change() {
    open = !open;
    tray.hidden = false;
    if (!frame) {
      previous = performance.now();
      animate(previous);
    }
  }

  function escape(event) {
    if (open && event.key==='Escape' && (toggle===event.target || tray.contains(event.target))) {
      event.stopPropagation();
      toggle.focus();
      change();
    }
  }
  onDestroy(()=>cancelAnimationFrame(frame));
</script>

<svelte:window on:keydown|capture={escape}/>
<div class="shortcut-drop">
  <!-- Blend overlapping solid buttons when the GPU glass layer is off. -->
  <svg class="filter-defs" width="0" height="0" aria-hidden="true">
    <defs>
      <filter id="shortcut-fusion" x="-10%" y="-50%" width="120%" height="1600%" color-interpolation-filters="sRGB">
        <feGaussianBlur in="SourceGraphic" stdDeviation="4" result="soft"/>
        <feColorMatrix in="soft" mode="matrix" values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 22 -10" result="bridge"/>
        <feComposite in="SourceGraphic" in2="bridge" operator="over"/>
      </filter>
    </defs>
  </svg>
  <button type="button" class="shortcut-toggle" bind:this={toggle} aria-expanded={open}
    aria-controls="shortcut-tray" aria-label="Shortcuts" title={open?'Hide shortcuts':'Show shortcuts'} on:click={change}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>
  </button>
  <div bind:this={tray} id="shortcut-tray" hidden inert><slot/></div>
</div>

<style>
  .shortcut-drop{position:relative;margin-top:12px;display:grid;justify-items:center}
  .shortcut-toggle{
    position:relative;z-index:1;display:grid;place-items:center;width:36px;height:36px;
    border:0;border-radius:50%;padding:0;background:#24262a;color:var(--ink);cursor:pointer;
    transition:background-color var(--ui-motion)
  }
  .shortcut-toggle:hover{background:#35383d}
  .shortcut-toggle:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
  .filter-defs{position:absolute;pointer-events:none}
  :global(.browser:not(.liquid-glass)) .shortcut-drop:global(.moving){filter:url(#shortcut-fusion)}
  .shortcut-toggle svg{width:19px;height:19px;fill:none;stroke:currentColor;stroke-linecap:round;stroke-linejoin:round;stroke-width:2;
    transition:transform 400ms cubic-bezier(.2,1.45,.35,1)}
  .shortcut-toggle[aria-expanded=true] svg{transform:rotate(180deg)}
  #shortcut-tray{position:absolute;top:calc(100% + 9px);left:0;right:0}
  .shortcut-drop:global(.moving) :global(.quick-grid :is(.pin-main b,.quick-add svg)){opacity:var(--drop-opacity);transition:none}
  @media (forced-colors:none) and (not (prefers-reduced-transparency:reduce)) and (not (prefers-contrast:more)){
    :global(.liquid-glass) .shortcut-toggle{
      background:rgb(22 26 32/.38);backdrop-filter:blur(6px) saturate(135%);box-shadow:var(--glass-edge);color:white
    }
    :global(.home-inner:has(> canvas.ready)) .shortcut-toggle{background:transparent;backdrop-filter:none;box-shadow:none}
    :global(.liquid-glass) .shortcut-toggle:hover{background-color:rgb(255 255 255/.16)}
    :global(.liquid-glass) .shortcut-toggle svg{filter:drop-shadow(0 1px 3px rgb(0 0 0/.55))}
  }
</style>
