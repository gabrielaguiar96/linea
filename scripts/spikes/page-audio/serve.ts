// SPIKE: serves rehearsal.html and its made-up audio (ffmpeg, in memory), and answers the app's other sources with nothing.
//   bun scripts/spikes/page-audio/serve.ts PORT
import { join } from "node:path";

const port = Number(process.argv[2]);
/** Words of noise with silences, so that each place of it is like no other. */
const noise = (seed: number, s: number) => ["-f", "lavfi", "-i", `anoisesrc=seed=${seed}:color=pink:duration=${s}:sample_rate=48000,volume='0.3+0.7*abs(sin(t*2.3)*sin(t*0.71))':eval=frame`];
const make = async (args: string[]) => new Uint8Array(await new Response(Bun.spawn(["ffmpeg", "-loglevel", "error", ...args, "-"], { stderr: "inherit" }).stdout).arrayBuffer());
const webm = (rate: string) => ["-ac", "2", "-c:a", "libopus", "-b:a", rate, "-cluster_time_limit", "5000", "-f", "webm", "-live", "1"];

const vint = (b: Uint8Array, at: number, marker: boolean): [number, number] => {
  const len = Math.clz32(b[at]) - 24 + 1;
  let v = marker ? b[at] : b[at] & (0xff >> len);
  for (let i = 1; i < len; i++) v = v * 256 + b[at + i];
  return [v, len];
};
/** Where the clusters are, by their id: good enough for files made here. */
const cutsOfWebm = (b: Uint8Array) => {
  const from: number[] = [];
  for (let i = 0; i + 4 < b.length; i++) if (b[i] === 0x1f && b[i + 1] === 0x43 && b[i + 2] === 0xb6 && b[i + 3] === 0x75) from.push(i);
  return {
    start: from[0],
    clusters: from.map((at, i) => {
      const [, sizeLen] = vint(b, at + 4, false);
      const time = at + 4 + sizeLen; // E7, its size, the time
      let ms = 0;
      for (let k = 0; k < (b[time + 1] & 0x7f); k++) ms = ms * 256 + b[time + 2 + k];
      return { from: at, to: from[i + 1] ?? b.length, atS: ms / 1000 };
    }),
  };
};
const cutsOfMp4 = (b: Uint8Array) => {
  const boxes: { type: string; from: number; to: number }[] = [];
  const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
  for (let at = 0; at + 8 <= b.length; at += view.getUint32(at)) boxes.push({ type: new TextDecoder().decode(b.subarray(at + 4, at + 8)), from: at, to: at + view.getUint32(at) });
  const parts = boxes.filter((box) => box.type === "moof");
  return { start: parts[0].from, clusters: parts.map((box, i) => ({ from: box.from, to: parts[i + 1]?.from ?? b.length, atS: i * 5 })) };
};
const made = {
  a: await make([...noise(1, 60), ...webm("128k")]),
  low: await make([...noise(1, 60), ...webm("40k")]),
  ad: await make([...noise(7, 20), ...webm("128k")]),
  aac: await make([...noise(1, 60), "-ac", "2", "-c:a", "aac", "-b:a", "128k", "-movflags", "empty_moov+default_base_moof+frag_keyframe", "-frag_duration", "5000000", "-f", "mp4"]),
};
Bun.serve({
  hostname: "127.0.0.1",
  port,
  fetch(request) {
    const { pathname } = new URL(request.url);
    const media = made[pathname.split("/")[2] as keyof typeof made];
    if (pathname.startsWith("/media/") && media) return new Response(media, { headers: { "x-cuts": JSON.stringify(pathname.endsWith("aac") ? cutsOfMp4(media) : cutsOfWebm(media)) } });
    if (pathname === "/") return new Response(Bun.file(join(import.meta.dir, "rehearsal.html")));
    return new Response("[]", { status: 404 });
  },
});
console.log("serving");
