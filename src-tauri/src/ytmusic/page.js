// Linea's side of the YouTube Music page: runs at the start of every document of the page's webview, after song.js
// and picture.js and in one function with them (`SCRIPT` in mod.rs), and does something only in the page itself (`window.__LINEA_ORIGIN`,
// which the Rust side sets first, and `__LINEA_SOFT`: whether the processor draws the page). The page has no way into
// Linea: the Rust side evaluates `window.__linea.*`, and takes only what `snapshot` and `answers` return.
//
//   snapshot()                       what the page is doing, read every 250 ms (`Snapshot` in reading.rs)
//   load(id, play, startMs, loadId)  a song, playing or waiting at `startMs`
//   again(loadId)                    the same load once more; see below
//   play() pause() seek(ms) stop()   of that song; after `stop` there is none
//   anew()                           what plays, the song or an ad, goes on from where it is, put anew in the system's output
//   renew()                          the song is loaded again, from where it is, playing or paused: what it had is gone
//   volume(percent)                  how loud whatever it plays is, 0 (mute) to 100, from now on; `snapshot().volume` says
//                                    `{ told, now }`: another `now` is of somebody who changed it here
//   fade(ms)                         what plays fades out in that long, and `volume` stays what it was, for `snapshot` too; 0:
//                                    it is heard in full again. A `load` is always heard in full
//   prepare(id)                      the song that comes next: its `load` then finds it ready. Nothing is heard nor seen of it
//   only(on, corners, clip)          nothing but the video, with its four corners' radii in px (0: square); without `clip`,
//                                    only an ad is drawn
//   home(again) more()               the Home (the first the page has, or only one newer than Linea's), and its next shelves
//   radio(id) open(id) pairs(ids)    a song's radio; the songs of an album, playlist or mix; songs with their clips
//   rating(id) rate(id, rating)      what the account thinks of a song, "none", "liked" or "disliked"; and the change of it
//   answers(n)                       what came of one of these seven, by the number it returned: `{ state: "waiting" |
//                                    "failed" }`, or `{ state: "done", signedIn, answer }`, once; failed after 10 s with
//                                    none, as of a list that YouTube Music does not have. Of `home` and `more` also
//                                    `more`: whether there are shelves still to ask for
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
if (window.top !== window || window.location.origin !== window.__LINEA_ORIGIN) return;

// The player keeps what it was last asked for (`picture.js`) for every page to come, and one that ends before it is asked
// for "auto" again leaves it there: a picture was once held at 144p by it. Nobody chooses one in Linea, so it goes before
// the player reads it.
try {
  window.localStorage.removeItem("yt-player-quality");
} catch {} // a page with no store has none

const NO_CLIP = "MUSIC_VIDEO_TYPE_ATV";
/** How long the page is given to answer; signed in, it leaves some of its first asks with no answer at all. */
const ANSWER_MS = 10_000;
/** With no Home, the page asks for it again this long after it began, or asked last: whichever comes first is the answer. */
const HOME_AGAIN_MS = 3_000;
/** `HTMLMediaElement.HAVE_FUTURE_DATA`: from here on it could play. */
const COULD_PLAY = 3;
const FRAME_MS = 16;

const root = () => document.documentElement;
const player = () => document.getElementById("movie_player");
const ask = (name, ...args) => {
  const p = player();
  return p && typeof p[name] === "function" ? p[name](...args) : undefined;
};
const config = (key) => (window.ytcfg ? window.ytcfg.get(key) : undefined);
const signedIn = () => config("LOGGED_IN") === true;
const number = (value) => (Number.isFinite(value) ? value : 0);

// ---- the song: what song.js decides, done ----

/** What the player shows now. Its `<video>` may come after it. */
const see = () => {
  const p = player();
  const video = p && p.querySelector("video");
  const data = ask("getVideoData") || {};
  const { playabilityStatus, videoDetails } = ask("getPlayerResponse") || {};
  return {
    id: data.video_id || "",
    title: data.title || null,
    author: data.author || null,
    code: data.errorCode || null,
    state: ask("getPlayerState") ?? UNSTARTED,
    timeS: number(ask("getCurrentTime")),
    durationS: number(ask("getDuration")),
    rate: number(ask("getPlaybackRate")) || 1,
    status: (playabilityStatus && playabilityStatus.status) || null,
    about: (videoDetails && videoDetails.videoId) || null,
    clip: videoDetails ? videoDetails.musicVideoType !== NO_CLIP : null,
    picture: video && video.videoWidth > 0 ? [video.videoWidth, video.videoHeight] : null,
    frames: video && video.getVideoPlaybackQuality ? video.getVideoPlaybackQuality().totalVideoFrames : null,
    cut: Boolean(video && video.error),
    ad: p && p.classList.contains("ad-showing") ? { playing: Boolean(video && !video.paused), ready: Boolean(video && video.readyState >= COULD_PLAY), timeS: number(video && video.currentTime) } : null,
    opening: opening(),
  };
};

