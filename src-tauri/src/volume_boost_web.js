(() => {
  // Drift volume boost. This script is installed on every page but stays
  // completely inert at 100% on a fresh document: it creates no
  // AudioContext, patches nothing, and installs no observers until Drift
  // first applies a level other than 100.
  let percent = 100;
  let active = false;
  let ctx = null;
  let gain = null;
  let observer = null;
  const routed = new WeakSet();
  const listened = new WeakSet();
  const frameListened = new WeakSet();

  const clampPercent = value => {
    const n = Math.round(Number(value));
    return Number.isFinite(n) ? Math.min(600, Math.max(0, n)) : 100;
  };

  function mediaUrl(el) {
    if (el.currentSrc) return el.currentSrc;
    if (el.src) return el.src;
    const source = el.querySelector("source[src]");
    return source ? source.src : "";
  }

  // "eligible" can be routed through Web Audio without silencing it:
  // same-origin, blob/data, or cross-origin with an explicit CORS mode.
  // Cross-origin media without CORS would be tainted and go silent when
  // routed, so it is reported as "blocked" and never routed.
  function eligibility(el) {
    const raw = mediaUrl(el);
    if (!raw) return "pending";
    let url;
    try { url = new URL(raw, document.baseURI); } catch { return "blocked"; }
    if (url.protocol === "blob:" || url.protocol === "data:") return "eligible";
    if (url.origin === location.origin) return "eligible";
    if (el.crossOrigin === "anonymous" || el.crossOrigin === "use-credentials") return "eligible";
    return "blocked";
  }

  function ensureGraph() {
    if (ctx) return true;
    const AudioCtor = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtor) return false;
    try {
      ctx = new AudioCtor();
      gain = ctx.createGain();
      gain.gain.value = percent / 100;
      gain.connect(ctx.destination);
    } catch {
      ctx = null;
      gain = null;
      return false;
    }
    return true;
  }

  function route(el) {
    if (routed.has(el)) return true;
    if (!ensureGraph()) return false;
    try {
      const source = ctx.createMediaElementSource(el);
      source.connect(gain);
      routed.add(el);
      if (ctx.state === "suspended") ctx.resume().catch(() => {});
      return true;
    } catch {
      // Already routed elsewhere (e.g. by the page itself); leave it alone.
      return false;
    }
  }

  function addStatus(into, other) {
    into.routed += other.routed;
    into.eligible += other.eligible;
    into.blocked += other.blocked;
    into.pending += other.pending;
    into.media += other.media;
    into.crossOriginFrames += other.crossOriginFrames;
    return into;
  }

  // Counts this frame's subtree media. Same-origin frames that carry their
  // own copy of this script (the normal case: it runs in every frame) are
  // delegated to, so their media is routed in their own realm. Cross-origin
  // frames cannot be inspected and are counted separately.
  function scan(win, activate, seen, into) {
    let doc;
    try { doc = win.document; } catch { into.crossOriginFrames++; return into; }
    if (!doc || seen.has(win)) return into;
    seen.add(win);

    for (const el of doc.querySelectorAll("audio,video")) {
      into.media++;
      if (active && !listened.has(el)) {
        listened.add(el);
        el.addEventListener("loadstart", () => activateSubtree());
      }
      if (routed.has(el)) { into.routed++; continue; }
      const state = eligibility(el);
      if (state === "eligible") {
        if (activate && route(el)) into.routed++;
        else if (activate) into.blocked++;
        else into.eligible++;
      } else if (state === "blocked") {
        into.blocked++;
      } else {
        into.pending++;
      }
    }

    for (const frame of doc.querySelectorAll("iframe")) {
      let child;
      try { child = frame.contentWindow; } catch { child = null; }
      if (!child) { into.crossOriginFrames++; continue; }
      if (active && !frameListened.has(frame)) {
        frameListened.add(frame);
        // A frame navigation gives the child a fresh, inactive copy of this
        // script; re-apply the current level when it finishes loading.
        frame.addEventListener("load", () => activateSubtree());
      }
      let childBoost;
      try { childBoost = child.__driftVolumeBoost; } catch { childBoost = undefined; }
      if (typeof childBoost === "function" && child !== win) {
        try {
          const childStatus = activate ? childBoost(percent) : childBoost("status");
          if (childStatus) addStatus(into, childStatus);
          continue;
        } catch {
          into.crossOriginFrames++;
          continue;
        }
      }
      scan(child, activate, seen, into);
    }
    return into;
  }

  function collect(activate) {
    const into = { routed: 0, eligible: 0, blocked: 0, pending: 0, media: 0, crossOriginFrames: 0 };
    return scan(window, activate, new Set(), into);
  }

  function activateSubtree() {
    if (!active) return;
    ensureGraph();
    if (gain) gain.gain.setTargetAtTime(percent / 100, ctx.currentTime, 0.03);
    collect(true);
  }

  function installObserver() {
    if (observer) return;
    observer = new MutationObserver(() => activateSubtree());
    observer.observe(document, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["src", "crossorigin"],
    });
    window.addEventListener("load", () => activateSubtree());
  }

  function status() {
    const counts = collect(false);
    return {
      percent,
      active,
      routed: counts.routed,
      eligible: counts.eligible,
      blocked: counts.blocked,
      pending: counts.pending,
      media: counts.media,
      crossOriginFrames: counts.crossOriginFrames,
      gain: gain ? gain.gain.value : null,
      ctxState: ctx ? ctx.state : null,
    };
  }

  Object.defineProperty(window, "__driftVolumeBoost", {
    configurable: true,
    value(argument) {
      if (argument === "status") return status();
      const next = clampPercent(argument);
      if (next === 100 && !active) {
        // Fresh page at 100%: do not touch the audio at all.
        percent = 100;
        return status();
      }
      percent = next;
      active = true;
      installObserver();
      ensureGraph();
      if (gain) gain.gain.setTargetAtTime(percent / 100, ctx.currentTime, 0.03);
      if (ctx && ctx.state === "suspended") ctx.resume().catch(() => {});
      collect(true);
      return status();
    },
  });
})();
