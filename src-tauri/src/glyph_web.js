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
  let miniTrack;
  let requested = false;
  let requesting = false;
  if (window.BroadcastChannel) {
    window.BroadcastChannel = class extends window.BroadcastChannel {
      constructor(name) {
        super(name);
        if (name === "glyph-web-mini") {
          mini = this;
          miniVolume = undefined;
          miniTrack = undefined;
          requested = false;
        }
      }
      postMessage(message) {
        if (this === mini && ["sync", "state_update"].includes(message?.type)) {
          const player = message.player;
          if (typeof player?.volume === "number") miniVolume = player.volume;
          if (player && "current" in player) miniTrack = player.current;
          if (requesting && message.type === "sync") return;
        }
        return super.postMessage(message);
      }
      close() {
        if (this === mini) {
          mini = undefined;
          miniTrack = undefined;
        }
        return super.close();
      }
    };
  }

  const dispatch = (data) => mini.dispatchEvent(new MessageEvent("message", { data }));
  let artwork = { key: "", data: null };

  function albumArt(metadata) {
    const trackCover = miniTrack?.title === metadata.title && miniTrack.artist === metadata.artist
      ? miniTrack.cover_url : undefined;
    const sources = [...new Set([trackCover, ...(metadata.artwork ?? []).map(({ src }) => src)])].filter(src =>
      typeof src === "string" && src.length < 1_400_000 &&
      /^(https:|blob:|data:image\/(?:png|jpeg|webp|gif);base64,)/i.test(src)
    ).slice(0, 4);
    const key = sources.length ? JSON.stringify([metadata.title, metadata.artist, metadata.album, sources]) : "";
    if (key !== artwork.key) {
      const current = artwork = { key, data: null };
      void (async () => {
        for (const src of sources) {
          if (artwork !== current) return;
          try {
            const image = new Image();
            image.crossOrigin = "anonymous";
            image.referrerPolicy = "no-referrer";
            image.src = src;
            await image.decode();
            const canvas = document.createElement("canvas");
            canvas.width = canvas.height = 96;
            const size = Math.min(image.naturalWidth, image.naturalHeight);
            canvas.getContext("2d").drawImage(image,
              (image.naturalWidth - size) / 2, (image.naturalHeight - size) / 2,
              size, size, 0, 0, 96, 96);
            current.data = canvas.toDataURL("image/jpeg", 0.85);
            return;
          } catch {
            // Try the next artwork entry if this image is unavailable.
          }
        }
      })();
    }
    return artwork.data;
  }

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
        album: metadata.album.slice(0, 256),
        playing,
        previous: !!mini?.onmessage || !!handlers.get("previoustrack"),
        next: !!mini?.onmessage || !!handlers.get("nexttrack"),
        volume: miniVolume ?? media?.volume ?? null,
        artwork: albumArt(metadata),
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
    if ((action === "previous" || action === "next") && mini?.onmessage) {
      dispatch({ type: "cmd", cmd: action });
      return true;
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