/** How loud Linea told the page to play (`null`: not yet), and whether what plays was `heard` so: from there on another volume
 *  is of somebody who changed it. Until then it is the player's own, which a song, an ad and a new player may each bring. */
const loud = { told: null, heard: false, of: null };
const volumeNow = () => (ask("isMuted") ? 0 : Math.round(number(ask("getVolume"))));
/** What plays on its way out, since `at` and in `ms`: under the volume it was told, which nobody is told of. Never down to
 *  silence, which is a mute. */
let fading = null;
const FADE_STEP_MS = 40;
/** One that nobody ended by then is over: the song is still there, and is heard. */
const FADED_FOR_MS = 1500;
const loudNow = () => (fading && loud.told > 0 ? Math.max(1, Math.round(loud.told * (1 - (Date.now() - fading.at) / fading.ms))) : loud.told);
const sound = () => {
  loud.heard = false;
  if (loud.told > 0) ask("setVolume", loudNow()), ask("unMute");
  else ask("mute");
};
const fade = (one) => {
  if (fading !== one) return;
  if (Date.now() - one.at >= one.ms + FADED_FOR_MS) fading = null;
  else setTimeout(() => fade(one), FADE_STEP_MS);
  keepLoud();
};
const keepLoud = () => {
  if (loud.told === null || !listened) return;
  const { song } = now;
  const ad = listened.classList.contains("ad-showing");
  const there = Boolean(song && song.phase === "on" && (ad || [PLAYING, PAUSED].includes(ask("getPlayerState"))));
  const of = [listened, song && song.loadId, ad, there];
  if (loud.of?.some((one, i) => one !== of[i]) ?? true) loud.heard = false;
  loud.of = of;
  if (fading) loud.heard = false;
  if (loud.heard) return;
  if (volumeNow() === loudNow()) loud.heard = there && !fading;
  else sound();
};

const DO = {
  load({ id, play, atS }) {
    ask(play ? "loadVideoById" : "cueVideoById", { videoId: id, startSeconds: atS });
    // As loud as it was told, before it sounds: a player may come to a song muted, or at a volume of its own.
    if (loud.told === null) play && ask("unMute");
    else sound();
    if (play) ask("playVideo");
  },
  play: () => ask("playVideo"),
  pause: () => ask("pauseVideo"),
  seek: (atS) => ask("seekTo", atS, true),
  stop: () => ask("stopVideo"),
};

// The player comes after the document, and tells of its changes only to who listens.
let listened = null;
const listen = () => {
  const p = player();
  if (!p || p === listened || typeof p.loadVideoById !== "function") return;
  listened = p;
  p.addEventListener("onStateChange", (state) => tick({ state }));
  p.addEventListener("onError", () => tick({ error: true }));
};

let now = { has: null, song: null };
let watching = false;
/** The one place where the song changes. The player speaks from inside what it is told: the new state is kept first. */
const tick = (event = {}) => {
  listen();
  const { asks, ...next } = step(now, event, see(), Date.now());
  now = next;
  // Until the song's first frame Linea's cover, under the page, is what shows.
  root().classList.toggle("linea-wait", !(next.song && next.song.frame));
  rest();
  for (const [name, arg] of asks) DO[name](arg);
  keepLoud();
  // (WebKitGTK never calls `requestVideoFrameCallback`.) Out of sight nothing is drawn: the next reading looks.
  if (watching || document.hidden || !awaitsFrame(now.song)) return;
  watching = true;
  setTimeout(() => ((watching = false), tick()), FRAME_MS);
};

/** Whether a screen of Linea's shows the clip. With none that keeps a place for the page, the last one's word holds for a
 *  moment (`driver.rs`), and then it is not shown. */
let clipGoes = false;
/** Where the page is drawn by the processor (Linux: `native::add_soft`), a video that nobody is to see is not drawn at
 *  all: it costs as much there as one that is seen. Only once it gave its first frame, or with none to give: before that
 *  its frames are what says that the song is there. An ad's is always drawn. */
const rest = () => {
  const { song } = now;
  root().classList.toggle("linea-rest", Boolean(window.__LINEA_SOFT && song && (song.clip === false || (song.frame && !clipGoes))));
};
const ASKED_EVERY_MS = 250;
let shows = null;
let looksAgain = false;
/** What becomes of the picture (picture.js). While a better one is asked for it is looked at whoever reads the page: the
 *  player goes back to "auto" even so. */
