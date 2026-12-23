// The YouTube Music page spike: runs at the start of every document of the page's webview.
// `window.__linea` answers the probe's questions; every answer is JSON. It reads no cookie, no
// password and no account detail (only whether someone is signed in).
(() => {
  "use strict";
  const TV = window.location.host === "www.youtube.com" && window.location.pathname.startsWith("/tv");
  if (window.top !== window || !(TV || window.location.host === "music.youtube.com")) return;
  const CSS = `
    html.linea-video, html.linea-video body { background: transparent !important; overflow: hidden !important; }
    html.linea-video .linea-player::backdrop { background: transparent !important; }
    /* Until the song's first new frame nothing is seen (not 0: WebKit then stops drawing, and no frame is
       ever reported): Linea's cover, under the page, is what shows. */
    html.linea-wait .linea-player:not(.ad-showing), html.linea-wait .linea-player:not(.ad-showing) * { opacity: 0.001 !important; }
    html.linea-video body * { visibility: hidden !important; }
    html.linea-video .linea-player { position: fixed !important; inset: 0 !important; width: 100vw !important; height: 100vh !important; z-index: 2147483647 !important; background: transparent !important; clip-path: inset(0 round var(--linea-radius, 10px)) !important; margin: 0 !important; border: 0 !important; padding: 0 !important; max-width: none !important; max-height: none !important; }
    html.linea-video.linea-square .linea-player { clip-path: none !important; }
    html.linea-video .linea-player .html5-video-container, html.linea-video .linea-player video { visibility: visible !important; }
    html.linea-video .linea-player .html5-video-container { position: absolute !important; inset: 0 !important; width: 100% !important; height: 100% !important; }
    html.linea-video .linea-player video { position: absolute !important; inset: 0 !important; width: 100% !important; height: 100% !important; transform: none !important; object-fit: contain !important; }
    /* An ad keeps everything YouTube shows with it: the skip button, the advertiser, the countdown. */
    html.linea-video .linea-player.ad-showing, html.linea-video .linea-player.ad-showing * { visibility: visible !important; }
  `;
  const player = () => (TV ? document.querySelector(".html5-video-player") : document.getElementById("movie_player"));
  const video = () => (player() && player().querySelector("video")) || document.querySelector("video");
  const ask = (name, ...args) => {
    try {
      const p = player();
      return p && typeof p[name] === "function" ? p[name](...args) : null;
    } catch (e) {
      return `error: ${e}`;
    }
  };
  // On a Mac someone is using (`__LINEA_QUIET`): next to silent, never muted (a muted page is throttled
  // in another way), from before the first sound. The clamp holds whoever sets the volume, an ad too.
  const QUIET = Boolean(window.__LINEA_QUIET);
  const LOUDEST = 0.01;
  let loudest = 0;
  if (QUIET) {
    const media = HTMLMediaElement.prototype;
    const own = Object.getOwnPropertyDescriptor(media, "volume");
    const { play } = media;
    Object.defineProperty(media, "volume", { ...own, set(value) { own.set.call(this, Math.min(value, LOUDEST)); } });
    media.play = function (...args) { own.set.call(this, Math.min(own.get.call(this), LOUDEST)); return play.apply(this, args); };
    setInterval(() => { for (const el of document.querySelectorAll("video, audio")) if (!el.paused && !el.muted) loudest = Math.max(loudest, own.get.call(el)); }, 200);
  }
  const quiet = () => (QUIET ? ask("setVolume", 1) : null);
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
  if (TV) {
    // Why the code does not come: failed requests (host, path and status only) and console errors.
    const note = (text) => state.errors.length < 14 && state.errors.push(String(text).slice(0, 220));
    const place = (url) => { try { const u = new URL(url, location.href); return u.host + u.pathname; } catch (e) { return "?"; } };
    window.addEventListener("unhandledrejection", (e) => note(`rejected ${e.reason}`));
    const { error } = console;
    console.error = (...args) => (note(`console ${args.map(String).join(" ")}`), error.apply(console, args));
    const { open, send } = XMLHttpRequest.prototype;
    XMLHttpRequest.prototype.open = function (method, url, ...rest) { this.__at = place(url); return open.call(this, method, url, ...rest); };
    XMLHttpRequest.prototype.send = function (...args) {
      this.addEventListener("loadend", () => (this.status < 200 || this.status >= 400 || /oauth|device|token/.test(this.__at)) && note(`xhr ${this.__at} ${this.status}`));
      return send.apply(this, args);
    };
    const { fetch } = window;
    window.fetch = (...args) => {
      const at = place(args[0] && args[0].url ? args[0].url : args[0]);
      return fetch.apply(window, args).then((a) => ((!a.ok || /oauth|device|token/.test(at)) && note(`fetch ${at} ${a.status}`), a), (e) => (note(`fetch ${at} ${e}`), Promise.reject(e)));
    };
  }
  /** What a home answer is, in counts: whose it is (`logged_in`), and what its cards open. No title. */
  const describeHome = (answer) => {
    const params = ((answer.responseContext || {}).serviceTrackingParams || []).flatMap((s) => s.params || []);
    const kinds = {};
    const add = (kind) => (kinds[kind] = (kinds[kind] || 0) + 1);
    const walk = (node) => {
      if (!node || typeof node !== "object") return;
      if (Array.isArray(node)) return node.forEach(walk);
      for (const key of ["musicTwoRowItemRenderer", "musicResponsiveListItemRenderer"]) {
        const card = node[key];
        if (!card) continue;
        const text = JSON.stringify(card.navigationEndpoint || card.title || card);
        const page = /MUSIC_PAGE_TYPE_(\w+)/.exec(text);
        if (/"watchEndpoint"/.test(text) || (key === "musicResponsiveListItemRenderer" && card.playlistItemData)) add("video");
        else if (/"watchPlaylistEndpoint"/.test(text)) add("mix");
        else add(page ? page[1].toLowerCase() : "other");
        return;
      }
      Object.values(node).forEach(walk);
    };
    walk(answer);
    const shelves = count(answer, "musicCarouselShelfRenderer") + count(answer, "musicImmersiveCarouselShelfRenderer");
    return { keys: Object.keys(answer).slice(0, 6), loggedIn: (params.find((p) => p.key === "logged_in") || {}).value || null, shelves, kinds, more: count(answer, "nextContinuationData") + count(answer, "continuationItemRenderer") };
  };
  // What the page itself asks and gets (its own fetch, its own session), kept in the page's memory: the
  // probe asks only for counts and shapes. `answers` keeps the last few per endpoint.
  const answers = [];
  const shape = (node, depth) => {
    if (node === null || typeof node !== "object") return typeof node;
    if (Array.isArray(node)) return node.length ? [shape(node[0], depth), `x${node.length}`] : [];
    if (depth === 0) return "{}";
    return Object.fromEntries(Object.entries(node).filter(([k]) => !/tracking|Params$|params$|clickTracking|accessibility|icon/i.test(k)).slice(0, 14).map(([k, v]) => [k, shape(v, depth - 1)]));
  };
  const collect = (node, keys, found = []) => {
    if (!node || typeof node !== "object") return found;
    if (Array.isArray(node)) { for (const child of node) collect(child, keys, found); return found; }
    for (const [k, child] of Object.entries(node)) { if (keys.includes(k)) found.push([k, child]); else collect(child, keys, found); }
    return found;
  };
  const text = (runs) => (runs && runs.runs ? runs.runs.map((r) => r.text).join("") : null);
  const first = (node, key) => (collect(node, [key])[0] || [])[1] || null;
  /** The cards of a home answer, or of a shelf's data: what opens, whether it has a title and a cover. */
  const cards = (node) => collect(node, ["musicTwoRowItemRenderer", "musicResponsiveListItemRenderer"]).map(([key, card]) => {
    const go = card.navigationEndpoint || {};
    const row = key === "musicResponsiveListItemRenderer";
    const watch = go.watchEndpoint || (row && first(card, "watchEndpoint")) || null;
    const mix = go.watchPlaylistEndpoint || null;
    const browse = go.browseEndpoint || null;
    const thumbs = first(card, "thumbnails");
    return {
      kind: watch ? "video" : mix ? "mix" : browse ? ((/MUSIC_PAGE_TYPE_(\w+)/.exec(JSON.stringify(browse)) || [])[1] || "browse").toLowerCase() : "other",
      id: watch ? watch.videoId : mix ? mix.playlistId : browse ? browse.browseId : null,
      title: Boolean(row ? first(card, "text") : text(card.title)),
      cover: Boolean(thumbs && thumbs.length && /^https:/.test(thumbs[thumbs.length - 1].url)),
      host: thumbs && thumbs.length ? new URL(thumbs[thumbs.length - 1].url).host : null,
    };
  });
  /** The songs of a list, as the answer to `browse` (album, playlist) or `next` (mix, radio) gives them. */
  const songs = (node) => collect(node, ["musicResponsiveListItemRenderer", "playlistPanelVideoRenderer"]).map(([key, row]) => ({
    key,
    id: key === "playlistPanelVideoRenderer" ? row.videoId : (row.playlistItemData || {}).videoId || (first(row, "watchEndpoint") || {}).videoId || null,
    type: (first(row, "watchEndpointMusicConfig") || {}).musicVideoType || null,
    title: Boolean(key === "playlistPanelVideoRenderer" ? text(row.title) : first(row, "text")),
    length: key === "playlistPanelVideoRenderer" ? text(row.lengthText) : text((first(row, "musicResponsiveListItemFixedColumnRenderer") || {}).text),
  }));
  // Only the probe's own ids are ever recorded: signed in, the page opens with the person's last song.
  const known = (id) => (!id ? null : (window.__LINEA_IDS || []).includes(id) ? id : "other");
  const events = [];
  const note = (kind, detail) => { events.push({ at: Date.now(), kind, ...detail }); if (events.length > 400) events.shift(); };
  /** Listens to the player once it is there (it comes after the document). */
  let heard = null;
  let ended = false;
  const listen = () => {
    const p = player();
    if (!p || p === heard || typeof p.addEventListener !== "function" || typeof p.getPlayerState !== "function") return;
    heard = p;
    p.addEventListener("onStateChange", (state) => {
      const id = known((ask("getVideoData") || {}).video_id);
      note("state", { state, id });
      // The song ended: nothing else starts until Linea says so. Signed in, the page loads the next song of
      // its own queue some 0.6 s later and plays it 0.6 s after that (measured): stopped while it loads.
      if (state === 0 && window.__linea.hold) { ended = true; ask("stopVideo"); note("held", { id }); }
      else if (ended && (state === 3 || state === 1)) { ask("stopVideo"); note("held-again", { id, state, t: video() ? video().currentTime : null }); }
    });
    p.addEventListener("onError", (code) => note("error", { code }));
  };
  let arming = 0;
  let asking = null;
  /** The first new frame of `id` after now: `fresh.at`. The player shows only then (`linea-wait`). */
  const arm = (id) => {
    const turn = ++arming;
    window.__linea.fresh = null;
    document.documentElement.classList.add("linea-wait");
    // `requestVideoFrameCallback` never fires on WebKitGTK (measured), so the signal is the same on every
    // system: the player is on this id and playing, no ad, and the video has drawn frames since.
    let drawn = null;
    const wait = () => {
      if (turn !== arming) return;
      const v = video();
      const ad = player() && player().classList.contains("ad-showing");
      const on = v && !ad && ask("getPlayerState") === 1 && (ask("getVideoData") || {}).video_id === id && v.readyState >= 2;
      const frames = on ? v.getVideoPlaybackQuality().totalVideoFrames : null;
      if (!on || drawn === null || frames < drawn) drawn = frames;
      else if (frames > drawn) {
        document.documentElement.classList.remove("linea-wait");
        window.__linea.fresh = { at: Date.now(), id, t: v.currentTime, size: [v.videoWidth, v.videoHeight] };
        return void note("fresh", { id });
      }
      setTimeout(wait, 16);
    };
    wait();
  };
  const pageHomes = [];
  if (!TV) {
    setInterval(listen, 250);
    const { fetch } = window;
    window.fetch = (...args) => {
      const url = String(args[0] && args[0].url ? args[0].url : args[0]);
      const answer = fetch.apply(window, args);
      const kind = (/\/youtubei\/v1\/(browse|next|player)\b/.exec(url) || [])[1];
      if (kind) answer.then((a) => a.clone().json()).then((body) => { answers.push({ at: Date.now(), kind, body }); if (answers.length > 12) answers.shift(); }).catch(() => {});
      if (/\/youtubei\/v1\/browse/.test(url)) answer.then((a) => a.clone().json()).then((body) => pageHomes.push(describeHome(body))).catch(() => {});
      return answer;
    };
  }
  window.__linea = {
    hold: true,
    fresh: null,
    /** The player takes a `load`: it comes about half a second after the home's shelves. */
    ready: () => Boolean(player() && typeof player().loadVideoById === "function" && ask("getPlayerState") !== null),
    /** The page asks for the home's next part when its own marker comes into sight (it may be out of the
     *  window's, and under the video): away from it first, so that coming back is a change. */
    down: () => {
      const marker = document.querySelector("ytmusic-browse-response yt-next-continuation");
      if (!marker) return { marker: false };
      document.body.scrollTop = 0;
      window.scrollTo(0, 0);
      return requestAnimationFrame(() => setTimeout(() => marker.scrollIntoView({ block: "center" }), 60)), { marker: true };
    },
    now: () => Date.now(),
    events: (since) => events.filter((e) => e.at >= since),
    /** One recipe to play: arm the first frame, load, play, and seek once the length is known. */
    start(id, at) {
      listen();
      note("start", { id });
      const had = Boolean(player() && typeof player().loadVideoById === "function");
      ended = false;
      const load = () => {
        quiet();
        ask("loadVideoById", at ? { videoId: id, startSeconds: at } : id);
        ask("unMute");
        quiet();
        ask("playVideo");
      };
      load();
      arm(id);
      asking = { id, load, at: Date.now(), still: 0, times: 0 };
      return { had, at: Date.now() };
    },
    /** Signed in, the page puts the person's last song back, paused, 2 to 4 s after it opens, over a song
     *  asked for before that (another id, or the same one stopped at -1): the song is asked for again. Called
     *  from outside, never from a timer of the page: WebKit lets `play` through only with a gesture, which a
     *  script sent by the app counts as (measured: `NotAllowedError` from a timer). */
    keep() {
      const a = asking;
      if (!a || a.times >= 6) return null;
      const has = (ask("getVideoData") || {}).video_id;
      const v = video();
      const ad = player() && player().classList.contains("ad-showing");
      const why = ad || !has ? null : has !== a.id ? "replaced" : ask("getPlayerState") === -1 && v && v.paused && !(ask("getVideoData") || {}).errorCode ? "stopped" : null;
      if (!why) return void (a.still = 0);
      a.still = a.still || Date.now();
      if (Date.now() - a.at < 600 || Date.now() - a.still < 200) return null;
      Object.assign(a, { at: Date.now(), still: 0, times: a.times + 1 });
      note("again", { why });
      a.load();
      return why;
    },
    loadOnly: (id) => (listen(), note("loadOnly", { id }), ask("loadVideoById", id), { at: Date.now() }),
    /** To `left` seconds before the end; null while the length is not known. */
    tail(left) { const d = ask("getDuration"); if (!(d > left)) return null; ask("seekTo", d - left, true); return { duration: d }; },
    /** What the page says about the video it has: what a mark in Linea's queue needs. */
    verdict() {
      const r = ask("getPlayerResponse") || {};
      const s = r.playabilityStatus || {};
      const d = r.videoDetails || {};
      const data = ask("getVideoData") || {};
      const seen = [...document.querySelectorAll(".ytp-error-content-wrap-reason, .ytp-error-content-wrap-subreason" + (cfg("LOGGED_IN") ? "" : ", ytmusic-you-there-renderer, tp-yt-paper-toast, yt-notification-action-renderer"))].map((el) => (el.innerText || "").trim().slice(0, 140)).filter(Boolean);
      return { state: ask("getPlayerState"), errorCode: data.errorCode || null, isPlayable: data.isPlayable, dataId: known(data.video_id), id: known(d.videoId), status: s.status || null, reason: s.reason || null, sub: text((first(s.errorScreen, "subreason"))) || null, messages: s.messages || null, type: d.musicVideoType || null, counterpart: r.captions ? undefined : null, thumbnails: ((d.thumbnail || {}).thumbnails || []).slice(-1).map((t) => [t.width, t.height, new URL(t.url).host])[0] || null, seen, native: video() ? [video().videoWidth, video().videoHeight] : null, playerClass: player() ? player().className.split(/\s+/).filter((c) => /error|unstarted|audio|ended|playing|paused|buffering/.test(c)) : null, appMode: { videoMode: Boolean((document.querySelector("ytmusic-player") || { hasAttribute() {} }).hasAttribute("video-mode")), playbackMode: (document.querySelector("ytmusic-player") || { getAttribute() {} }).getAttribute("playback-mode"), hasAv: Boolean(document.querySelector("ytmusic-av-toggle")), av: (document.querySelector("ytmusic-av-toggle") || { getAttribute() {} }).getAttribute("playback-mode") } };
    },
    /** The page goes somewhere by its own navigation, as a click on its own link does. */
    visit(endpoint) {
      const app = document.querySelector("ytmusic-app");
      note("go", {});
      app.dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint } }));
      return { path: location.pathname, at: Date.now() };
    },
    /** The page's own answers since `at`, in counts and shapes. */
    got: (at, depth = 0) => answers.filter((a) => a.at >= at).map((a) => {
      const cs = a.kind === "browse" ? cards(a.body) : [];
      const list = songs(a.body);
      const params = ((a.body.responseContext || {}).serviceTrackingParams || []).flatMap((s) => s.params || []);
      return { at: a.at, kind: a.kind, loggedIn: (params.find((p) => p.key === "logged_in") || {}).value || null, shelves: count(a.body, "musicCarouselShelfRenderer") + count(a.body, "musicImmersiveCarouselShelfRenderer"), cards: cs.length, whole: cs.filter((c) => c.title && c.cover && c.id).length, kinds: cs.reduce((n, c) => ((n[c.kind] = (n[c.kind] || 0) + 1), n), {}), hosts: [...new Set(cs.map((c) => c.host))], songs: list.length, playable: list.filter((x) => x.id).length, titled: list.filter((x) => x.title).length, timed: list.filter((x) => x.length).length, keys: [...new Set(list.map((x) => x.key))], types: list.reduce((n, x) => ((n[x.type] = (n[x.type] || 0) + 1), n), {}), more: collect(a.body, ["nextContinuationData", "continuationItemRenderer", "nextRadioContinuationData"]).map(([k]) => k), shape: depth ? shape(a.body.continuationContents || a.body.contents || a.body.onResponseReceivedActions || a.body, depth) : undefined };
    }),
    /** The shelves on screen, by the data the page gave them. */
    shelves() {
      return [...document.querySelectorAll("ytmusic-carousel-shelf-renderer, ytmusic-immersive-carousel-shelf-renderer")].map((el) => {
        const data = el.data || (el.polymerController && el.polymerController.data) || (el.inst && el.inst.data);
        const cs = data ? cards(data) : [];
        return { title: Boolean(data && text(first(data, "title"))), cards: cs.length, whole: cs.filter((c) => c.title && c.cover && c.id).length, kinds: cs.reduce((n, c) => ((n[c.kind] = (n[c.kind] || 0) + 1), n), {}) };
      });
    },
    /** One id of each kind from the home: what the probe opens next. Public ids, logged out only. */
    samples() {
      if (cfg("LOGGED_IN")) return { signedIn: true };
      const out = {};
      const all = [...answers.filter((a) => a.kind === "browse").flatMap((a) => cards(a.body)), ...[...document.querySelectorAll("ytmusic-carousel-shelf-renderer")].flatMap((el) => cards(el.data || (el.polymerController && el.polymerController.data) || (el.inst && el.inst.data)))];
      for (const c of all) if (c.id && !out[c.kind]) out[c.kind] = c.id;
      return out;
    },
    drawFrame() { const v = video(); const c = document.createElement("canvas"); c.width = 32; c.height = 18; const g = c.getContext("2d"); g.drawImage(v, 0, 0, 32, 18); const d = g.getImageData(0, 0, 32, 18).data; let s = [0, 0, 0]; for (let i = 0; i < d.length; i += 4) for (let k = 0; k < 3; k += 1) s[k] += d[i + k]; return s.map((n) => Math.round(n / 576)); },
    askHome() {
      state.home = "asking";
      innertube("browse", { browseId: "FEmusic_home" }).then(({ status, body }) => (state.home = { status, ...describeHome(body) })).catch((e) => (state.home = { error: String(e) }));
      window.scrollTo(0, 1e6);
      return { asked: true };
    },
    homes() {
      // The data the page gave its own shelves on screen.
      const initial = [...document.querySelectorAll("ytmusic-carousel-shelf-renderer, ytmusic-immersive-carousel-shelf-renderer")].map((el) => {
        const data = el.data || (el.polymerController && el.polymerController.data) || (el.inst && el.inst.data);
        return data ? describeHome(data).kinds : "no data";
      });
      return { own: state.home, initial, page: pageHomes, cards: document.querySelectorAll("ytmusic-two-row-item-renderer, ytmusic-responsive-list-item-renderer").length };
    },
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
        videoId: data && typeof data === "object" ? known(data.video_id) : null,
        errorCode: data && typeof data === "object" ? data.errorCode || null : null,
        t: v ? v.currentTime : null,
        paused: v ? v.paused : null,
        muted: v ? v.muted : null,
        volume: v ? v.volume : null,
        loudest: QUIET ? loudest : undefined,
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
      window.__linea.only = on;
      if (!window.__linea.watching) {
        // The page moves its player in the document (at some widths, and between its screens), and a moved
        // popover closes: it is opened again in the same turn, before anything is drawn.
        window.__linea.watching = new MutationObserver(() => {
          const p = player();
          if (window.__linea.only && p && !(p.classList.contains("linea-player") && p.matches(":popover-open"))) { note("moved", {}); window.__linea.isolate(true); }
        });
        window.__linea.watching.observe(document.documentElement, { childList: true, subtree: true });
      }
      let style = document.getElementById("linea-style");
      if (!style) {
        style = document.createElement("style");
        style.id = "linea-style";
        style.textContent = CSS;
        document.documentElement.append(style);
      }
      for (const el of document.querySelectorAll(".linea-player")) el.classList.remove("linea-player");
      const p = player();
      if (p) {
        p.classList.add("linea-player");
        // The top layer: there "fixed" is the window's, whatever an ancestor's transform or containment.
        p.popover = "manual";
        if (on !== p.matches(":popover-open")) on ? p.showPopover() : p.hidePopover();
      }
      document.documentElement.classList.toggle("linea-video", on);
      return { on, over: over() };
    },
    over: () => ({ over: over() }),
    /** The TV page: goes to a hash route, and what it drew (counts only). */
    go: (hash) => ((location.hash = hash), { hash: location.hash }),
    drawn: () => ({
      hash: location.hash.slice(0, 60),
      // Only whether a code is there, never the code.
      code: /[A-Z]{3}-[A-Z]{3}-[A-Z]{3,4}/.test(document.body.innerText || document.body.textContent),
      signIn: document.querySelectorAll("ytlr-url-sign-in-renderer").length,
      shelves: document.querySelectorAll("ytlr-shelf-renderer").length,
      tiles: document.querySelectorAll("ytlr-tile-renderer").length,
    }),
    load: (id) => TV ? { hash: (location.hash = `#/watch?v=${id}`) } : ({ load: ask("loadVideoById", id) }),
    play: () => ({ play: ask("playVideo"), unmute: ask("unMute"), quiet: quiet() }),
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
