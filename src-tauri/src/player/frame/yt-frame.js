// The frame that holds the official YouTube player (plan 5), served from http://localhost by
// player::frame. The server writes the page: this script, then the IFrame Player API's tag (or the fake
// player's), and the parent origins in <html data-parent-origins>, so the page has no inline script.
//
// The protocol with the parent page (every message is `{ linea: 1, ... }`):
// - parent → frame: `{ linea: 1, command }`, the Rust `PlayerCommand` (camelCase), taken only from
//   `window.parent` and only from the parent origins;
// - frame → parent (to the parent's origin only, see `parentOrigin`): `{ linea: 1, ready: true }` on `onReady`, and `{ linea: 1, snapshot }` on every
//   `onStateChange`, every `onError` and every 250 ms (a timer, never `requestAnimationFrame`, which
//   stops in a hidden window);
// - parent → frame `{ linea: 1, identity: true }`: the frame answers
//   `{ linea: 1, identity: { origin, referrer, playerSrc } }`, what YouTube's own frame was given (its
//   URL carries `origin` and `widget_referrer`), for the real-YouTube e2e's record. Read-only.
// The page's own scripts (the embed gate) still hear the player through `window.lineaFrame` and the
// `linea-frame:*` events.
(() => {
  "use strict";
  const SNAPSHOT_MS = 250;
  const parentOrigins = (document.documentElement.dataset.parentOrigins || "").split(" ").filter(Boolean);
  // Where the frame posts: the page's one parent origin or, when it has two (dev builds: the app's
  // scheme and the dev server), the one the browser names as this frame's parent. Never a guess: a
  // post to an origin the parent does not have is dropped with a console warning, 4 times a second.
  const ancestor = window.location.ancestorOrigins ? window.location.ancestorOrigins[0] : undefined;
  const parentOrigin = parentOrigins.length === 1 ? parentOrigins[0] : parentOrigins.find((origin) => origin === ancestor) || null;
  if (parentOrigin === null) {
    // Nothing would reach the parent (no ready, no snapshot): the player would never load. Say so once.
    console.error(
      `linea frame: no parent origin; expected one of [${parentOrigins.join(", ")}], the browser names ${ancestor === undefined ? "none" : ancestor}. The frame posts nothing.`,
    );
  }
  const frame = { player: null, parentOrigins, parentOrigin };
  window.lineaFrame = frame;
  const announce = (name, detail) => window.dispatchEvent(new CustomEvent(name, { detail }));
  /** The video of the last `load`: an error before the player has the video's data is about it. */
  let loadedId = "";

  const toParent = (message) => {
    if (parentOrigin !== null) window.parent.postMessage(Object.assign({ linea: 1 }, message), parentOrigin);
  };

  // The id is the player's own (`getVideoData()`), never the one asked for: on a change it lags the
  // `load` with the previous video's position (Task 1), and the parent must see that reading as the
  // previous video's. Only an error snapshot without any id falls back to the one asked for.
  const snapshot = (error) => {
    const player = frame.player;
    const data = player.getVideoData() || {};
    const videoId = data.video_id || (error === null ? "" : loadedId);
    if (!videoId) return null;
    return {
      videoId,
      state: player.getPlayerState(),
      currentTimeS: player.getCurrentTime(),
      durationS: player.getDuration(),
      nowMs: Date.now(),
      error,
      title: data.title || null,
      author: data.author || null,
    };
  };

  const report = (error) => {
    const taken = snapshot(error === undefined ? null : error);
    if (taken) toParent({ snapshot: taken });
  };

  const run = (command) => {
    const player = frame.player;
    switch (command.command) {
      case "load": {
        loadedId = command.videoId;
        const args = { videoId: command.videoId, startSeconds: command.startMs / 1000 };
        if (command.play) player.loadVideoById(args);
        else player.cueVideoById(args);
        break;
      }
      case "play":
        player.playVideo();
        break;
      case "pause":
        player.pauseVideo();
        break;
      case "seek":
        player.seekTo(command.positionMs / 1000, true);
        break;
      case "stop":
        player.stopVideo();
        break;
    }
  };

  const identity = () => {
    const iframe = frame.player.getIframe ? frame.player.getIframe() : null;
    return { origin: window.location.origin, referrer: document.referrer, playerSrc: iframe ? iframe.src : null };
  };

  window.addEventListener("message", (event) => {
    if (event.source !== window.parent || !parentOrigins.includes(event.origin)) return;
    const data = event.data;
    if (!data || data.linea !== 1 || !frame.player) return;
    if (data.identity === true) toParent({ identity: identity() });
    else if (data.command) run(data.command);
  });

  // The API calls this global once it has loaded.
  window.onYouTubeIframeAPIReady = () => {
    frame.player = new YT.Player("player", {
      width: "100%",
      height: "100%",
      // Only these: nothing hides, skips or blocks ads, and the YouTube controls stay on.
      playerVars: {
        playsinline: 1,
        enablejsapi: 1,
        origin: window.location.origin,
        widget_referrer: "https://app.linea.desktop",
      },
      events: {
        onReady: () => {
          announce("linea-frame:ready", frame.player);
          toParent({ ready: true });
          window.setInterval(() => report(null), SNAPSHOT_MS);
        },
        onStateChange: (event) => {
          announce("linea-frame:state", event.data);
          report(null);
        },
        onError: (event) => {
          announce("linea-frame:error", event.data);
          report(event.data);
        },
      },
    });
  };
})();