const seePicture = () => {
  const { song } = now;
  const [width, height] = [window.innerWidth, window.innerHeight].map((side) => Math.round(side * (window.devicePixelRatio || 1)));
  const { range, ...next } = picture(
    shows,
    {
      load: song ? song.loadId : null,
      px: width * height,
      plays: Boolean(clipGoes && song && song.phase === "on" && song.state === PLAYING && !song.ad && song.frame && song.clip !== false),
      ad: Boolean(player()?.classList.contains("ad-showing")),
      fetched: ask("getPlaybackQuality"),
      best: () => bestOf(ask("getStatsForNerds")?.resolution),
    },
    Date.now(),
  );
  shows = next;
  if (range) ask("setPlaybackQualityRange", ...range);
  if (!next.asked || looksAgain) return;
  looksAgain = true;
  setTimeout(() => ((looksAgain = false), seePicture()), ASKED_EVERY_MS);
};

const THERE = "ytmusic-you-there-renderer yt-button-renderer button";
/** "Are you still there?", asked with a pause after 41 min with nobody at the page: what the person does in Linea does not
 *  count there. A song they play in Linea is their answer, given as their hand would: a press on the box's own button.
 *  Its `mousedown` is what the page takes for somebody there, and `click()` has none: with only that the box closes, and
 *  every song from then on pauses again. Linea never answers by itself. */
const answerThere = () => {
  const box = [...document.querySelectorAll("tp-yt-paper-dialog")].find((one) => one.opened && one.querySelector(THERE));
  const yes = box?.querySelector(THERE);
  yes?.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, composed: true }));
  yes?.click();
};

/** The page asks the person before its document goes, in a box of the browser's own that stops everything until it is
 *  answered. Nobody is to see one, and the song goes on in the document that comes: heard first, it goes no further. */
window.addEventListener("beforeunload", (event) => event.stopImmediatePropagation());

// ---- Linea's keys ----

/** Space, Ctrl+F (⌘F on a Mac) and Esc pressed here since they were last read: Linea does with them what it does with its own
 *  window's (`windowKey` in src/lib/shortcuts.ts, the same three by the same rule), and the page has none of them. While an
 *  ad is there the keys are the ad's, every one. */
let keys = [];
const MAC = /Mac/.test(navigator.platform);
const keyOf = ({ key, code, ctrlKey, metaKey, altKey, shiftKey, isComposing }) => {
  if (isComposing || altKey || shiftKey) return null;
  const letter = String(key).toLowerCase();
  const isF = letter === "f" || (code === "KeyF" && !/^[a-z]$/.test(letter));
  if (ctrlKey || metaKey) return isF && ctrlKey !== metaKey && metaKey === MAC ? "search" : null;
  return { " ": "play", Escape: "close" }[key] ?? null;
};
window.addEventListener(
  "keydown",
  (event) => {
    const key = keyOf(event);
    if (key === null || !isolated() || player()?.classList.contains("ad-showing")) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (!event.repeat) keys.push(key);
  },
  true,
);

// ---- what the system shows as playing ----

/** The one of linea-media's own.rs, whose readers of the system know the page's session by it, in an ad too. It ends
 *  the artist, unseen, before the system hears of it (the album is not told to Windows by a WebView2 before 150). */
const OWN_MARK = "\u2063\u2064\u2063";
const sign = ({ mediaSession } = navigator) => {
  // On its class: WebKit may throw the object away and make another one, with nothing of ours in it.
  const its = mediaSession && Object.getPrototypeOf(mediaSession);
  const own = its && Object.getOwnPropertyDescriptor(its, "metadata");
  if (!own?.set) return;
  Object.defineProperty(its, "metadata", {
    ...own,
    set(metadata) {
      const signed = metadata ?? new MediaMetadata({});
      if (!signed.artist.endsWith(OWN_MARK)) signed.artist += OWN_MARK;
      own.set.call(this, signed);
    },
  });
  mediaSession.metadata = null; // what plays with nothing said of it is the page's too
};
sign();

// ---- only the video ----

