// Linea's side of the YouTube Music page: runs at the start of every document of the page's webview, and does
// something only in the page itself (`window.__LINEA_ORIGIN`, which the Rust side sets first). The page has no way
// into Linea: the Rust side evaluates `window.__linea.*`, and takes only what `snapshot` and `answers` return.
//
//   snapshot()                       what the page is doing, read every 250 ms (`Snapshot` in reading.rs)
//   load(id, play, startMs, loadId)  a song, playing or waiting at `startMs`
//   again(loadId)                    the same load once more; see below
//   play() pause() seek(ms) stop()   of that song; after `stop` there is none
//   only(on, radius)                 nothing but the video, with corners of `radius` px (0: square)
//   home(again) radio(id) open(id)   asks for the Home (the one the page came with, or a new one), a song's radio,
//                                    the songs of an album, playlist or mix; each returns its number
//   answers(n)                       `{ state: "waiting" | "failed" }` or `{ state: "done", signedIn, answer }`, once;
//                                    failed after 10 s with none
//
// **Asking again.** Now and then a load does not hold, by no fault of the song, and has to be made once more. The
// page cannot do it: WebKit lets a page play only in answer to a gesture, and only the app's own `eval` counts as
// one. So `snapshot().again` says why, and the Rust side evaluates `again(loadId)`, with the same `loadId`:
//   "replaced"  the page put another song in the player: signed in, the account's last one, 1.6 to 3.7 s after it
//               opens, or the next one of its own queue
//   "stopped"   the song, or the ad before it, is in the player and does not start
//   "refused"   YouTube refused the stream of a song it says is fine (`ump.spsrejectfailure`)
// It goes on from where the song was, playing or not as last wanted. After `TRIES` in a row with no music in
// between it is `null`, and `gaveUp` says why. A new load, or a play, starts the count again.
//
// The queue is Linea's: from the end of a song to the next `load`, and before the first one, whatever the page
// starts is stopped before it sounds. All numbers here were measured: docs/spikes/ytmusic/results.md.
(() => {
  "use strict";
  if (window.top !== window || window.location.origin !== window.__LINEA_ORIGIN) return;

  const [UNSTARTED, ENDED, PLAYING, PAUSED, BUFFERING, CUED] = [-1, 0, 1, 2, 3, 5];
  /** How long a load may take to show in the player: it takes 45 to 60 ms. */
  const SETTLE_MS = 600;
  /** How long what is wrong has to stay wrong: a load goes through unstarted on its way. */
  const STILL_MS = 200;
  const TRIES = 5;
  const REFUSED = "ump.spsrejectfailure";
  const NO_CLIP = "MUSIC_VIDEO_TYPE_ATV";
  /** How long the page is given to answer; signed in, it leaves some of its first asks with no answer at all. */
  const ANSWER_MS = 10_000;
  /** `HTMLMediaElement.HAVE_FUTURE_DATA`: from here on it could play. */
  const COULD_PLAY = 3;
  const LISTEN_MS = 250;
  const FRAME_MS = 16;
  const FRAME_IN_AD_MS = 100;

  const root = () => document.documentElement;
  const player = () => document.getElementById("movie_player");
  const ask = (name, ...args) => {
    const p = player();
    return p && typeof p[name] === "function" ? p[name](...args) : undefined;
  };
  const config = (key) => (window.ytcfg ? window.ytcfg.get(key) : undefined);
  const signedIn = () => config("LOGGED_IN") === true;
  const number = (value) => (Number.isFinite(value) ? value : 0);
  const sounds = (state) => state === PLAYING || state === BUFFERING;

  // ---- the song Linea asked for ----

  /**
   * The last `load`; `null` before one, and after `stop`.
   * - `play`, `atS`: how, and from where, it is asked for again;
   * - `over`: "ended" or "failed": the page may play nothing until it is asked for again;
   * - `heard`, `taken`: the player said something since it was asked for, and has it;
   * - `before`: the id the player may still name until then;
   * - `wrong`, `wrongAt`: why it does not hold, and since when;
   * - `adPlayed`: the ad over it played, so its pause is the person's;
   * - `asksBefore`: the number of the last ask before it, so that a list opened earlier does not concern it.
   */
  let song = null;

  const read = () => {
    const data = ask("getVideoData") || {};
    const p = player();
    return {
      id: data.video_id || "",
      errorCode: data.errorCode || null,
      title: data.title || null,
      author: data.author || null,
      state: ask("getPlayerState") ?? UNSTARTED,
      timeS: number(ask("getCurrentTime")),
      ad: Boolean(p && p.classList.contains("ad-showing")),
    };
  };

  /** Asks the player for the song. Only ever from the app's `eval`. */
  const put = () => {
    const args = { videoId: song.id, startSeconds: song.atS };
    Object.assign(song, { before: read().id, askedAt: Date.now(), over: null, heard: false, taken: false, failed: false, wrong: null, wrongAt: 0, pausedAt: 0, frame: false });
    drawn = null;
    cover();
    if (song.play) {
      ask("loadVideoById", args);
      ask("unMute");
      ask("playVideo");
    } else ask("cueVideoById", args);
  };

  const finish = (how) => {
    song.over = how;
    song.wrong = null;
    song.frame = false;
    cover();
    ask("stopVideo");
  };

  const status = () => {
    const response = ask("getPlayerResponse");
    return (response && response.playabilityStatus && response.playabilityStatus.status) || null;
  };

  /** What an ad does: the player's state stays -1 all through one before the song, and 1 through one after it. */
  const adMedia = () => player().querySelector("video");
  const adState = () => {
    if (!adMedia()?.paused) return PLAYING;
    return song && song.play && !song.adPlayed ? UNSTARTED : PAUSED;
  };

  /** Why the load does not hold right now, if it does not. */
  const wrongNow = (now) => {
    if (now.id !== song.id) return now.id ? "replaced" : song.play ? "stopped" : null;
    if (song.taken && broken(now)) return "refused";
    return song.play && (now.state === UNSTARTED || now.state === CUED) ? "stopped" : null;
  };
  const broken = (now) => (now.errorCode !== null || song.failed) && now.state !== PLAYING && now.state !== PAUSED;

  const doubt = (wrong, at) => {
    if (wrong !== song.wrong) [song.wrong, song.wrongAt] = [wrong, at];
  };

  /** What the player does, seen at each of its events and at each reading: the one place that decides. */
  const mind = (now = read()) => {
    if (!song || song.over) {
      if (sounds(now.state) || (now.ad && adState() === PLAYING)) ask("stopVideo");
      return now;
    }
    const at = Date.now();
    const own = now.id === song.id;
    const settled = at - song.askedAt >= SETTLE_MS;
    if (own && (song.heard || settled)) song.taken = true;
    if (now.ad) {
      const state = adState();
      if (state === PLAYING) song.adPlayed = true;
      return doubt(state === UNSTARTED && adMedia().readyState >= COULD_PLAY && !opening() ? "stopped" : null, at), now;
    }
    song.adPlayed = false;
    if (!own && now.id && sounds(now.state) && (settled || song.taken || now.id !== song.before)) ask("stopVideo");
    if (own && song.taken) {
      if (now.state === ENDED) {
        song.ends += 1;
        song.atS = song.endS = number(ask("getDuration"));
        return finish("ended"), now;
      }
      if (broken(now) && now.errorCode !== REFUSED) {
        const says = status();
        if (says !== null && says !== "OK") {
          song.status = says;
          song.failures += 1;
          return finish("failed"), now;
        }
      }
      if (now.state === PLAYING && now.timeS > song.atS) song.tries = 0;
      if ((now.state === PLAYING || now.state === PAUSED) && now.timeS > 0) song.atS = now.timeS;
      // A pause that lasts is the person's, in the player or by the system's keys; every load starts with one.
      if (now.state !== PAUSED) song.pausedAt = 0;
      else song.pausedAt ||= at;
      if (now.state === PLAYING) song.play = true;
      else if (song.pausedAt && at - song.pausedAt >= SETTLE_MS) song.play = false;
    }
    return doubt(opening() ? null : wrongNow(now), at), now;
  };

  /** Why the song has to be asked for again now. */
  const due = () => (song && song.wrong && Date.now() - song.askedAt >= SETTLE_MS && Date.now() - song.wrongAt >= STILL_MS ? song.wrong : null);

  // The player comes after the document, and tells of its changes only to who listens.
  let listened = null;
  const listen = () => {
    const p = player();
    if (!p || p === listened || typeof p.loadVideoById !== "function") return;
    listened = p;
    p.addEventListener("onStateChange", (state) => {
      if (song && (state === UNSTARTED || state === BUFFERING || state === CUED)) song.heard = true;
      const now = mind();
      if (sounds(now.state)) watch();
    });
    p.addEventListener("onError", () => {
      if (song && song.taken) song.failed = true;
      mind();
    });
  };
  setInterval(listen, LISTEN_MS);

  // ---- only the video ----

  // The top layer (`popover`): there `fixed` is the window's, whatever an ancestor's transform.
  const CSS = `
    html.linea-video, html.linea-video body { background: transparent !important; overflow: hidden !important; }
    html.linea-video body * { visibility: hidden !important; }
    html.linea-video .linea-player { position: fixed !important; inset: 0 !important; width: 100vw !important; height: 100vh !important; max-width: none !important; max-height: none !important; margin: 0 !important; border: 0 !important; padding: 0 !important; background: transparent !important; }
    html.linea-video.linea-round .linea-player { clip-path: inset(0 round var(--linea-radius)) !important; }
    html.linea-video .linea-player::backdrop { background: transparent !important; }
    html.linea-video .linea-player .html5-video-container, html.linea-video .linea-player video { visibility: visible !important; position: absolute !important; inset: 0 !important; width: 100% !important; height: 100% !important; }
    html.linea-video .linea-player video { transform: none !important; object-fit: contain !important; }
    /* An ad keeps all that YouTube shows with it: the skip button, the advertiser, the countdown. */
    html.linea-video .linea-player.ad-showing, html.linea-video .linea-player.ad-showing * { visibility: visible !important; }
    /* Until the song's first frame Linea's cover, under the page, is what shows. Never 0: WebKit stops drawing. */
    html.linea-video.linea-wait .linea-player:not(.ad-showing) { opacity: 0.001 !important; }
  `;
  let isolates = false;
  const isolated = () => {
    const p = player();
    return Boolean(p && isolates && p.classList.contains("linea-player") && p.matches(":popover-open"));
  };
  const isolate = () => {
    const p = player();
    if (!p || !isolates || isolated()) return;
    p.classList.add("linea-player");
    p.popover = "manual";
    if (!p.matches(":popover-open")) p.showPopover();
  };
  const cover = () => root().classList.add("linea-wait");
  // The page moves its player between its screens, and a moved popover closes: opened again before anything is drawn.
  let watched = false;
  const keepOnly = () => {
    if (!document.getElementById("linea-style")) {
      const style = document.createElement("style");
      style.id = "linea-style";
      style.textContent = CSS;
      root().append(style);
    }
    if (watched) return;
    watched = true;
    new MutationObserver(isolate).observe(root(), { childList: true, subtree: true });
  };

  /**
   * The song's first new frame: it plays, with no ad, and the video has drawn frames since. (WebKitGTK never calls
   * `requestVideoFrameCallback`.) Looks only while something is on its way to playing.
   */
  let watching = false;
  /** The frames drawn when the song was first seen playing since it was asked for. */
  let drawn = null;
  const watch = () => {
    if (watching) return;
    watching = true;
    const look = () => {
      const now = read();
      if (!song || song.over || song.frame || !sounds(now.state)) return void (watching = false);
      const video = player().querySelector("video");
      if (now.state === PLAYING && !now.ad && song.taken && now.id === song.id && video) {
        const frames = video.getVideoPlaybackQuality().totalVideoFrames;
        if (drawn === null || frames < drawn) drawn = frames; // a new stream counts from 0
        else if (frames > drawn) {
          song.frame = true;
          root().classList.remove("linea-wait");
          return void (watching = false);
        }
      }
      setTimeout(look, now.ad ? FRAME_IN_AD_MS : FRAME_MS);
    };
    look();
  };

  // ---- what only the page can ask for ----

  /** The last ask of each kind: `{ n, kind, askedAt, state, id, answer, signedIn }`. */
  const asks = { home: null, radio: null, open: null };
  let numbers = 0;
  const begin = (kind, id) => (asks[kind] = { n: ++numbers, kind, id, askedAt: Date.now(), state: "waiting" });
  /** A list is being opened over the song: the page plays its first one in its place, which is silenced as any
   *  other, and Linea's is not asked for again until it had the time to `load` the list. */
  function opening() {
    const { open } = asks;
    if (!open || open.n <= song.asksBefore) return false;
    return Date.now() < (open.state === "waiting" ? open.askedAt + ANSWER_MS : open.doneAt + SETTLE_MS);
  }

  // Only what linea-core reads of an answer leaves the page (`home::shelves`, `radio::songs`): a real one also has
  // the account's name and picture, in the first shelf's header, and the visitor's ids.
  const TEXTS = ["runs", "text", "navigationEndpoint"];
  const KEPT = {
    contents: ["singleColumnBrowseResultsRenderer", "singleColumnMusicWatchNextResultsRenderer", "musicCarouselShelfRenderer", "musicTwoRowItemRenderer", "musicResponsiveListItemRenderer", "playlistPanelVideoRenderer", "playlistPanelVideoWrapperRenderer"],
    singleColumnBrowseResultsRenderer: ["tabs"],
    singleColumnMusicWatchNextResultsRenderer: ["tabbedRenderer"],
    tabbedRenderer: ["watchNextTabbedResultsRenderer"],
    watchNextTabbedResultsRenderer: ["tabs"],
    tabs: ["tabRenderer"],
    tabRenderer: ["content"],
    content: ["sectionListRenderer", "musicQueueRenderer", "playlistPanelRenderer", "musicPlayButtonRenderer"],
    sectionListRenderer: ["contents"],
    musicQueueRenderer: ["content"],
    playlistPanelRenderer: ["contents"],
    musicCarouselShelfRenderer: ["header", "contents"],
    header: ["musicCarouselShelfBasicHeaderRenderer"],
    musicCarouselShelfBasicHeaderRenderer: ["title"],
    musicTwoRowItemRenderer: ["title", "subtitle", "navigationEndpoint", "thumbnailRenderer", "thumbnailOverlay"],
    musicResponsiveListItemRenderer: ["thumbnail", "flexColumns", "overlay"],
    flexColumns: ["musicResponsiveListItemFlexColumnRenderer"],
    musicResponsiveListItemFlexColumnRenderer: ["text"],
    thumbnailOverlay: ["musicItemThumbnailOverlayRenderer"],
    overlay: ["musicItemThumbnailOverlayRenderer"],
    musicItemThumbnailOverlayRenderer: ["content"],
    musicPlayButtonRenderer: ["playNavigationEndpoint"],
    playlistPanelVideoWrapperRenderer: ["primaryRenderer"],
    primaryRenderer: ["playlistPanelVideoRenderer"],
    playlistPanelVideoRenderer: ["videoId", "title", "shortBylineText", "lengthText", "thumbnail", "navigationEndpoint"],
    title: TEXTS,
    subtitle: TEXTS,
    text: TEXTS,
    shortBylineText: TEXTS,
    lengthText: TEXTS,
    runs: TEXTS,
    navigationEndpoint: ["watchEndpoint", "watchPlaylistEndpoint", "browseEndpoint"],
    playNavigationEndpoint: ["watchEndpoint", "watchPlaylistEndpoint"],
    watchEndpoint: ["videoId", "watchEndpointMusicSupportedConfigs"],
    watchEndpointMusicSupportedConfigs: ["watchEndpointMusicConfig"],
    watchEndpointMusicConfig: ["musicVideoType"],
    watchPlaylistEndpoint: ["playlistId"],
    browseEndpoint: ["browseId", "browseEndpointContextSupportedConfigs"],
    browseEndpointContextSupportedConfigs: ["browseEndpointContextMusicConfig"],
    browseEndpointContextMusicConfig: ["pageType"],
    thumbnailRenderer: ["musicThumbnailRenderer"],
    thumbnail: ["musicThumbnailRenderer", "thumbnails"],
    musicThumbnailRenderer: ["thumbnail"],
    thumbnails: ["url", "width", "height"],
  };
  /**
   * Under a playlist YouTube Music writes its owner, who may be the account, and nothing tells that name from an
   * artist's. So a card's second line leaves the page only where it names no person: a song or a video, an album,
   * and the lists YouTube Music makes itself (`RD…`).
   */
  const lineLeaves = (to = {}, overlay) => {
    if (to.watchEndpoint) return true;
    const page = to.browseEndpoint?.browseEndpointContextSupportedConfigs?.browseEndpointContextMusicConfig?.pageType;
    if (page === "MUSIC_PAGE_TYPE_ALBUM") return true;
    const plays = to.watchPlaylistEndpoint ? to : overlay?.musicItemThumbnailOverlayRenderer?.content?.musicPlayButtonRenderer?.playNavigationEndpoint;
    return (plays?.watchPlaylistEndpoint?.playlistId || "").startsWith("RD");
  };
  /** Where a row leads: its title, the first column, says it. */
  const rowLeads = ([first]) => first?.musicResponsiveListItemFlexColumnRenderer?.text?.runs?.find((run) => run.navigationEndpoint)?.navigationEndpoint;
  /** `node`, found under `key`, with only what is kept of it. A section or a card of another kind stays as an empty
   *  object: linea-core tells one it may skip from one it does not know. */
  const keep = (node, key) => {
    if (Array.isArray(node)) return node.map((child) => keep(child, key));
    if (node === null || typeof node !== "object") return node;
    const kept = KEPT[key] || [];
    const out = {};
    for (const [name, child] of Object.entries(node)) {
      if (name === "subtitle" && !lineLeaves(node.navigationEndpoint, node.thumbnailOverlay)) continue;
      if (name === "flexColumns" && !lineLeaves(rowLeads(child), node.overlay)) {
        out[name] = keep(child.slice(0, 1), name);
        continue;
      }
      if (kept.includes(name)) out[name] = keep(child, name);
      else if (key === "contents") out[name] = {};
    }
    return out;
  };

  const settle = (one, body, account) => {
    if (one.state !== "waiting") return;
    Object.assign(one, body ? { state: "done", signedIn: account, answer: { contents: keep(body.contents, "contents") } } : { state: "failed" }, { doneAt: Date.now() });
  };
  const loggedIn = (body) => {
    const services = (body.responseContext && body.responseContext.serviceTrackingParams) || [];
    return services.some((service) => (service.params || []).some((param) => param.key === "logged_in" && param.value === "1"));
  };
  const panelId = (body) => {
    const tabs = body.contents.singleColumnMusicWatchNextResultsRenderer?.tabbedRenderer?.watchNextTabbedResultsRenderer?.tabs;
    const queue = tabs?.[0]?.tabRenderer?.content?.musicQueueRenderer;
    // A list it does not have comes back as a queue with nothing in it, and no id.
    return queue && !queue.content ? null : queue?.content.playlistPanelRenderer?.playlistId;
  };
  /** Whether `body` is the answer to `one`: the page asks for other things of its own. */
  const answersTo = (one, body) => {
    if (!body.contents) return false;
    if (one.kind === "home") return Boolean(body.contents.singleColumnBrowseResultsRenderer);
    const id = panelId(body);
    return id === one.id || id === null;
  };

  const { fetch } = window;
  window.fetch = function (...args) {
    const answer = fetch.apply(this, args);
    const url = String((args[0] && args[0].url) || args[0]);
    const kind = /\/youtubei\/v1\/browse\b/.test(url) ? "home" : /\/youtubei\/v1\/next\b/.test(url) ? "open" : null;
    const one = kind && asks[kind];
    if (one && one.state === "waiting" && !one.embedded) {
      answer.then((response) => response.clone().json()).then((body) => answersTo(one, body) && settle(one, body, loggedIn(body)), () => settle(one, null));
    }
    return answer;
  };

  /** The page goes somewhere by its own navigation, as a click on one of its links does: it asks with its session. */
  const visit = (endpoint) => {
    const app = document.querySelector("ytmusic-app");
    if (!app) return false;
    app.dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint } }));
    return true;
  };

  /** The Home the page came with, from the data its shelves were given; none while they are not drawn. */
  const embedded = () => {
    const shelves = [...document.querySelectorAll("ytmusic-carousel-shelf-renderer")].map((shelf) => shelf.data).filter(Boolean);
    if (shelves.length === 0) return null;
    const contents = shelves.map((data) => ({ musicCarouselShelfRenderer: data }));
    return { contents: { singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: { content: { sectionListRenderer: { contents } } } }] } } };
  };

  window.__linea = {
    snapshot() {
      listen();
      isolate();
      const now = mind();
      const response = ask("getPlayerResponse");
      const details = (response && response.videoDetails) || {};
      const why = due();
      const own = song && !song.over && song.taken && now.id === song.id;
      const over = song && song.over === "ended";
      return {
        atMs: Date.now(),
        ready: Boolean(player() && typeof player().loadVideoById === "function"),
        signedIn: signedIn(),
        online: navigator.onLine,
        only: isolated(),
        song: song && {
          loadId: song.loadId,
          videoId: song.id,
          // Until the player has it, and while the page has another one there, it has not started.
          state: over ? ENDED : song.over ? UNSTARTED : now.ad ? adState() : own ? now.state : UNSTARTED,
          ad: !song.over && now.ad,
          timeS: own && (now.ad || now.timeS > 0) ? now.timeS : song.atS,
          durationS: over ? song.endS : own ? number(ask("getDuration")) || null : null,
          rate: own ? number(ask("getPlaybackRate")) || 1 : 1,
          ends: song.ends,
          failures: song.failures,
          status: song.over === "failed" ? song.status : null,
          title: own ? (song.title = now.title) : over ? song.title : null,
          author: own ? (song.author = now.author) : over ? song.author : null,
          clip: details.videoId === song.id ? details.musicVideoType !== NO_CLIP : null,
          frame: song.frame,
        },
        again: why && song.tries < TRIES ? why : null,
        gaveUp: why && song.tries >= TRIES ? why : null,
      };
    },

    load(id, play, startMs, loadId) {
      listen();
      song = { id, loadId, play, atS: startMs / 1000, ends: 0, failures: 0, tries: 0, asksBefore: numbers };
      put();
    },
    again(loadId) {
      if (!song || song.loadId !== loadId || !due()) return;
      song.tries += 1;
      put();
    },
    play() {
      if (!song) return;
      Object.assign(song, { play: true, tries: 0, adPlayed: false });
      const now = read();
      if (song.over === "ended") song.atS = 0;
      if (song.over || (!now.ad && !(song.taken && now.id === song.id))) return put();
      song.askedAt = Date.now();
      ask("playVideo");
    },
    pause() {
      if (!song) return;
      song.play = false;
      if (song.over) return;
      if (song.taken) ask("pauseVideo");
      else put();
    },
    seek(ms) {
      if (!song) return;
      const now = read();
      if (now.ad && !song.over) return; // an ad is never skipped
      song.atS = ms / 1000;
      if (song.over === "failed") return; // only a play, or a load, tries it again
      if (song.over || !song.taken || now.id !== song.id) return put();
      ask("seekTo", song.atS, true);
    },
    stop() {
      if (!song) return;
      song = null;
      cover();
      ask("stopVideo");
    },

    only(on, radius) {
      isolates = on;
      keepOnly();
      root().classList.toggle("linea-video", on);
      root().classList.toggle("linea-round", on && radius > 0);
      root().style.setProperty("--linea-radius", `${radius}px`);
      const p = player();
      if (on) isolate();
      else if (p && p.matches(":popover-open")) p.hidePopover();
    },

    home(again) {
      const one = begin("home");
      if (again) visit({ browseEndpoint: { browseId: "FEmusic_home" } }) || settle(one, null);
      else one.embedded = true;
      return one.n;
    },
    // Of the page's own the radio also starts its first song, over the one that plays: asked for here, with nothing
    // of the account.
    radio(id) {
      const one = begin("radio");
      const { clientName, clientVersion, hl, gl } = config("INNERTUBE_CONTEXT").client;
      const body = { context: { client: { clientName, clientVersion, hl, gl } }, videoId: id, playlistId: `RDAMVM${id}`, isAudioOnly: true, enablePersistentPlaylistPanel: true };
      fetch("/youtubei/v1/next?prettyPrint=false", { method: "POST", credentials: "omit", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })
        .then((response) => (response.ok ? response.json() : null))
        .then((answer) => settle(one, answer, false), () => settle(one, null));
      return one.n;
    },
    open(id) {
      const one = begin("open", id);
      visit({ watchPlaylistEndpoint: { playlistId: id } }) || settle(one, null);
      return one.n;
    },
    answers(n) {
      const one = Object.values(asks).find((asked) => asked && asked.n === n);
      if (!one) return { state: "failed" };
      const here = one.embedded && one.state === "waiting" ? embedded() : null;
      if (here) settle(one, here, signedIn());
      if (Date.now() - one.askedAt >= ANSWER_MS) settle(one, null);
      if (one.state === "waiting") return { state: "waiting" };
      const { state, signedIn: account, answer } = one;
      Object.assign(one, { state: "failed", answer: null });
      return state === "done" ? { state, signedIn: account, answer } : { state };
    },
  };
})();
