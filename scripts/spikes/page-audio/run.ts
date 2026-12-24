// SPIKE (docs/spikes/ytmusic/audio-da-pagina.md): drives the app by its control CLI, pulls what observe.js copied as the app
// itself would (`Engine::ask`, by `player page`), and hands it to the `page_audio` example. The audio, the page's and
// yt-dlp's, is only ever in memory; what is written to the output folder is times, sizes and lags.
//
//   sh scripts/headless/run-linux.sh "bun scripts/spikes/page-audio/run.ts OUT STEP…"      (env.sh has the rest)
//
// Steps: choose:ID:DURATION_S  add:ID:DURATION_S (to Linea's queue)  song:ID (what the next steps wait for)  until:S[:LIMIT_S]  seek:S  minimize (needs a window manager)  sleep:S  ended[:LIMIT_S]  copy:0|1  block:BYTES  bulk:MB:BYTES  quality:read|LEVEL  ref:ID (yt-dlp)
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../../tools/linea-ctl";

const [out, ...steps] = process.argv.slice(2);
if (!out || steps.length === 0) throw new Error("usage: run.ts OUT STEP…");
const port = Number(process.env.LINEA_CONTROL_PORT);
const root = join(import.meta.dir, "../../..");
const began = performance.now();
const at = () => +((performance.now() - began) / 1000).toFixed(2);
const say = (...words: unknown[]) => console.log(`[${at()}s]`, ...words);

const page = async <T>(expression: string): Promise<T | null> => {
  const { code, output } = await run(["player", "page", expression], { port });
  return code === 0 ? (output as { value: T }).value : null;
};

type Event = { t: number; kind: string; n?: number | null; buffer?: number; source?: number; mime?: string; bytes?: number; offsetS?: number; id?: string; about?: string; ad?: boolean; state?: number; on?: unknown; onS?: number; loaded?: [number, number][]; durationS?: number; paused?: boolean };
const events: Event[] = [];
const audio = new Map<number, Uint8Array[]>();
const pulls: { t: number; ms: number; pageMs: number; bytes: number; left: number }[] = [];
const uses: { t: number; pssMb: number; pagePssMb: number; appCpuS: number; pageCpuS: number }[] = [];
let block = 262_144;
let going = true;

type Pulled = { parts: { n: number; at: number; b64: string }[]; left: number; ms: number };
const pull = async () => {
  for (;;) {
    const asked = performance.now();
    const got = await page<Pulled>(`__paudio.pull(${block})`);
    if (!got || got.parts.length === 0) return;
    let bytes = 0;
    for (const part of got.parts) {
      const raw = new Uint8Array(Buffer.from(part.b64, "base64"));
      bytes += raw.length;
      audio.set(part.n, [...(audio.get(part.n) ?? []), raw]);
    }
    pulls.push({ t: at(), ms: +(performance.now() - asked).toFixed(1), pageMs: got.ms, bytes, left: got.left });
    if (got.left === 0) return;
  }
};
const read = async () => {
  for (;;) {
    const more = await page<Event[]>(`__paudio.log(${events.length})`);
    if (!more) return;
    for (const event of more) if (!["tick", "append", "updateend"].includes(event.kind)) say("page", JSON.stringify(event).slice(0, 260));
    events.push(...more);
    if (more.length < 400) return;
  }
};

/** Memory and CPU of the app and all it started. */
const use = () => {
  if (process.platform !== "linux") return uses.push({ t: at(), pssMb: 0, pagePssMb: 0, appCpuS: 0, pageCpuS: 0 }); // not measured there
  const all = new Map<number, { parent: number; cpu: number; name: string }>();
  for (const pid of readdirSync("/proc").filter((name) => /^\d+$/.test(name)).map(Number)) {
    try {
      const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
      const rest = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
      all.set(pid, { parent: Number(rest[1]), cpu: (Number(rest[11]) + Number(rest[12])) / 100, name: stat.slice(stat.indexOf("(") + 1, stat.lastIndexOf(")")) });
    } catch {}
  }
  const app = Number(process.env.LINEA_APP_PID);
  const ours = (pid: number): boolean => pid === app || (all.has(pid) && ours(all.get(pid)!.parent));
  const sum = { t: at(), pssMb: 0, pagePssMb: 0, appCpuS: 0, pageCpuS: 0 };
  for (const [pid, { cpu, name }] of all) {
    if (!ours(pid)) continue;
    let pss = 0;
    try {
      pss = Number(/^Pss:\s+(\d+)/m.exec(readFileSync(`/proc/${pid}/smaps_rollup`, "utf8"))?.[1] ?? 0) / 1024;
    } catch {}
    sum.pssMb += pss;
    if (pid === app) sum.appCpuS += cpu;
    if (name.startsWith("WebKitWebProces")) (sum.pageCpuS += cpu), (sum.pagePssMb = Math.max(sum.pagePssMb, pss));
  }
  uses.push(Object.fromEntries(Object.entries(sum).map(([k, v]) => [k, +v.toFixed(2)])) as (typeof uses)[number]);
};

