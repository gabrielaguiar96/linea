// The frame that holds the official YouTube player (plan 5), served from http://localhost by
// player::frame. The server writes the page: this script, then the IFrame Player API's tag (or the fake
// player's), and the parent origins in <html data-parent-origins>, so the page has no inline script.
//
// The protocol with the parent page (every message is `{ linea: 1, ... }`):
// - parent → frame: `{ linea: 1, command }`, the Rust `PlayerCommand` (camelCase), taken only from
//   `window.parent` and only from the parent origins;
// - frame → parent (to the parent's origin only, see `parentOrigin`): `{ linea: 1, ready: true }` on `onReady`, and `{ linea: 1, snapshot }` on every
//   `onStateChange`, every `onError` (a 150 once its error code is known, see ERROR_CODE_WAIT_MS) and every 250 ms (a timer, never `requestAnimationFrame`, which
//   stops in a hidden window).
// The page's own scripts (the embed gate) still hear the player through `window.lineaFrame` and the
// `linea-frame:*` events.
(() => {
  "use strict";
  const SNAPSHOT_MS = 250;
  // On YouTube's anti-bot screen `onError` fires with 150 before `getVideoData().errorCode` is "auth":
  // empty at the call in 31 of 31 errors on Linux and on Windows, "auth" 250 ms later in all of them
  // (embed gate, run 49715929081). A 150 with no code yet goes to the parent when the code is there,
  // when the player's data names another video (the next load is out), or after ERROR_CODE_WAIT_MS
  // with no code: then it is a 150 without one, the video's own embed block (`error_rule`).
  const ERROR_CODE_WAIT_MS = 1000;
  const ERROR_CODE_POLL_MS = 50;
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
  const UNSTARTED = -1;
  const ENDED = 0;
  const PAUSED = 2;
  /** The last `load` (its `loadId`, its video and how many times it came to its end) and the one before it:
   *  every reading is tagged with the load it belongs to. */
  let loaded = { loadId: 0, videoId: "", ends: 0 };
  let previous = loaded;
  /** The player said something since the last `load`: it took that load. A pause or an end does not say so:
   *  the run before may still be telling of its own. */
  let heardSinceLoad = false;
  /** The state last read, whatever the load: `ends` goes up only when the video comes to its end. */
  let lastState = UNSTARTED;

  const toParent = (message) => {
    if (parentOrigin !== null) window.parent.postMessage(Object.assign({ linea: 1 }, message), parentOrigin);
  };

  // The id is the player's own (`getVideoData()`), never the one asked for: on a change it lags the
  // `load` with the previous video's position (Task 1), and the parent must see that reading as the
  // previous video's. With no id at all (no data yet, or a load that never got any: the anti-bot
  // screen's second form stays at −1), the reading names the last load's video, so the parent still
  // hears a load that never starts.
  // Every reading is tagged with the load it belongs to (`loadId`), and says how many times that load came to
  // its end (`ends`: an ENDED read again and again is one). It is the last load, unless the player has not
  // taken it yet, and tells of the one before:
  // - the player's data still names another video than the last load's;
  // - or the last load is the same video again and the player has said nothing since it: its data cannot tell
  //   the two loads apart. Every error measured came after a state change of its own load (state 3 at
  //   12–194 ms, the error after it: embed gate, run 49715929081). An unstarted reading is the last load's
  //   all the same: a load that never starts changes no state, and the parent must hear of it.
  // The title and author go only when the player's data is that video's.
  const snapshot = (error) => {
    const player = frame.player;
    const data = player.getVideoData() || {};
    const videoId = data.video_id || loaded.videoId;
    if (!videoId) return null;
    const state = player.getPlayerState();
    const replayed = previous.loadId > 0 && previous.videoId === loaded.videoId;
    const late = videoId !== loaded.videoId || (replayed && !heardSinceLoad && (error !== null || state !== UNSTARTED));
    const load = late ? previous : loaded;
    if (state === ENDED && lastState !== ENDED) load.ends += 1;
    lastState = state;
    const own = data.video_id === videoId;
    const rate = typeof player.getPlaybackRate === "function" ? player.getPlaybackRate() : 1;
    return {
      videoId,
      state,
      currentTimeS: player.getCurrentTime(),
      durationS: player.getDuration(),
      nowMs: Date.now(),
      error,
      errorCode: typeof data.errorCode === "string" ? data.errorCode : null,
      rate: typeof rate === "number" ? rate : 1,
      loadId: load.loadId,
      ends: load.ends,
      title: (own && data.title) || null,
      author: (own && data.author) || null,
    };
  };

  const report = (error) => {
    const taken = snapshot(error === undefined ? null : error);
    if (taken) toParent({ snapshot: taken });
  };

  /** `onError`: the reading taken now (its video and load), sent once its error code is known. */
  const reportError = (code) => {
    const taken = snapshot(code);
    if (!taken) return;
    if (code !== 150 || taken.errorCode !== null) {
      toParent({ snapshot: taken });
      return;
    }
    const since = Date.now();
    const poll = () => {
      const data = frame.player.getVideoData() || {};
      const moved = !!data.video_id && data.video_id !== taken.videoId;
      const errorCode = !moved && typeof data.errorCode === "string" ? data.errorCode : null;
      if (errorCode !== null || moved || Date.now() - since >= ERROR_CODE_WAIT_MS) {
        toParent({ snapshot: Object.assign({}, taken, { errorCode }) });
      } else {
        window.setTimeout(poll, ERROR_CODE_POLL_MS);
      }
    };
    window.setTimeout(poll, ERROR_CODE_POLL_MS);
  };

  const run = (command) => {
    const player = frame.player;
    switch (command.command) {
      case "load": {
        previous = loaded;
        loaded = { loadId: typeof command.loadId === "number" ? command.loadId : 0, videoId: command.videoId, ends: 0 };
        heardSinceLoad = false;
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

  window.addEventListener("message", (event) => {
    if (event.source !== window.parent || !parentOrigins.includes(event.origin)) return;
    const data = event.data;
    if (!data || data.linea !== 1 || !data.command || !frame.player) return;
    run(data.command);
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
          if (event.data !== ENDED && event.data !== PAUSED) heardSinceLoad = true;
          announce("linea-frame:state", event.data);
          report(null);
        },
        onError: (event) => {
          announce("linea-frame:error", event.data);
          reportError(event.data);
        },
      },
    });
  };
})();
