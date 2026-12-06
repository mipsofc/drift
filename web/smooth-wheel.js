export function smoothWheel(root, reducedMotion) {
  const systemMotion = matchMedia('(prefers-reduced-motion: reduce)');
  let scroller = null;
  let target = 0;
  let frame = 0;
  let lastTime = 0;

  function cancel() {
    cancelAnimationFrame(frame);
    frame = 0;
    scroller = null;
  }

  function advance(time) {
    if (!scroller?.isConnected || !scroller.clientHeight) {
      cancel();
      return;
    }
    target = Math.min(target, scroller.scrollHeight - scroller.clientHeight);
    const position = scroller.scrollTop;
    const remaining = target - position;
    if (Math.abs(remaining) < 1) {
      scroller.scrollTop = target;
      cancel();
      return;
    }
    const elapsed = Math.max(1, time - lastTime);
    lastTime = time;
    // Preserve a subpixel remainder by moving at least one rendered pixel.
    scroller.scrollTop = position + Math.sign(remaining) *
      Math.max(1, Math.abs(remaining) * (1 - Math.exp(-elapsed / 42)));
    frame = requestAnimationFrame(advance);
  }

  function wheel(event) {
    const { deltaMode, deltaX, deltaY, wheelDeltaY } = event;
    // Leave precision touchpad gestures, horizontal scrolling and zoom native.
    const discrete = deltaMode !== 0 || (Math.abs(deltaY) >= 40 && Number.isInteger(deltaY) &&
      (wheelDeltaY == null || wheelDeltaY % 120 === 0));
    if (reducedMotion || systemMotion.matches || !discrete || !event.cancelable ||
        event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey ||
        !deltaY || Math.abs(deltaX) > 0) {
      cancel();
      return;
    }

    for (const element of event.composedPath()) {
      if (!(element instanceof HTMLElement)) continue;
      const limit = element.scrollHeight - element.clientHeight;
      if (limit > 1) {
        const style = getComputedStyle(element);
        if (style.overflowY === 'auto' || style.overflowY === 'scroll') {
          const position = element.scrollTop;
          if ((deltaY > 0 && position < limit - 1) || (deltaY < 0 && position > 1)) {
            event.preventDefault();
            const step = deltaMode === 1 ? parseFloat(style.lineHeight) || 16
              : deltaMode === 2 ? element.clientHeight : 1;
            const base = element === scroller && Math.sign(target - position) === Math.sign(deltaY)
              ? target : position;
            target = Math.min(limit, Math.max(0, base + deltaY * step));
            scroller = element;
            if (!frame) {
              lastTime = performance.now();
              frame = requestAnimationFrame(advance);
            }
            return;
          }
          if (style.overscrollBehaviorY !== 'auto') break;
        }
      }
      if (element === root) break;
    }
    cancel();
  }

  root.addEventListener('wheel', wheel, { passive: false });
  root.addEventListener('pointerdown', cancel);
  root.addEventListener('keydown', cancel);
  systemMotion.addEventListener('change', cancel);
  return {
    update(value) { reducedMotion = value; cancel(); },
    destroy() {
      cancel();
      root.removeEventListener('wheel', wheel);
      root.removeEventListener('pointerdown', cancel);
      root.removeEventListener('keydown', cancel);
      systemMotion.removeEventListener('change', cancel);
    },
  };
}