const last = () => events.findLast((event) => event.kind === "tick" || event.kind === "change");
let song = "";
const until = async (what: string, limitS: number, is: (e: Event) => boolean, stopped = false) => {
  const limit = performance.now() + limitS * 1000;
  while (performance.now() < limit) {
    const now = last();
    if (now && (now.id === song || (stopped && !now.id)) && !now.ad && is(now)) return say("reached", what);
    if (events.some((e) => e.kind === "encrypted")) return say("ENCRYPTED: stop");
    await Bun.sleep(100);
  }
  say("LIMIT reached waiting for", what, JSON.stringify(last()));
};

const reference: { id: string; bytes: Uint8Array; ms: number }[] = [];
const loop = (async () => {
  let turn = 0;
  while (going) {
    await read();
    await pull();
    if (turn++ % 20 === 0) use();
    await Bun.sleep(200);
  }
})();

const marks: { t: number; step: string }[] = [];
for (const step of steps) {
  const [name, ...args] = step.split(":");
  marks.push({ t: at(), step });
  say("step", step);
  if (name === "choose") {
    song = args[0];
    const { code, output } = await run(["player", "choose", "--id", song, "--title", `song ${song}`, "--channel", "spike", "--duration", String(Number(args[1]) * 1000)], { port });
    if (code !== 0) say("choose failed", JSON.stringify(output));
  } else if (name === "add") await run(["player", "add", "--id", args[0], "--title", `song ${args[0]}`, "--channel", "spike", "--duration", String(Number(args[1]) * 1000)], { port });
  else if (name === "song") song = args[0];
  else if (name === "until") await until(step, Number(args[1] ?? 420), (e) => e.state === 1 && (e.onS ?? 0) >= Number(args[0]) && (e.onS ?? 0) < Number(args[0]) + 30);
  else if (name === "ended") await until(step, Number(args[0] ?? 420), (e) => e.state === 0 || e.state === 5, true);
  else if (name === "seek") await run(["action", "seek", String(Number(args[0]) * 1000)], { port });
  else if (name === "minimize") {
    await run(["window", "--minimize"], { port });
    await Bun.sleep(1000);
    say("the page is hidden:", await page("document.hidden"));
  } else if (name === "sleep") await Bun.sleep(Number(args[0]) * 1000);
  else if (name === "copy") await page(`(__paudio.state.copy = ${args[0] === "1"})`);
  else if (name === "block") block = Number(args[0]);
  // MB of made-up audio pulled by blocks of the size given, while the page plays; the loop is out of the way.
  else if (name === "bulk") {
    going = false;
    await loop;
    const size = Number(args[1]), times: number[] = [], inPage: number[] = [];
    await page(`__paudio.gap()`);
    await page(`__paudio.fill(${Number(args[0]) * 1_048_576})`);
    use();
    const before = uses.at(-1)!;
    await page(`__paudio.gap()`);
    const start = performance.now();
    for (let left = 1; left > 0; ) {
      const asked = performance.now();
      const got = (await page<Pulled>(`__paudio.pull(${size})`))!;
      for (const part of got.parts) Buffer.from(part.b64, "base64");
      times.push(performance.now() - asked), inPage.push(got.ms), (left = got.left);
    }
    const ms = performance.now() - start;
    use();
    const after = uses.at(-1)!;
    times.sort((a, b) => a - b), inPage.sort((a, b) => a - b);
    say("bulk", JSON.stringify({ mb: args[0], block: size, ms: Math.round(ms), each: +times[times.length >> 1].toFixed(1), worst: +times.at(-1)!.toFixed(1), inPage: inPage[inPage.length >> 1], pageGapMs: await page(`__paudio.gap()`), appCpuS: +(after.appCpuS - before.appCpuS).toFixed(2), pageCpuS: +(after.pageCpuS - before.pageCpuS).toFixed(2), pssMb: +(after.pssMb - before.pssMb).toFixed(0) }));
  }
  // The player's own menu does this. It answers with what it plays now.
  else if (name === "quality") say("quality", JSON.stringify(await page(`(() => { const p = document.getElementById("movie_player"); const s = () => { const v = p.getVideoStats ? p.getVideoStats() : {}; return { video: v.fmt, audio: v.afmt, shown: p.getPlaybackQuality(), can: p.getAvailableQualityLevels() }; }; const was = s(); if ("${args[0]}" !== "read") p.setPlaybackQualityRange("${args[0]}", "${args[0]}"); return was; })()`)));
  else if (name === "ref") {
    const started = performance.now();
    const child = Bun.spawn([process.env.LINEA_SPIKE_YTDLP!, "-f", args[1] ?? "251/140", "--no-js-runtimes", "--no-warnings", "-o", "-", `https://www.youtube.com/watch?v=${args[0]}`], { stderr: "pipe" });
    const bytes = new Uint8Array(await new Response(child.stdout).arrayBuffer());
    reference.push({ id: args[0], bytes, ms: Math.round(performance.now() - started) });
    say("yt-dlp", args[0], bytes.length, "bytes in", reference.at(-1)!.ms, "ms", (await new Response(child.stderr).text()).split("\n").filter((l) => l.startsWith("ERROR")).join(" ").slice(0, 200));
  } else throw new Error(`unknown step ${step}`);
}
const facts = await page(`__paudio.facts()`);
await Bun.sleep(700);
going = false;
await loop;