// The top layer (`popover`): there `fixed` is the window's, whatever an ancestor's transform. Only one that is not drawn
// takes the player with it, and the page does that to a clip in its own mode for songs (`playback-mode="ATV_PREFERRED"`,
// `#song-video`), which stays as its queue left it: Linea's loads do not change it. So none of them may, by any name.
const SCREENS = "ytmusic-browse-response, ytmusic-search-page, ytmusic-nav-bar, ytmusic-player-bar, tp-yt-app-drawer, #mini-guide, #side-panel";
const CSS = `
  html.linea-video, html.linea-video body { background: transparent !important; overflow: hidden !important; }
  html.linea-video body * { visibility: hidden !important; }
  /* The page's own screens are not even laid out (their cards: CARDS). The queue's is beside the player, in its page. */
  html.linea-video :is(${SCREENS}):not(:has(.linea-player)) { display: none !important; }
  html.linea-video :has(.linea-player) { display: block !important; content-visibility: visible !important; }
  html.linea-video .linea-player { display: block !important; position: fixed !important; inset: 0 !important; width: 100vw !important; height: 100vh !important; max-width: none !important; max-height: none !important; margin: 0 !important; border: 0 !important; padding: 0 !important; background: transparent !important; }
  html.linea-video.linea-round .linea-player { clip-path: inset(0 round var(--linea-radius)) !important; }
  html.linea-video .linea-player::backdrop { background: transparent !important; }
  html.linea-video .linea-player .html5-video-container, html.linea-video .linea-player video { visibility: visible !important; position: absolute !important; inset: 0 !important; width: 100% !important; height: 100% !important; }
  html.linea-video .linea-player video { transform: none !important; object-fit: contain !important; }
  /* An ad keeps all that YouTube shows with it: the skip button, the advertiser, the countdown. */
  html.linea-video .linea-player.ad-showing, html.linea-video .linea-player.ad-showing * { visibility: visible !important; }
  /* Linea's cover, under the page, is what shows until the song's first frame and wherever its clip does not go
     (linea-cover). Never 0: WebKit stops drawing. */
  html.linea-video:is(.linea-wait, .linea-cover) .linea-player:not(.ad-showing) { opacity: 0.001 !important; }
  html.linea-video.linea-rest .linea-player:not(.ad-showing) video { visibility: hidden !important; }
`;
let isolates = false;
const onTop = (p) => p.classList.contains("linea-player") && p.matches(":popover-open");
const isolated = () => {
  const p = player();
  return Boolean(p && isolates && onTop(p) && p.getClientRects().length > 0);
};
/** Runs at every change the page makes to itself, so it asks for nothing that takes a layout, as where the player is. */
const isolate = () => {
  const p = player();
  if (!p || !isolates || onTop(p)) return;
  p.classList.add("linea-player");
  p.popover = "manual";
  if (!p.matches(":popover-open")) p.showPopover();
};
// The page moves its player between its screens, and a moved popover closes: opened again before anything is drawn.
let watched = false;
const dress = () => {
  if (document.getElementById("linea-style")) return;
  const style = document.createElement("style");
  style.id = "linea-style";
  style.textContent = CSS;
  root().append(style);
};
const keepOnly = () => {
  dress();
  if (watched) return;
  watched = true;
  new MutationObserver(isolate).observe(root(), { childList: true, subtree: true });
};
// Nobody sees the page before its video: from its first moment it draws nothing of its own, which on Linux is the
// processor's work, just as Linea opens.
if (root()) dress(), root().classList.add("linea-video");

/**
 * The page's own cards: of its Home, of its queue, of its guide. Signed in, it builds all of them as it opens, unseen or
 * not (`SCREENS` only spares their layout): 9,000 elements of the Home in 4 s, then 11,000 of the queue at once, and the
 * song asked for meanwhile waited for them all (measured: 3 to 3.8 s; with none of them, 0.8 to 1 s). Each is an element
 * of the page's own making; here it makes empty ones, which take what they are given (`data`) and draw nothing. The lists
 * they are in, the page's store and its player stay as they are.
 */
const CARDS = new Set([
  "ytmusic-carousel-shelf-renderer",
  "ytmusic-immersive-carousel-shelf-renderer",
  "ytmusic-grid-carousel-shelf",
  "ytmusic-two-row-item-renderer",
  "ytmusic-responsive-list-item-renderer",
  "ytmusic-multi-row-list-item-renderer",
  "ytmusic-player-queue-item",
  "ytmusic-playlist-panel-video-wrapper-renderer",
  "ytmusic-guide-entry-renderer",
]);
const { define } = customElements;
customElements.define = function (name, its, options) {
  return define.call(this, name, CARDS.has(name) ? class extends HTMLElement {} : its, options);
};

// ---- what only the page can ask for ----

/** The last ask of each kind: `{ n, kind, id, askedAt, state, take, signedIn, answer, more }`. `take(one)` settles it, if
 *  it can, from what the page already has. */
const asks = { home: null, more: null, radio: null, open: null, pairs: null, rating: null, rate: null };
let numbers = 0;
const begin = (kind, rest) => (asks[kind] = { n: ++numbers, kind, askedAt: Date.now(), state: "waiting", ...rest });
const isWaiting = (one) => Boolean(one && one.state === "waiting");
/** A list is being opened over the song: the page plays its first one in its place, which is silenced as any
 *  other, and Linea's is not asked for again until it had the time to `load` the list. */
function opening() {
  const { open } = asks;
  if (!open || open.loaded) return false;
  return Date.now() < (isWaiting(open) ? open.askedAt + ANSWER_MS : open.doneAt + SETTLE_MS);
}

