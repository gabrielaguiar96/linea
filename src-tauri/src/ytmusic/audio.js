// The song's audio, for the sync (crates/linea-sync/src/page.rs): what the page hands its own `<video>`, copied as it
// goes by. Runs after page.js, in one function with it, before the page makes anything. It copies and stamps, and no more:
// what the pieces are worth, audio.rs decides, and when they are read, driver.rs.
//
//   audio(load, n, at, most, pieces)   what there is of the load `load` from byte `at` of its source `n` on, and of the
//                                      sources after it: `{ shut, last, parts }` (`Heard` in audio.rs), at most `most` bytes in
//                                      as many `pieces`; `null`, with nothing done, when another load is there by now.
//                                      What comes before was taken, and is let go of; the rest is given again when asked
//                                      again. With `at` `null`, nobody wants any more of source `n`: it is over
//
// The page's own call always goes first, as it was made, and its value or its error comes back as it was: nothing that
// goes wrong in here may reach the page, or its music stops. `buffered` is never read: it throws on a buffer the page
// has dropped. Measured with a real one: docs/spikes/ytmusic, `spike/audio-da-pagina`.

/** The most the page keeps for a sync that did not ask yet, or that is slow to take: about a whole song (3.5 MB in 218 s).
 *  Past it the oldest sources are over, and then the one that asks for more: what was kept of them goes. */
const KEPT_BYTES = 4 * 1024 * 1024;
/** The largest piece (`PART_BYTES` in page.rs). */
const PIECE_BYTES = 256 * 1024;

/** Each audio `SourceBuffer` of a song: `{ n, song, mime, at, restart, over, held }`. `song` is the load it was made for,
 *  decided once, as it is made (later the player may already name the next one): an ad's, and any other's, is not here. */
const streams = new WeakMap();
let made = 0;
/** Those of the last song that had one, oldest first. */
let ours = [];
let locked = null;

const loaded = () => now.song?.loadId ?? null;
const named = () => ({ id: ask("getVideoData")?.video_id || "", ad: Boolean(player()?.classList.contains("ad-showing")) });
/** The load whose song shows now; `null` for an ad, or another video. */
const showing = () => (({ id, ad }) => (!ad && id === now.song?.id ? loaded() : null))(named());
const quietly = (run) => {
  try {
    return run();
  } catch {}
};
const end = (stream) => {
  stream.over = true;
  stream.held = [];
};
const heldBytes = () => ours.reduce((all, { held }) => held.reduce((sum, { bytes }) => sum + bytes.length, all), 0);

/** `then(self, args, out, had)` once the page's call is done; `had` is what `first(self)` read before it. Only where
 *  `name` is `proto`'s own: a `ManagedMediaSource` has a `MediaSource`'s. */
const after = (proto, name, then, first = () => {}) => {
  if (!proto || !Object.hasOwn(proto, name)) return;
  const native = proto[name];
  const { [name]: ours } = {
    [name](...args) {
      const had = quietly(() => first(this));
      const out = native.apply(this, args);
      quietly(() => then(this, args, out, had));
      return out;
    },
  };
  Object.defineProperty(ours, "length", { value: native.length, configurable: true });
  proto[name] = ours;
};

for (const type of new Set([window.MediaSource, window.ManagedMediaSource])) {
  after(type?.prototype, "addSourceBuffer", (_source, [mime], buffer) => {
    const song = String(mime).startsWith("audio/") ? showing() : null;
    if (song === null) return;
    const stream = { n: ++made, song, mime: String(mime), at: 0, restart: false, over: false, held: [] };
    streams.set(buffer, stream);
    ours = [...ours.filter((before) => before.song === song), stream];
  });
}
const buffers = window.SourceBuffer?.prototype;
after(buffers, "appendBuffer", (buffer, [data], _out, had) => {
  const stream = streams.get(buffer);
  if (!stream || stream.over) return;
  try {
    const bytes = ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : new Uint8Array(data);
    const room = () => heldBytes() + bytes.length <= KEPT_BYTES;
    for (const older of ours) if (older.n < stream.n && !room()) end(older);
    if (stream.song !== loaded() || locked === stream.song || !room()) return end(stream);
    const { id: nowId, ad: nowAd } = named();
    for (let from = 0; from < bytes.length; from += PIECE_BYTES) {
      const piece = bytes.slice(from, from + PIECE_BYTES);
      stream.held.push({ bytes: piece, mime: stream.mime, at: stream.at, offsetMs: had.offsetS * 1000, mode: had.mode, restart: stream.restart, nowId, nowAd });
      stream.at += piece.length;
      stream.restart = false;
    }
  } catch {
    end(stream); // a hole is worse than the end
  }
}, (buffer) => (streams.has(buffer) ? { offsetS: buffer.timestampOffset, mode: buffer.mode } : null));
for (const name of ["abort", "changeType"]) {
  after(buffers, name, (buffer, [mime]) => {
    const stream = streams.get(buffer);
    if (!stream) return;
    stream.restart = true;
    if (mime !== undefined) stream.mime = String(mime);
  });
}
// An ad's, or the song before's, says nothing of the song.
document.addEventListener("encrypted", () => quietly(() => (locked = showing() ?? locked)), true);

/** Why nothing of this song can be copied: its media is protected, or its source is in a worker, out of sight. */
const shut = () => {
  if (locked === loaded()) return "protected";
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
  audio(load, n, at, most, pieces) {
    if (load !== loaded()) return null;
    const song = ours.filter((stream) => stream.song === load);
    for (const stream of song) {
      if (stream.n < n || (stream.n === n && at === null)) end(stream);
      else if (stream.n === n) stream.held = stream.held.filter((piece) => piece.at >= at);
    }
    const parts = [];
    let left = most;
    for (const { stream, bytes, ...stamps } of song.flatMap(({ n: stream, held }) => held.map((piece) => ({ stream, ...piece })))) {
      left -= bytes.length;
      if (left < 0 || parts.length === pieces) break;
      parts.push({ ...stamps, stream, bytes: base64(bytes) });
    }
    const last = song.at(-1);
    return { shut: shut(), last: last ? { stream: last.n, over: last.over } : null, parts };
  },
});
