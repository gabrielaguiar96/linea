// The song's audio, for the sync (crates/linea-sync/src/page.rs): what the page hands its own `<video>`, copied as it
// goes by. Runs after page.js, in one function with it, before the page makes anything. It copies and stamps, and no more:
// what the pieces are worth, audio.rs decides, and when they are read, driver.rs.
//
//   audio(most, pieces)   what was copied and not given yet, at most `most` bytes in as many `pieces`, given away:
//                         `{ document, shut, parts }` (`Heard` in audio.rs)
//   deaf()                nobody asks any more: nothing is copied until the next load, or the next `audio`
//
// The page's own call always goes first, as it was made, and its value or its error comes back as it was: nothing that
// goes wrong in here may reach the page, or its music stops. `buffered` is never read: it throws on a buffer the page
// has dropped. Measured with a real one: docs/spikes/ytmusic, `spike/audio-da-pagina`.

/** The most the page keeps for a sync that did not ask yet, or that is slow to take: about a whole song (3.5 MB in 218 s).
 *  Past it the stream is over, and what was kept of it goes. */
const KEPT_BYTES = 4 * 1024 * 1024;

/** Each audio `SourceBuffer`: `{ n, song, id, mime, at, restart, over }`. `song` is the load it was made for, decided once,
 *  as it is made (later the player may already name the next one); `null` for an ad's and any other's. */
const streams = new WeakMap();
let made = 0;
let held = [];
let heldBytes = 0;
let deafTo = null;
let locked = null;

const loaded = () => now.song?.loadId ?? null;
const named = () => ({ id: ask("getVideoData")?.video_id || "", ad: Boolean(player()?.classList.contains("ad-showing")) });
const quietly = (run) => {
  try {
    return run();
  } catch {}
};
const drop = (gone) => {
  held = held.filter((piece) => !gone(piece));
  heldBytes = held.reduce((sum, piece) => sum + piece.bytes.length, 0);
};

/** `then(self, args, out, had)` once the page's call is done; `had` is what `first(self)` read before it. */
const after = (proto, name, then, first = () => {}) => {
  const native = proto?.[name];
  if (typeof native !== "function") return;
  proto[name] = function (...args) {
    const had = quietly(() => first(this));
    const out = native.apply(this, args);
    quietly(() => then(this, args, out, had));
    return out;
  };
};

for (const type of new Set([window.MediaSource, window.ManagedMediaSource])) {
  after(type?.prototype, "addSourceBuffer", (_source, [mime], buffer) => {
    if (!String(mime).startsWith("audio/")) return;
    drop((piece) => piece.stream.song !== loaded()); // nobody took them, and their room is this one's
    const { id, ad } = named();
    streams.set(buffer, { n: ++made, song: !ad && id === now.song?.id ? loaded() : null, id, mime: String(mime), at: 0, restart: false, over: false });
  });
}
const buffers = window.SourceBuffer?.prototype;
after(buffers, "appendBuffer", (buffer, [data], _out, had) => {
  const stream = streams.get(buffer);
  if (!stream || stream.over || stream.song === null) return;
  const over = () => ((stream.over = true), drop((piece) => piece.stream === stream));
  if (stream.song !== loaded() || deafTo === stream.song || heldBytes + data.byteLength > KEPT_BYTES) return over();
  try {
    const bytes = ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength).slice() : new Uint8Array(data.slice(0));
    const { id: nowId, ad: nowAd } = named();
    held.push({ stream, bytes, mime: stream.mime, at: stream.at, offsetMs: had.offsetS * 1000, mode: had.mode, restart: stream.restart, nowId, nowAd });
    heldBytes += bytes.length;
    stream.at += bytes.length;
    stream.restart = false;
  } catch {
    over(); // a hole is worse than the end
  }
}, (buffer) => ({ offsetS: buffer.timestampOffset, mode: buffer.mode }));
for (const name of ["abort", "changeType"]) {
  after(buffers, name, (buffer, [mime]) => {
    const stream = streams.get(buffer);
    if (!stream) return;
    stream.restart = true;
    if (mime !== undefined) stream.mime = String(mime);
  });
}
document.addEventListener("encrypted", () => (locked = loaded()), true);

/** Why nothing of this song can be copied: its media is protected, or its source is in a worker, out of sight. */
const shut = () => {
  if (locked !== null && locked === loaded()) return "protected";
  const source = player()?.querySelector("video")?.srcObject;
  return window.MediaSourceHandle && source instanceof window.MediaSourceHandle ? "worker" : null;
};
const base64 = (bytes) => {
  if (bytes.toBase64) return bytes.toBase64();
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(text);
};

Object.assign(window.__linea, {
  audio(most, pieces) {
    deafTo = null;
    drop((piece) => piece.stream.song !== loaded());
    const parts = [];
    let left = most;
    while (held.length > 0 && left > 0 && parts.length < pieces) {
      const [{ stream, bytes, ...stamps }] = held;
      const given = bytes.subarray(0, left);
      parts.push({ ...stamps, stream: stream.n, id: stream.id, bytes: base64(given) });
      left -= given.length;
      heldBytes -= given.length;
      if (given.length === bytes.length) held.shift();
      else held[0] = { ...held[0], bytes: bytes.subarray(given.length), at: stamps.at + given.length, restart: false };
    }
    return { document: performance.timeOrigin, shut: shut(), parts };
  },
  deaf() {
    deafTo = loaded();
    drop(() => true);
  },
});
