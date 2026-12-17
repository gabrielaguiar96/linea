// The embed gate (plan 5, Task 1). Runs inside the production frame, after yt-frame.js, with no click:
// for each video of /gate-videos.json it calls loadVideoById (no mute) on the frame's own player and
// reads it every 250 ms (setInterval, never requestAnimationFrame) for 15 s, the window that decides
// "played". A video with no error and under 10 s of content by then (a long ad, a slow start) is read
// on, up to 45 s, so a preroll is seen to its end. Every record is one JSON line posted to
// /gate-record, in order:
//   boot     the frame ran: its origin, referrer, parent origins, user agent, media codecs
//   csp      a load the frame's CSP blocked;  load-error  a script that did not load
//   ready    the player's onReady;            fatal       no onReady within 30 s
//   sample   { id, index, t, state, time, duration, videoId, muted } every 250 ms
//   state    an onStateChange;                error       an onError (153 = no Referer), with what
//            getVideoData() says at that instant (`atError`: its errorCode and video_id) and the ms
//            since the video's load;  error-later  the same reading 0 ms and 250 ms after it (is the
//            errorCode already there when onError fires, or does it come later?)
//   video    the summary of one video (see summarize)
//   done     the totals, last
(() => {
  "use strict";
  const WINDOW_MS = 15000;
  const EXTENDED_MS = 45000;
  const SAMPLE_MS = 250;
  const CLOCK_WINDOW_MS = 5000;
  const READY_TIMEOUT_MS = 30000;
  const PLAYED_SEC = 10;
  const PLAYING = 1;

  // Posts in order: each record waits for the one before it.
  let queue = Promise.resolve();
  const post = (kind, data = {}) => {
    const line = JSON.stringify({ kind, wallMs: Date.now(), ...data });
    queue = queue.then(() => fetch("/gate-record", { method: "POST", body: line }).catch(() => {}));
    return queue;
  };

  const codecs = [
    'video/webm; codecs="vp9"',
    'video/mp4; codecs="avc1.42E01E"',
    'video/mp4; codecs="av01.0.05M.08"',
    'audio/webm; codecs="opus"',
    'audio/mp4; codecs="mp4a.40.2"',
  ];
  const mediaSource = window.MediaSource || window.ManagedMediaSource;
  post("boot", {
    origin: window.location.origin,
    referrer: document.referrer,
    parentOrigins: window.lineaFrame ? window.lineaFrame.parentOrigins : null,
    userAgent: navigator.userAgent,
    mediaSource: mediaSource ? mediaSource.name : null,
    codecs: Object.fromEntries(codecs.map((c) => [c, !!(mediaSource && mediaSource.isTypeSupported(c))])),
  });
  document.addEventListener("securitypolicyviolation", (e) =>
    post("csp", { directive: e.violatedDirective, blocked: e.blockedURI, source: e.sourceFile }),
  );
  // Capture phase: a script element that fails to load fires `error` on itself, not on window.
  window.addEventListener(
    "error",
    (e) => {
      if (e.target && e.target !== window && e.target.src) post("load-error", { src: e.target.src });
      else post("script-error", { message: e.message, source: e.filename, line: e.lineno });
    },
    true,
  );

  const safe = (read) => {
    try {
      return read();
    } catch {
      return null;
    }
  };
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const median = (values) => {
    if (!values.length) return null;
    const sorted = [...values].sort((a, b) => a - b);
    return sorted[Math.floor(sorted.length / 2)];
  };
  const max = (values) => (values.length ? Math.max(...values) : null);

  let current = null; // the video being played: { id, t0, states, errors }
  const ready = new Promise((resolve) => window.addEventListener("linea-frame:ready", (e) => resolve(e.detail), { once: true }));
  window.addEventListener("linea-frame:state", (e) => {
    if (current) current.states.push([Date.now() - current.t0, e.detail]);
    post("state", { id: current && current.id, state: e.detail });
  });
  // What the player's data says at a given instant: the anti-bot rule reads `errorCode`, and the frame
  // tags an error by the video the data names.
  const dataNow = () => {
    const player = window.lineaFrame && window.lineaFrame.player;
    const data = (player && safe(() => player.getVideoData())) || {};
    return { errorCode: data.errorCode ?? null, videoId: data.video_id || null, state: player ? safe(() => player.getPlayerState()) : null };
  };
  window.addEventListener("linea-frame:error", (e) => {
    // Read first, in the onError call itself (yt-frame.js announces before it reports).
    const atError = dataNow();
    const id = current && current.id;
    const msSinceLoad = current ? Date.now() - current.t0 : null;
    if (current) current.errors.push(e.detail);
    if (current) current.errorReads.push({ code: e.detail, atError });
    post("error", { id, code: e.detail, atError, msSinceLoad });
    setTimeout(() => post("error-later", { id, code: e.detail, afterMs: 0, read: dataNow() }), 0);
    setTimeout(() => post("error-later", { id, code: e.detail, afterMs: 250, read: dataNow() }), 250);
  });

  function read(player) {
    const data = safe(() => player.getVideoData()) || {};
    return {
      t: Date.now(),
      state: safe(() => player.getPlayerState()),
      time: safe(() => player.getCurrentTime()),
      duration: safe(() => player.getDuration()),
      videoId: data.video_id || null,
      muted: safe(() => player.isMuted()),
    };
  }

  // A playing sample of this video; with no id, of any video (getVideoData() may lag or be empty).
  const isPlayingOf = (id) => (s) => s.state === PLAYING && (id === null || s.videoId === id) && typeof s.time === "number";

  // The content's advance while playing (state 1, this video, or any with id null), over steps of 0-2 s.
  function playedOver(samples, id) {
    const isPlaying = isPlayingOf(id);
    let played = 0;
    for (let k = 1; k < samples.length; k += 1) {
      if (!isPlaying(samples[k]) || !isPlaying(samples[k - 1])) continue;
      const step = samples[k].time - samples[k - 1].time;
      if (step > 0 && step < 2) played += step;
    }
    return played;
  }

  // One video's summary, from its samples:
  // - played, playedSec: the content's advance in the first 15 s (played: at least 10 s of it);
  // - playedSecAnyId: the same without requiring getVideoData().video_id to be this video (diagnostic);
  // - startedAtMs, sampledMs, playedSecTotal: when it was loaded, how long it was read, the advance
  //   over all of it;
  // - unmutedPlaying: reached state 1 with isMuted() false (sound with no gesture);
  // - clock: in each run of playing samples, (position advance - Date.now advance) over 5 s, in ms;
  // - stepMs: the position's step between readings; sampleGapMs: the timer's step;
  // - durations, videoIds, timeResets: what an ad would change (another duration, id, or a jump back),
  //   from the first sample that names this video on; transitionSamples: the ones before it, which still
  //   show the previous video;
  // - blockedNoPlay: never reached state 1, with or without an error (an id that never matched with
  //   10 s of content advancing anyway is not blocked: see playedSecAnyId);
  // - antiBotSuspect: never played, and either getVideoData().errorCode is "auth" (how the "Sign in to
  //   confirm you're not a bot" screen showed up, with error 150, on all three webviews in CI, run of
  //   2026-12-08) or there was no error and it stopped at -1.
  function summarize(video, index, samples, record, player) {
    let timeResets = 0;
    const steps = [];
    const gaps = [];
    const drifts = [];
    const isPlaying = isPlayingOf(video.id);
    let run = [];
    const closeRun = () => {
      for (let i = 0; i < run.length; i += 1) {
        const j = run.findIndex((s, k) => k > i && s.t - run[i].t >= CLOCK_WINDOW_MS);
        if (j < 0) break;
        drifts.push(Math.round((run[j].time - run[i].time) * 1000 - (run[j].t - run[i].t)));
      }
      run = [];
    };
    for (let k = 0; k < samples.length; k += 1) {
      const s = samples[k];
      const prev = samples[k - 1];
      if (prev) gaps.push(s.t - prev.t);
      if (!isPlaying(s)) {
        closeRun();
        continue;
      }
      if (run.length && s.time < run[run.length - 1].time) closeRun();
      if (prev && isPlaying(prev)) steps.push(Math.round((s.time - prev.time) * 1000));
      run.push(s);
    }
    closeRun();
    const firstOwn = samples.findIndex((s) => s.videoId === video.id);
    const own = firstOwn < 0 ? [] : samples.slice(firstOwn);
    for (let k = 1; k < own.length; k += 1) {
      if (typeof own[k].time === "number" && typeof own[k - 1].time === "number" && own[k - 1].time - own[k].time > 1) timeResets += 1;
    }
    const playing = samples.filter(isPlaying);
    const first = playing[0];
    const last = samples[samples.length - 1] || {};
    const data = safe(() => player.getVideoData()) || {};
    const absDrifts = drifts.map(Math.abs);
    const inWindow = samples.filter((s) => s.t - record.t0 <= WINDOW_MS);
    const playedSec = playedOver(inWindow, video.id);
    const tenth = (x) => Math.round(x * 10) / 10;
    return {
      id: video.id,
      label: video.label,
      index,
      played: playedSec >= PLAYED_SEC,
      playedSec: tenth(playedSec),
      playedSecAnyId: tenth(playedOver(inWindow, null)),
      startedAtMs: record.t0,
      sampledMs: last.t === undefined ? null : last.t - record.t0,
      playedSecTotal: tenth(playedOver(samples, video.id)),
      firstPlayingMs: first ? first.t - record.t0 : null,
      unmutedPlaying: playing.some((s) => s.muted === false),
      mutedPlaying: playing.some((s) => s.muted === true),
      errors: record.errors,
      errorReads: record.errorReads,
      error153: record.errors.includes(153),
      states: record.states,
      finalState: last.state === undefined ? null : last.state,
      clock: {
        windows: drifts.length,
        medianAbsMs: median(absDrifts),
        worstAbsMs: max(absDrifts),
        medianMs: median(drifts),
      },
      stepMs: { median: median(steps), max: max(steps) },
      sampleGapMs: { median: median(gaps), max: max(gaps) },
      durations: [...new Set(own.map((s) => s.duration).filter((d) => typeof d === "number" && d > 0).map((d) => Math.round(d)))],
      videoIds: [...new Set(own.map((s) => s.videoId).filter(Boolean))],
      timeResets,
      transitionSamples: firstOwn < 0 ? samples.length : firstOwn,
      // With an id that never matched, content that advanced anyway still counts as played.
      blockedNoPlay:
        !own.some((s) => s.state === PLAYING) &&
        !record.states.some(([, state]) => state === PLAYING) &&
        !(firstOwn < 0 && playedOver(samples, null) >= PLAYED_SEC),
      antiBotSuspect: !playing.length && (data.errorCode === "auth" || (!record.errors.length && last.state === -1)),
      videoData: { title: data.title || null, author: data.author || null, errorCode: data.errorCode ?? null, isPlayable: data.isPlayable ?? null },
    };
  }

  async function play(player, index, video) {
    const record = { id: video.id, t0: Date.now(), states: [], errors: [], errorReads: [] };
    current = record;
    const samples = [];
    safe(() => player.loadVideoById(video.id));
    const timer = setInterval(() => {
      const sample = read(player);
      samples.push(sample);
      post("sample", { id: video.id, index, ...sample });
    }, SAMPLE_MS);
    await sleep(WINDOW_MS);
    while (Date.now() - record.t0 < EXTENDED_MS && !record.errors.length && playedOver(samples, video.id) < PLAYED_SEC) await sleep(SAMPLE_MS);
    clearInterval(timer);
    current = null;
    const summary = summarize(video, index, samples, record, player);
    post("video", summary);
    return summary;
  }

  async function main() {
    const videos = await fetch("/gate-videos.json").then((r) => r.json());
    const player = await Promise.race([ready, sleep(READY_TIMEOUT_MS).then(() => null)]);
    if (!player) {
      post("fatal", { reason: "no-ready", afterMs: READY_TIMEOUT_MS });
      await post("done", { videos: 0 });
      return;
    }
    post("ready");
    const results = [];
    for (const [index, video] of videos.entries()) results.push(await play(player, index, video));
    safe(() => player.stopVideo());
    const errors = {};
    for (const r of results) for (const code of r.errors) errors[code] = (errors[code] || 0) + 1;
    await post("done", {
      videos: results.length,
      played: results.filter((r) => r.played).length,
      unmutedPlaying: results.filter((r) => r.unmutedPlaying).length,
      error153: results.filter((r) => r.error153).length,
      antiBotSuspect: results.filter((r) => r.antiBotSuspect).length,
      blockedNoPlay: results.filter((r) => r.blockedNoPlay).length,
      errors,
    });
  }

  main().catch((error) => {
    post("fatal", { reason: String(error) });
    post("done", { videos: 0 });
  });
})();
