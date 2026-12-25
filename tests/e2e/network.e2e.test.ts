// The network goes and comes back, as the system says it (Linux): in a network of its own, whose only route is taken away and
// given back, so that `navigator.onLine` and the `online` event are WebKitGTK's own. The fakes are on the loopback, which
// stays. LINEA_E2E_NETWORK=1 selects it, and scripts/headless/own-network.sh runs it:
//   LINEA_E2E=1 LINEA_E2E_NETWORK=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
//     sh scripts/headless/own-network.sh "bun test tests/e2e/network.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { retryAfterMs } from "../../src/home/home";
import { run } from "../../tools/linea-ctl";
import { startLrclibFake } from "../media/lrclib-fake";
import { startYouTubeFake } from "../media/youtube-fake";
import { startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { okWith } from "./ctl-ok";
import { lineaE2ELyrics } from "./lyrics-fake";

const ctlOk = okWith((...argv: string[]) => run(argv, { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) }));
type State = { positionMs: number | null; player: { status: { status: string; reason?: string } } | null };
const state = async () => (await ctlOk("state")) as State;
const evaluate = async (expression: string) => ((await ctlOk("eval", expression)) as { value: string }).value;
async function until(what: string, condition: () => Promise<boolean>, limitMs = 30_000): Promise<number> {
  const from = Date.now();
  while (!(await condition())) {
    if (Date.now() - from > limitMs) throw new Error(`${what}: not in ${limitMs} ms; ${JSON.stringify((await state()).player?.status)}`);
    await Bun.sleep(50);
  }
  return Date.now() - from;
}
const said = (what: string) => readFileSync(join(process.env.LINEA_CACHE_DIR!, "app.log"), "utf8").split(what).length - 1;
const ip = (...args: string[]) => {
  const { exitCode, stderr } = Bun.spawnSync(["ip", ...args]);
  if (exitCode !== 0) throw new Error(`ip ${args.join(" ")}: ${stderr}`);
};
/** The way out of this network (own-network.sh). */
const ROUTE = ["default", "dev", "linea0"];

/** The processes of the app's webviews. */
function webProcesses(): number[] {
  const all = new TextDecoder().decode(Bun.spawnSync(["ps", "-eo", "pid=,ppid=,comm="]).stdout).trim().split("\n").map((line) => line.trim().split(/\s+/));
  const under = (pid: string): string[] => all.filter(([, parent]) => parent === pid).flatMap(([child]) => [child, ...under(child)]);
  const ours = new Set(under(process.env.LINEA_APP_PID!));
  return all.filter(([pid, , name]) => ours.has(pid) && name.startsWith("WebKitWebProces")).map(([pid]) => Number(pid));
}

describe.if(process.env.LINEA_E2E_NETWORK === "1")("with the network gone and back, as the system says it", () => {
  const fakes: { stop: () => void }[] = [];
  let ytmusic: YtmusicFake;
  const port = (name: string) => Number(new URL(process.env[name]!).port);
  const page = () => startYtmusicFake(port("LINEA_YTMUSIC_URL"), {}, process.env.LINEA_INNERTUBE_URL);
  beforeAll(() => {
    fakes.push(startLrclibFake(port("LINEA_LRCLIB_URL"), [lineaE2ELyrics("Linea player long", 120)]), startYouTubeFake(port("LINEA_INNERTUBE_URL")));
    ytmusic = page();
  });
  afterAll(() => [...fakes, ytmusic].forEach((fake) => fake.stop()));

  for (const asleep of [false, true]) {
    test(`the_song_goes_on_by_itself${asleep ? "_from_a_page_that_slept_meanwhile" : ""}`, async () => {
      await ctlOk("player", "clear");
      await ctlOk("player", "add", "--id", "lineaplong1", "--title", "Linea player long", "--channel", "Linea E2E", "--duration", "120000");
      await ctlOk("player", "play", "0");
      await until("it plays", async () => ((await state()).positionMs ?? 0) > 3_000 && (await state()).player?.status.status === "playing");
      ip("route", "del", ...ROUTE);
      ytmusic.cut(true);
      let stopped: number[] = [];
      try {
        const ms = await until("it says there is no network", async () => (await state()).player?.status.reason === "ytmusic-offline");
        console.log(`MEASURE with the route gone, said after ${ms} ms`);
        expect(ms).toBeLessThan(8_000);
        const { positionMs } = await state();
        if (asleep) {
          stopped = webProcesses();
          expect(stopped.length).toBeGreaterThan(0);
          stopped.forEach((pid) => process.kill(pid, "SIGSTOP"));
          await Bun.sleep(3_000); // a page is asleep after 1 s of silence
        }
        ytmusic.cut(false);
        ip("route", "add", ...ROUTE);
        if (asleep) {
          await Bun.sleep(1_000);
          expect((await state()).player?.status.status).toBe("failed");
          stopped.forEach((pid) => process.kill(pid, "SIGCONT"));
          stopped = [];
        }
        const back = await until("it plays again", async () => (await state()).player?.status.status === "playing");
        console.log(`MEASURE with the route back${asleep ? " and the page awake" : ""}, it plays after ${back} ms`);
        expect((await state()).positionMs!).toBeGreaterThan(positionMs! - 1_500);
        expect((await state()).positionMs!).toBeLessThan(positionMs! + 5_000);
      } finally {
        stopped.forEach((pid) => process.kill(pid, "SIGCONT"));
        ytmusic.cut(false);
        Bun.spawnSync(["ip", "route", "replace", ...ROUTE]);
      }
    }, 120_000);
  }

  test("the_home_is_asked_for_at_once", async () => {
    await ctlOk("player", "clear");
    await ctlOk("player", "leave");
    const failures = said("no Home came");
    ip("route", "del", ...ROUTE);
    ytmusic.stop();
    try {
      await evaluate("(document.querySelector('[data-action=home]')?.click(), '')");
      await evaluate("(window.__TAURI_INTERNALS__.invoke('music_sign_out'), '')");
      await until("it failed three times", async () => said("no Home came") >= failures + 3, 90_000);
    } finally {
      ytmusic = page();
      Bun.spawnSync(["ip", "route", "replace", ...ROUTE]);
    }
    const ms = await until("the shelves", async () => Number(await evaluate("String(document.querySelectorAll('[data-home] h2').length)")) >= 2);
    console.log(`MEASURE with the route back, the Home is there after ${ms} ms`);
    expect(ms).toBeLessThan(retryAfterMs(3) / 2); // not by its own next try
  }, 180_000);
});
