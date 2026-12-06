(() => {
  const isPlayer = () => location.origin === "https://glyph.my" &&
    (location.pathname === "/web" || location.pathname.startsWith("/web/"));
  const session = navigator.mediaSession;
  if (window !== window.top || !isPlayer() || !session) return;

  // Media Session exposes metadata but does not expose registered handlers.
  const handlers = new Map();
  const register = session.setActionHandler.bind(session);
  session.setActionHandler = (action, handler) => {
    register(action, handler);
    handlers.set(action, handler);
  };

  // Glyph can play detached audio elements. Remember the active one for
  // volume when the web mini-player channel is unavailable.
  let audio;
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () {
    audio = new WeakRef(this);
    return play.call(this);
  };

  let mini;
  let miniVolume;
  let requested = false;
  let requesting = false;
  if (window.BroadcastChannel) {
    window.BroadcastChannel = class extends window.BroadcastChannel {
      constructor(name) {
        super(name);
        if (name === "glyph-web-mini") {
          mini = this;
          miniVolume = undefined;
          requested = false;
        }
      }
      postMessage(message) {
        if (this === mini && ["sync", "state_update"].includes(message?.type)) {
          const player = message.player;
          if (typeof player?.volume === "number") miniVolume = player.volume;
          if (requesting && message.type === "sync") return;
        }
        return super.postMessage(message);
      }
      close() {
        if (this === mini) mini = undefined;
        return super.close();
      }
    };
  }

  const dispatch = (data) => mini.dispatchEvent(new MessageEvent("message", { data }));
  Object.defineProperty(window, "__driftGlyph", { value(action, volume) {
    if (!isPlayer()) return null;
    const media = audio?.deref() ?? document.querySelector("audio,video");
    const metadata = session.metadata;
    const playing = session.playbackState === "playing" ||
      (session.playbackState === "none" && !!media && !media.paused && !media.ended);
    if (action === undefined) {
      if (!metadata?.title || (!playing && session.playbackState !== "paused" &&
          (!media || media.ended || !media.currentSrc))) return null;
      if (playing && mini?.onmessage && !requested) {
        requested = requesting = true;
        try { dispatch({ type: "request_sync" }); }
        finally { requesting = false; }
      }
      return {
        title: metadata.title.slice(0, 256),
        artist: metadata.artist.slice(0, 256),
        playing,
        previous: !!handlers.get("previoustrack"),
        next: !!handlers.get("nexttrack"),
        volume: miniVolume ?? media?.volume ?? null,
      };
    }
    if (action === "volume" && Number.isFinite(volume) && volume >= 0 && volume <= 1) {
      if (mini?.onmessage) {
        dispatch({ type: "cmd", cmd: "set_volume", args: { volume } });
        miniVolume = volume;
        return true;
      }
      if (media) {
        media.volume = volume;
        return true;
      }
      return false;
    }
    const names = { play: "play", pause: "pause", previous: "previoustrack", next: "nexttrack" };
    const name = names[action];
    if (name && handlers.get(name)) {
      if ((action === "play" && playing) || (action === "pause" && !playing)) return true;
      handlers.get(name)({ action: name });
      return true;
    }
    if (media && action === "play") {
      media.play().catch(() => {});
      return true;
    }
    if (media && action === "pause") {
      media.pause();
      return true;
    }
    return false;
  } });
})();
