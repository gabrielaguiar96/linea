// A small PNG of a cover, made here so the fakes need no image file: a vertical gradient between two
// colours, with a lighter disc, enough for the cover tint to read a real colour from its edge.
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

/** A `size` × `size` PNG: `top` to `bottom` from top to bottom, a soft disc of `top` lightened. */
export function coverPng(top: Rgb, bottom: Rgb, size = 120): Uint8Array<ArrayBuffer> {
  const raw = new Uint8Array(size * (1 + size * 3));
  for (let y = 0; y < size; y += 1) {
    raw[y * (1 + size * 3)] = 0;
    const t = y / (size - 1);
    for (let x = 0; x < size; x += 1) {
      const d = Math.hypot(x - size * 0.6, y - size * 0.45) / (size * 0.3);
      const light = d < 1 ? 0.45 * (1 - d) : 0;
      for (let c = 0; c < 3; c += 1) {
        const base = top[c] + (bottom[c] - top[c]) * t;
        raw[y * (1 + size * 3) + 1 + x * 3 + c] = Math.round(base + (255 - base) * light);
      }
    }
  }
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, size);
  view.setUint32(4, size);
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
