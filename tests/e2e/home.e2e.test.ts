// Linea's Home (src/home, src-tauri/src/ytmusic/home.rs), filled by the page of a local fake of YouTube Music: the app
// opens on its shelves, a cover plays, and the house leads back with the music going on. Its own app instance:
//   LINEA_E2E=1 LINEA_E2E_HOME=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/home.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { HOME_SIZE } from "../../src/home/home";
import { run } from "../../tools/linea-ctl";
import { startLrclibFake } from "../media/lrclib-fake";
import { startYouTubeFake, type YouTubeFake } from "../media/youtube-fake";
import { startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { lineaE2ELyrics } from "./lyrics-fake";
import { okWith } from "./ctl-ok";

const ctlOk = okWith((...argv: string[]) => run(argv, { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) }));
type State = { positionMs: number | null; nowPlaying: { videoId?: string | null } | null; player: { queue: { videoId: string }[]; shown: boolean; status: { status: string } } | null };
const state = async () => (await ctlOk("state")) as State;
const evaluate = async (expression: string) => ((await ctlOk("eval", expression)) as { value: string }).value;
const surface = () => evaluate("document.getElementById('linea').dataset.surface");
const titles = async () => JSON.parse(await evaluate("JSON.stringify([...document.querySelectorAll('[data-home] h2')].map((h) => h.textContent))")) as string[];
async function until(what: string, condition: () => Promise<boolean>, limitMs = 40_000): Promise<number> {
  const from = Date.now();
  while (!(await condition())) {
    if (Date.now() - from > limitMs) throw new Error(`${what}: not in ${limitMs} ms; ${await evaluate("document.getElementById('linea').innerText")}`);
    await Bun.sleep(50);
  }
  return Date.now() - from;
}
const plays = (id: string) =>
  until(`${id} plays`, async () => {
    const now = await state();
    return now.nowPlaying?.videoId === id && now.player?.status.status === "playing";
  });
const log = () => {
  const file = join(process.env.LINEA_CACHE_DIR ?? "", "app.log");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
};

describe.if(process.env.LINEA_E2E_HOME === "1")("Linea's Home, in the background", () => {
  const fakes: { stop: () => void }[] = [];
  let ytmusic: YtmusicFake;
  beforeAll(() => {
    const port = (name: string) => Number(new URL(process.env[name]!).port);
    fakes.push(startLrclibFake(port("LINEA_LRCLIB_URL"), ["Linea player one", "Linea song one"].map((title) => lineaE2ELyrics(title, 20))));
    const youtube: YouTubeFake = startYouTubeFake(port("LINEA_INNERTUBE_URL"));
    ytmusic = startYtmusicFake(port("LINEA_YTMUSIC_URL"), {}, process.env.LINEA_INNERTUBE_URL);
    fakes.push(youtube, ytmusic);
  });
  afterAll(() => fakes.forEach((fake) => fake.stop()));

  test("the_app_opens_on_the_shelves_and_a_cover_plays", async () => {
    expect(await surface()).toBe("home");
    const ms = await until("the shelves", async () => (await titles()).length >= 2);
    console.log(`MEASURE the first shelves are there ${ms} ms after the test began`);
    expect((await titles()).slice(0, 2)).toEqual(["Músicas para começar", "Vídeos em alta"]);
    expect(await ctlOk("window")).toMatchObject({ ...HOME_SIZE });
    expect(ytmusic.sounds()).toEqual([]); // the page is there, and silent
    // The covers near the view have their picture.
    await until("the covers", async () => (await evaluate("String(document.querySelectorAll('[data-home] [data-cover=true]').length)")) !== "0");
    await ctlOk("click", `[data-home] [aria-label*="Linea player one"]`);
    await plays("lineaplay01");
    // In the form the window had, which for the first time is one column.
    await until("the song's screen", async () => (await surface()) === "column");
    expect(await ctlOk("window")).toMatchObject({ width: 600, height: 600 });
  }, 120_000);

  test("the_house_leads_back_with_the_music_going_on", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await surface()) === "home" && (await titles()).length >= 2);
    const from = (await state()).positionMs ?? 0;
    await until("the music goes on", async () => ((await state()).positionMs ?? 0) > from + 500);
    // The page is out of sight, or it would cover the shelves.
    const { at } = (await ctlOk("player", "page", "1")) as { at: { x: number } };
    expect(at.x).toBeLessThan(-1000);
    await ctlOk("click", "[data-home-song] [data-action=playPause]");
    await until("paused", async () => (await state()).player?.status.status === "paused");
    await ctlOk("click", "[data-action=backToSong]");
    await until("the song's screen", async () => (await surface()) === "column");
  }, 120_000);

  test("the_next_shelves_come_and_a_list_plays_whole", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("the last shelves", async () => {
      await evaluate("(() => { const home = document.querySelector('[data-home]'); home?.scrollTo(0, home.scrollHeight); return ''; })()");
      return (await titles()).includes("Para relaxar");
    });
    await ctlOk("click", `[data-home] [aria-label*="Linea album"]`);
    await plays("lineasong01");
    expect((await state()).player!.queue.map((item) => item.videoId).join()).toContain("lineasong01,lineasong02,lineaplay01");
    await until("the song's screen", async () => (await surface()) === "column");
    // Two columns open Home too, and a song played there comes back to them, at their size.
    await ctlOk("click", "[data-action=twoColumns]");
    const wide = { width: 820, height: 560 };
    const sized = async ({ width, height }: { width: number; height: number }) => {
      const now = (await ctlOk("window")) as { width: number; height: number };
      return now.width === width && now.height === height;
    };
    await until("two columns", async () => (await surface()) === "wide" && (await sized(wide)));
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await surface()) === "home" && (await titles()).length >= 2);
    await ctlOk("click", `[data-home] [aria-label*="Linea player one"]`);
    await plays("lineaplay01");
    await until("two columns again", async () => (await surface()) === "wide" && (await sized(wide)));
    // What is said of it has no title.
    for (const title of [...(await titles()), "Linea album", "Vídeos em alta"]) expect(log()).not.toContain(title);
  }, 120_000);
});
