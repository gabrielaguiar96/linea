// The fake `YT.Player` of the control build's tests (plan 5, Task 7). Only a control build started with
// LINEA_YT_FAKE=1 serves it (as /yt-fake.js), in place of YouTube's `iframe_api`. It runs inside the
// real frame (player::frame, from http://localhost), after /yt-frame.js, so the e2e goes through the
// production messages, origins and CSP. The server puts the catalog in front of it
// (`window.lineaFakeCatalog`, from tests/media/fixtures/youtube-catalog.json): the fake page has no
// `connect-src`.
//
// As the IFrame Player API does:
// - `new YT.Player(id, options)` puts an empty element of the same size where YouTube's iframe would
//   go, and calls `onReady` 300 ms later (late on purpose: the e2e's race of the first play);
// - the clock is the wall clock, and runs only while playing; `getCurrentTime()` reads 0 while
//   unstarted, cued, and buffering before the first play of a load (the real API does);
// - `loadVideoById`: unstarted (-1), buffering (3), then playing (1) from `startSeconds`;
//   `cueVideoById`: unstarted, then cued (5); `playVideo` from cued buffers, then plays from where it
//   was cued; `seekTo` keeps a pause paused and plays from any other state; at the duration, ended (0);
// - a catalog `error` fires `onError` with that code `errorDelayMs` after the load (50 by default); the
//   catalog's `errorCode`, if any (the anti-bot screen's `"auth"`), is in `getVideoData()` only
//   ERROR_CODE_LAG_MS after `onError`, as measured (empty at the call, there 250 ms later: embed gate,
//   run 49715929081); an id not in the catalog, 100. A load while an error is still due fires that
//   error first, with the previous video's data, as an error already on its way from YouTube's iframe
//   reaches the page after the page sent the next load;
// - a catalog `stuck` video is the anti-bot screen's second form: it stays unstarted (-1), with no data
//   (`getVideoData()` empty) and no error, whatever is asked of it (`playVideo`, `pauseVideo`, `seekTo`);
//   a `stuckMs` video does the same for that many ms after its load, then starts as the load asked
//   (buffering then playing, or cued), whatever was asked meanwhile: a load that starts late (a freeze
//   past the app's unstarted limit, or an ad that holds -1; neither was measured);
// - `getPlaybackRate()` / `setPlaybackRate()`: the clock runs at that rate (1 until set);
// - `onReady`, `onStateChange` and `onError` get `{ target, data }`.
// A catalog `adS` plays an ad first, for that many seconds of play. Task 1 never saw an ad
// (docs/spikes/sync-gate/results/embed.md, "Anúncio"): what it measured is that no video changed id
// or duration and none had its position go back. So during the ad the content keeps its id and its
// duration, reads 0 and is buffering (the content is not playing); a pause holds the ad, and a seek
// never skips it. With `adState: "playing"` (the adversarial ad), the player says PLAYING through the
// ad while the content's time stays frozen at 0: what an ad that reports itself as playback would look
// like to the app, short of a clock going back, which Task 1 never saw.
//
// Test-only messages from the parent (never in /yt-frame.js, which ships in release):
// - `{ linea: 1, test: "open" }` from a parent origin: `window.open` of a YouTube watch page, as a
//   click on the YouTube logo or an ad would;
// - `{ linea: 1, test: "probe" }` from `window.parent`, whatever its origin: answers to "*" with the
//   origins this frame sees, so the e2e can record them even where the strict post would fail.
(() => {
  "use strict";
  const READY_DELAY_MS = 300;
  const BUFFER_MS = 200;
  const TICK_MS = 50;
  const ERROR_DELAY_MS = 50;
  const ERROR_CODE_LAG_MS = 100;
  const NO_DATA = { video_id: "", title: "", author: "" };
  const S = { UNSTARTED: -1, ENDED: 0, PLAYING: 1, PAUSED: 2, BUFFERING: 3, CUED: 5 };
  const catalog = new Map((window.lineaFakeCatalog || []).map((video) => [video.videoId, video]));
  const cssSize = (value) => (typeof value === "number" ? `${value}px` : value || "100%");

  class Player {
    constructor(element, options) {
      const opts = options || {};
      const old = typeof element === "string" ? document.getElementById(element) : element;
      const stand = document.createElement("div");
      stand.id = old && old.id ? old.id : "player";
      stand.setAttribute("data-fake-player", "");
      stand.style.cssText = `display:block;width:${cssSize(opts.width)};height:${cssSize(opts.height)};background:#000`;
      if (old && old.parentNode) old.parentNode.replaceChild(stand, old);
      this.element = stand;
      this.events = opts.events || {};
      this.video = null;
      this.state = S.UNSTARTED;
      /** Content seconds at `since` (playing) or where it stands (any other state). */
      this.base = 0;
      this.since = null;
      /** The content played since its last load (before that, buffering reads 0). */
      this.started = false;
      this.adLeftMs = 0;
      this.adSince = null;
      this.rate = 1;
      /** The `onError` code of the current video, until it fires. */
      this.dueError = null;
      /** Until when a `stuckMs` video stays unstarted with no data (`null`: not stuck for a time). */
      this.stuckUntil = null;
      /** When the current video's `errorCode` shows in its data (`ERROR_CODE_LAG_MS` after its error). */
      this.errorCodeAt = null;
      /** Bumped by every command: a timer of an older one does nothing. */
      this.generation = 0;
      setTimeout(() => this.fire("onReady"), READY_DELAY_MS);
      setInterval(() => this.tick(), TICK_MS);
    }

    fire(name, data) {
      const handler = this.events[name];
      if (typeof handler === "function") handler({ target: this, data });
    }

    setState(state) {
      if (this.state === state) return;
      this.state = state;
      this.fire("onStateChange", state);
    }

    later(ms, run) {
      const generation = this.generation;
      setTimeout(() => {
        if (generation === this.generation) run();
      }, ms);
    }

    durationS() {
      return this.video && !this.video.error ? this.video.durationS : 0;
    }

    position() {
      if (this.state !== S.PLAYING || this.since === null) return this.base;
      return Math.min(this.durationS(), this.base + ((Date.now() - this.since) / 1000) * this.rate);
    }

    /** The content plays from `base`. */
    begin() {
      this.since = Date.now();
      this.started = true;
      this.setState(S.PLAYING);
    }

    /** The ad (what is left of it) plays, or the content buffers and then plays. */
    start() {
      if (this.adLeftMs > 0) {
        this.adSince = Date.now();
        this.setState(this.video.adState === "playing" ? S.PLAYING : S.BUFFERING);
        return;
      }
      this.setState(S.BUFFERING);
      this.later(BUFFER_MS, () => this.begin());
    }

    load(args, play) {
      if (this.dueError !== null) {
        // Already on its way: it arrives now, about the previous video (its data still in place).
        const code = this.dueError;
        this.dueError = null;
        this.fire("onError", code);
      }
      this.generation += 1;
      const videoId = typeof args === "string" ? args : String((args && args.videoId) || "");
      const startS = Number((typeof args === "object" && args && args.startSeconds) || 0);
      this.video = catalog.get(videoId) || { videoId, title: "", channel: "", durationS: 0, error: 100 };
      this.base = Math.max(0, startS);
      this.since = null;
      this.started = false;
      this.adLeftMs = (this.video.adS || 0) * 1000;
      this.adSince = null;
      this.errorCodeAt = null;
      this.stuckUntil = this.video.stuckMs ? Date.now() + this.video.stuckMs : null;
      this.state = null; // a load always announces unstarted, whatever came before
      this.setState(S.UNSTARTED);
      if (this.video.stuck) return;
      if (this.stuckUntil !== null) {
        this.later(this.video.stuckMs, () => {
          this.stuckUntil = null;
          if (play) this.start();
          else this.setState(S.CUED);
        });
        return;
      }
      if (this.video.error) {
        this.dueError = this.video.error;
        this.later(this.video.errorDelayMs || ERROR_DELAY_MS, () => {
          const code = this.dueError;
          this.dueError = null;
          if (code === null) return;
          this.errorCodeAt = Date.now() + ERROR_CODE_LAG_MS;
          this.fire("onError", code);
        });
        return;
      }
      if (play) this.later(BUFFER_MS, () => this.start());
      else this.setState(S.CUED);
    }

    loadVideoById(args) {
      this.load(args, true);
    }

    cueVideoById(args) {
      this.load(args, false);
    }

    /** Unstarted with no data, whatever is asked: a `stuck` video, or a `stuckMs` one before its time. */
    isStuck() {
      return Boolean(this.video && (this.video.stuck || (this.stuckUntil !== null && Date.now() < this.stuckUntil)));
    }

    playVideo() {
      if (!this.video || this.video.error || this.isStuck()) return;
      if (this.state === S.PLAYING || this.state === S.BUFFERING) return;
      this.generation += 1;
      if (this.state === S.ENDED) this.base = 0;
      if (this.state === S.PAUSED && this.started && this.adLeftMs === 0) return this.begin();
      this.start();
    }

    pauseVideo() {
      if (!this.video || this.video.error || this.isStuck()) return; // a stuck load stays at −1
      this.generation += 1;
      if (this.adSince !== null) {
        this.adLeftMs = Math.max(0, this.adLeftMs - (Date.now() - this.adSince));
        this.adSince = null;
      } else if (this.state === S.PLAYING) {
        this.base = this.position();
        this.since = null;
      } else if (this.state !== S.BUFFERING && this.state !== S.UNSTARTED) {
        return;
      }
      this.setState(S.PAUSED);
    }

    seekTo(seconds) {
      if (!this.video || this.video.error || this.isStuck()) return;
      if (this.adLeftMs > 0) return; // an ad is never sought past
      this.generation += 1;
      this.base = Math.min(this.durationS(), Math.max(0, Number(seconds) || 0));
      if (this.state === S.PAUSED) {
        this.since = null;
      } else if (this.state === S.PLAYING) {
        this.since = Date.now();
      } else {
        this.begin();
      }
      this.tick();
    }

    stopVideo() {
      this.generation += 1;
      this.dueError = null;
      this.base = 0;
      this.since = null;
      this.started = false;
      this.adSince = null;
      this.setState(S.UNSTARTED);
    }

    tick() {
      if (this.adSince !== null && Date.now() - this.adSince >= this.adLeftMs) {
        this.adLeftMs = 0;
        this.adSince = null;
        this.begin();
      }
      if (this.state === S.PLAYING && this.position() >= this.durationS()) {
        this.base = this.durationS();
        this.since = null;
        this.setState(S.ENDED);
      }
    }

    getCurrentTime() {
      if (!this.video) return 0;
      if (this.state === S.UNSTARTED || this.state === S.CUED) return 0;
      if (this.state === S.BUFFERING && !this.started) return 0;
      return this.position();
    }

    getDuration() {
      return this.durationS();
    }

    getPlayerState() {
      return this.state;
    }

    getVideoData() {
      const video = this.video;
      if (!video || video.error === 100 || this.isStuck()) return NO_DATA;
      const data = { video_id: video.videoId, title: video.title, author: video.channel };
      const shown = video.errorCode && this.errorCodeAt !== null && Date.now() >= this.errorCodeAt;
      return shown ? Object.assign(data, { errorCode: video.errorCode }) : data;
    }

    getPlaybackRate() {
      return this.rate;
    }

    setPlaybackRate(rate) {
      const next = Number(rate);
      if (!(next > 0)) return;
      if (this.state === S.PLAYING && this.since !== null) {
        this.base = this.position();
        this.since = Date.now();
      }
      this.rate = next;
    }

    isMuted() {
      return false;
    }

    mute() {}
    unMute() {}
    setVolume() {}

    getIframe() {
      return this.element;
    }

    destroy() {
      this.generation += 1;
    }
  }

  window.addEventListener("message", (event) => {
    if (event.source !== window.parent) return;
    const data = event.data;
    if (!data || data.linea !== 1 || typeof data.test !== "string") return;
    const frame = window.lineaFrame || { parentOrigins: [], parentOrigin: null };
    if (data.test === "probe") {
      const ancestors = window.location.ancestorOrigins;
      window.parent.postMessage(
        {
          linea: 1,
          test: "probe",
          seen: event.origin,
          origin: window.location.origin,
          ancestor: ancestors && ancestors.length > 0 ? ancestors[0] : null,
          referrer: document.referrer,
          parentOrigin: frame.parentOrigin,
        },
        "*",
      );
    } else if (data.test === "open" && frame.parentOrigins.includes(event.origin)) {
      window.open("https://www.youtube.com/watch?v=lineaplay01", "_blank");
    }
  });

  window.YT = { Player, PlayerState: { UNSTARTED: -1, ENDED: 0, PLAYING: 1, PAUSED: 2, BUFFERING: 3, CUED: 5 } };
  if (typeof window.onYouTubeIframeAPIReady === "function") window.onYouTubeIframeAPIReady();
})();
