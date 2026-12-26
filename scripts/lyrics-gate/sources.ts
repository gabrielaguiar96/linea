// The lyric sources behind one local address, for `run.ts`: each question is asked of the real one once, politely, and its
// answer kept in a directory outside the repo (it has lyrics in it). An answer that is no answer (429, 5xx, a page in the
// place of JSON) is never kept, so it is asked again on the next run.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

type Kept = { status: number; body: string };
type Source = { base: string; gapMs: number; queue: Promise<unknown>[]; next: number };

const lane = (base: string, lanes: number, gapMs: number): Source => ({ base, gapMs, queue: Array(lanes).fill(Promise.resolve()), next: 0 });

/** Which source a path is of. */
export function sourceOf(path: string): "lrclib" | "netease" | "music" {
  if (path.startsWith("/youtubei/")) return "music";
  return path.startsWith("/api/search/get") || path.startsWith("/api/song/") ? "netease" : "lrclib";
}

/** Whether an answer says something of the question. */
export function answers(status: number, body: string): boolean {
  // 400: the question itself is refused, and would be the next time.
  if (![200, 400, 404].includes(status)) return false;
  try {
    const json = JSON.parse(body);
    return json?.code === undefined || json.code === 200 || status !== 200;
  } catch {
    return false;
  }
}

export function serveSources(dir: string, offline: boolean) {
  mkdirSync(dir, { recursive: true });
  const sources = { lrclib: lane("https://lrclib.net", 3, 150), netease: lane("https://music.163.com", 2, 400), music: lane("https://music.youtube.com", 1, 1500) };
  const asking = new Map<string, Promise<Kept>>();
  const counts = { asked: 0, refused: 0 };

  async function ask(path: string, body: string): Promise<Kept> {
    const source = sources[sourceOf(path)];
    const turn = source.next++ % source.queue.length;
    const answer = source.queue[turn].then(async () => {
      counts.asked++;
      const post = body ? { method: "POST", body } : {};
      const headers = { "User-Agent": "lyrics-gate/1.0", Referer: source.base, ...(body ? { "content-type": "application/json", origin: source.base } : {}) };
      let kept: Kept = { status: 504, body: "" };
      // Asked for too much, it says so (429): a pause, and again.
      for (let turn = 0; turn < 3; turn++) {
        await Bun.sleep(turn * 4000);
        try {
          const response = await fetch(source.base + path, { ...post, headers, signal: AbortSignal.timeout(30_000) });
          kept = { status: response.status, body: await response.text() };
        } catch {
          kept = { status: 504, body: "" };
        }
        if (kept.status !== 429) break;
      }
      return kept;
    });
    source.queue[turn] = answer.then(() => Bun.sleep(source.gapMs));
    return answer;
  }

  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    idleTimeout: 120,
    async fetch(request) {
      const url = new URL(request.url);
      const path = url.pathname + url.search;
      const body = request.method === "POST" ? await request.text() : "";
      const key = createHash("sha256").update(`${path}\n${body}`).digest("hex");
      const file = join(dir, `${key}.json`);
      let kept: Kept;
      if (existsSync(file)) {
        kept = JSON.parse(readFileSync(file, "utf8"));
      } else if (offline) {
        counts.refused++;
        kept = { status: 503, body: "" };
      } else {
        // It goes on when who asked gave up: the next run finds it.
        const mine = asking.get(key) ?? ask(path, body);
        asking.set(key, mine);
        kept = await mine;
        asking.delete(key);
        if (answers(kept.status, kept.body)) writeFileSync(file, JSON.stringify({ path, ...kept }));
        else {
          counts.refused++;
          console.error(`no answer (${kept.status}): ${path.slice(0, 200)}`);
        }
      }
      return new Response(kept.body, { status: kept.status, headers: { "content-type": "application/json" } });
    },
  });
  return { url: `http://127.0.0.1:${server.port}`, counts, stop: () => server.stop(true), idle: () => Promise.all([...asking.values()]) };
}
