// The translator's server (GB of memory) starts as lyrics need it, on what the app brought or its package asked for, and is
// gone at once as the person turns the translation off, as they leave Linea and as Linea is killed. (That it also goes after a
// while with nothing to translate is `crates/linea-translate/src/tests.rs`'s: five minutes are too many here.)
// Each test starts its own app. LINEA_E2E_TRANSLATOR selects it: a folder with the `models/` and the `bin/` of a cache, which
// is only read. Any model will do under the name of Qwen's: what it says is not looked at. Linux:
//   LINEA_HEADLESS_ONLY=1 LINEA_E2E_TRANSLATOR=<dir> [LINEA_APP_BIN=<package>] \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/translator-ends.e2e.test.ts"
import { afterAll, afterEach, beforeAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { run } from "../../tools/linea-ctl";
import { type FakeLyrics, startLrclibFake } from "../media/lrclib-fake";
import { okWith } from "./ctl-ok";

const given = process.env.LINEA_E2E_TRANSLATOR ?? "";
/** Away from the runner's own app, and one for each app: a port just let go may not be taken again at once. */
const FIRST_PORT = Number(process.env.LINEA_CONTROL_PORT ?? 17900) + 60;
const LYRICS_PORT = FIRST_PORT - 1;
const bin = process.env.LINEA_APP_BIN ?? join(import.meta.dir, "../../target/debug/linea");
/** Korean goes to Qwen, whatever the target. */
const SONG: FakeLyrics = {
  title: "Linea translator ends",
  artist: "Linea E2E",
  durationMs: 60_000,
  lrc: ["창밖에 비가 내려요", "커피는 벌써 식었어요", "너의 노래를 틀어 놓고", "천천히 창문을 열어요"].map((line, i) => `[00:${String(4 * i + 4).padStart(2, "0")}.00]${line}`).join("\n"),
};
/** A start reads up to 2.5 GB. */
const STARTS_WITHIN_MS = 180_000;
const GONE_WITHIN_MS = 10_000;

/** The processes whose command line names `path`: the server, and its guard. */
function named(path: string): { pid: string; words: string[] }[] {
  return readdirSync("/proc")
    .filter((name) => /^\d+$/.test(name))
    .map((pid) => {
      try {
        return { pid, words: readFileSync(`/proc/${pid}/cmdline`, "utf8").split("\0") };
      } catch {
        return { pid, words: [] }; // Gone since the listing.
      }
    })
    .filter(({ words }) => words.some((word) => word.includes(path)));
}

async function until<T>(what: string, read: () => Promise<T | false>, limitMs: number, else_: () => unknown = () => ""): Promise<T> {
  const from = Date.now();
  for (;;) {
    const now = await read();
    if (now !== false) return now;
    if (Date.now() - from > limitMs) throw new Error(`${what}: not in ${limitMs} ms; ${JSON.stringify(await else_())}`);
    await Bun.sleep(50);
  }
}

describe.if(given !== "")("the translator's server", () => {
  let lyrics: { stop: () => void } | null = null;
  let app: { stop: () => Promise<void> } | null = null;
  let ports = FIRST_PORT;
  beforeAll(() => {
    lyrics = startLrclibFake(LYRICS_PORT, [SONG]);
  });
  afterAll(() => lyrics?.stop());
  afterEach(async () => {
    await app?.stop();
    app = null;
  }, 60_000);

  /** An app with a song on the screen, being translated by its server. */
  async function translating() {
    const [port, fake] = [ports++, `http://127.0.0.1:${LYRICS_PORT}`];
    const [cache, config] = ["cache", "config"].map((name) => mkdtempSync(join(tmpdir(), `linea-translator-${name}-`)));
    for (const folder of ["models", "bin"]) {
      mkdirSync(join(cache, folder));
      for (const name of readdirSync(join(given, folder))) symlinkSync(resolve(given, folder, name), join(cache, folder, name));
    }
    const env = {
      ...process.env,
      LINEA_CONTROL_PORT: String(port),
      LINEA_CACHE_DIR: cache,
      LINEA_CONFIG_DIR: config,
      LINEA_SYNC_OFFLINE: "1",
      LINEA_YTMUSIC_URL: process.env.LINEA_YTMUSIC_URL ?? "http://127.0.0.1:17999",
      LINEA_LRCLIB_URL: fake,
      LINEA_NETEASE_URL: fake,
      LINEA_ITUNES_URL: fake,
      LINEA_INNERTUBE_URL: fake,
    };
    const started = Bun.spawn([bin], { env, stdin: "ignore", stdout: "ignore", stderr: Bun.file(join(config, "app.log")) });
    const log = () => readFileSync(join(config, "app.log"), "utf8").split("\n").slice(-30).join("\n");
    app = {
      stop: async () => {
        if (started.exitCode === null && started.signalCode === null) started.kill("SIGKILL");
        await started.exited;
        const left = named(cache);
        for (const dir of [cache, config]) rmSync(dir, { recursive: true, force: true });
        expect(left).toEqual([]);
      },
    };
    const ctl = okWith((...argv: string[]) => run(argv, { port }));
    const state = async () => (await ctl("state")) as { control: { pid: number }; lyrics: { translation: { status: { status: string } } | null } };
    const { pid } = (await until("the app answers", () => state().catch(() => false as const), 60_000, log)).control;
    await ctl("aux", "--translate", "on", "--target", "pt");
    await ctl("fake", "--title", SONG.title, "--artist", SONG.artist, "--duration", String(SONG.durationMs), "--position", "0", "--paused");
    const from = Date.now();
    const server = await until(
      "the server answers",
      async () => {
        const found = named(cache).find(({ words }) => words[0].endsWith("/llama-server"));
        if (!found) {
          const { translation } = (await state()).lyrics;
          if (translation?.status.status === "unavailable") throw new Error(`the server never starts: ${JSON.stringify(translation)}\n${log()}`);
          return false;
        }
        const { pid, words } = found;
        return fetch(`http://127.0.0.1:${words[words.indexOf("--port") + 1]}/health`).then((answer) => answer.ok && pid, () => false as const);
      },
      STARTS_WITHIN_MS,
      async () => [(await state()).lyrics.translation, log()],
    );
    console.log(`MEASURE the translator's server: answers ${Date.now() - from} ms after the song`);
    /** What `ends` does takes the server, and its guard, away. */
    const gone = async (how: string, ends: () => Promise<unknown>) => {
      const from = Date.now();
      await ends();
      await until("no process of it is left", async () => named(cache).length === 0, GONE_WITHIN_MS, () => named(cache));
      console.log(`MEASURE the translator's server: gone ${Date.now() - from} ms after ${how}`);
    };
    return { ctl, pid, server, gone };
  }

  test("goes_as_the_translation_is_turned_off", async () => {
    const { ctl, server, gone } = await translating();
    // An AppImage brings what the server needs and a desktop may not have; a .deb asks the system for it.
    const loaded = [...new Set(readFileSync(`/proc/${server}/maps`, "utf8").match(/\/\S*\/lib(gomp|ssl|crypto)\.so\S*/g))];
    console.log(`the translator's server loads ${loaded.join(", ")}`);
    expect(loaded.map((path) => path.includes("/usr/lib/Linea/translator/"))).toEqual(Array(3).fill(bin.endsWith(".AppImage")));
    await gone("the translation is turned off", () => ctl("aux", "--translate", "off"));
    await ctl("state");
  }, 300_000);

  test("goes_as_the_person_leaves", async () => {
    const { ctl, gone } = await translating();
    await gone("Linea is left", () => ctl("quit"));
  }, 300_000);

  test("goes_as_the_app_is_killed", async () => {
    const { pid, gone } = await translating();
    await gone("Linea is killed", async () => process.kill(pid, "SIGKILL"));
  }, 300_000);
});