// Only what linea-core reads of an answer leaves the page (`home::shelves`, `radio::songs`,
// `radio::described_songs`): a real one also has
// the account's name and picture, in the first shelf's header, and the visitor's ids.
const TEXTS = ["runs", "text", "navigationEndpoint"];
const KEPT = {
  contents: ["singleColumnBrowseResultsRenderer", "singleColumnMusicWatchNextResultsRenderer", "musicCarouselShelfRenderer", "musicGridCarouselShelfViewModel", "musicTwoRowItemRenderer", "musicResponsiveListItemRenderer", "musicMultiRowListItemRenderer", "lockupViewModel", "playlistPanelVideoRenderer", "playlistPanelVideoWrapperRenderer"],
  singleColumnBrowseResultsRenderer: ["tabs"],
  singleColumnMusicWatchNextResultsRenderer: ["tabbedRenderer"],
  tabbedRenderer: ["watchNextTabbedResultsRenderer"],
  watchNextTabbedResultsRenderer: ["tabs"],
  tabs: ["tabRenderer"],
  tabRenderer: ["content"],
  content: ["sectionListRenderer", "musicQueueRenderer", "playlistPanelRenderer", "musicPlayButtonRenderer", "playlistPanelVideoRenderer", "playlistPanelVideoWrapperRenderer"],
  queueDatas: ["content"],
  sectionListRenderer: ["contents"],
  musicQueueRenderer: ["content"],
  playlistPanelRenderer: ["contents"],
  musicCarouselShelfRenderer: ["header", "contents"],
  header: ["musicCarouselShelfBasicHeaderRenderer", "sectionHeaderViewModel"],
  musicCarouselShelfBasicHeaderRenderer: ["title"],
  musicGridCarouselShelfViewModel: ["header", "contents"],
  sectionHeaderViewModel: ["headline"],
  headline: ["content"],
  lockupViewModel: ["metadata", "contentImage", "rendererContext"],
  metadata: ["lockupMetadataViewModel"],
  lockupMetadataViewModel: ["title"],
  contentImage: ["thumbnailViewModel"],
  thumbnailViewModel: ["image", "overlays"],
  image: ["sources"],
  sources: ["url", "width", "height"],
  overlays: ["thumbnailHoverOverlayViewModel"],
  thumbnailHoverOverlayViewModel: ["rendererContext"],
  rendererContext: ["commandContext"],
  commandContext: ["onTap"],
  onTap: ["innertubeCommand", "watchEndpoint"],
  musicMultiRowListItemRenderer: ["title", "onTap"],
  innertubeCommand: ["watchEndpoint", "watchPlaylistEndpoint", "browseEndpoint"],
  musicTwoRowItemRenderer: ["title", "subtitle", "navigationEndpoint", "thumbnailRenderer", "thumbnailOverlay"],
  musicResponsiveListItemRenderer: ["thumbnail", "flexColumns", "overlay"],
  flexColumns: ["musicResponsiveListItemFlexColumnRenderer"],
  musicResponsiveListItemFlexColumnRenderer: ["text"],
  thumbnailOverlay: ["musicItemThumbnailOverlayRenderer"],
  overlay: ["musicItemThumbnailOverlayRenderer"],
  musicItemThumbnailOverlayRenderer: ["content"],
  musicPlayButtonRenderer: ["playNavigationEndpoint"],
  playlistPanelVideoWrapperRenderer: ["primaryRenderer", "counterpart"],
  counterpart: ["counterpartRenderer", "segmentMap"],
  segmentMap: ["segment"],
  segment: ["primaryVideoStartTimeMilliseconds", "counterpartVideoStartTimeMilliseconds", "durationMilliseconds"],
  counterpartRenderer: ["playlistPanelVideoRenderer"],
  primaryRenderer: ["playlistPanelVideoRenderer"],
  playlistPanelVideoRenderer: ["videoId", "title", "shortBylineText", "lengthText", "thumbnail", "navigationEndpoint"],
  title: [...TEXTS, "content"],
  subtitle: TEXTS,
  text: TEXTS,
  shortBylineText: TEXTS,
  lengthText: TEXTS,
  runs: TEXTS,
  navigationEndpoint: ["watchEndpoint", "watchPlaylistEndpoint", "browseEndpoint"],
  playNavigationEndpoint: ["watchEndpoint", "watchPlaylistEndpoint"],
  watchEndpoint: ["videoId", "playlistId", "watchEndpointMusicSupportedConfigs"],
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
const lineLeaves = (to, overlay) => {
  if (to?.watchEndpoint) return true;
  const page = to?.browseEndpoint?.browseEndpointContextSupportedConfigs?.browseEndpointContextMusicConfig?.pageType;
  if (page === "MUSIC_PAGE_TYPE_ALBUM") return true;
  const plays = to?.watchPlaylistEndpoint ? to : overlay?.musicItemThumbnailOverlayRenderer?.content?.musicPlayButtonRenderer?.playNavigationEndpoint;
  return String((plays?.watchPlaylistEndpoint ?? plays?.watchEndpoint)?.playlistId).startsWith("RD");
};
const listOf = (value) => (Array.isArray(value) ? value : []);
/** Where a row leads: its title, the first column, says it. */
const rowLeads = ([first]) => listOf(first?.musicResponsiveListItemFlexColumnRenderer?.text?.runs).find((run) => run?.navigationEndpoint)?.navigationEndpoint;
/** `node`, found under `key`, with only what is kept of it. A section or a card of another kind stays as an empty
 *  object: linea-core tells one it may skip from one it does not know. */
const keep = (node, key) => {
  if (Array.isArray(node)) return node.map((child) => keep(child, key));
  if (node === null || typeof node !== "object") return node;
  const names = KEPT[key] || [];
  const out = {};
  for (const [name, child] of Object.entries(node)) {
    if (name === "subtitle" && !lineLeaves(node.navigationEndpoint, node.thumbnailOverlay)) continue;
    if (name === "flexColumns" && Array.isArray(child) && !lineLeaves(rowLeads(child), node.overlay)) {
      out[name] = keep(child.slice(0, 1), name);
      continue;
    }
    if (names.includes(name)) out[name] = keep(child, name);
    else if (key === "contents") out[name] = {};
  }
  return out;
};

const settle = (one, answer, account, more) => {
  if (isWaiting(one)) Object.assign(one, answer ? { state: "done", signedIn: account, answer, more } : { state: "failed" }, { doneAt: Date.now() });
};
const loggedIn = (body) => listOf(body.responseContext?.serviceTrackingParams).some((service) => listOf(service?.params).some((param) => param?.key === "logged_in" && param.value === "1"));
const kept = (contents) => ({ contents: keep(contents, "contents") });
const listed = (body) => (body && body.contents ? kept(body.contents) : null);

/**
 * The Home the page has, as it came: `parts` of `{ signedIn, answer }`, each in the shape of the first. `given`: how many
 * of them Linea has. `next`: what the page asks for the next one with, `null` after the last; it stays in the page.
 * The page may ask for the next part by itself too: each is kept until Linea asks for it.
 * `order`: which request it is the answer to, 0 for the one the page came with.
 */
let home = null;
let drawnAt = null;
/** When the Home was last asked for, by whichever ask: the page begins with one. */
let homeAskedAt = Date.now();
const HOME = "FEmusic_home";
const MARK = "ytmusic-browse-response yt-next-continuation";
const homePart = (sections, account) => ({ signedIn: account, answer: kept({ singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: { content: { sectionListRenderer: { contents: sections } } } }] } }) });
const nextOf = (list) => list.continuations?.[0]?.nextContinuationData?.continuation ?? null;
/** The one the page came with, from the data its list of sections was given; none while it has none. Its mark is drawn
 *  after them, and there is none when there are no more. */
