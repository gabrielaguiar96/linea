// SPIKE (docs/spikes/ytmusic/audio-da-pagina.md): what the page hands its own <video>, copied as it goes by. Runs at the
// start of the document. It only looks: every call goes to the browser first, with the same arguments, and its value or its
// error comes back as it was; what fails in here is counted and never reaches the page. Nothing here is sent anywhere:
// the Rust side pulls (`__paudio.pull`), as it does with `__linea.snapshot`.
(() => {
  "use strict";
  if (window.top !== window || !window.MediaSource && !window.ManagedMediaSource) return;
  const born = performance.now();
  const t = () => Math.round((performance.now() - born) * 10) / 10;
  const log = [];
  const held = []; // the audio not pulled yet: { n, at, bytes }
  const state = { copy: true, failures: 0, heldBytes: 0, peakBytes: 0, n: 0, workers: 0 };
  const note = (kind, more) => log.push({ t: t(), kind, ...more });
  const quietly = (f) => {
    try { return f(); } catch (error) { state.failures++; state.lastFailure = String(error); }
  };
  const sources = new WeakMap(), buffers = new WeakMap(), urls = new Map();
  let sourceCount = 0, bufferCount = 0;
  const sourceId = (ms) => {
    if (!sources.has(ms)) {
      sources.set(ms, ++sourceCount);
      note("source", { source: sourceCount, type: ms.constructor && ms.constructor.name });
      for (const name of ["sourceopen", "sourceended", "sourceclose"]) ms.addEventListener(name, () => note(name, { source: sources.get(ms), durationS: ms.duration }));
    }
    return sources.get(ms);
  };
  const ranges = (r) => quietly(() => Array.from({ length: r.length }, (_, i) => [+r.start(i).toFixed(3), +r.end(i).toFixed(3)])) || [];
  /** What the player says it is doing, at this instant. */
  const now = () => {
    const p = document.getElementById("movie_player");
    const video = p && p.querySelector("video");
    const data = (p && p.getVideoData && p.getVideoData()) || {};
    const answer = (p && p.getPlayerResponse && p.getPlayerResponse()) || {};
    return {
      id: data.video_id || null,
      about: (answer.videoDetails && answer.videoDetails.videoId) || null,
      ad: Boolean(p && p.classList.contains("ad-showing")),
      state: p && p.getPlayerState ? p.getPlayerState() : null,
      onS: video ? +video.currentTime.toFixed(3) : null,
      on: video ? attached(video) : null,
    };
  };
  const attached = (video) => (video.srcObject ? `object:${video.srcObject.constructor.name}` : urls.get(video.currentSrc) ?? (video.currentSrc ? `other:${video.currentSrc.split(":")[0]}` : null));

  /** `after(self, args, out, before)` once the browser has done it without an error. */
  const watch = (proto, name, after, before = () => {}) => {
    const own = proto && Object.getOwnPropertyDescriptor(proto, name);
    if (!own || typeof own.value !== "function") return;
    const native = own.value;
    proto[name] = function (...args) {
      const had = quietly(() => before(this, args));
      let out;
      try {
        out = native.apply(this, args);
      } catch (error) {
        quietly(() => note(`${name}-threw`, { error: error && error.name, buffer: buffers.get(this)?.id }));
        throw error;
      }
      quietly(() => after(this, args, out, had));
      return out;
    };
  };

  for (const type of new Set([window.MediaSource, window.ManagedMediaSource].filter(Boolean))) {
    watch(type.prototype, "addSourceBuffer", (ms, [mime], sb) => {
      const buffer = { id: ++bufferCount, source: sourceId(ms), mime: String(mime), appends: 0 };
      buffers.set(sb, buffer);
      note("buffer", { buffer: buffer.id, source: buffer.source, mime: buffer.mime, ...now() });
      // A source closed with an append under way takes its buffer out, and the `updateend` still comes: `buffered` of a
      // buffer that is out throws InvalidStateError.
      sb.addEventListener("updateend", () => quietly(() => Array.from(ms.sourceBuffers).includes(sb) && (buffer.ends = ranges(sb.buffered), buffer.durationS = ms.duration)));
    });
    watch(type.prototype, "endOfStream", (ms, [why]) => note("endOfStream", { source: sourceId(ms), why }));
  }
  watch(SourceBuffer.prototype, "appendBuffer", (sb, [data], _, had) => {
    const buffer = buffers.get(sb) || { id: 0, mime: "?" };
    const began = performance.now();
    const isAudio = buffer.mime.startsWith("audio/");
    const n = isAudio ? ++state.n : null;
    if (isAudio && state.copy) {
      const bytes = ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength).slice() : new Uint8Array(data.slice(0));
      held.push({ n, at: 0, bytes });
      state.heldBytes += bytes.length;
      state.peakBytes = Math.max(state.peakBytes, state.heldBytes);
    }
    const copyMs = performance.now() - began;
    note("append", { n, buffer: buffer.id, source: buffer.source, bytes: data.byteLength, copyMs: +copyMs.toFixed(3), ...had, ...now(), had: buffer.ends });
  }, (sb) => ({ offsetS: sb.timestampOffset, fromS: sb.appendWindowStart, toS: Number.isFinite(sb.appendWindowEnd) ? sb.appendWindowEnd : null }));
  watch(SourceBuffer.prototype, "abort", (sb) => note("abort", { buffer: buffers.get(sb)?.id }));
  watch(SourceBuffer.prototype, "remove", (sb, [fromS, toS]) => note("remove", { buffer: buffers.get(sb)?.id, fromS, toS: Number.isFinite(toS) ? toS : null }));
  watch(SourceBuffer.prototype, "changeType", (sb, [mime]) => {
    const buffer = buffers.get(sb);
    if (buffer) buffer.mime = String(mime);
    note("changeType", { buffer: buffer?.id, mime });
  });
  watch(URL, "createObjectURL", (_, [of], url) => {
    if ((window.MediaSource && of instanceof MediaSource) || (window.ManagedMediaSource && of instanceof ManagedMediaSource)) urls.set(url, sourceId(of));
  });
  // Protected media is the end of the idea: only noted.
  document.addEventListener("encrypted", () => note("encrypted"), true);
  for (const name of ["waiting", "stalled", "seeking", "seeked", "playing", "ended", "emptied"]) document.addEventListener(name, () => quietly(() => note(name, now())), true);

  /** Every 250 ms: where the player is, and how far each media source of the page is loaded. */
  let before = "";
  setInterval(() => quietly(() => {
    const video = document.querySelector("#movie_player video");
    if (!video) return;
    const at = now();
    const same = JSON.stringify([at.id, at.about, at.ad, at.state, at.on]);
    note(same === before ? "tick" : "change", { ...at, paused: video.paused, readyState: video.readyState, loaded: ranges(video.buffered), durationS: video.duration, protectedMedia: Boolean(video.mediaKeys), rate: video.playbackRate });
    before = same;
  }), 250);

  const base64 = (bytes) => {
    if (bytes.toBase64) return bytes.toBase64();
    let text = "";
    for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return btoa(text);
  };
  window.__paudio = {
    state,
    facts: () => ({ mediaSource: Boolean(window.MediaSource), managed: Boolean(window.ManagedMediaSource), inWorker: Boolean(window.MediaSource && MediaSource.canConstructInDedicatedWorker), toBase64: Boolean(Uint8Array.prototype.toBase64), agent: navigator.userAgent, bornAt: performance.timeOrigin + born, ...state }),
    log: (from) => log.slice(from, from + 400),
    /** Made-up audio, to time the pulls alone; and the longest the page went without its 10 ms timer since asked last. */
    fill(bytes) {
      held.push({ n: 0, at: 0, bytes: crypto.getRandomValues(new Uint8Array(65_536)) });
      const [{ bytes: one }] = held.splice(-1);
      for (let left = bytes; left > 0; left -= one.length) held.push({ n: 0, at: 0, bytes: one.slice() }), (state.heldBytes += one.length);
      return held.length;
    },
    gap() {
      const was = state.gap;
      state.gap = 0;
      if (was === undefined) {
        let last = performance.now();
        setInterval(() => { const t = performance.now(); state.gap = Math.max(state.gap, t - last); last = t; }, 10);
      }
      return was ?? 0;
    },
    /** At most `max` bytes of audio, given away: the page keeps nothing of them. */
    pull(max) {
      const began = performance.now();
      const parts = [];
      let left = max;
      while (left > 0 && held.length > 0) {
        const [first] = held;
        const take = Math.min(left, first.bytes.length - first.at);
        parts.push({ n: first.n, at: first.at, b64: base64(first.bytes.subarray(first.at, first.at + take)) });
        first.at += take;
        left -= take;
        state.heldBytes -= take;
        if (first.at === first.bytes.length) held.shift();
      }
      return { parts, left: state.heldBytes, ms: +(performance.now() - began).toFixed(2) };
    },
  };
})();
