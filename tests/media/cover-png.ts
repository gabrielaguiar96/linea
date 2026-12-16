// A small PNG of a cover (or a video's thumbnail), made here so the fakes need no image file: a vertical
// gradient between two colours, with a lighter disc, enough for the cover tint to read a real colour
// from its edge.
import { deflateSync } from "node:zlib";

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

function crc32(bytes: Uint8Array): number {
  let c = 0xffffffff;
  for (const b of bytes) c = CRC_TABLE[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type: string, data: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + data.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length);
  out.set(new TextEncoder().encode(type), 4);
  out.set(data, 8);
  view.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
  return out;
}

export type Rgb = [number, number, number];

/** A dark colour pair from a text (a title, an id), so every fake picture has a colour of its own. */
export function colourPair(text: string): [Rgb, Rgb] {
  // FNV-1a: ids that differ by one letter ("lineaplay01", "lineaplay02") get far-apart hues.
  let h = 0x811c9dc5;
  for (const c of text) h = Math.imul(h ^ c.charCodeAt(0), 0x01000193) >>> 0;
  const hue = h % 360;
  const rgb = (l: number): Rgb => {
    const k = (n: number) => (n + hue / 30) % 12;
    const a = 0.6 * Math.min(l, 1 - l);
    const f = (n: number) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1))));
    return [f(0), f(8), f(4)];
  };
  return [rgb(0.42), rgb(0.18)];
}

/** A `size` × `size` PNG (`height` tall when given): `top` to `bottom` from top to bottom, a soft disc
 *  of `top` lightened. */
export function coverPng(top: Rgb, bottom: Rgb, size = 120, height = size): Uint8Array<ArrayBuffer> {
  const width = size;
  const row = 1 + width * 3;
  const raw = new Uint8Array(height * row);
  const disc = Math.min(width, height);
  for (let y = 0; y < height; y += 1) {
    raw[y * row] = 0;
    const t = y / Math.max(1, height - 1);
    for (let x = 0; x < width; x += 1) {
      const d = Math.hypot(x - width * 0.6, y - height * 0.45) / (disc * 0.3);
      const light = d < 1 ? 0.45 * (1 - d) : 0;
      for (let c = 0; c < 3; c += 1) {
        const base = top[c] + (bottom[c] - top[c]) * t;
        raw[y * row + 1 + x * 3 + c] = Math.round(base + (255 - base) * light);
      }
    }
  }
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header.set([8, 2, 0, 0, 0], 8);
  const signature = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const parts = [signature, chunk("IHDR", header), chunk("IDAT", new Uint8Array(deflateSync(raw))), chunk("IEND", new Uint8Array(0))];
  const out: Uint8Array<ArrayBuffer> = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}