const SECTIONS = "ytmusic-browse-response ytmusic-section-list-renderer";
const drawnHome = () => {
  const sections = document.querySelector(SECTIONS)?.data?.contents;
  if (!Array.isArray(sections) || sections.length === 0) return null;
  const next = document.querySelector(MARK)?.data?.continuation ?? null;
  drawnAt ??= Date.now();
  if (next === null && Date.now() - drawnAt < SETTLE_MS) return null;
  return { order: 0, parts: [homePart(sections, signedIn())], given: 0, next };
};
const give = (one, at) => {
  const part = home.parts[at];
  if (part) home.given = at + 1;
  const { signedIn: account, answer } = part ?? homePart([], home.parts[0].signedIn);
  settle(one, answer, account, home.given < home.parts.length || home.next !== null);
};
const takeHome = (one) => {
  if (!one.again) home ??= drawnHome();
  if (home && (!one.again || home.order > one.after)) return give(one, 0);
  if (Date.now() - homeAskedAt >= HOME_AGAIN_MS && Date.now() - one.askedAt < ANSWER_MS) goHome();
};
const takeMore = (one) => {
  if (!home || home.given === 0) return settle(one, null); // not of the Home that Linea has
  if (home.given < home.parts.length || home.next === null) return give(one, home.given);
  if (one.asked) return;
  one.asked = true;
  // As the page asks when its mark comes into sight, which it never does here (`SCREENS`). The answer is taken from its
  // client and not from `listenTo`: one that the client already has goes through no `fetch` of the window's.
  const network = document.querySelector("ytmusic-app")?.networkManager;
  if (!network) return settle(one, null);
  const [of, token] = [home, encodeURIComponent(home.next)];
  Promise.resolve(network.fetch(`/browse?ctoken=${token}&continuation=${token}&type=next`, {}))
    .then(hearMore.bind(null, of, of.next))
    .catch(() => settle(one, null));
};