/** Whose each source was: what the player said while the source was the one attached, with no ad, and moving. */
const whose = new Map<number, string>();
for (const [i, e] of events.entries()) if (e.kind === "tick" && typeof e.on === "number" && e.state === 1 && e.id === e.about) whose.set(e.on, e.ad ? `ad of ${e.id}` : (e.id ?? "?"));

if (process.env.LINEA_SPIKE_REHEARSAL) reference.push({ id: "*", bytes: new Uint8Array(await (await fetch(`${process.env.LINEA_YTMUSIC_URL}/media/a`)).arrayBuffer()), ms: 0 });
const streams = [];
for (const buffer of events.filter((e) => e.kind === "buffer" && e.mime!.startsWith("audio/"))) {
  const mine = events.filter((e) => e.buffer === buffer.buffer && ["append", "abort"].includes(e.kind));
  const appends: { bytes: number; offset_s: number; reset: boolean; t: number }[] = [];
  const blobs: Uint8Array[] = [];
  let reset = false;
  for (const e of mine) {
    if (e.kind === "abort") reset = true;
    else {
      const got = Buffer.concat(audio.get(e.n!) ?? []);
      if (got.length !== e.bytes) say("append", e.n, "has", got.length, "of", e.bytes);
      if (got.length === 0) continue;
      appends.push({ bytes: got.length, offset_s: e.offsetS ?? 0, reset, t: e.t });
      blobs.push(got);
      reset = false;
    }
  }
  if (appends.length === 0) continue;
  const of = whose.get(buffer.source!) ?? "never attached while playing";
  const ref = reference.find((r) => r.id === of || r.id === "*");
  const header = Buffer.from(JSON.stringify({ appends, reference: ref?.bytes.length ?? 0 }));
  const size = Buffer.alloc(4);
  size.writeUInt32LE(header.length);
  const child = Bun.spawn([process.env.LINEA_SPIKE_DECODER || join(root, `target/release/examples/page_audio${process.platform === "win32" ? ".exe" : ""}`)], { stdin: Buffer.concat([size, header, ...blobs, ref?.bytes ?? new Uint8Array()]), stderr: "inherit" });
  const text = await new Response(child.stdout).text();
  const { spans, ...found } = text ? JSON.parse(text) : { spans: [] };
  streams.push({ buffer: buffer.buffer, source: buffer.source, mime: buffer.mime, of, appends: appends.map((a, i) => ({ t: a.t, bytes: a.bytes, offsetS: a.offset_s, span: spans[i] })), ...found });
  say("stream", JSON.stringify({ buffer: buffer.buffer, source: buffer.source, mime: buffer.mime, of, appends: appends.length, ...found }));
}
const by = new Map<number, typeof pulls>();
for (const p of pulls) by.set(Math.ceil(p.bytes / 65_536) * 64, [...(by.get(Math.ceil(p.bytes / 65_536) * 64) ?? []), p]);
const median = (xs: number[]) => xs.sort((a, b) => a - b)[Math.floor(xs.length / 2)];
for (const [kb, ps] of [...by].sort((a, b) => a[0] - b[0])) say(`pull up to ${kb} KB:`, ps.length, "times, median", median(ps.map((p) => p.ms)), "ms, worst", Math.max(...ps.map((p) => p.ms)), "ms; in the page", median(ps.map((p) => p.pageMs)), "ms");
say("facts", JSON.stringify(facts));
say("use", JSON.stringify([uses[0], uses.at(-1)]));
writeFileSync(out, JSON.stringify({ steps: marks, facts, whose: [...whose], reference: reference.map(({ id, bytes, ms }) => ({ id, bytes: bytes.length, ms })), streams, pulls, uses, events }));
