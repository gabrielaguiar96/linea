// The script of the fake YouTube Music page (ytmusic-fake.ts): a `#movie_player` that misbehaves the way the
// real one was measured to (docs/spikes/ytmusic/results.md), and as much of the page around it as Linea uses.
// The page puts its data in `window.ytmusicFake` first (`PageData` in ytmusic-fake.ts). It needs no network but
// its own `fetch`, and no real media (but for a song that `sounds`): the clock is `Date.now()`, and the frame count is made up from it.
//
// What it does, with the times measured:
// - a load while something plays: 2 and -1 still under the old id (45 ms), 3 under the new one (60 ms), -1 and
//   3 again (250 ms), then 1 (650 ms). A cue ends in 5;
// - told of a song ahead (`preloadVideoByPlayerVars`, with its id alone), it says nothing and what plays goes on: the load of
//   it then needs neither its answer nor its first bytes, and plays in `READY_MS`. What is ready is spent by its load;
// - `stopVideo` says -1 and 5 before it returns;
// - signed in, `restoreAtMs` after it opens it puts the account's last song over whatever is there, stopped at
//   -1 (or playing by itself, with `restorePlays`);
// - at the end of a song (0) it loads the next one of its own queue 0.6 s later (-1, 3) and plays it 0.6 s after
//   that. Signed out, `stopVideo` calls that off; signed in it does not, and only a second one, once the song is
//   loading, does;
// - an ad has the class `ad-showing`, and the state says nothing of it: -1 all through one before the song, playing
//   or paused, and 1 through one after it, with 0 only once that is over. `getCurrentTime()` stays the song's; the
//   media element's `currentTime` and `paused` are the ad's; a seek does not skip it;
// - two ads may come one after the other with `ad-showing` all the while; by which id the player goes in an ad, and
//   what its answer is about, was seen only before a song (the song's own, always): `adIds` and `adsUnnamed` have it
//   both ways. `adAtOnce`: an ad with no event of its song before it (not seen either);
// - the media session has the song's channel, and in an ad the advertiser's name;
// - with no network an ad stops as well, its media still "playing";
// - a video that cannot play: `onError` 150 and `errorCode` "auth", all alike, told apart by the `status`. Whether the
//   last two may come after the first was not measured: `errorLagMs`;
// - `refusals`: that many loads end in `ump.spsrejectfailure`, with the status OK;
// - with nobody at the page for long (41 min), it asks "are you still there?" in a box, and pauses. A play goes on with
//   that song and leaves the box where it is. The box's own button closes it, and plays. Only a press of the mouse
//   (`mousedown`, which a script's `click()` has none of) is somebody there: without one, every song after it pauses
//   again, `THERE_MS` in, whatever became of the box;
// - until something has played, it plays only in a load or a play asked with the person's gesture (WebKit);
// - out of sight (`document.hidden`) it draws no frame;
// - it moves its player in the document at every navigation;
// - its player is in a `ytmusic-player`, whose `playback-mode` says what its own queue is for: at a song with no picture of
//   its own (`ATV_PREFERRED`) the video's place is not drawn at all, and what Linea loads does not change it. A video that is
//   not drawn had no frames (0 in the first 10 s, measured);
// - it asks for the Home's next shelves by itself when its mark (`yt-next-continuation`) comes into sight, never
//   with the page out of sight (`document.hidden`; measured), and what it
//   sends YouTube Music is a `Request` with a compressed body;
// - it chooses the picture by the size it has as a song is loaded, and keeps to it as it grows. Asked for another
//   (`setPlaybackQualityRange`) it fetches that one `RAISED_MS` later, if it is still asked for by then, and goes on with it
//   back in "auto". What was asked for is kept in its store (`yt-player-quality`), and one found there as it opens may hold
//   every song to it;
// - it asks the browser to ask the person before its document goes (`beforeunload`).
(() => {
  "use strict";
  const fake = window.ytmusicFake;
  window.addEventListener("beforeunload", (event) => {
    event.preventDefault();
    event.returnValue = "";
  });
  const S = { UNSTARTED: -1, ENDED: 0, PLAYING: 1, PAUSED: 2, BUFFERING: 3, CUED: 5 };
  const LEFT_MS = 45;
  const TAKEN_MS = 60;
  const ANSWERED_MS = 250;
  const PLAYS_MS = 650;
  const READY_MS = 200;
  const ANSWERED_READY_MS = 80;
  const NEXT_MS = 600;
  const THERE_MS = 560;
  const TICK_MS = 50;
  const FPS = 30;
  const RAISED_MS = 600;
  const LINES = { tiny: 144, medium: 360, large: 480, hd720: 720, hd1080: 1080 };
  /** The mark of the Home's next shelves is drawn after them. */
  const MARKED_MS = 100;
  /** For how long a place is asked for once. That it is, was measured; for how long, not: 3 s later it is asked again. */
  const JOINED_MS = 1000;
  const STATUS = {
    blocked: ["UNPLAYABLE", "Este vídeo não está disponível no seu país"],
    private: [fake.signedIn ? "ERROR" : "LOGIN_REQUIRED", "Este vídeo é privado"],
    removed: ["ERROR", "Vídeo indisponível"],
  };
  fake.gesture ??= () => true;
  fake.calls ??= [];
  fake.sounds ??= [];
  fake.adsHeld ??= []; // whether each of the next ads is there and does not start, as media the browser refuses to play
  const QUALITY = "yt-player-quality";
  const held = JSON.parse(JSON.parse(window.localStorage.getItem(QUALITY) ?? "null")?.data ?? "null")?.quality === LINES.tiny;
  /** The one for the page's size: up to 1.2 times its lines, and from 360 on, as measured. */
  const fitting = () => ["medium", "large", "hd720"].find((name) => LINES[name] * 1.2 >= window.innerHeight * window.devicePixelRatio) ?? "hd1080";
  const sizeOf = (name) => `${Math.round((LINES[name] * 16) / 9)}x${LINES[name]}@30`;
  let quality = "medium";
  /** How loud its player is. A song or an ad may come with a volume of its own (`volumes`, one for each, in order). */
  const loud = { volume: 100, muted: false };
  const setLoud = (next) => {
    Object.assign(loud, next);
    // What is heard of it is the element's.
    if (sounding !== null) [video.muted, video.volume] = [loud.muted, loud.volume / 100];
  };
  const comesAt = () => setLoud(fake.volumes?.shift());
  let chosen = held ? "tiny" : "auto";
  const videos = new Map(fake.catalog.videos.map((video) => [video.videoId, video]));
  const make = (tag, className, text) => {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text) el.textContent = text;
    return el;
  };

  // ---- the page ----
  const app = make("ytmusic-app");
  const browse = make("div", "browse");
  const holders = [make("div", "player-page"), make("div", "player-bar")];
  const home = make("ytmusic-browse-response");
  const list = make("ytmusic-section-list-renderer");
  browse.append(home);
  home.append(list);
  const nav = make("nav", "chrome", "YouTube Music");
  // What the real page shows of the account, for the tests that nothing of it leaves the page.
  if (fake.signedIn) nav.append(make("ytmusic-settings-button", "account", fake.accountName));
  app.append(nav, browse, ...holders);
  const root = make("div", "html5-video-player");
  if (fake.playerAtMs === 0) root.id = "movie_player";
  else setTimeout(() => (root.id = "movie_player"), fake.playerAtMs);
  if (fake.reloadsAtMs !== null) setTimeout(() => location.reload(), fake.reloadsAtMs);
  const box = make("div", "html5-video-container");
  const video = make("video");
  const skip = make("button", "ytp-ad-skip-button", "Pular anúncio");
  box.append(video);
  root.append(box, make("div", "ytp-chrome-bottom", "0:00 / 0:20"), skip);
  const host = make("ytmusic-player");
  const songVideo = make("div");
  songVideo.id = "song-video";
  host.append(songVideo);
  songVideo.append(root);
  holders[0].append(host);
  document.body.append(app);
  // What a section has is in its list's data: an element's own is not always there to read (measured, of the grid).
  const addSections = (sections) => {
    list.data = { contents: [...(list.data?.contents ?? []), ...sections] };
    for (const section of sections) if (section.musicCarouselShelfRenderer) list.append(make("ytmusic-carousel-shelf-renderer", "", "A shelf"));
  };
  const drawSections = (sections) => {
    for (const old of document.querySelectorAll("ytmusic-carousel-shelf-renderer")) old.remove();
    list.data = undefined;
    addSections(sections);
  };
  setTimeout(() => {
    drawSections(fake.sections);
    setTimeout(() => setMark(fake.nextShelves), MARKED_MS);
  }, fake.drawsAtMs);

  // ---- the player ----
  const listeners = { onStateChange: [], onError: [] };
  let current = { videoId: "", title: "", channel: "", durationS: 0 };
  let state = S.UNSTARTED;
  let errorCode = null;
  let answered = false;
  let base = 0;
  let since = null;
  let frames = 0;
  let rate = 1;
  let ad = null; // { id, totalMs, leftMs, since, paused, more, then }
  let adAfterDone = false;
  let stalled = false;
  let asked = false; // you there? In this song
  let nobody = false; // for long: until a press of the mouse
  app.addEventListener("mousedown", () => (nobody = false));
  const there = make("tp-yt-paper-dialog");
  let playsOnce = false;
  let pausedWhileLoading = false;
  let turn = 0; // a load, a stop: the timers of the one before do nothing
  let pageTurn = 0;
  let playsMs = 0; // from the answer to the song, of the last load
  const refused = new Map();
  const ready = new Set(); // songs asked for ahead
  const queue = [...(fake.pageQueue ?? fake.catalog.pageQueue)];

  const later = (ms, run) => {
    const mine = turn;
    setTimeout(() => mine === turn && run(), ms);
  };
  const fire = (name, data) => {
    for (const listener of [...listeners[name]]) listener(data);
  };
  const isPlaying = () => state === S.PLAYING && ad === null;
  /** The network the media comes by. */
  const stream = () => fetch("/fake/stream").then((answer) => {
    if (!answer.ok) throw new Error("no network");
  });
  /** With `real`, a tone the system hears and shows: it plays from the first load on, as far as a test needs it. In the
   *  document, as the real page's media is. */
  const tone = fake.real ? Object.assign(document.createElement("audio"), { src: "/tone.wav", loop: true }) : null;
  if (tone) document.body.append(tone);
  /** With `sings`, the song and its ads come as the real page's audio does: WebM/Opus, in a media source of its own for
   *  each, the first 20 s at once and the rest as it goes. Nobody hears it. An ad's says its words 5 s late: were it
   *  taken for the song's, the lyrics would be 5 s off. */
  const sources = [];
  const sing = (offsetS) => {
    const mine = turn;
    const source = new (window.ManagedMediaSource ?? window.MediaSource)();
    const media = Object.assign(document.createElement("audio"), { muted: true, disableRemotePlayback: true, src: URL.createObjectURL(source) });
    sources.push(media); // nothing else holds it
    source.addEventListener("sourceopen", async () => {
      const buffer = source.addSourceBuffer('audio/webm; codecs="opus"');
      buffer.timestampOffset = offsetS;
      buffer.mode = current.mode ?? "segments";
      for (let n = 0; mine === turn; n += 1) {
        const piece = await fetch(`/fake/song/${n}`);
        if (!piece.ok) return source.endOfStream();
        buffer.appendBuffer(await piece.arrayBuffer());
        await new Promise((done) => buffer.addEventListener("updateend", done, { once: true }));
        if (n >= 2) await new Promise((done) => setTimeout(done, 500));
      }
    }, { once: true });
  };
  let sings = false; // the song's own source is there
  /** With `sounds`, the song is the player's own `<video>`, as the real page's is: a tone, WebM/Opus in a media source, heard, whose
   *  clock is the song's. Of any other the element only says what it would. */
  let own = null; // what the browser itself has of the element, under what it says here
  let sounding = null; // the load whose tone is in the element
  const sound = () => {
    if (sounding === turn) return void video.play();
    const mine = (sounding = turn);
    own ??= Object.fromEntries(["currentTime", "paused", "readyState", "videoWidth", "videoHeight"].map((name) => [name, Object.getOwnPropertyDescriptor(name.startsWith("video") ? HTMLVideoElement.prototype : HTMLMediaElement.prototype, name)]));
    const source = new MediaSource();
    source.addEventListener("sourceopen", async () => {
      const buffer = source.addSourceBuffer('audio/webm; codecs="opus"');
      const tone = await (await fetch("/fake/tone.webm")).arrayBuffer();
      if (mine !== sounding) return;
      buffer.addEventListener("updateend", () => source.readyState === "open" && source.endOfStream(), { once: true });
      buffer.appendBuffer(tone);
    }, { once: true });
    video.src = URL.createObjectURL(source);
    setLoud();
    own.currentTime.set.call(video, base);
    void video.play();
  };
  const hush = () => {
    if (sounding === null) return;
    sounding = null;
    video.removeAttribute("src");
    video.load();
  };
  const position = () => (sounding !== null ? own.currentTime.get.call(video) : since === null ? base : Math.min(current.durationS, base + ((Date.now() - since) / 1000) * rate));
  const hold = () => {
    if (since === null) return;
    frames += Math.floor((position() - base) * FPS);
    base = position();
    since = null;
  };
  /** What is heard, from when to when: the tests ask for silence. */
  let heard = null;
  let reported = 0; // two of the same millisecond, the end of one thing and the start of the next, arrive in any order
  const hear = () => {
    const now = (ad ? !ad.paused : state === S.PLAYING) ? { videoId: current.videoId, ad: ad !== null } : null;
    if (heard && now && heard.videoId === now.videoId && heard.ad === now.ad) return;
    if (heard) heard.toMs = Date.now();
    heard = now && { ...now, fromMs: Date.now(), toMs: null };
    if (heard) fake.sounds.push(heard);
    if (fake.reports) void fetch("/fake/sound", { method: "POST", body: JSON.stringify({ now, atMs: Date.now(), nth: reported++ }) }).catch(() => {});
  };
  const set = (next) => {
    if (state === next) return;
    if (next !== S.PLAYING) hold();
    state = next;
    if (next === S.PLAYING) since = Date.now();
    hear();
    fire("onStateChange", next);
  };
  const endAd = () => {
    const { more, then } = ad;
    if (more.length > 0) return startAds(more, then);
    ad = null;
    root.classList.remove("ad-showing");
    then();
  };
  /** Whose name the system shows. */
  const publish = (artist, title) => {
    if (navigator.mediaSession) navigator.mediaSession.metadata = new MediaMetadata({ artist, title });
  };
  let adNumber = 0;
  const startAds = ([seconds, ...more], then) => {
    hold();
    const held = fake.adsHeld.shift() ?? false;
    ad = { id: `fakead${String(++adNumber).padStart(5, "0")}`, totalMs: seconds * 1000, leftMs: seconds * 1000, since: Date.now(), paused: held, more, then };
    root.classList.add("ad-showing");
    comesAt();
    publish("Linea advertiser", "An ad");
    if (current.sings) sing(5);
    playsOnce ||= !held;
    if (state !== S.PLAYING) set(S.UNSTARTED);
    hear();
  };
  skip.addEventListener("click", () => ad && endAd());
  {
    const [box, holder, yes] = [make("ytmusic-you-there-renderer", "", "Você ainda está aí?"), make("yt-button-renderer"), make("button", "", "Sim")];
    there.append(box);
    box.append(holder);
    holder.append(yes);
    yes.addEventListener("click", () => {
      there.opened = false;
      if (state === S.PAUSED) plays();
    });
  }

  const plays = () => {
    if (current.sings && !sings) sing(0);
    sings = true;
    playsOnce = true;
    publish(current.channel, current.title);
    if (current.sounds && !pausedWhileLoading) sound();
    set(pausedWhileLoading ? S.PAUSED : S.PLAYING);
  };
  /** The video is in the player, and nothing is wrong with it: it starts. */
  const begin = (allowed) => {
    answered = true;
    if (current.stuck || !allowed) return;
    const go = () => {
      const left = refused.has(current.videoId) ? refused.get(current.videoId) : current.refusals || 0;
      if (left > 0) {
        refused.set(current.videoId, left - 1);
        errorCode = "ump.spsrejectfailure";
        return set(S.UNSTARTED);
      }
      plays();
    };
    if (current.adBeforeS) later(0, () => startAds(current.adBeforeS, go));
    else later(playsMs, go);
    set(S.BUFFERING);
  };
  const take = (videoId, startS) => {
    hold();
    hush();
    comesAt();
    current = videos.get(videoId) || { videoId, title: "", channel: "", durationS: 0, bad: "removed" };
    errorCode = null;
    answered = false;
    base = startS;
    sings = false;
    adAfterDone = false;
    stalled = false;
    asked = false;
    if (ad) {
      ad = null;
      root.classList.remove("ad-showing");
      hear();
    }
  };
  /** `loadVideoById` or `cueVideoById`, from Linea. */
  const load = (args, play) => {
    const { videoId, startSeconds = 0 } = typeof args === "string" ? { videoId: args } : args;
    const allowed = fake.gesture() || playsOnce;
    fake.calls.push({ name: play ? "loadVideoById" : "cueVideoById", videoId, startSeconds, gesture: fake.gesture(), size: [window.innerWidth, window.innerHeight] });
    quality = held ? "tiny" : fitting();
    if (play) void tone?.play();
    turn += 1;
    if (!fake.signedIn) pageTurn += 1;
    answered = false; // whatever is asked until then is about this load
    pausedWhileLoading = false;
    const isReady = play && ready.delete(videoId);
    playsMs = isReady ? READY_MS - ANSWERED_READY_MS : PLAYS_MS - ANSWERED_MS;
    later(LEFT_MS, () => {
      if (state === S.PLAYING) set(S.PAUSED);
      if (state !== S.UNSTARTED) set(S.UNSTARTED);
    });
    later(TAKEN_MS, () => {
      take(videoId, startSeconds);
      if (!play) return;
      if (!(fake.adAtOnce && current.adBeforeS && allowed)) return set(S.BUFFERING);
      turn += 1; // the ad is what comes
      answered = true;
      state = S.UNSTARTED;
      startAds(current.adBeforeS, plays);
    });
    later(isReady ? ANSWERED_READY_MS : ANSWERED_MS, () => {
      if (current.bad || fake.antiBot) {
        const says = () => ((answered = true), (errorCode = "auth"));
        if (fake.errorLagMs > 0) later(fake.errorLagMs, says);
        else says();
        fire("onError", 150);
        return set(S.UNSTARTED);
      }
      set(S.UNSTARTED);
      if (play && fake.slowMs > 0) later(fake.slowMs, () => begin(allowed));
      else if (play) begin(allowed);
      else {
        answered = true;
        set(S.CUED);
      }
    });
  };
  /** A song the page itself puts in the player, over whatever is there: stopped, or on its way to playing. */
  const pageLoads = (videoId, play) => {
    turn += 1;
    if (state === S.PLAYING) set(S.PAUSED);
    if (state !== S.UNSTARTED) set(S.UNSTARTED);
    take(videoId, 0);
    host.setAttribute("playback-mode", current.kind === "song" ? "ATV_PREFERRED" : "OMV_PREFERRED");
    pausedWhileLoading = false;
    answered = true;
    fire("onStateChange", S.UNSTARTED);
    if (!play) return;
    later(2, () => {
      if (current.adBeforeS && fake.adAtOnce) return startAds(current.adBeforeS, plays);
      if (current.adBeforeS) {
        later(NEXT_MS, () => startAds(current.adBeforeS, plays));
        return set(S.BUFFERING);
      }
      later(NEXT_MS, plays); // before 3 is told: who hears it may stop the song
      set(S.BUFFERING);
    });
  };
  const pageGoesOn = () => {
    const mine = ++pageTurn;
    const next = queue[(queue.indexOf(current.videoId) + 1) % queue.length];
    setTimeout(() => mine === pageTurn && pageLoads(next, true), NEXT_MS);
  };
  const end = () => {
    base = current.durationS;
    since = null;
    set(S.ENDED);
    if (state === S.ENDED || fake.signedIn) pageGoesOn();
  };
  setInterval(() => {
    if (ad && !ad.paused && !ad.stalled && Date.now() - ad.since >= ad.leftMs) return endAd();
    if (!isPlaying()) return;
    if (!asked && (nobody ? Date.now() - since >= THERE_MS : current.youThereAtS && position() >= current.youThereAtS)) {
      asked = true;
      nobody = true;
      there.opened = true;
      app.append(there);
      set(S.PAUSED);
    } else if (position() >= current.durationS) {
      if (current.adAfterS && !adAfterDone) {
        adAfterDone = true;
        startAds(current.adAfterS, end);
      } else end();
    }
  }, TICK_MS);
  // The song comes from the network: with none, it stalls (3), and goes on when it is back.
  setInterval(() => {
    const mine = turn;
    if (ad && !ad.paused) {
      const of = ad;
      stream().then(
        () => of === ad && of.stalled && Object.assign(of, { stalled: false, since: Date.now() }),
        () => of === ad && !of.stalled && Object.assign(of, { stalled: true, leftMs: of.leftMs - (Date.now() - of.since) }),
      );
      return;
    }
    if (!isPlaying() && !stalled) return;
    stream().then(
      () => mine === turn && stalled && ((stalled = false), set(S.PLAYING)),
      () => mine === turn && isPlaying() && ((stalled = true), set(S.BUFFERING)),
    );
  }, 1000);
  if (fake.signedIn && fake.restoreAtMs !== null) {
    setTimeout(() => pageLoads(queue[0], fake.restorePlays), fake.restoreAtMs);
  }

  /** The page puts a song of its own in its player, now: the tests' handle. */
  fake.pageLoads = pageLoads;

  Object.assign(root, {
    addEventListener: (name, listener) => listeners[name].push(listener),
    loadVideoById: (args) => load(args, true),
    cueVideoById: (args) => load(args, false),
    preloadVideoByPlayerVars({ videoId, ...rest }) {
      fake.calls.push({ name: "preloadVideoByPlayerVars", videoId, gesture: fake.gesture() });
      if (Object.keys(rest).length === 0 && videoId !== current.videoId) ready.add(videoId);
    },
    playVideo() {
      fake.calls.push({ name: "playVideo", gesture: fake.gesture() });
      if (!fake.gesture() && !playsOnce) return;
      if (ad) return void (ad.paused && (Object.assign(ad, { paused: false, since: Date.now() }), hear()));
      if (current.bad || fake.antiBot || current.stuck || !current.videoId || state === S.PLAYING) return;
      if (state === S.BUFFERING || !answered) return void (pausedWhileLoading = false);
      if (state === S.ENDED) base = 0;
      if (state === S.PAUSED) return plays();
      pausedWhileLoading = false;
      begin(true);
    },
    pauseVideo() {
      fake.calls.push({ name: "pauseVideo", gesture: fake.gesture() });
      if (ad) return void (!ad.paused && (Object.assign(ad, { paused: true, leftMs: ad.leftMs - (Date.now() - ad.since) }), hear()));
      if (state === S.BUFFERING || !answered) pausedWhileLoading = true;
      else if (state === S.PLAYING) sounding !== null && video.pause(), set(S.PAUSED);
    },
    seekTo(seconds) {
      fake.calls.push({ name: "seekTo", seconds, gesture: fake.gesture() });
      if (ad || current.bad || current.stuck) return;
      hold();
      base = Math.max(0, Math.min(current.durationS, seconds));
      if (sounding !== null) own.currentTime.set.call(video, base);
      if (state === S.PLAYING) since = Date.now();
      else if (state === S.ENDED || state === S.CUED) plays();
    },
    stopVideo() {
      fake.calls.push({ name: "stopVideo", gesture: fake.gesture() });
      tone?.pause();
      hush();
      turn += 1;
      if (!fake.signedIn) pageTurn += 1;
      ad = null;
      root.classList.remove("ad-showing");
      set(S.UNSTARTED);
      base = 0;
      set(S.CUED);
    },
    getPlaybackQuality: () => quality,
    getPreferredQuality: () => chosen,
    getStatsForNerds: () => ({ resolution: `${sizeOf(quality)} / ${sizeOf(fitting())}` }),
    setPlaybackQualityRange(least, most) {
      fake.calls.push({ name: "setPlaybackQualityRange", range: [least, most], gesture: fake.gesture() });
      chosen = most;
      window.localStorage.setItem(QUALITY, JSON.stringify({ data: JSON.stringify({ quality: LINES[most] ?? 0, previousQuality: LINES[quality] }) }));
      setTimeout(() => chosen === most && most in LINES && (quality = most), RAISED_MS);
    },
    setVolume(percent) {
      fake.calls.push({ name: "setVolume", percent, gesture: fake.gesture() });
      setLoud({ volume: percent });
    },
    mute() {
      fake.calls.push({ name: "mute", gesture: fake.gesture() });
      setLoud({ muted: true });
    },
    unMute() {
      fake.calls.push({ name: "unMute", gesture: fake.gesture() });
      setLoud({ muted: false });
    },
    getVolume: () => loud.volume,
    isMuted: () => loud.muted,
    getPlayerState: () => state,
    getCurrentTime: () => position(),
    getDuration: () => (current.bad ? 0 : current.durationS),
    getPlaybackRate: () => rate,
    getVideoData: () => (ad && fake.adIds === "own" ? { video_id: ad.id, title: "An ad", author: "An advertiser", errorCode, isPlayable: true } : { video_id: current.videoId, title: current.title, author: current.channel, errorCode, isPlayable: true }),
    getPlayerResponse() {
      if (!answered || (ad && fake.adsUnnamed)) return null;
      const [status, reason] = fake.antiBot ? ["LOGIN_REQUIRED", "Faça login para confirmar que você não é um robô"] : STATUS[current.bad] || ["OK", undefined];
      const known = status === "OK" || status === "UNPLAYABLE";
      return {
        playabilityStatus: { status, reason },
        ...(known && { videoDetails: { videoId: current.videoId, musicVideoType: current.kind === "song" ? "MUSIC_VIDEO_TYPE_ATV" : "MUSIC_VIDEO_TYPE_OMV" } }),
      };
    },
  });
  // The media element, as far as it is read: an ad's own time, and frames only of a song with a clip.
  const clip = () => current.kind !== "song";
  for (const [name, get] of Object.entries({
    currentTime: () => (ad ? (ad.totalMs - ad.leftMs + (ad.paused || ad.stalled ? 0 : Date.now() - ad.since)) / 1000 : position()),
    paused: () => (ad ? ad.paused : state !== S.PLAYING),
    readyState: () => (ad?.stalled ? 2 : ad || state === S.PLAYING ? 4 : 0),
    videoWidth: () => (clip() ? 1280 : 0),
    videoHeight: () => (clip() ? 720 : 0),
  })) Object.defineProperty(video, name, { get: () => (sounding !== null ? own[name].get.call(video) : get()), set: (value) => sounding !== null && own[name].set?.call(video, value), configurable: true });
  let drawn = 0;
  const count = () => (clip() ? frames + (isPlaying() && since !== null ? Math.floor((position() - base) * FPS) : 0) : 0);
  video.getVideoPlaybackQuality = () => {
    if (!document.hidden && video.getClientRects().length > 0) drawn = count();
    return { totalVideoFrames: drawn };
  };

  // ---- what the page asks for when it goes somewhere ----
  let place = 0;
  const songsOf = (answer) => {
    const [tab] = answer.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs;
    const panel = tab.tabRenderer.content.musicQueueRenderer.content?.playlistPanelRenderer;
    return (panel?.contents ?? []).flatMap((entry) => (entry.playlistPanelVideoWrapperRenderer?.primaryRenderer ?? entry).playlistPanelVideoRenderer?.videoId ?? []);
  };
  const post = async (endpoint, body, query = "", signal = undefined) => {
    const plain = new Response(JSON.stringify({ context: {}, ...body })).body;
    const packed = await new Response(plain.pipeThrough(new CompressionStream("gzip"))).arrayBuffer();
    const headers = { "content-type": "application/json", "content-encoding": "gzip" };
    const [url, init] = [`/youtubei/v1/${endpoint}?${query}prettyPrint=false`, { method: "POST", headers, signal }];
    // The real one sends a `Request`. A stream can be read only once, by whoever sends it.
    const answer = await (fake.streams ? fetch(url, { ...init, body: new Response(packed).body, duplex: "half" }) : fetch(new Request(url, { ...init, body: packed })));
    return answer.json();
  };
  /** The page's own client of the network, with its session. */
  app.networkManager = {
    fetch: (path, body) => {
      const [endpoint, query] = path.slice(1).split("?");
      return post(endpoint, body, query && `${query}&`);
    },
  };
  let visit = null; // the last place asked for, until it comes
  /** The page goes to a place: twice to the same one in a moment is one request (measured), unless `rushes`, when each
   *  new one calls off the one before (`"abort"`) or goes along with it (`"both"`). */
  const goTo = (browseId) => {
    if (visit?.browseId === browseId && fake.rushes === null && Date.now() - visit.askedAt < JOINED_MS) return;
    if (fake.rushes === "abort") visit?.controller.abort();
    const mine = (visit = { browseId, askedAt: Date.now(), controller: new AbortController() });
    post("browse", { browseId }, "", mine.controller.signal)
      .then((answer) => {
        if (visit !== mine) return;
        drawSections(listOf(answer).contents);
        setMark(nextOf(listOf(answer)));
      })
      .catch(() => {})
      .finally(() => visit === mine && (visit = null));
  };
  // The Home's next shelves: asked for whenever the mark comes into sight, one at a time, the last one with no mark.
  const mark = make("yt-next-continuation");
  const marks = make("div", "marks");
  let asking = false;
  const setMark = (next) => {
    mark.data = next && { continuation: next };
    if (next) marks.append(mark);
    else mark.remove();
  };
  const goOn = () => {
    if (asking || !mark.data) return;
    asking = true;
    const { continuation } = mark.data;
    post("browse", {}, `ctoken=${continuation}&continuation=${continuation}&type=next&`)
      .then((answer) => {
        if (mark.data?.continuation !== continuation) return;
        const more = answer.continuationContents.sectionListContinuation;
        addSections(more.contents);
        setMark(nextOf(more));
      })
      .catch(() => {})
      .finally(() => (asking = false));
  };
  const nextOf = (list) => list.continuations?.[0].nextContinuationData.continuation ?? null;
  home.append(marks);
  if (window.IntersectionObserver) new IntersectionObserver((seen) => seen.at(-1).isIntersecting && goOn()).observe(mark);
  else mark.addEventListener("fake-in-sight", () => !document.hidden && goOn());
  /** The page asks for the next shelves with nobody scrolling. */
  fake.goOn = goOn;
  const listOf = (answer) => answer.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer;
  app.addEventListener("yt-navigate", (event) => {
    const { browseEndpoint, watchEndpoint, watchPlaylistEndpoint } = event.detail.endpoint;
    place = 1 - place;
    holders[place].append(host);
    if (browseEndpoint) return goTo(browseEndpoint.browseId);
    post("next", watchEndpoint || watchPlaylistEndpoint).then((answer) => {
      const songs = songsOf(answer);
      if (songs.length === 0) return;
      queue.splice(0, queue.length, ...songs);
      pageTurn += 1;
      pageLoads(songs[0], true);
    }).catch(() => {});
  });
})();