// What the page is answered. Whose an answer is, it says itself (measured: a list's, its id; the Home's, its own), and the
// page's request is never touched: it comes compressed by the page's own code, and not every webview can undo that. One
// that nobody waits for is not even copied. One that failed, or was called off, says of nothing what it was: the ask goes
// on waiting, for the next one or for its time to end. Only the Home's next part is known by its address.
const isHome = (tab) => tab?.endpoint?.browseEndpoint?.browseId === HOME;
const hearHome = (order, body) => {
  const tab = body?.contents?.singleColumnBrowseResultsRenderer?.tabs?.[0]?.tabRenderer;
  const list = tab?.content?.sectionListRenderer;
  // The page makes one request of two for the same place, so an earlier one's answer may be the later ask's; but it never
  // takes the place of a later answer.
  if (!isHome(tab) || !Array.isArray(list?.contents) || home?.order > order) return;
  home = { order, parts: [homePart(list.contents, loggedIn(body))], given: home?.given ? 1 : 0, next: nextOf(list) };
};
const hearMore = (of, token, body) => {
  if (of.next !== token) return; // here already
  const list = body?.continuationContents?.sectionListContinuation;
  if (!Array.isArray(list?.contents)) return of === home ? settle(asks.more, null) : undefined;
  of.parts.push(homePart(list.contents, loggedIn(body)));
  of.next = nextOf(list);
};
const hearList = (body) => {
  const tabs = body?.contents?.singleColumnMusicWatchNextResultsRenderer?.tabbedRenderer?.watchNextTabbedResultsRenderer?.tabs;
  const queue = tabs?.[0]?.tabRenderer?.content?.musicQueueRenderer?.content?.playlistPanelRenderer;
  if (queue?.playlistId === asks.open.id) settle(asks.open, listed(body), loggedIn(body));
};
let orders = 0;
/** What to do with the answer to a request for `endpoint`, or nothing when Linea waits for none of it. */
const hears = (endpoint, token) => {
  if (endpoint === "next") return token === null && isWaiting(asks.open) ? hearList : null;
  if (token === null) return isWaiting(asks.home) ? hearHome.bind(null, ++orders) : null;
  home ??= drawnHome();
  return home?.next === token ? hearMore.bind(null, home, token) : null;
};
const listenTo = ([input, init], answer) => {
  const [path, query] = String(input?.url ?? input).split("?");
  const [, endpoint] = /\/youtubei\/v1\/(browse|next)$/.exec(path) ?? [];
  const hear = endpoint && hears(endpoint, new URLSearchParams(query).get("continuation"));
  if (!hear) return;
  const isCalledOff = () => (init?.signal ?? input?.signal)?.aborted;
  // Copied before the page has the answer: it may read it at once, and then there is no copy to take.
  answer.then((response) => response.clone().json()).then(hear, () => isCalledOff() || hear(null)).catch(() => {});
};
const { fetch } = window;
window.fetch = function (...args) {
  const answer = fetch.apply(this, args);
  try {
    listenTo(args, answer);
  } catch {} // whatever changed in the page, its own request is as it was
  return answer;
};

/** `one` is asked of YouTube Music through the page's own client, which has its session: with no account nothing is. `take`
 *  makes the answer that leaves the page of the one that came; `null`: it is not what it should be. */
const askSigned = (one, path, body, take) => {
  const network = document.querySelector("ytmusic-app")?.networkManager;
  if (!signedIn() || !network) return settle(one, null), one.n;
  Promise.resolve(network.fetch(path, body))
    .then((answer) => settle(one, take(answer), loggedIn(answer)))
    .catch(() => settle(one, null));
  return one.n;
};
const RATINGS = { INDIFFERENT: "none", LIKE: "liked", DISLIKE: "disliked" };
const RATES = { none: "/like/removelike", liked: "/like/like", disliked: "/like/dislike" };
/** What `next` says of the video it was asked of, in the button of the page's own player. (A queue's rows, `get_queue`'s too,
 *  do not tell a song disliked from one with no rating.) `null` in it: this one takes no rating. */
const ratingIn = (id, body) => {
  const button = listOf(body?.playerOverlays?.playerOverlayRenderer?.actions).find((action) => action?.likeButtonRenderer?.target?.videoId === id)?.likeButtonRenderer;
  if (button?.likesAllowed === false) return { videoId: id, rating: null };
  const rating = RATINGS[button?.likeStatus];
  return rating ? { videoId: id, rating } : null;
};

/** The page goes somewhere by its own navigation, as a click on one of its links does: it asks with its session. */
const visit = (endpoint) => {
  const app = document.querySelector("ytmusic-app");
  if (!app) return false;
  app.dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint } }));
  return true;
};
const goHome = () => {
  homeAskedAt = Date.now();
  return visit({ browseEndpoint: { browseId: HOME } });
};

