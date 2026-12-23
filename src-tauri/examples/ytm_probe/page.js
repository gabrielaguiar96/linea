// The YouTube Music page spike: runs at the start of every document of the page's webview.
// `window.__linea` answers the probe's questions; every answer is JSON. It reads no cookie, no
// password and no account detail (only whether someone is signed in).
(() => {
  "use strict";
  if (window.top !== window || window.location.host !== "music.youtube.com") return;
  const CSS = `
    html.linea-video, html.linea-video body { background: #000 !important; overflow: hidden !important; }
    html.linea-video body * { visibility: hidden !important; }
    html.linea-video #movie_player { position: fixed !important; inset: 0 !important; width: 100vw !important; height: 100vh !important; z-index: 2147483647 !important; background: #000 !important; }
    html.linea-video #movie_player .html5-video-container, html.linea-video #movie_player video { visibility: visible !important; }
    html.linea-video #movie_player video { position: fixed !important; inset: 0 !important; width: 100vw !important; height: 100vh !important; object-fit: contain !important; }
    /* A transform, a filter or a containment on an ancestor would make it the place of "fixed". */
    html.linea-video .linea-around { transform: none !important; filter: none !important; perspective: none !important; contain: none !important; will-change: auto !important; backdrop-filter: none !important; container-type: normal !important; clip-path: none !important; opacity: 1 !important; }
    /* An ad keeps everything YouTube shows with it: the skip button, the advertiser, the countdown. */
    html.linea-video #movie_player.ad-showing, html.linea-video #movie_player.ad-showing * { visibility: visible !important; }
  `;
  const player = () => document.getElementById("movie_player");
  const video = () => document.querySelector("#movie_player video") || document.querySelector("video");
  const ask = (name, ...args) => {
    try {
      const p = player();
      return p && typeof p[name] === "function" ? p[name](...args) : null;
    } catch (e) {
      return `error: ${e}`;
    }
  };
  const cfg = (key) => {
    try {
      return window.ytcfg && window.ytcfg.get ? window.ytcfg.get(key) : null;
    } catch (e) {
      return null;
    }
  };
  const describe = (el) => (el ? `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ""}${typeof el.className === "string" && el.className ? `.${el.className.trim().split(/\s+/).slice(0, 2).join(".")}` : ""}` : null);
  /** What is drawn over the video: every visible element, not the video nor one of its ancestors, that
   *  has a box inside the window and paints something (text, a background, an image). */
  const over = () => {
    const v = video();
    const found = [];
    if (!v) return found;
    for (const el of document.body.querySelectorAll("*")) {
      if (el === v || el.contains(v)) continue;
      const style = getComputedStyle(el);
      if (style.visibility !== "visible" || style.display === "none" || Number(style.opacity) === 0) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 2 || r.height < 2 || r.right <= 0 || r.bottom <= 0 || r.left >= innerWidth || r.top >= innerHeight) continue;
      const text = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
      const paints = text || ["IMG", "SVG", "CANVAS", "BUTTON"].includes(el.tagName.toUpperCase()) || style.backgroundImage !== "none" || !/rgba\(0, 0, 0, 0\)|transparent/.test(style.backgroundColor);
      if (paints) found.push(describe(el));
      if (found.length >= 12) break;
    }
    return found;
  };
  /** One InnerTube call as the page itself makes it: its own key, client and session. */
  const innertube = async (endpoint, fields) => {
    const headers = { "content-type": "application/json" };
    const response = await fetch(`/youtubei/v1/${endpoint}?prettyPrint=false`, {
      method: "POST",
      credentials: "include",
      headers,
      body: JSON.stringify({ context: cfg("INNERTUBE_CONTEXT"), ...fields }),
    });
    return { status: response.status, body: await response.json() };
  };
  const count = (value, key) => {
    let n = 0;
    const walk = (node) => {
      if (!node || typeof node !== "object") return;
      if (Array.isArray(node)) return node.forEach(walk);
      for (const [k, child] of Object.entries(node)) {
        if (k === key) n += 1;
        walk(child);
      }
    };
    walk(value);
    return n;
  };
  const state = { home: null, radio: null, errors: [] };
  window.addEventListener("error", (e) => state.errors.length < 5 && state.errors.push(String(e.message).slice(0, 120)));
  window.__linea = {
    snapshot() {
      const v = video();
      const r = v ? v.getBoundingClientRect() : null;
      const data = ask("getVideoData");
      const p = player();
      return {
        at: Date.now(),
        path: location.pathname,
        ready: document.readyState,
        signedIn: cfg("LOGGED_IN"),
        player: Boolean(p),
        state: ask("getPlayerState"),
        videoId: data && typeof data === "object" ? data.video_id : null,
        errorCode: data && typeof data === "object" ? data.errorCode || null : null,
        t: v ? v.currentTime : null,
        paused: v ? v.paused : null,
        muted: v ? v.muted : null,
        volume: v ? v.volume : null,
        readyState: v ? v.readyState : null,
        native: v ? [v.videoWidth, v.videoHeight] : null,
        frames: v && v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality().totalVideoFrames : null,
        rect: r ? [r.left, r.top, r.width, r.height].map(Math.round) : null,
        window: [innerWidth, innerHeight, devicePixelRatio],
        hidden: document.hidden,
        ad: Boolean(p && p.classList.contains("ad-showing")),
        errors: state.errors,
      };
    },
    isolate(on) {
      let style = document.getElementById("linea-style");
      if (!style) {
        style = document.createElement("style");
        style.id = "linea-style";
        style.textContent = CSS;
        document.documentElement.append(style);
      }
      for (const el of document.querySelectorAll(".linea-around")) el.classList.remove("linea-around");
      for (let el = video(); el && el !== document.documentElement; el = el.parentElement) if (el !== video() && el !== player()) el.classList.add("linea-around");
      document.documentElement.classList.toggle("linea-video", on);
      return { on, over: over() };
    },
    over: () => ({ over: over() }),
    load: (id) => ({ load: ask("loadVideoById", id) }),
    play: () => ({ play: ask("playVideo"), unmute: ask("unMute") }),
    pause: () => ({ pause: ask("pauseVideo") }),
    next: () => ({ next: ask("nextVideo") }),
    /** Asks for the home (the recommendations) and a song's radio; `asked` reads the answers. */
    askLists(id) {
      state.home = state.radio = "asking";
      innertube("browse", { browseId: "FEmusic_home" })
        .then(({ status, body }) => (state.home = { status, shelves: count(body, "musicCarouselShelfRenderer"), items: count(body, "musicTwoRowItemRenderer") + count(body, "musicResponsiveListItemRenderer") }))
        .catch((e) => (state.home = { error: String(e) }));
      innertube("next", { videoId: id, playlistId: `RDAMVM${id}`, isAudioOnly: true, enablePersistentPlaylistPanel: true })
        .then(({ status, body }) => (state.radio = { status, songs: count(body, "playlistPanelVideoRenderer") }))
        .catch((e) => (state.radio = { error: String(e) }));
      return { asked: true };
    },
    asked: () => ({ home: state.home, radio: state.radio }),
  };
})();