window.__linea = {
  snapshot() {
    isolate();
    tick();
    seePicture();
    const pressed = keys;
    keys = [];
    return {
      atMs: Date.now(),
      ready: Boolean(player() && typeof player().loadVideoById === "function"),
      signedIn: signedIn(),
      online: navigator.onLine,
      only: isolated(),
      volume: loud.told === null ? null : { told: loud.told, now: loud.heard ? volumeNow() : loud.told },
      ...tell(now.song, Date.now()),
      keys: pressed,
    };
  },

  load(id, play, startMs, loadId) {
    if (asks.open) asks.open.loaded = true;
    fading = null;
    tick({ load: { id, play, atS: startMs / 1000, loadId } });
    seePicture();
    if (play) answerThere();
  },
  again: (loadId) => tick({ again: { loadId } }),
  play() {
    tick({ play: {} });
    answerThere();
  },
  pause: () => tick({ pause: {} }),
  seek: (ms) => tick({ seek: { atS: ms / 1000 } }),
  stop: () => tick({ stop: {} }),
  // WebKit's own seek, and not the player's: it empties what the output had, even to where it is, and in an ad too. No more
  // is known to do that and keep the song: a pause does not (output.rs).
  anew() {
    const video = player()?.querySelector("video");
    if (video) video.currentTime = video.currentTime;
  },
  renew: () => tick({ renew: {} }),
  volume(percent) {
    loud.told = percent;
    sound();
    keepLoud();
  },
  fade(ms) {
    if (loud.told === null) return;
    fading = ms > 0 ? { at: Date.now(), ms } : null;
    if (fading) fade(fading);
    else keepLoud();
  },
  /** As the page itself does for who subscribes. With the id alone, as `load` asks for it: the player knows by all it was
   *  given which one it has ready. */
  prepare: (id) => void ask("preloadVideoByPlayerVars", { videoId: id }),

  only(on, corners, clip) {
    isolates = on;
    clipGoes = on && clip;
    keepOnly();
    root().classList.toggle("linea-video", on);
    root().classList.toggle("linea-cover", on && !clip);
    rest();
    root().classList.toggle("linea-round", on && corners.some((radius) => radius > 0));
    root().style.setProperty("--linea-radius", corners.map((radius) => `${radius}px`).join(" "));
    const p = player();
    if (on) return isolate();
    // As it was: a popover that is not open is not drawn at all.
    if (p) p.removeAttribute("popover"), p.classList.remove("linea-player");
  },

  home(again) {
    const one = begin("home", { again, after: home?.order ?? 0, take: takeHome });
    if (again && !goHome()) settle(one, null);
    return one.n;
  },
  more() {
    const one = begin("more", { take: takeMore });
    takeMore(one);
    return one.n;
  },
  // Of the page's own the radio also starts its first song, over the one that plays: asked for here, with nothing
  // of the account.
  radio(id) {
    const one = begin("radio");
    const { clientName, clientVersion, hl, gl } = config("INNERTUBE_CONTEXT")?.client ?? {};
    if (!clientName) return settle(one, null), one.n;
    const body = { context: { client: { clientName, clientVersion, hl, gl } }, videoId: id, playlistId: `RDAMVM${id}`, isAudioOnly: true, enablePersistentPlaylistPanel: true };
    fetch("/youtubei/v1/next?prettyPrint=false", { method: "POST", credentials: "omit", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })
      .then((response) => response.json())
      .then((answer) => settle(one, listed(answer), false))
      .catch(() => settle(one, null));
    return one.n;
  },
  // Only the page's own requests have its session, and this one only describes the videos: nothing plays, and the page's
  // queue stays as it is.
  pairs: (ids) => askSigned(begin("pairs"), "/music/get_queue", { videoIds: ids }, (answer) => (Array.isArray(answer?.queueDatas) ? { queueDatas: keep(answer.queueDatas, "queueDatas") } : null)),
  // Linea's loads go straight to the player, and the page's own button stays with its queue: so it is asked of each song.
  // It too only describes the video.
  rating: (id) => askSigned(begin("rating"), "/next", { videoId: id }, (answer) => ratingIn(id, answer)),
  // The page's client may give a refusal as any other answer: what says it is one is its `error`.
  rate: (id, rating) => askSigned(begin("rate"), RATES[rating], { target: { videoId: id } }, (answer) => (answer?.responseContext && !answer.error ? { videoId: id, rating } : null)),
  open(id) {
    const one = begin("open", { id });
    if (!visit({ watchPlaylistEndpoint: { playlistId: id } })) settle(one, null);
    return one.n;
  },
  answers(n) {
    const one = Object.values(asks).find((asked) => asked && asked.n === n);
    if (!one) return { state: "failed" };
    if (isWaiting(one) && one.take) one.take(one);
    if (Date.now() - one.askedAt >= ANSWER_MS) settle(one, null);
    if (isWaiting(one)) return { state: "waiting" };
    const { state, signedIn: account, answer, more } = one;
    Object.assign(one, { state: "failed", answer: null });
    return state === "done" ? { state, signedIn: account, answer, ...(more !== undefined && { more }) } : { state };
  },
};
