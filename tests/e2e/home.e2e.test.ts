// Linea's Home (src/home, src-tauri/src/ytmusic/home.rs), filled by the page of a local fake of YouTube Music: the app
// opens on its shelves, a cover plays, and the house leads back with the music going on. Its own app instance:
//   LINEA_E2E=1 LINEA_E2E_HOME=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/home.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { HOME_SIZE } from "../../src/home/home";
import { type Blurred, type CoverPicture, blurredCover } from "../../src/lib/blurred";
import { BACKDROP } from "../../src/lib/look";
import { type StringKey, STRINGS } from "../../src/lib/i18n";
import { run } from "../../tools/linea-ctl";
import { startLrclibFake } from "../media/lrclib-fake";
import { startYouTubeFake, type YouTubeFake } from "../media/youtube-fake";
import { NOBODY, CLIP_OPENING_MS, CLIPS, ELSEWHERE, GRID_TITLE, startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { lineaE2ELyrics } from "./lyrics-fake";
import { CROSSINGS, type Crossings, NOTE_CROSSINGS } from "./crossing";
import { okWith } from "./ctl-ok";
import { GIVEN, NOTE_VALUES } from "./kept-in-memory";
import { preferMotion } from "./line-step";
import { immersiveSizeOn } from "./screen-place";

const ctlOk = okWith((...argv: string[]) => run(argv, { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) }));
type State = { positionMs: number | null; volume: number | null; nowPlaying: { videoId?: string | null; title: string; artist: string } | null; artwork: { url: string | null }; lyrics: { status: string }; player: { queue: { videoId: string; pair?: { videoId: string } }[]; current: number | null; shown: boolean; ad: boolean; rating?: string; rates?: boolean; leavingTo?: number; status: { status: string; reason?: string } } | null };
const state = async () => (await ctlOk("state")) as State;
const evaluate = async (expression: string) => ((await ctlOk("eval", expression)) as { value: string }).value;
const surface = () => evaluate("document.getElementById('linea').dataset.surface");
/** At Home, and no longer on the way there: the song's screen, whose pieces go there, is gone. */
const atHome = async () => (await surface()) === "home" && (await evaluate("String(document.querySelector('.playing') === null)")) === "true";
/** Home is gone, and not on its way: asked for again before that, it would be the same one, scrolled as it was. */
const leftHome = async () => (await surface()) !== "home" && (await evaluate("String(document.querySelector('[data-home]') === null)")) === "true";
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
/** A shelf down, as a notch of the wheel leaves it: where Home comes to rest. */
const shelfDown = async () => {
  const at = () => evaluate("String(document.querySelector('[data-home]').scrollTop)");
  await evaluate("(document.querySelector('[data-home]').scrollTo(0, 60), '')");
  await until("Home at rest, a shelf down", async () => (await evaluate("(() => { const home = document.querySelector('[data-home]'); return String(Math.abs(home.scrollTop - home.querySelector('.row').getBoundingClientRect().height) < 1); })()")) === "true", 5_000);
  return Number(await at());
};
type Box = { x: number; y: number; width: number; height: number };
const log = () => {
  const file = join(process.env.LINEA_CACHE_DIR ?? "", "app.log");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
};

describe.if(process.env.LINEA_E2E_HOME === "1")("Linea's Home, in the background", () => {
  const fakes: { stop: () => void }[] = [];
  let ytmusic: YtmusicFake;
  let lyrics: ReturnType<typeof startLrclibFake>;
  let youtube: YouTubeFake;
  beforeAll(() => {
    const port = (name: string) => Number(new URL(process.env[name]!).port);
    const texts = ["Linea player one", "Linea song one", "Linea song two", "Linea ad before"].map((title) => lineaE2ELyrics(title, 20));
    const long = lineaE2ELyrics("Linea player long", 120);
    // Every other line on two rows.
    long.lrc = long.lrc.replace(/(line \d*[13579])$/gm, "$1 has more words than a row of the clip holds, whatever its size");
    lyrics = startLrclibFake(port("LINEA_LRCLIB_URL"), [...texts, long, lineaE2ELyrics("Linea duet", 20, "Linea Duo")]);
    fakes.push(lyrics);
    youtube = startYouTubeFake(port("LINEA_INNERTUBE_URL"));
    ytmusic = startYtmusicFake(port("LINEA_YTMUSIC_URL"), {}, process.env.LINEA_INNERTUBE_URL);
    fakes.push(youtube, ytmusic);
  });
  afterAll(() => fakes.forEach((fake) => fake.stop()));

  test("the_app_opens_on_the_shelves_and_a_cover_plays", async () => {
    expect(await surface()).toBe("home");
    const ms = await until("the shelves", async () => (await titles()).length >= 2);
    console.log(`MEASURE the first shelves are there ${ms} ms after the test began`);
    // The shelf that fills the width opens the screen, though YouTube Music gives it after a short one.
    expect((await titles()).slice(0, 2)).toEqual(["Vídeos em alta", "Músicas para começar"]);
    expect(await ctlOk("window")).toMatchObject({ ...HOME_SIZE });
    expect(ytmusic.sounds()).toEqual([]); // the page is there, and silent
    // The covers near the view have their picture.
    await until("the covers", async () => (await evaluate("String(document.querySelectorAll('[data-home] [data-cover=true]').length)")) !== "0");
    // A row of a song names no picture over 120 px: its card asks for the one it is drawn at, on a sharp screen.
    await until("a song's cover, sharp", async () => {
      await evaluate("(document.querySelector('[data-home] [aria-label*=\"Linea song one\"]')?.scrollIntoView(), '')");
      return (await evaluate("String(document.querySelector('[data-home] [aria-label*=\"Linea song one\"] img')?.naturalWidth)")) === "240";
    });
    expect(youtube.pictureHits().filter((path) => path.startsWith("/yt3/lineasong01="))).toEqual(["/yt3/lineasong01=w240-h240-l90-rj"]);
    await ctlOk("click", `[data-home] [aria-label*="Linea player one"]`);
    await plays("lineaplay01");
    // The first song, with no clip shown yet: loaded with the page as big as the window a clip is first seen in.
    expect(((await ctlOk("player", "page", "window.ytmusicFake.calls.find((call) => call.videoId === 'lineaplay01').size")) as { value: unknown }).value).toEqual([960, 530]);
    // In the form the window had, which for the first time is one column.
    await until("the clip's screen", async () => (await leftHome()) && (await surface()) === "immersive");
    // The window comes to its size a little after the screen is there (`straight`, App.svelte).
    const sized = async () => (({ width, height }) => `${width}x${height}`)((await ctlOk("window")) as { width: number; height: number });
    const { width, height } = await immersiveSizeOn(evaluate);
    await until("one column's own size with a clip", async () => (await sized()) === `${width}x${height}`, 10_000);
  }, 120_000);

  test("the_house_leads_back_with_the_music_going_on", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    const from = (await state()).positionMs ?? 0;
    await until("the music goes on", async () => ((await state()).positionMs ?? 0) > from + 500);
    // The page is out of sight, or it would cover the shelves.
    const { at } = (await ctlOk("player", "page", "1")) as { at: { x: number } };
    expect(at.x).toBeLessThan(-1000);
    await ctlOk("click", "[data-home-song] [data-action=playPause]");
    await until("paused", async () => (await state()).player?.status.status === "paused");
    await ctlOk("click", "[data-action=backToSong]");
    await until("the clip's screen", async () => (await leftHome()) && (await surface()) === "immersive");
  }, 120_000);

  test("the_lines_on_the_clip_come_back_from_home_where_they_stay", async () => {
    await preferMotion(evaluate, "full");
    await ctlOk("player", "choose", "--id", "lineaplong1", "--title", "Linea player long", "--channel", "Linea E2E", "--duration", "120000");
    await plays("lineaplong1");
    await until("the clip's screen", async () => (await leftHome()) && (await surface()) === "immersive");
    const rows = async () => Number(await evaluate("(() => { const line = [...document.querySelectorAll('[data-caption=current]')].at(-1); return String(line ? Math.round(line.getBoundingClientRect().height / parseFloat(getComputedStyle(line).lineHeight)) : 0); })()"));
    await ctlOk("click", "[data-action=playPause]");
    await until("paused", async () => (await state()).player?.status.status === "paused");
    await ctlOk("action", "seek", "10000");
    await until("a line on two rows", async () => (await rows()) === 2);
    await ctlOk("click", "[data-action=home]");
    await until("Home", atHome);
    // One on a single row by then: they come where that one goes, and stay as far from the clip's foot all the way.
    await ctlOk("action", "seek", "12000");
    await until("the other line", async () => ((await state()).positionMs ?? 0) >= 12_000);
    await Bun.sleep(500);
    await evaluate(`(() => { const seen = window.__lines = []; window.__recording = true;
      const step = () => { if (!window.__recording) return;
        const [place, line] = [document.querySelector(".caption-place"), document.querySelector("[data-caption=current]")];
        if (place && line && Number(getComputedStyle(place).opacity) > 0.01) seen.push(document.querySelector(".playing").getBoundingClientRect().bottom - line.getBoundingClientRect().top);
        requestAnimationFrame(step); };
      requestAnimationFrame(step); return ""; })()`);
    await ctlOk("click", "[data-action=backToSong]");
    await until("the clip's screen, again", async () => (await leftHome()) && (await surface()) === "immersive");
    expect(await rows()).toBe(1);
    const lines = JSON.parse(await evaluate("(window.__recording = false, JSON.stringify(window.__lines))")) as number[];
    console.log(`MEASURE the lines on the clip, as Home goes ${process.platform}: ${lines.length} frames, from ${Math.min(...lines).toFixed(1)} to ${Math.max(...lines).toFixed(1)} px from its foot`);
    expect(lines.length).toBeGreaterThan(5);
    expect(Math.max(...lines) - Math.min(...lines)).toBeLessThanOrEqual(1.5);
  }, 120_000);

  test("home_and_back_is_one_way_with_nothing_cut_and_no_form_lit", async () => {
    await preferMotion(evaluate, "full");
    const lit = () => evaluate("[...new Set([...document.querySelectorAll('[data-regular-chrome] .btn.lit, .playing > .chrome .btn.lit')].map((b) => b.dataset.action))].join()");
    type Frame = { size: [number, number]; cover: number[]; lyrics: [list: number, clip: number]; shelves: number; home: number[] };
    /** Every frame of the way `click` starts, and the cover of Home's bar where it rests. */
    const way = async (click: string, over: () => Promise<boolean>) => {
      await evaluate(`(() => { const seen = window.__way = []; window.__recording = true;
        const box = (at) => { const r = document.querySelector(at)?.getBoundingClientRect(); return r ? [r.left, r.top, r.right, r.bottom] : []; };
        const seenOf = (at) => { const e = document.querySelector(at); return e ? Number(getComputedStyle(e).opacity) : 0; };
        const step = () => { if (!window.__recording) return;
          if (document.querySelector("[data-form-moving]")) { const [, , w, h] = box(".playing"); seen.push({ size: [w, h], cover: box(".playing > .cover"), lyrics: [seenOf(".lyrics"), seenOf(".caption-place")], shelves: 1 - seenOf(".playing__behind"), home: box("[data-home]") }); }
          requestAnimationFrame(step); };
        requestAnimationFrame(step); return ""; })()`);
      await ctlOk("click", click);
      await until(`the way by ${click}`, over);
      return JSON.parse(await evaluate("(window.__recording = false, JSON.stringify(window.__way))")) as Frame[];
    };
    const near = (a: number[], b: number[]) => a.length === 4 && b.length === 4 && a.every((side, i) => Math.abs(side - b[i]) <= 1.5);
    const oneWay = (name: string, frames: Frame[]) => {
      const widths = frames.map(({ cover }) => cover[2] - cover[0]);
      const both = Math.max(...frames.map(({ lyrics, shelves }) => Math.min(Math.max(...lyrics), shelves)));
      const cut = Math.max(...frames.filter(({ shelves }) => shelves > 0.01).map(({ size, home }) => Math.max(-home[0], home[2] - size[0], home[3] - size[1])));
      console.log(`MEASURE ${name} ${process.platform}: ${frames.length} frames, the cover from ${widths[0].toFixed(0)} to ${widths.at(-1)!.toFixed(0)} px, the lyrics and the shelves seen together at ${both.toFixed(2)}, ${cut.toFixed(1)} px of the shelves out${both < 0.02 ? "" : `; the list, the lines on the clip and the shelves: ${frames.map(({ lyrics, shelves }) => [...lyrics, shelves].map((by) => by.toFixed(2)).join("/")).join(" ")}`}`);
      expect(widths.filter((width) => width > 60 && width < 580).length).toBeGreaterThan(5);
      expect(both).toBeLessThan(0.02);
      expect(cut).toBeLessThan(1);
    };
    /** Home from the song's screen, whatever is on it, and back. */
    const homeAndBack = async (form: string) => {
      expect([await surface(), await lit()]).toEqual([form, "oneColumn"]);
      await evaluate(NOTE_VALUES);
      const there = await way("[data-action=home]", atHome);
      oneWay(`the way Home from ${form}`, there);
      expect(await lit()).toBe("");
      // What went there is where Home has it.
      const cover = JSON.parse(await evaluate("(() => { const r = document.querySelector('[data-home-song] .song__cover').getBoundingClientRect(); return JSON.stringify([r.left, r.top, r.right, r.bottom]); })()")) as number[];
      expect(near(there.at(-1)!.cover, cover)).toBe(true);
      const back = await way("[data-action=backToSong]", leftHome);
      oneWay(`the way back to ${form}`, back);
      expect(near(back[0].cover, cover)).toBe(true);
      // As between the other forms (`ytmusic.e2e.test.ts`): no font, nor value that all of Home inherits, is of a single frame.
      const given = JSON.parse(await evaluate(GIVEN)) as [string, number][];
      console.log(`MEASURE values home ${form} ${process.platform}: ${JSON.stringify(given.slice(0, 6))}`);
      expect(given.filter(([, values]) => values > 13)).toEqual([]);
      expect([await surface(), await lit()]).toEqual([form, "oneColumn"]);
    };
    // The clip, with the lyrics on it and under it; and the song, whose cover is the window's background.
    await ctlOk("player", "choose", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000", "--song");
    await plays("lineaplay01");
    await until("the clip's screen", async () => (await leftHome()) && (await surface()) === "immersive");
    await homeAndBack("immersive");
    await ctlOk("click", "[data-action=lyricsOnVideo]");
    await until("the lyrics under the clip", async () => (await leftHome()) && (await surface()) === "clipColumn");
    await homeAndBack("clipColumn");
    await ctlOk("click", "[data-action=lyricsOnVideo]");
    await until("the lyrics on the clip", async () => (await leftHome()) && (await surface()) === "immersive");
    const picture = `${process.env.LINEA_INNERTUBE_URL}/yt3/lineasong01=w544-h544-l90-rj`;
    await ctlOk("player", "choose", "--id", "lineasong01", "--title", "Linea song one", "--channel", "Linea E2E", "--duration", "20000", "--song", "--thumbnail", picture);
    await plays("lineasong01");
    await until("the song's screen", async () => (await leftHome()) && (await surface()) === "column");
    await homeAndBack("column");
    // Turned back midway it is the same Home, that still knows whose it is.
    const account = () => evaluate("document.querySelector('[data-account]')?.dataset.account ?? ''");
    await ctlOk("click", "[data-action=home]");
    await until("Home, and whose it is", async () => (await atHome()) && (await account()) === "out");
    await evaluate(`(() => { window.__turned = false; document.querySelector("[data-action=backToSong]").click();
      const step = () => { const home = document.getElementById("linea").dataset.surface === "column" && document.querySelector("[data-form-moving] [data-action=home]");
        if (home) { window.__turned = true; home.click(); } else requestAnimationFrame(step); }; step(); return ""; })()`);
    await until("turned back", async () => (await evaluate("String(window.__turned)")) === "true");
    await until("Home again", atHome);
    await until("whose it is, again", async () => (await account()) === "out", 5_000);
    // The song ends midway: that is a screen of its own from its first frame on, with no Home left in it.
    await evaluate(`(() => { const seen = window.__ended = { asked: false, own: 0, home: 0 }; document.querySelector("[data-action=backToSong]").click();
      const step = () => { const now = document.getElementById("linea").dataset.surface;
        if (now === "idle") seen[document.querySelector("[data-home]") ? "home" : "own"]++;
        else if (now === "column" && !seen.asked && document.querySelector("[data-form-moving]")) { seen.asked = true; window.__TAURI_INTERNALS__.invoke("player_queue", { op: { op: "clear" } }); }
        if (seen.own < 20) requestAnimationFrame(step); }; step(); return ""; })()`);
    await until("nothing playing", async () => (JSON.parse(await evaluate("JSON.stringify(window.__ended)")) as { own: number }).own >= 20, 10_000);
    expect(JSON.parse(await evaluate("JSON.stringify(window.__ended)"))).toEqual({ asked: true, own: 20, home: 0 });
    await ctlOk("player", "choose", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000", "--song");
    await plays("lineaplay01");
    await until("the clip's screen", async () => (await leftHome()) && (await surface()) === "immersive");
    await preferMotion(evaluate, null);
  }, 120_000);

  test("an_ad_is_seen_over_the_shelves_and_goes_when_the_song_starts", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    await ctlOk("player", "add", "--id", "lineaadbef1", "--title", "Linea ad before", "--channel", "Linea E2E", "--duration", "20000");
    await ctlOk("player", "play", String((await state()).player!.queue.findIndex((item) => item.videoId === "lineaadbef1")));
    const kept = async () => JSON.parse(await evaluate("JSON.stringify((() => { const box = (at) => { const r = document.querySelector(at)?.getBoundingClientRect(); return r ? { x: r.x, y: r.y, width: r.width, height: r.height } : null; }; return { ad: box('[data-ad-place]'), bar: box('[data-home-song]'), says: document.querySelector('[data-home-song]')?.innerText ?? '' }; })())")) as { ad: Box | null; bar: Box | null; says: string };
    const page = async () => ((await ctlOk("player", "page", "1")) as { at: Box }).at;
    await until("the ad in the corner", async () => {
      const [{ ad }, at] = [await kept(), await page()];
      return ad !== null && (["x", "y", "width", "height"] as const).every((side) => Math.abs(at[side] - ad[side]) <= 1);
    });
    const { ad, bar } = await kept();
    expect([ad!.width, ad!.height, ad!.x + ad!.width + 16, ad!.y + ad!.height + 16]).toEqual([320, 180, HOME_SIZE.width, bar!.y]);
    await until("the bar says it is one", async () => /\b(Ad|Anúncio)(\s|$)/.test((await kept()).says));
    const [dir, display] = [process.env.LINEA_FORMS_SHOTS, process.env.DISPLAY];
    if (dir && display) Bun.spawnSync(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-video_size", "1280x800", "-i", display, "-frames:v", "1", `${dir}/ad-7-home.png`]);
    await until("the song, with nothing over the shelves", async () => (await page()).x < -1000 && (await kept()).ad === null && ((await state()).positionMs ?? 0) > 500);
    expect(await surface()).toBe("home");
    await ctlOk("click", "[data-action=backToSong]");
    await until("the clip's screen", async () => (await leftHome()) && (await surface()) === "immersive");
  }, 120_000);

  /** How far each of the background's covers, the last on top, is from the one at `of` as the window draws it, blurred: the
   *  mean over the picture, in levels of 255. `null` for a layer with none yet. */
  const covers = async (of: string) => {
    const { behind, cover } = JSON.parse(
      await evaluate(`JSON.stringify((() => {
        const inked = (img, cols, rows) => { const ink = document.createElement('canvas'); [ink.width, ink.height] = [cols, rows]; ink.getContext('2d').drawImage(img, 0, 0, cols, rows); return ink; };
        const read = (canvas) => ({ cols: canvas.width, rows: canvas.height, data: [...canvas.getContext('2d', { willReadFrequently: true }).getImageData(0, 0, canvas.width, canvas.height).data] });
        const whole = (img) => ({ ...read(inked(img, 48, 48)), width: img.naturalWidth, height: img.naturalHeight });
        const img = document.querySelector(${JSON.stringify(of)});
        const layers = [...document.querySelectorAll('[data-home-backdrop]')].map((layer) => { const art = layer.querySelector('.backdrop__art'); return art && { ...read(art.tagName === 'IMG' ? inked(art, art.naturalWidth, art.naturalHeight) : art), across: art.offsetWidth, down: art.offsetHeight }; });
        return { behind: layers, cover: img && img.complete && img.naturalWidth > 0 ? whole(img) : null };
      })())`),
    ) as { behind: (Blurred & { across: number; down: number } | null)[]; cover: CoverPicture | null };
    return behind.map((layer) => {
      if (layer === null || cover === null) return null;
      const wanted = blurredCover(cover, layer.across, layer.down, BACKDROP).data;
      return wanted.length !== layer.data.length ? null : wanted.reduce((sum, value, i) => sum + Math.abs(value - layer.data[i]), 0) / wanted.length;
    });
  };
  /** The background is one cover, and it is the one at `of`. */
  const behind = async (of: string) => {
    const seen = await covers(of);
    return seen.length === 1 && seen[0] !== null && seen[0] < 3;
  };
  const FIRST = "[data-home] section .card__cover img";

  test("the_background_is_the_songs_cover_and_passes_to_the_next_ones", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    const SONG = "[data-home-song] .song__cover img";
    const play = async (id: string, title: string) => {
      const at = async () => (await state()).player!.queue.findIndex((item) => item.videoId === id);
      if ((await at()) < 0) await ctlOk("player", "add", "--id", id, "--title", title, "--channel", "Linea E2E", "--duration", "20000");
      await ctlOk("player", "play", String(await at()));
      await plays(id);
    };
    await play("lineaplay01", "Linea player one");
    await until("the song's cover behind", () => behind(SONG));
    // With the motion whole, whatever the machine asks for.
    console.log(`MEASURE motion ${process.platform}: the machine asks for ${await preferMotion(evaluate, "full")}`);
    // Every frame from here on: how much there is of each background, and which cover it is.
    await evaluate(`(() => { const covers = []; const seen = window.__behind = []; const look = () => {
      const now = [...document.querySelectorAll('[data-home-backdrop]')].map((layer) => { const art = layer.querySelector('.backdrop__art'); const src = art?.tagName === 'CANVAS' ? art.toDataURL() : art?.src; if (src && !covers.includes(src)) covers.push(src); return [src ? covers.indexOf(src) : -1, Number(getComputedStyle(layer).opacity)]; });
      if (document.querySelector('[data-home-backdrop]') && JSON.stringify(seen.at(-1)) !== JSON.stringify(now)) seen.push(now); requestAnimationFrame(look); }; look(); return ''; })()`);
    const seen = async () => JSON.parse(await evaluate("JSON.stringify(window.__behind)")) as [cover: number, opacity: number][][];
    // A card under the pointer, or with the keyboard on it, is not the background's.
    for (const card of ["Linea player two", "Linea album"]) {
      const cover = `[data-home] [aria-label*="${card}"]`;
      await until(`the cover of ${card}`, async () => (await evaluate(`(() => { const card = document.querySelector(${JSON.stringify(cover)}); card?.scrollIntoView(); return String(!!card?.querySelector('img')); })()`)) === "true");
      // Another cover is far from the one behind: what tells them apart does.
      await until(`the cover of ${card}, far from the one behind`, async () => ((await covers(`${cover} img`))[0] ?? 0) > 10);
      await evaluate(`(() => { const card = document.querySelector(${JSON.stringify(cover)}); card.dispatchEvent(new PointerEvent('pointerenter')); card.focus(); return ''; })()`);
      await Bun.sleep(300);
    }
    expect(await seen()).toEqual([[[0, 1]]]);
    // Another song: from the one cover to the other, over it, and never the bare window.
    await play("lineaplay02", "Linea player two");
    await until("the next song's cover behind", async () => (await behind(SONG)) && (await seen()).at(-1)![0][0] === 1);
    const passage = await seen();
    console.log(`MEASURE the background's passage ${process.platform}: ${JSON.stringify(passage)}`);
    expect(passage.every(([under]) => under[0] >= 0 && under[1] === 1)).toBe(true);
    expect(passage.filter((now) => now.length === 2 && now[1][1] > 0 && now[1][1] < 1 && now[1][0] === 1).length).toBeGreaterThan(3);
    expect(new Set(passage.flat().map(([cover]) => cover).filter((cover) => cover >= 0)).size).toBe(2);
    await preferMotion(evaluate, null);
    // No song: the first cover there is.
    await ctlOk("player", "clear");
    await until("the first cover behind", () => behind(FIRST));
    expect((await seen()).every(([under]) => under[0] >= 0 && under[1] === 1)).toBe(true);
    await play("lineaplay01", "Linea player one");
    await until("the song's screen", async () => {
      await evaluate("(document.querySelector('[data-action=backToSong]')?.click(), '')");
      return leftHome();
    });
  }, 120_000);

  test("the_queue_over_home_hides_neither_an_ad_nor_what_was_there", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    await evaluate("(() => { const field = document.querySelector('[data-home-search]'); field.value = 'half a thought'; field.dispatchEvent(new Event('input', { bubbles: true })); return ''; })()");
    const down = await shelfDown();
    // Over what is there: a player emptied and played is one that opens, and leads to its song.
    await ctlOk("player", "add", "--id", "lineaadlong", "--title", "Linea long ad", "--channel", "Linea E2E", "--duration", "20000");
    await ctlOk("player", "play", String((await state()).player!.queue.findIndex((item) => item.videoId === "lineaadlong")));
    const adAt = async () => {
      const ad = JSON.parse(await evaluate("JSON.stringify((() => { const r = document.querySelector('[data-ad-place]')?.getBoundingClientRect(); return r ? { x: r.x, y: r.y, width: r.width, height: r.height } : null; })())")) as Box | null;
      const { at } = (await ctlOk("player", "page", "1")) as { at: Box };
      return ad !== null && (["x", "y", "width", "height"] as const).every((side) => Math.abs(at[side] - ad[side]) <= 1) ? ad : null;
    };
    await until("the ad in its corner", async () => (await adAt()) !== null);
    const before = await adAt();
    await ctlOk("click", "[data-player-tab=queue]");
    await until("the queue", async () => (await evaluate("String(!!document.querySelector('[data-regular-panel] [data-queue-index]'))")) === "true", 5_000);
    expect(await adAt()).toEqual(before);
    // The list ends over it, and the shelves wait under the list.
    const [panelEnds, home] = JSON.parse(await evaluate("JSON.stringify([document.querySelector('[data-regular-panel]').getBoundingClientRect().bottom, getComputedStyle(document.querySelector('[data-home]')).visibility])")) as [number, string];
    expect(panelEnds).toBeLessThanOrEqual(before!.y + 0.5);
    expect(home).toBe("hidden");
    await ctlOk("click", "[data-player-tab=queue]");
    await until("the shelves", async () => (await evaluate("getComputedStyle(document.querySelector('[data-home]')).visibility")) === "visible", 5_000);
    expect(await evaluate("JSON.stringify([document.querySelector('[data-home-search]').value, document.querySelector('[data-home]').scrollTop])")).toBe(JSON.stringify(["half a thought", down]));
    expect(await adAt()).toEqual(before);
    await evaluate("(() => { const field = document.querySelector('[data-home-search]'); field.value = ''; field.dispatchEvent(new Event('input', { bubbles: true })); return ''; })()");
    await ctlOk("player", "clear");
    await ctlOk("player", "add", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000");
    await ctlOk("player", "play", "0");
    await plays("lineaplay01");
    // By itself when a state found the player closed in between, 4 a second; by its button otherwise.
    await until("the song's screen", async () => {
      await evaluate("(document.querySelector('[data-action=backToSong]')?.click(), '')");
      return leftHome();
    });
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
    await until("the song's screen", async () => (await leftHome()) && (await surface()) === "column");
    // A song's cover is its album's, as YouTube Music gives it, at the size of the screen.
    expect((await state()).artwork.url).toEndWith("/yt3/lineasong01=w1200-h1200-l90-rj");
    await until("its cover", async () => (await evaluate("String([...document.images].some((img) => img.complete && img.naturalWidth === 1200))")) === "true");
    // Two columns open Home too, and a song played there comes back to them, at their size.
    await ctlOk("click", "[data-action=twoColumns]");
    const wide = { width: 820, height: 560 };
    const sized = async ({ width, height }: { width: number; height: number }) => {
      const now = (await ctlOk("window")) as { width: number; height: number };
      return now.width === width && now.height === height;
    };
    await until("two columns", async () => (await surface()) === "wide" && (await sized(wide)));
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    expect(await evaluate("[...document.querySelectorAll('[data-regular-chrome] [aria-pressed=true]')].map((b) => b.dataset.action).join()")).toBe("");
    await ctlOk("click", `[data-home] [aria-label*="Linea player one"]`);
    await plays("lineaplay01");
    await until("two columns again", async () => (await surface()) === "wide" && (await sized(wide)));
    // What is said of it has no title.
    for (const title of [...(await titles()), "Linea album", "Vídeos em alta"]) expect(log()).not.toContain(title);
  }, 120_000);

  test("a_list_pressed_twice_opens_once_and_leaves_home", async () => {
    // With a song in the player: only the answer to the press leaves Home.
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    const card = `[data-home] [aria-label*="Linea album"]`;
    await until("the album", async () => (await evaluate(`String(!!document.querySelector(${JSON.stringify(card)}))`)) === "true");
    ytmusic.options.listMs = 1_000;
    try {
      await evaluate(`(() => { const card = document.querySelector(${JSON.stringify(card)}); card.click(); setTimeout(() => card.click(), 150); return ''; })()`);
      await Bun.sleep(400);
      expect(await evaluate(`document.querySelector(${JSON.stringify(card)}).getAttribute('aria-busy')`)).toBe("true");
      await plays("lineasong01");
      await until("the song's screen", leftHome, 5_000);
    } finally {
      ytmusic.options.listMs = 0;
    }
  }, 120_000);

  test("a_player_closed_opened_and_played_at_once_leaves_home", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    // Open and empty for a while, which the screen has seen; and all the rest before it looks again.
    await ctlOk("player", "clear");
    await ctlOk("player", "open");
    await Bun.sleep(600);
    expect((await state()).player).toMatchObject({ shown: true, current: null });
    expect(await surface()).toBe("home");
    await ctlOk("player", "leave");
    await ctlOk("player", "add", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000");
    await ctlOk("player", "play", "0");
    await plays("lineaplay01");
    await until("the clip's screen", async () => (await surface()) === "youtube");
  }, 120_000);

  test("a_form_asked_for_at_home_comes_at_its_own_size", async () => {
    const sized = async () => {
      const { width, height } = (await ctlOk("window")) as { width: number; height: number };
      return [width, height].join("x");
    };
    const home = async () => {
      await ctlOk("click", "[data-action=home]");
      await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    };
    // A song, with its cover: one column with the clip has a size of its own (`columnClip.ts`).
    await ctlOk("player", "clear");
    await ctlOk("player", "add", "--id", "lineasong01", "--title", "Linea song one", "--channel", "Linea E2E", "--duration", "20000", "--song", "--thumbnail", `${process.env.LINEA_INNERTUBE_URL}/yt3/lineasong01=w544-h544-l90-rj`);
    await ctlOk("player", "play", "0");
    await plays("lineasong01");
    await until("the cover", async () => (await surface()) === "wide");
    // A border dragged before the way there or back is no size of the next screen's: that one takes its own.
    await home();
    await ctlOk("window", "--drag", "1000x650");
    await ctlOk("click", "[data-action=oneColumn]");
    await until("one column, from a Home dragged bigger", async () => (await surface()) === "column" && (await sized()) === "600x600", 10_000);
    await ctlOk("window", "--drag", "500x540");
    await home();
    await until("Home whole, from a column dragged smaller", async () => (await sized()) === [HOME_SIZE.width, HOME_SIZE.height].join("x"), 10_000);
    await ctlOk("click", "[data-action=backToSong]");
    await until("the column as it was dragged", async () => (await surface()) === "column" && (await sized()) === "500x540", 10_000);
    // Let go of, and kept.
    const saved = join(process.env.LINEA_CONFIG_DIR!, "settings.json");
    const kept = (size: string) => until(`the column's ${size} kept`, async () => JSON.parse(readFileSync(saved, "utf8")).lastColumnSize?.join("x") === size, 10_000);
    await ctlOk("window", "--drag", "560x580");
    await kept("560x580");
    // Also on the way, with the window just made to hold both, and the page not told yet: with less motion there is no way.
    await home();
    await preferMotion(evaluate, "full");
    await ctlOk("hold", "--after");
    await ctlOk("click", "[data-action=backToSong]");
    await until("the room for both", async () => ((await ctlOk("hold")) as { resizeHeld: boolean }).resizeHeld);
    expect(await sized()).toBe(`${HOME_SIZE.width}x580`);
    await ctlOk("window", "--drag", "600x600");
    await ctlOk("hold", "--end");
    await kept("600x600");
    const drawn = () => evaluate("(() => { const at = document.getElementById('linea').getBoundingClientRect(); return `${at.width}x${at.height}`; })()");
    await until("the column drawn as it was dragged", async () => (await surface()) === "column" && (await drawn()) === "600x600", 10_000);
    await preferMotion(evaluate, null);
    await ctlOk("click", "[data-action=twoColumns]");
    await until("two columns", async () => (await surface()) === "wide");
    await home();
    // The bar, lower than Home may be.
    await ctlOk("click", "[data-action=dock]");
    await until("the bar", async () => (await surface()) === "bar" && (await sized()).endsWith("x70"));
    await ctlOk("click", "[data-action=expand]");
    await until("two columns", async () => (await surface()) === "wide");
    // With nothing playing it is the mini-player; and a song that comes while the window still takes that size, slowly,
    // has its own screen, not a column squeezed in there.
    await home();
    await ctlOk("player", "clear");
    await until("nothing playing", async () => (await evaluate("document.getElementById('linea').dataset.lyricsState")) === "idle");
    await ctlOk("hold", "--after");
    await ctlOk("click", "[data-action=oneColumn]");
    await until("the window is asked", async () => ((await ctlOk("hold")) as { resizeHeld: boolean }).resizeHeld);
    expect(await sized()).toBe("320x252");
    await ctlOk("player", "add", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000");
    await ctlOk("player", "play", "0");
    await plays("lineaplay01");
    await Bun.sleep(1_000); // past the mini-player's debounce
    await ctlOk("hold", "--end");
    const { width, height } = await immersiveSizeOn(evaluate);
    await until("one column, with the clip", async () => (await surface()) === "immersive" && (await sized()) === `${width}x${height}`, 10_000);
    await ctlOk("click", "[data-action=twoColumns]");
    await until("the clip's screen", async () => (await surface()) === "youtube");
  }, 120_000);

  test("a_search_has_the_shelves_place_until_it_is_cleared_and_a_result_plays", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    // The field is the only search there, and there is no cover to change for the clip; the forms and the queue stay.
    const buttons = await evaluate("JSON.stringify([...document.querySelectorAll('[data-regular-chrome] button')].map((b) => b.dataset.action ?? b.dataset.playerTab ?? b.dataset.view))");
    expect(JSON.parse(buttons)).toEqual(["hideWindow", "minimize", "oneColumn", "twoColumns", "dock", "queue", "account"]);
    const query = (text: string) =>
      evaluate(`(() => { const field = document.querySelector('[data-home-search]'); field.value = ${JSON.stringify(text)}; field.dispatchEvent(new Event('input', { bubbles: true })); return ''; })()`);
    const scrolled = () => evaluate("(() => { const home = document.querySelector('[data-home]'); return JSON.stringify([getComputedStyle(home).visibility, home.scrollTop]); })()");
    const found = () => evaluate("String(document.querySelectorAll('[data-home-found] [data-result-index]').length)");
    const down = await shelfDown();
    const apart = "(() => { const field = document.querySelector('form[data-in-bar]').getBoundingClientRect(); return String(field.width > 100 && [...document.querySelectorAll('[data-optic=top-bar] button')].every((b) => { const r = b.getBoundingClientRect(); return r.right <= field.left || field.right <= r.left; })); })()";
    await until("the field is between the bar's buttons", async () => (await evaluate(apart)) === "true", 2_000);
    const [dir, display] = [process.env.LINEA_FORMS_SHOTS, process.env.DISPLAY];
    if (dir && display) Bun.spawnSync(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-video_size", "1280x800", "-i", display, "-frames:v", "1", `${dir}/home-8-bar.png`]);
    await query("linea player");
    expect(await found()).toBe("0"); // typing alone asks for nothing
    await ctlOk("click", "[data-action=homeSearch]");
    await until("the results", async () => Number(await found()) >= 2);
    expect(await scrolled()).toBe(JSON.stringify(["hidden", down]));
    await ctlOk("click", "[data-action=clearHomeSearch]");
    await until("the shelves", async () => (await found()) === "0");
    expect(await scrolled()).toBe(JSON.stringify(["visible", down]));
    await query("linea player one");
    await ctlOk("click", "[data-action=homeSearch]");
    await until("the result", async () => (await found()) === "1");
    await ctlOk("click", "[data-home-found] [data-action=resultPlay]");
    await plays("lineaplay01");
    // The two columns the window had, with the clip: the result is one.
    await until("the form the window had", async () => (await surface()) === "youtube");
    expect(log()).not.toContain("linea player one");
  }, 120_000);

  // On a Mac a page that keeps nothing (`Storage::Apart`) shares nothing with the sheet's: an account needs a store.
  const shares = process.platform !== "darwin" || process.env.LINEA_YTMUSIC_STORED === "1";
  const signIn = () => evaluate("document.querySelector('[data-sign-in]')?.dataset.signIn ?? 'closed'");
  const sheet = async () => (await ctlOk("player", "sheet", "document.querySelector('h1')?.textContent ?? ''")) as { value: string; at: { x: number; y: number; width: number; height: number } };
  /** The way in from the window's bar, and Google's page in its place in the sheet. */
  async function sheetOpens() {
    await until("nobody is in, as YouTube Music says", async () => (await evaluate("document.querySelector('[data-account]')?.dataset.account ?? ''")) === "out");
    await ctlOk("click", "[data-action=account]");
    await ctlOk("click", "[data-action=signIn]");
    await until("Google's page", async () => (await signIn()) === "open");
    await until("in its place", async () => (await sheet()).at.x > 0);
    expect((await sheet()).value).toContain("Fazer login");
    // Right under the sheet's head, once the sheet and the window are still.
    await until("under its head", async () => {
      const { at } = await sheet();
      const head = JSON.parse(await evaluate("(() => { const r = document.querySelector('[data-sign-in] header').getBoundingClientRect(); return JSON.stringify([r.left, r.bottom, r.width]); })()")) as number[];
      return at.height >= 419 && [at.x, at.y, at.width].every((side, i) => Math.abs(side - head[i]) <= 1.5);
    }, 5_000);
    // From its top, whatever its field did as it loaded.
    const scrolled = (await ctlOk("player", "sheet", "[document.documentElement.scrollHeight > innerHeight, scrollY]")) as { value: string };
    expect(JSON.parse(scrolled.value)).toEqual([true, 0]);
  }

  test("the_sign_in_is_a_sheet_that_cancel_closes", async () => {
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
    const before = (await ctlOk("window")) as { width: number; height: number };
    const from = (await state()).positionMs ?? 0;
    ytmusic.options.signInMs = 1_000; // its place is known before it comes
    try {
      await sheetOpens();
    } finally {
      ytmusic.options.signInMs = 0;
    }
    // It loaded out of sight at the size it is seen at: no frame of it is of another.
    const born = (await ctlOk("player", "sheet", "String(window.bornWidth === innerWidth)")) as { value: string };
    expect(born.value).toContain("true");
    expect(((await ctlOk("window")) as typeof before).height).toBeGreaterThanOrEqual(538);
    await ctlOk("click", "[data-action=signInCancel]");
    await until("closed", async () => (await signIn()) === "closed");
    expect((await run(["player", "sheet", "1"], { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) })).code).not.toBe(0);
    await until("the window as it was", async () => ((await ctlOk("window")) as typeof before).height === before.height);
    // The music went on under it.
    expect((await state()).positionMs ?? 0).toBeGreaterThan(from);
  }, 120_000);

  test.if(process.platform !== "darwin")("a_sign_in_whose_first_page_does_not_come_says_so", async () => {
    if ((await surface()) !== "home") await ctlOk("click", "[data-action=home]");
    ytmusic.options.signInGone = true;
    try {
      await until("nobody is in", async () => (await evaluate("document.querySelector('[data-account]')?.dataset.account ?? ''")) === "out");
      await ctlOk("click", "[data-action=account]");
      await ctlOk("click", "[data-action=signIn]");
      // Far from the 30 s a page has to come.
      await until("it failed", async () => (await signIn()) === "failed", 10_000);
    } finally {
      ytmusic.options.signInGone = false;
    }
    await ctlOk("click", "[data-action=signInCancel]");
    await until("closed", async () => (await signIn()) === "closed");
  }, 60_000);

  test("a_first_page_that_comes_with_an_error_of_its_own_is_shown", async () => {
    if ((await surface()) !== "home") await ctlOk("click", "[data-action=home]");
    ytmusic.options.signInRefuses = true;
    try {
      await sheetOpens();
    } finally {
      ytmusic.options.signInRefuses = false;
    }
    await ctlOk("click", "[data-action=signInCancel]");
    await until("closed", async () => (await signIn()) === "closed");
  }, 60_000);

  const goes = (to: string) => ctlOk("player", "sheet", `(location.href = ${JSON.stringify(to)}, '')`);
  /** The sheet's own words have these, in the app's language. */
  const says = async (key: StringKey) => {
    const words = await evaluate("document.querySelector('[data-sign-in]')?.innerText ?? ''");
    return [STRINGS.en[key], STRINGS["pt-BR"][key]].some((text) => words.includes(text));
  };
  const noSheet = async () => (await run(["player", "sheet", "1"], { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) })).code !== 0;
  /** The screen, for a person to look at: only where it is asked for. */
  function shoot(name: string) {
    const [dir, display] = [process.env.LINEA_HOME_SHOTS, process.env.XVFB_DISPLAY];
    if (dir && display) Bun.spawnSync(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "0", "-video_size", "1280x800", "-i", display, "-frames:v", "1", join(dir, `${name}.png`)]);
  }

  test("an_account_that_signs_in_on_its_companys_site_is_told_so_and_another_one_can_be_used", async () => {
    if ((await surface()) !== "home") await ctlOk("click", "[data-action=home]");
    await sheetOpens();
    // Straight there, to a site that answers and to one that does not, and through a page of its own site that sends it on.
    for (const site of [ytmusic.company, ELSEWHERE]) {
      await goes(site);
      await until("told so", async () => (await signIn()) === "company", 10_000);
      await ctlOk("click", "[data-action=signInRetry]");
      await until("Google's page again", async () => (await signIn()) === "open");
    }
    // Linux alone lets it get there before it is told: without it, that way was not tried.
    if (process.platform === "linux") expect(ytmusic.companySeen()).toBeGreaterThan(0);
    await goes("/signin/away");
    await until("told so", async () => (await signIn()) === "company", 10_000);
    expect([await says("companyAccount"), await says("companyAccountWhy")]).toEqual([true, true]);
    await until("nothing of Google's over it", noSheet, 5_000);
    expect(log()).not.toMatch(/example\.invalid|company\.localhost/); // it names whose company it is
    shoot("sheet-company");
    // From the start, with nothing of that account's.
    await ctlOk("click", "[data-action=signInRetry]");
    await until("Google's page again", async () => (await signIn()) === "open");
    expect((await sheet()).value).toContain("Fazer login");
    await ctlOk("click", "[data-action=signInCancel]");
    await until("closed", async () => (await signIn()) === "closed");
  }, 60_000);

  /** Frames of other sites in the sheet's page, once it is there: one that answers and one that does not. */
  const framed = () => ctlOk("player", "sheet", `(document.body.append(...${JSON.stringify([ytmusic.company, ELSEWHERE])}.map((src) => Object.assign(document.createElement("iframe"), { src }))), '')`);

  test("a_frame_of_another_site_in_googles_page_is_no_companys_account", async () => {
    if ((await surface()) !== "home") await ctlOk("click", "[data-action=home]");
    ytmusic.options.signInFrame = true; // one that comes with the page too
    try {
      await sheetOpens();
      await framed();
      await Bun.sleep(1_500);
      expect([await signIn(), (await sheet()).value, log().includes("example.invalid")]).toEqual(["open", expect.stringContaining("Fazer login"), false]);
      // And an account of a company's is told of there all the same.
      await goes(ELSEWHERE);
      await until("told so", async () => (await signIn()) === "company", 10_000);
      // The sign-in goes on to its end with them there. (With an account kept, below: a Mac's page here keeps none.)
      ytmusic.options.signInLost = true;
      await ctlOk("click", "[data-action=signInRetry]");
      await until("Google's page again", async () => (await signIn()) === "open");
      await framed();
      await Bun.sleep(500);
      await ctlOk("player", "sheet", "document.querySelector('form').submit()");
      await until("it is over", async () => (await signIn()) === "failed");
      expect(await says("signInFailed")).toBe(true);
    } finally {
      ytmusic.options.signInFrame = false;
      ytmusic.options.signInLost = false;
    }
    await ctlOk("click", "[data-action=signInCancel]");
    await until("closed", async () => (await signIn()) === "closed");
  }, 60_000);

  test("a_load_of_the_sheet_cut_short_leaves_it_open_and_one_that_fails_says_so", async () => {
    if ((await surface()) !== "home") await ctlOk("click", "[data-action=home]");
    await sheetOpens();
    // Stopped by the page itself: WebView2 runs nothing it is asked for while a page is on its way.
    await ctlOk("player", "sheet", "(setTimeout(() => window.stop(), 300), '')");
    await goes("/signin/never");
    await Bun.sleep(1000);
    expect([await signIn(), (await sheet()).value]).toEqual(["open", expect.stringContaining("Fazer login")]);
    // A Mac says nothing of a load that fails.
    if (process.platform !== "darwin") {
      await goes(NOBODY);
      await until("it failed", async () => (await signIn()) === "failed");
    }
    await ctlOk("click", "[data-action=signInCancel]");
    await until("closed", async () => (await signIn()) === "closed");
  }, 60_000);

  test("an_ad_waits_for_the_sheet_to_be_closed_to_be_seen", async () => {
    const at = async () => ((await ctlOk("player", "page", "1")) as { at: { x: number; width: number } }).at;
    await sheetOpens();
    await ctlOk("player", "add", "--id", "lineaadlong", "--title", "Linea long ad", "--channel", "Linea E2E", "--duration", "20000");
    await ctlOk("player", "play", String((await state()).player!.queue.findIndex((item) => item.videoId === "lineaadlong")));
    await until("the ad", async () => (await state()).player?.ad === true);
    await Bun.sleep(600); // two readings of the page
    expect((await at()).x).toBeLessThan(-1000);
    expect(await signIn()).toBe("open");
    await ctlOk("click", "[data-action=signInCancel]");
    await until("the ad in the corner", async () => (await at()).x > 0 && (await at()).width === 320);
    // The song the next test finds.
    await ctlOk("player", "play", String((await state()).player!.queue.findIndex((item) => item.videoId === "lineaplay01")));
    await plays("lineaplay01");
  }, 120_000);

  test.if(shares)("a_sign_in_that_leaves_no_account_says_so", async () => {
    ytmusic.options.signInLost = true;
    await sheetOpens();
    await ctlOk("player", "sheet", "document.querySelector('form').submit()");
    await until("it failed", async () => (await signIn()) === "failed");
    ytmusic.options.signInLost = false;
    await ctlOk("click", "[data-action=signInRetry]");
    await until("Google's page again", async () => (await signIn()) === "open");
  }, 120_000);

  test.if(shares)("signed_in_the_home_is_the_persons_and_the_music_is_where_it_was", async () => {
    await plays((await state()).nowPlaying!.videoId!);
    const before = await state();
    // With a frame of another site in Google's page: it is no way out of it.
    await framed();
    await Bun.sleep(500);
    await ctlOk("player", "sheet", "document.querySelector('form').submit()");
    const ms = await until("closed", async () => (await signIn()) === "closed");
    const shelves = await until("the person's shelves", async () => (await titles()).includes("Ouça de novo"));
    // What it is made of is said in types and counts.
    const made = (await ctlOk("home")) as { signedIn: boolean; shelves: number[]; parts: number[]; sections: { section: string; cards: Record<string, number> }[] };
    expect([made.signedIn, made.parts.reduce((sum, n) => sum + n, 0)]).toEqual([true, made.shelves.length]);
    expect(made.sections.map(({ section }) => section)).toEqual(expect.arrayContaining(["musicGridCarouselShelfViewModel", "musicCarouselShelfRenderer"]));
    expect(JSON.stringify(made)).not.toContain("unknown");
    expect((await titles())[0]).toBe(GRID_TITLE);
    expect(JSON.stringify(made)).not.toMatch(/Ouça|Linea|lineaplay|PLlinea|RDlinea/i);
    console.log(`MEASURE signed in after ${ms} ms, the person's Home ${shelves} ms later`);
    // The way out is the last of the window's bar.
    expect(await evaluate("[...document.querySelectorAll('[data-optic=top-bar] button')].at(-1)?.dataset.action ?? ''")).toBe("account");
    // The page leaves its first asks with no answer: the clips of the queue's songs are asked for again soon.
    const clips = await until("the queue's clips", async () => log().includes("the songs' other recordings came"), 20_000);
    expect(ytmusic.calls().filter((call) => call.endpoint === "get_queue").length).toBeGreaterThan(1);
    console.log(`MEASURE the queue's clips ${clips} ms later, with ${ytmusic.unanswered()} asks left with no answer`);
    // Each keeps one of the six connections WebView2 has for a site: with all of them kept nothing of the page's comes.
    expect(ytmusic.unanswered()).toBeLessThan(6);
    await plays(before.nowPlaying!.videoId!);
    await until("from there on", async () => ((await state()).positionMs ?? 0) > (before.positionMs ?? 0));
    expect(await surface()).toBe("home");
    signedInLog();
    // The background goes with the Home: with no song it is the first cover of the person's, wherever else it has the last one's.
    await ctlOk("player", "clear");
    await until("the first cover behind", () => behind(FIRST)).finally(async () => console.log(`MEASURE the person's first cover ${process.platform}: ${JSON.stringify(await covers(FIRST))}`));
    // A card of the grid says no artist: the page does, and the lyrics are looked for with it.
    await ctlOk("click", `[data-home] section [aria-label$="Linea song one"]`);
    await plays("lineasong01");
    await until("its lyrics", async () => (await state()).lyrics.status === "found");
    expect((await state()).nowPlaying).toMatchObject({ title: "Linea song one", artist: "Linea E2E" });
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
  }, 120_000);

  test.if(shares)("a_song_goes_on_in_its_clip_and_back_from_the_same_point", async () => {
    await until("the album", async () => (await evaluate(`String(document.querySelector('[data-home] section [aria-label$="Linea album"]') !== null)`)) === "true");
    await ctlOk("click", `[data-home] section [aria-label$="Linea album"]`);
    // The test before leaves this same song playing: the album is the queue when its songs come with their clips.
    const inAlbum = async () => (await state()).player!.queue.findIndex((item) => item.videoId === "lineasong02" && item.pair?.videoId === CLIPS.lineasong02);
    await until("the album in the queue", async () => (await inAlbum()) >= 0);
    await plays("lineasong01");
    await ctlOk("player", "play", String(await inAlbum()));
    await plays("lineasong02");
    await until("a while of it", async () => ((await state()).positionMs ?? 0) > 3_000 && (await state()).lyrics.status === "found");
    // What the page draws of the lyrics while the recordings change, looked at every 10 ms.
    const watch = () => evaluate(`(() => {
      const seen = (window.__lyrics = { states: [], least: Infinity, lines: [] });
      const add = (list, one) => list.at(-1) === one || list.push(one);
      seen.timer = setInterval(() => {
        add(seen.states, document.getElementById("linea").dataset.lyricsState);
        seen.least = Math.min(seen.least, document.querySelectorAll("[data-lyrics-scroller] [data-line]").length);
        const now = document.querySelector("[data-lyrics-scroller] [data-active=true]")?.textContent.match(/line (\\d+)/);
        add(seen.lines, now ? Number(now[1]) : null);
      }, 10);
      return "watching";
    })()`);
    const seen = async () => JSON.parse(await evaluate("(() => { clearInterval(window.__lyrics.timer); return JSON.stringify(window.__lyrics); })()")) as { states: string[]; least: number; lines: (number | null)[] };
    const turns = async (view: string, id: string, openingMs: number) => {
      const lookups = lyrics.hits() + lyrics.neteaseHits();
      await until(`the choice of ${view}`, async () => (await evaluate(`String(document.querySelector('[data-view=${view}]') !== null)`)) === "true");
      await watch();
      const [from, at] = [(await state()).positionMs!, Date.now()];
      // Right before a line, one every 2 s: the screen, told late that the song stopped to turn, gets to it. In the page, as
      // `linea-ctl click` does it: asked from outside, the line may be another by the time it lands.
      await evaluate(`(() => { const now = () => document.querySelector("[data-lyrics-scroller] [data-active=true]")?.dataset.line; const [first, button] = [now(), document.querySelector("[data-view=${view}]")]; window.__turned = false; const wait = setInterval(() => { if (now() === first) return; clearInterval(wait); setTimeout(() => { button.click(); window.__turned = true; }, 1_800); }, 10); return "on"; })()`);
      await until("the choice, right before a line", async () => (await evaluate("String(window.__turned)")) === "true");
      await plays(id);
      const now = (await state()).positionMs! - openingMs;
      expect((await state()).artwork.url).toEndWith("/yt3/lineasong02=w1200-h1200-l90-rj");
      expect(now).toBeGreaterThanOrEqual(from);
      expect(now - from).toBeLessThanOrEqual(Date.now() - at + 500);
      // Heard, and nothing else with it.
      expect(ytmusic.sounds().filter((sound) => sound.toMs === null).map((sound) => sound.videoId)).toEqual([id]);
      // One song, one text: nobody is asked for it again, it never goes, and it stays at its line.
      expect(lyrics.hits() + lyrics.neteaseHits()).toBe(lookups);
      const drawn = await seen();
      expect([drawn.states, drawn.least >= 10]).toEqual([["found"], true]);
      expect(drawn.lines).not.toContain(null);
      const inOrder = drawn.lines.map((_, i) => drawn.lines[0]! + i);
      expect(drawn.lines).toEqual(inOrder);
      return (await state()).player!.queue.length;
    };
    // The album left the page in its mode for songs, where it does not draw the video's place.
    type Look = { mode: string; box: [number, number]; window: [number, number]; hiddenBy: string | null; opacity: number; frames: number; timeS: number; paused: boolean; at: Box };
    const look = async () => (await ctlOk("player", "look")) as [Look, Look];
    /** The clip is all of its place in the window, and moves. */
    const clipShows = (form: string) =>
      until(`the clip in ${form}`, async () => {
        const [a, b] = await look();
        const place = JSON.parse(await evaluate("JSON.stringify((() => { const r = document.querySelector('[data-yt-place]')?.getBoundingClientRect(); return r ? [r.x, r.y, r.width, r.height].map(Math.round) : null; })())")) as number[] | null;
        const whole = b.box[0] === b.window[0] && b.box[1] === b.window[1] && place !== null && [b.at.x, b.at.y, b.at.width, b.at.height].every((v, i) => Math.abs(v - place[i]) <= 1);
        return b.mode === "ATV_PREFERRED" && b.hiddenBy === null && b.opacity === 1 && whole && b.box[0] >= 300 && !b.paused && b.frames > a.frames && b.timeS > a.timeS;
      });
    const songs = (await state()).player!.queue.length;
    expect(await turns("video", CLIPS.lineasong02, CLIP_OPENING_MS)).toBe(songs);
    expect((await state()).nowPlaying!.title).toBe("Linea song two");
    await clipShows("two columns");
    await ctlOk("click", "[data-action=oneColumn]");
    await until("one column", async () => (await surface()) === "immersive");
    await clipShows("one column");
    expect(await evaluate("document.querySelector('[data-view][aria-pressed=true]')?.dataset.view ?? ''")).toBe("video");
    await ctlOk("click", "[data-action=twoColumns]");
    await until("two columns", async () => (await surface()) === "youtube");
    await clipShows("two columns, from one");
    // The bar has no place for it: the clip goes on out of sight, and it is there again after.
    await ctlOk("click", "[data-action=dock]");
    await until("the bar", async () => (await surface()) === "bar");
    const [a, b] = await look();
    expect([b.at.x < -1000, b.paused, b.timeS > a.timeS]).toEqual([true, false, true]);
    await ctlOk("click", "[data-action=expand]");
    await clipShows("two columns, from the bar");
    // Back in what the song has too, which is 20 s long.
    const rewind = async () => {
      await ctlOk("action", "seek", String(CLIP_OPENING_MS + 3_000));
      await until("the seek", async () => Math.abs(((await state()).positionMs ?? 0) - CLIP_OPENING_MS - 3_000) < 2_000);
      await Bun.sleep(600); // the screen has it at the next state, 4 a second
    };
    await rewind();
    expect(await turns("music", "lineasong02", -CLIP_OPENING_MS)).toBe(songs);
    await until("the cover, with the page out of sight", async () => (await surface()) === "wide" && (await look())[1].at.x < -1000);
    expect(await turns("video", CLIPS.lineasong02, CLIP_OPENING_MS)).toBe(songs);
    await clipShows("two columns, again");
    await rewind();
    expect(await turns("music", "lineasong02", -CLIP_OPENING_MS)).toBe(songs);
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
  }, 120_000);

  /** The song's own screen: a song that comes after a silence leads there by itself, one that follows another does not. */
  const outOfHome = () =>
    until("out of Home", async () => {
      if ((await surface()) !== "home") return true;
      await evaluate("(document.querySelector('[data-action=backToSong]')?.click(), '')");
      return false;
    });

  test.if(shares)("a_song_that_came_with_no_clip_is_given_it_and_plays_on_until_the_button_is_pressed", async () => {
    const described = () => ytmusic.calls().filter((call) => call.endpoint === "get_queue");
    const before = described().length;
    const sounds = ytmusic.sounds().length;
    await ctlOk("player", "add", "--id", "lineasong02", "--title", "Linea song two", "--channel", "Linea E2E", "--duration", "20000", "--song", "--next");
    const at = (await state()).player!.current! + 1;
    const ms = await until("its clip", async () => (await state()).player!.queue[at]?.pair?.videoId === CLIPS.lineasong02);
    console.log(`MEASURE the clip of a song added known ${ms} ms later`);
    // One request, with the account: nothing was heard of it, and what played plays on.
    expect(described().slice(before).map((call) => [call.id.split(",").includes("lineasong02"), call.signedIn])).toEqual([[true, true]]);
    expect(ytmusic.sounds()).toHaveLength(sounds);
    await ctlOk("player", "play", String(at));
    await plays("lineasong02");
    const lit = () => evaluate("document.querySelector('[data-view][aria-pressed=true]')?.dataset.view ?? 'none'");
    await outOfHome();
    await until("the choice, with the song lit", async () => (await lit()) === "music");
    await ctlOk("click", "[data-view=video]");
    await plays(CLIPS.lineasong02);
    await until("the clip", async () => (await surface()) === "youtube" && (await lit()) === "video");
    // Video is the choice now. A song whose clip comes once it plays goes on as the song, and says so, until it is pressed.
    await ctlOk("player", "clear");
    const heard = ytmusic.sounds().length;
    await ctlOk("player", "choose", "--id", "lineasong02", "--title", "Linea song two", "--channel", "Linea E2E", "--duration", "20000", "--song");
    await plays("lineasong02");
    await until("its clip, once it plays", async () => (await state()).player!.queue[0]?.pair?.videoId === CLIPS.lineasong02);
    await until("the cover, with the song lit", async () => (await surface()) === "wide" && (await lit()) === "music");
    await Bun.sleep(1_000);
    expect(ytmusic.sounds().slice(heard).map((sound) => sound.videoId)).toEqual(["lineasong02"]);
    await ctlOk("click", "[data-view=video]");
    await plays(CLIPS.lineasong02);
    await until("the clip, pressed", async () => (await surface()) === "youtube" && (await lit()) === "video");
    await ctlOk("click", "[data-view=music]");
    await plays("lineasong02");
    await until("the cover again", async () => (await surface()) === "wide" && (await lit()) === "music");
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
  }, 120_000);

  // The page gives the account this song with no other recording, as the real one does with some whose clip its own search finds.
  // Its channel is its own, so that no shelf, grid or radio of the other tests has it.
  test.if(shares)("a_song_with_no_clip_from_the_account_has_the_official_one_its_search_finds", async () => {
    await ctlOk("player", "clear");
    const heard = ytmusic.sounds().length;
    await ctlOk("player", "choose", "--id", "lineaduet01", "--title", "Linea duet", "--channel", "Linea Duo", "--duration", "20000", "--song");
    await plays("lineaduet01");
    await until("its lyrics", async () => (await state()).lyrics.status === "found"); // without them two columns are not the cover's
    const ms = await until("its clip", async () => (await state()).player!.queue[0]?.pair !== undefined);
    console.log(`MEASURE the clip the search found known ${ms} ms after the song played`);
    expect((await state()).player!.queue[0]).toMatchObject({ videoId: "lineaduet01", pair: { videoId: "lineaduetcl", kind: "video" } });
    await outOfHome();
    const lit = () => evaluate("document.querySelector('[data-view][aria-pressed=true]')?.dataset.view ?? 'none'");
    await until("the choice, with the song lit", async () => (await lit()) === "music");
    // The song played before it was known, and plays on.
    await Bun.sleep(1_000);
    expect(ytmusic.sounds().slice(heard).map((sound) => sound.videoId)).toEqual(["lineaduet01"]);
    await ctlOk("click", "[data-view=video]");
    await plays("lineaduetcl");
    await until("the clip", async () => (await surface()) === "youtube" && (await lit()) === "video");
    await ctlOk("click", "[data-view=music]");
    await plays("lineaduet01");
    await until("the cover again", async () => (await surface()) === "wide" && (await lit()) === "music");
    expect(youtube.searched().filter((query) => query === "Linea Duo Linea duet")).toHaveLength(1);
    await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await atHome()) && (await titles()).length >= 2);
  }, 120_000);

  const rating = async () => (await state()).player?.rating;
  const rate = (id: string, button: "like" | "dislike") => run(["player", "rate", id, button], { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) });
  const chooses = async (id: string, title: string) => {
    await ctlOk("player", "choose", "--id", id, "--title", title, "--channel", "Linea E2E", "--duration", "20000", "--song");
    await plays(id);
  };
  test.if(shares)("the_accounts_rating_is_of_the_recording_that_plays_and_a_press_changes_it", async () => {
    ytmusic.ratings.set("lineasong01", "LIKE");
    await ctlOk("player", "autoplay", "off");
    await ctlOk("player", "clear");
    await chooses("lineasong01", "Linea song one");
    console.log(`MEASURE the rating of a song ${await until("liked before", async () => (await rating()) === "liked")} ms after it plays`);
    await chooses("lineasong02", "Linea song two");
    await until("no rating", async () => (await rating()) === "none");
    const sounds = ytmusic.sounds().length;
    // The same button again takes it back, and the other one changes it at once.
    for (const [button, says, kept] of [["like", "liked", "LIKE"], ["like", "none", undefined], ["like", "liked", "LIKE"], ["dislike", "disliked", "DISLIKE"]] as const) {
      expect(await rate("lineasong02", button)).toMatchObject({ code: 0, output: { rating: says } });
      expect([await rating(), ytmusic.ratings.get("lineasong02")]).toEqual([says, kept]);
    }
    // Disliked with nothing after it, it plays on, for longer than a song that leaves does.
    await Bun.sleep(3_000);
    expect((await state()).nowPlaying?.videoId).toBe("lineasong02");
    expect(ytmusic.sounds()).toHaveLength(sounds);
    await ctlOk("action", "seek", "2000"); // it is 20 s long
    // Its clip is another video for YouTube Music, with a rating of its own.
    await until("its clip", async () => (await state()).player!.queue[(await state()).player!.current!]?.pair?.videoId === CLIPS.lineasong02);
    await outOfHome();
    await until("the choice", async () => (await evaluate("document.querySelector('[data-view=music]')?.getAttribute('aria-pressed') ?? 'none'")) === "true");
    await ctlOk("click", "[data-view=video]");
    await plays(CLIPS.lineasong02);
    await until("the clip's", async () => (await rating()) === "none");
    await ctlOk("click", "[data-view=music]");
    await plays("lineasong02");
    await until("the song's", async () => (await rating()) === "disliked");
  }, 120_000);

  /** The page's own volume, whatever Linea says it is. */
  const pageVolume = async () => ((await ctlOk("player", "page", "(() => { const p = document.querySelector('#movie_player'); return p.isMuted() ? 0 : p.getVolume(); })()")) as { value: number }).value;
  const kept = () => (JSON.parse(readFileSync(join(process.env.LINEA_CONFIG_DIR!, "queue.json"), "utf8")) as { volume: number }).volume;
  const detail = () => evaluate("document.getElementById('linea').innerText");
  const hands = async () => JSON.parse(await evaluate("JSON.stringify([...document.querySelectorAll('[data-rate]')].map((b) => [b.dataset.rate, b.getAttribute('aria-pressed') === 'true', b.disabled]))")) as unknown[];
  const press = (button: "like" | "dislike") => ctlOk("click", `[data-rate=${button}]`);
  /** `lineasong02` heard at 40 on its own screen, with `lineasong01` after it and nothing else, both rated by nobody. */
  const heardAt40 = async () => {
    ytmusic.ratings.delete("lineasong01"); // read as it comes to play
    await ctlOk("player", "clear");
    await chooses("lineasong02", "Linea song two");
    await outOfHome();
    await ctlOk("volume", "40");
    // What the test before it left is taken back, before there is a song to go to.
    await until("its rating", async () => (await rating()) !== undefined, 15_000);
    const was = await rating();
    if (was !== "none") expect((await rate("lineasong02", was === "liked" ? "like" : "dislike")).code).toBe(0);
    await ctlOk("player", "add", "--id", "lineasong01", "--title", "Linea song one", "--channel", "Linea E2E", "--duration", "20000", "--song");
    // The file is written by a thread of its own, at the disk's pace.
    await until("heard at 40, and kept, with no rating", async () => (await rating()) === "none" && (await pageVolume()) === 40 && kept() === 40);
    await until("the two hands", async () => (await hands()).length === 2);
    await ctlOk("action", "seek", "1000"); // it is 20 s long
    expect((await state()).nowPlaying?.videoId).toBe("lineasong02");
  };
  /** It goes on for good, as loud as it was. */
  const stays = async (how: string) => {
    await until(`as loud as before, ${how}`, async () => (await pageVolume()) === 40, 2_000);
    expect([how, (await state()).player!.leavingTo]).toEqual([how, undefined]);
    await Bun.sleep(3_000);
    expect([how, (await state()).nowPlaying?.videoId, (await state()).volume, await pageVolume()]).toEqual([how, "lineasong02", 40, 40]);
    expect(await detail()).not.toContain("Linea song one");
  };

  test.if(shares)("a_song_disliked_fades_out_says_what_comes_and_gives_its_place", async () => {
    await heardAt40();
    expect(await hands()).toEqual([["like", false, false], ["dislike", false, false]]);
    await press("dislike");
    const from = Date.now();
    const heard: number[] = [];
    let said = false;
    let last = await state();
    for (; Date.now() - from < 10_000 && last.nowPlaying?.videoId === "lineasong02"; last = await state()) {
      const volume = await pageVolume();
      if (last.player!.leavingTo === undefined) continue;
      heard.push(volume);
      expect([last.volume, kept(), last.player!.rating]).toEqual([40, 40, "disliked"]);
      said ||= (await detail()).includes("Linea song one");
    }
    const ms = Date.now() - from;
    console.log(`MEASURE a song disliked gave its place in ${ms} ms, heard at ${heard.join(" ")}`);
    expect(last.nowPlaying?.videoId).toBe("lineasong01");
    expect(ms).toBeGreaterThanOrEqual(1_900);
    expect(ms).toBeLessThan(5_000);
    expect([said, Math.min(...heard) < 30, Math.min(...heard) > 0]).toEqual([true, true, true]);
    await plays("lineasong01");
    await until("the next one, in full", async () => (await pageVolume()) === 40, 2_000);
    await until("rated by nobody", async () => Bun.deepEquals(await hands(), [["like", false, false], ["dislike", false, false]]));
    expect([(await state()).volume, kept(), ytmusic.ratings.get("lineasong02")]).toEqual([40, 40, "DISLIKE"]);
  }, 120_000);

  test.if(shares)("a_song_on_its_way_out_stays_when_the_person_takes_it_back_likes_it_or_youtube_refuses", async () => {
    await heardAt40();
    for (const [how, button, says] of [["disliked again", "dislike", "none"], ["liked", "like", "liked"]] as const) {
      await press("dislike");
      await until("fading", async () => (await pageVolume()) < 40, 1_500);
      await press(button);
      await until(`${how}: ${says}`, async () => (await rating()) === says, 1_500);
      await stays(how);
      await ctlOk("action", "seek", "1000"); // it is 20 s long
    }
    Object.assign(ytmusic.options, { rateMs: 800, rateRefused: true });
    try {
      await press("dislike");
      await until("shown at once", async () => (await rating()) === "disliked", 700);
      await until("taken back", async () => (await rating()) === "liked", 5_000);
      await stays("refused");
    } finally {
      Object.assign(ytmusic.options, { rateMs: 0, rateRefused: false });
    }
  }, 120_000);

  test.if(shares)("a_paused_song_disliked_gives_its_place_to_one_that_waits_and_a_volume_changed_meanwhile_is_the_persons", async () => {
    await heardAt40();
    await ctlOk("action", "pause");
    await until("paused", async () => (await state()).player?.status.status === "paused");
    const sounds = ytmusic.sounds().length;
    await press("dislike");
    await until("the next one", async () => (await state()).nowPlaying?.videoId === "lineasong01");
    await until("waiting", async () => (await state()).player?.status.status === "paused");
    await Bun.sleep(1_000);
    expect([ytmusic.sounds().length, await pageVolume(), (await state()).volume, kept()]).toEqual([sounds, 40, 40, 40]);

    await heardAt40();
    await press("dislike");
    await until("fading", async () => (await pageVolume()) < 40, 1_500);
    await ctlOk("volume", "70");
    await plays("lineasong01");
    await until("at the person's", async () => (await pageVolume()) === 70, 2_000);
    expect((await state()).volume).toBe(70);
    await until("kept", async () => kept() === 70);
  }, 120_000);

  test.if(shares)("the_two_hands_are_in_every_form_wait_under_an_ad_and_are_of_lineas_songs_alone", async () => {
    await heardAt40();
    /** Where the last one's ink ends, from the end of the progress (the tall forms) or before the speaker (the bar). */
    const at = async () =>
      JSON.parse(
        await evaluate(`(() => {
          const box = (one) => document.querySelector(one).getBoundingClientRect();
          const [hand, track, speaker, title] = [box('[data-rate=dislike] g'), box('.progress__track'), box('[data-volume] svg'), box('[data-rate=like] g')];
          return JSON.stringify({ fromTrack: Math.round(track.right - hand.right), before: hand.right < speaker.left && title.left > 0 });
        })()`),
      ) as { fromTrack: number; before: boolean };
    for (const [button, form] of [["oneColumn", "column"], ["twoColumns", "wide"]] as const) {
      await ctlOk("click", `[data-action=${button}]`);
      await until(form, async () => (await surface()) === form && Math.abs((await at()).fromTrack) <= 2);
    }
    await ctlOk("click", "[data-action=dock]");
    await until("the bar", async () => (await surface()) === "bar" && (await hands()).length === 2 && (await at()).before);
    await ctlOk("action", "seek", "1000"); // it is 20 s long
    // Pressed there too: the bar says where it goes, and a second press keeps the song.
    await press("dislike");
    await until("said in the bar", async () => (await detail()).includes("Linea song one"), 1_500);
    await press("dislike");
    await stays("in the bar");
    await ctlOk("click", "[data-action=expand]");
    await until("a tall form", async () => (await surface()) !== "bar");
    // An ad: they stay, and wait.
    await ctlOk("player", "choose", "--id", "lineaadbef1", "--title", "Linea ad before", "--channel", "Linea E2E", "--duration", "20000");
    await until("an ad", async () => (await state()).player?.ad === true);
    await until("locked", async () => Bun.deepEquals(await hands(), [["like", false, true], ["dislike", false, true]]), 3_000);
    await press("dislike");
    await Bun.sleep(500);
    expect([(await state()).player!.ad, (await state()).player!.leavingTo, await hands()]).toEqual([true, undefined, [["like", false, true], ["dislike", false, true]]]);
    await until("the song", async () => (await state()).player?.ad === false);
    await until("free", async () => Bun.deepEquals(await hands(), [["like", false, false], ["dislike", false, false]]));
    // Another player's song has none.
    await ctlOk("player", "leave");
    await ctlOk("fake", "--title", "Linea player one", "--artist", "Linea E2E", "--duration", "20000", "--position", "1000");
    try {
      await until("another player's", async () => (await state()).nowPlaying?.title === "Linea player one" && (await surface()) !== "home");
      expect(await hands()).toEqual([]);
    } finally {
      await ctlOk("fake", "--clear");
    }
  }, 120_000);

  test("on_no_way_between_two_forms_a_control_goes_over_another_nor_the_progress_through_a_text", async () => {
    if (shares) await heardAt40();
    else {
      await ctlOk("player", "clear");
      await chooses("lineasong02", "Linea song two");
      await outOfHome();
    }
    await ctlOk("action", "pause"); // it is 20 s long
    await until("paused", async () => (await state()).player?.status.status === "paused");
    await preferMotion(evaluate, "full");
    const still = async () => (await evaluate("String(document.querySelector('[data-form-moving]') === null)")) === "true";
    const go = async (action: string, there: () => Promise<boolean>) => {
      await ctlOk("click", `[data-action=${action}]`);
      await until(`the way by ${action}`, async () => (await there()) && (await still()));
    };
    const at = (form: string) => async () => (await surface()) === form;
    await go("oneColumn", at("column"));
    const crossed: [string, Crossings["met"]][] = [];
    type Way = readonly [name: string, action: string, there: () => Promise<boolean>];
    const looksAt = async (ways: readonly Way[]) => {
      for (const [name, action, there] of ways) {
        await evaluate(NOTE_CROSSINGS);
        await go(action, there);
        const { frames, seen, met, gone, faded } = JSON.parse(await evaluate(CROSSINGS)) as Crossings;
        if (name === "") continue;
        console.log(`MEASURE crossings ${name} ${process.platform}: ${frames} frames, ${JSON.stringify(met)}, seen in ${JSON.stringify(seen)}`);
        // A way that was not looked at proves nothing.
        const missed = ["previous", "playPause", "next", "speaker", "progress", ...(name.includes("clip") ? ["lyricsOnVideo", "musicOrVideo"] : []), ...(shares ? ["like"] : [])].filter((piece) => !seen[piece]);
        expect([name, frames > 10, missed]).toEqual([name, true, []]);
        // Music | Video, which neither Home nor the bar has, fades out and in, as the rest of its row, and is never cut.
        if (name.includes("clip") && (name.includes("Home") || name.includes("bar"))) expect([name, faded]).toEqual([name, ["musicOrVideo"]]);
        // From Home it is another one: Home draws its own bar. And only the clip in one column has the lyrics' button.
        const stays = action === "backToSong" ? [] : ["speaker", ...(action === "lyricsOnVideo" ? ["lyricsOnVideo"] : [])];
        expect([name, gone.filter((piece) => stays.includes(piece))]).toEqual([name, []]);
        if (Object.keys(met).length > 0) crossed.push([name, met]);
      }
    };
    await looksAt([
      ["one column to two", "twoColumns", at("wide")],
      ["two to one", "oneColumn", at("column")],
      ["one to Home", "home", atHome],
      ["Home to one", "backToSong", leftHome],
      ["one to the bar", "dock", at("bar")],
      ["the bar to one", "expand", at("column")],
      ["", "twoColumns", at("wide")],
      ["two to Home", "home", atHome],
      ["Home to two", "backToSong", leftHome],
      ["two to the bar", "dock", at("bar")],
      ["the bar to two", "expand", at("wide")],
    ]);
    // The clip in one column, with the lyrics on it and under it, whose row has one button more.
    // It has its song too, and so there is Music | Video in the top bar.
    await ctlOk("player", "clear");
    await ctlOk("player", "add", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000", "--pair", "lineasong01", "--pair-duration", "20000");
    await ctlOk("player", "play", "0");
    await until("Music | Video", async () => (await evaluate("String(document.querySelector('[data-view=video]') !== null)")) === "true");
    await ctlOk("click", "[data-view=video]");
    await plays("lineaplay01");
    await ctlOk("action", "pause");
    await until("the clip, paused", async () => (await state()).player?.status.status === "paused" && (await still()));
    const [on, under] = [at("immersive"), at("clipColumn")];
    if (!(await on())) await go("oneColumn", async () => (await on()) || (await under()));
    if (await under()) await go("lyricsOnVideo", on);
    const waysOf = (form: string, there: () => Promise<boolean>): Way[] => [
      [`${form} to the bar`, "dock", at("bar")],
      [`the bar to ${form}`, "expand", there],
      [`${form} to two`, "twoColumns", at("youtube")],
      [`two to ${form}`, "oneColumn", there],
      [`${form} to Home`, "home", atHome],
      [`Home to ${form}`, "backToSong", there],
    ];
    await looksAt([...waysOf("the clip", on), ["the lyrics off the clip", "lyricsOnVideo", under], ...waysOf("the clip over the lyrics", under), ["the lyrics on the clip", "lyricsOnVideo", on]]);
    expect(crossed).toEqual([]);
    await go("home", atHome); // where the next ones begin
    await preferMotion(evaluate, null);
  }, 120_000);

  test.if(shares)("a_change_that_fails_is_taken_back_and_one_under_way_stays_with_its_song", async () => {
    ytmusic.ratings.clear();
    ytmusic.ratings.set("lineasong01", "LIKE").set("lineasong02", "DISLIKE");
    await ctlOk("player", "clear"); // with nothing after it, a song disliked does not leave
    await chooses("lineasong01", "Linea song one");
    await until("liked before", async () => (await rating()) === "liked");
    Object.assign(ytmusic.options, { rateMs: 2_000, rateRefused: true });
    try {
      const refused = rate("lineasong01", "dislike");
      await until("shown at once", async () => (await rating()) === "disliked", 1_500);
      expect(await refused).toEqual({ code: 1, output: { error: "failed" } });
      expect([await rating(), ytmusic.ratings.get("lineasong01")]).toEqual(["liked", "LIKE"]);
      ytmusic.options.rateRefused = false;
      const undone = rate("lineasong01", "like");
      await until("shown at once", async () => (await rating()) === "none", 1_500);
      await chooses("lineasong02", "Linea song two");
      expect((await undone).code).toBe(0);
      await until("the other song's own", async () => (await rating()) === "disliked");
      expect([...ytmusic.ratings]).toEqual([["lineasong02", "DISLIKE"]]);
    } finally {
      Object.assign(ytmusic.options, { rateMs: 0, rateRefused: false });
    }
    await ctlOk("player", "autoplay", "on");
    // Of a song whose rating nobody said there is none to change.
    const calls = ytmusic.calls().length;
    expect(await rate("lineanobody", "like")).toEqual({ code: 1, output: { error: "unknown" } });
    expect(ytmusic.calls().slice(calls).filter((call) => call.endpoint === "like")).toEqual([]);
    if ((await surface()) !== "home") await ctlOk("click", "[data-action=home]");
    await until("Home", async () => (await surface()) === "home" && (await titles()).length >= 2);
  }, 120_000);

  test.if(shares)("signed_out_the_music_stops_and_the_home_is_nobodys", async () => {
    const kept = () => readFileSync(join(process.env.LINEA_CACHE_DIR!, "home.json"), "utf8");
    await until("the person's Home on the disk", async () => kept().includes("Ouça de novo"));
    await ctlOk("click", "[data-action=account]");
    await ctlOk("click", "[data-action=signOut]");
    await until("silence", async () => ytmusic.sounds().every((sound) => sound.toMs !== null) && (await state()).player?.status.status === "paused");
    await until("signed out", async () => log().includes("signed out of YouTube Music"));
    const calls = ytmusic.calls().length; // the page before may have asked until it closed
    const ms = await until("a Home of nobody's", async () => (await titles()).includes("Músicas para começar"));
    expect(await evaluate("document.querySelector('[data-account]')?.dataset.account ?? ''")).toBe("out");
    console.log(`MEASURE signed out, a Home of nobody's ${ms} ms later`);
    expect(await titles()).not.toContain("Ouça de novo");
    expect(kept()).not.toContain("Ouça de novo");
    // The song waits where it was, and plays with no account.
    const sounds = ytmusic.sounds().length;
    await ctlOk("action", "play");
    await until("it plays again", async () => ytmusic.sounds().length > sounds);
    expect([await rating(), (await state()).player!.rates, await hands()]).toEqual([undefined, false, []]);
    expect(await rate((await state()).nowPlaying!.videoId!, "like")).toEqual({ code: 1, output: { error: "unknown" } });
    // Shelves are asked for near the end, and with no account.
    await evaluate("(() => { const home = document.querySelector('[data-home]'); home?.scrollTo(0, home.scrollHeight); return ''; })()");
    await until("asked for something", async () => ytmusic.calls().length > calls);
    expect(ytmusic.calls().slice(calls).filter((call) => call.signedIn || call.endpoint === "get_queue")).toEqual([]);
    signedInLog();
  }, 120_000);

  // Where nothing is shared there is no account to leave, but the system's own calls are the same.
  test.if(!shares)("signing_out_with_nothing_kept_answers", async () => {
    await evaluate("(window.__TAURI_INTERNALS__.invoke('music_sign_out'), '')");
    await until("signed out", async () => log().includes("signed out of YouTube Music"));
    await until("a Home of nobody's", async () => (await titles()).length >= 2);
  }, 120_000);

  const invokes = (command: string, args = "{}") => evaluate(`(window.__TAURI_INTERNALS__.invoke('${command}', ${args}), '')`);
  /** What a list opened from Home came to, in the page. */
  const opens = () => evaluate(`(window.__opened = "on its way", window.__TAURI_INTERNALS__.invoke('music_open', ${album}).then((player) => (window.__opened = player === null ? "not wanted" : "opened"), (error) => (window.__opened = error)), '')`);
  const said = (what: string) => log().split(what).length - 1;
  const album = JSON.stringify({ item: { opens: { type: "collection", id: "OLAK5uy_lineaalbum" }, title: "Linea album", detail: "", thumbnailUrl: null } });
  /** Nobody plays, and there is no page. */
  async function nobody() {
    await ctlOk("player", "clear");
    await ctlOk("player", "leave");
    if ((await run(["player", "page", "1"], { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) })).code === 0) await ctlOk("player", "crash");
    await until("no page", async () => (await run(["player", "page", "1"], { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) })).code !== 0);
  }

  test("signed_out_twice_in_a_row_both_are_done", async () => {
    if ((await surface()) !== "home") await ctlOk("click", "[data-action=home]");
    const [LEFT, STAYED] = ["signed out of YouTube Music", "what YouTube Music keeps did not go"];
    const [left, stayed] = [said(LEFT), said(STAYED)];
    await evaluate("(['', '', ''].forEach(() => window.__TAURI_INTERNALS__.invoke('music_sign_out')), '')");
    await until("all of them", async () => said(LEFT) + said(STAYED) >= left + stayed + 3);
    expect(said(STAYED)).toBe(stayed);
    await until("a Home of nobody's", async () => (await titles()).length >= 2);
  }, 120_000);

  test("signed_out_the_accounts_cover_is_not_left_behind_the_empty_home", async () => {
    await nobody();
    await evaluate("(document.querySelector('[data-action=home]')?.click(), '')");
    const covers = async () => Number(await evaluate("String(document.querySelectorAll('[data-home-backdrop] .backdrop__art').length)"));
    await until("a cover behind", async () => (await surface()) === "home" && (await covers()) > 0);
    ytmusic.options.documentMs = 8_000; // the next Home takes a while
    try {
      await invokes("music_sign_out");
      await until("an empty Home", async () => (await titles()).length === 0, 5_000);
      await until("nothing behind it", async () => (await covers()) === 0, 2_000);
      expect(await titles()).toEqual([]);
    } finally {
      ytmusic.options.documentMs = 0;
    }
    await until("the next Home", async () => (await titles()).length >= 2 && (await covers()) > 0);
  }, 120_000);

  test("while_the_first_home_does_not_come_a_search_answers_and_a_song_plays_and_it_says_so_in_time", async () => {
    await nobody();
    await evaluate("(document.querySelector('[data-action=home]')?.click(), '')");
    Object.assign(ytmusic.options, { drawsAtMs: 600_000, homeMs: Array(100).fill(600_000) });
    const [openings, failed] = [ytmusic.openings(), said("no Home came")];
    try {
      await invokes("music_sign_out"); // a new page, with nothing kept
      await until("the page", async () => ytmusic.openings() > openings);
      const askedAt = Date.now();
      await evaluate(`(() => { const field = document.querySelector('[data-home-search]'); field.value = "linea player one"; field.dispatchEvent(new Event('input', { bubbles: true })); return ''; })()`);
      await ctlOk("click", "[data-action=homeSearch]");
      const search = await until("the result", async () => (await evaluate("String(document.querySelectorAll('[data-home-found] [data-result-index]').length)")) === "1", 5_000);
      await ctlOk("click", "[data-home-found] [data-action=resultPlay]");
      await plays("lineaplay01");
      const song = Date.now() - askedAt;
      expect([await titles(), said("no Home came")]).toEqual([[], failed]);
      await until("the Home says so", async () => said("no Home came") > failed, 30_000);
      // By the app's own clock, from the page that is ready: how long it takes to open is the machine's.
      const lastAt = (what: string) => Date.parse(log().split("\n").filter((line) => line.includes(what)).at(-1)!.match(/\d{4}-\d\d-\d\dT[\d:.]+Z/)![0]);
      const told = lastAt("no Home came") - lastAt("the YouTube Music page is ready");
      console.log(`MEASURE with no Home: a search answers in ${search} ms, its song plays ${song} ms after the page opened, and the Home says so ${told} ms after the page is ready`);
      expect(told).toBeGreaterThan(9_000);
      expect(told).toBeLessThan(11_500);
      expect((await state()).player?.status.status).toBe("playing");
    } finally {
      Object.assign(ytmusic.options, { drawsAtMs: 200, homeMs: [] });
    }
    await ctlOk("click", "[data-action=home]");
    await invokes("music_sign_out");
    await until("the shelves", async () => (await titles()).length >= 2);
  }, 120_000);

  test("a_page_whose_document_is_slow_to_come_is_waited_for", async () => {
    await nobody();
    ytmusic.options.documentMs = 15_000; // 26 s was the slowest opening measured
    try {
      const openings = ytmusic.openings();
      await opens();
      const ms = await until("the album", async () => (await state()).player?.status.status === "playing", 40_000);
      console.log(`MEASURE an album opened with a page whose document takes 15 s plays ${ms} ms later`);
      expect(ytmusic.openings()).toBe(openings + 1);
      expect(await evaluate("window.__opened")).toBe("opened");
    } finally {
      ytmusic.options.documentMs = 0;
    }
  }, 120_000);

  test("the_window_closed_while_a_list_is_read_stays_closed_and_nothing_plays", async () => {
    await ctlOk("player", "clear");
    await ctlOk("player", "leave");
    const visible = async () => ((await ctlOk("window")) as { visible: boolean }).visible;
    ytmusic.options.listMs = 3_000;
    try {
      // With nothing playing, as it is when Linea is opened: hiding has nothing to stop.
      for (const close of [["window", "--hide"], ["player", "leave"]]) {
        const [lists, sounds] = [ytmusic.calls().filter((call) => call.endpoint === "next").length, ytmusic.sounds().length];
        await opens();
        await until("the list is asked for", async () => ytmusic.calls().filter((call) => call.endpoint === "next").length > lists);
        await ctlOk(...close);
        await Bun.sleep(5_000);
        expect([close[0], await visible(), ytmusic.sounds().length - sounds, (await state()).player?.shown]).toEqual([close[0], close[0] === "player", 0, false]);
        expect(await evaluate("window.__opened")).toBe("not wanted");
        await ctlOk("window", "--show");
        await until("the window", visible);
      }
      // Another song asked for meanwhile plays on.
      const lists = ytmusic.calls().filter((call) => call.endpoint === "next").length;
      await opens();
      await until("the list is asked for", async () => ytmusic.calls().filter((call) => call.endpoint === "next").length > lists);
      await ctlOk("player", "add", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000");
      await ctlOk("player", "play", "0");
      await until("the list is there", async () => (await evaluate("window.__opened")) !== "on its way");
      const { queue, current } = (await state()).player!; // the similar songs may be there already, after it
      expect([await evaluate("window.__opened"), current, queue[0]?.videoId]).toEqual(["not wanted", 0, "lineaplay01"]);
    } finally {
      ytmusic.options.listMs = 0;
    }
  }, 120_000);

  test("the_shelves_go_on_when_the_page_that_gave_them_is_gone", async () => {
    await nobody();
    await evaluate("(document.querySelector('[data-action=home]')?.click(), '')");
    ytmusic.options.noMore = true;
    try {
      await invokes("music_sign_out"); // a new Home, whose next part does not come
      await until("the first shelves", async () => (await surface()) === "home" && (await titles()).length === 2);
      await until("more is asked for, in vain", async () => said("no more of the Home came") > 0);
    } finally {
      ytmusic.options.noMore = false;
    }
    const first = await titles();
    await nobody();
    const failed = said("no more of the Home came");
    await until("the last shelves", async () => {
      await evaluate("(() => { const home = document.querySelector('[data-home]'); home?.scrollTo(0, home.scrollHeight); return ''; })()");
      return (await titles()).includes("Para relaxar");
    }, 30_000);
    expect(said("no more of the Home came") - failed).toBeLessThanOrEqual(1);
    expect((await titles()).slice(0, 2)).toEqual(first); // what was there is where it was, once
    expect(new Set(await titles()).size).toBe((await titles()).length);
  }, 120_000);

  // YouTube's question of consent, which who has no account is asked in the European Union before any page comes.

  const asked = async () => {
    const words = await evaluate("document.querySelector('[data-home=failed]')?.innerText ?? ''");
    return [STRINGS.en, STRINGS["pt-BR"]].some((strings) => words.includes(strings.consentAsked));
  };
  /** Nobody is in, nothing plays, and what was answered before went with what the sites kept: Home waits for the answer. */
  async function untilAsked() {
    await nobody();
    const left = said("signed out of YouTube Music");
    ytmusic.options.needsConsent = true;
    await invokes("music_sign_out");
    await until("signed out", async () => said("signed out of YouTube Music") > left);
    await evaluate("(document.querySelector('[data-action=home]')?.click(), '')");
    await until("Home says so", asked);
  }
  /** The question is in the sheet, in its place, over any screen. */
  async function questionOpens() {
    await until("the question", async () => (await signIn()) === "open");
    await until("in its place", async () => (await sheet()).at.x > 0 && (await sheet()).at.height >= 419, 10_000);
    expect([(await sheet()).value.includes("Antes de continuar"), await says("consentTitle")]).toEqual([true, true]);
  }
  const answers = (answer: "yes" | "no") => ctlOk("player", "sheet", `(document.querySelector('form').requestSubmit(document.querySelector('button[value=${answer}]')), '')`);
  const choosesAsked = () => ctlOk("player", "choose", "--id", "lineasong01", "--title", "Linea song one", "--channel", "Linea E2E", "--duration", "20000", "--song");
  const heldBy = async () => (await state()).player?.status.reason;
  const closes = () => until("closed", async () => (await signIn()) === "closed");

  test("the_question_of_consent_waits_at_home_until_the_person_presses_and_closed_it_can_be_come_back_to", async () => {
    const before = ytmusic.answered().length;
    await untilAsked();
    // It is theirs to answer: Home does not go on trying, and no sheet comes by itself.
    const openings = ytmusic.openings();
    await Bun.sleep(6_000);
    expect([await signIn(), ytmusic.openings()]).toEqual(["closed", openings]);
    shoot("home-consent");
    await ctlOk("click", "[data-action=retryHome]");
    await questionOpens();
    shoot("sheet-consent-home");
    await ctlOk("click", "[data-action=signInCancel]");
    await closes();
    await until("Home says so again", asked);
    await ctlOk("click", "[data-action=retryHome]");
    await questionOpens();
    expect(ytmusic.answered()).toHaveLength(before); // nobody answers for them
    if (shares) {
      await answers("no");
      await closes();
      await until("the shelves", async () => (await titles()).length >= 2);
      expect(ytmusic.answered().slice(before)).toEqual(["no"]);
    } else {
      await ctlOk("click", "[data-action=signInCancel]");
      await closes();
    }
    expect(log()).toContain("YouTube asks for the person's consent first");
  }, 120_000);

  test("a_companys_account_from_the_question_is_told_so_too_and_leads_back_to_the_question", async () => {
    const before = ytmusic.answered().length;
    await untilAsked();
    await ctlOk("click", "[data-action=retryHome]");
    await questionOpens();
    await goes("/signin/away");
    await until("told so", async () => (await signIn()) === "company", 10_000);
    expect(await says("companyAccount")).toBe(true);
    await until("nothing of Google's over it", noSheet, 5_000);
    await ctlOk("click", "[data-action=signInRetry]");
    await questionOpens();
    await ctlOk("click", "[data-action=signInCancel]");
    await closes();
    expect(ytmusic.answered()).toHaveLength(before);
  }, 120_000);

  test("a_song_chosen_brings_the_question_and_closed_the_song_says_how_to_come_back_to_it", async () => {
    await untilAsked();
    const [before, sounds] = [ytmusic.answered().length, ytmusic.sounds().length];
    await choosesAsked();
    await questionOpens();
    expect([await heldBy(), await surface() === "home"]).toEqual(["ytmusic-consent", false]);
    expect(log()).toContain('reason="ytmusic-consent"');
    shoot("sheet-consent-song");
    await ctlOk("click", "[data-action=signInCancel]");
    await closes();
    await Bun.sleep(1_500);
    expect([await signIn(), await heldBy(), ytmusic.sounds().length]).toEqual(["closed", "ytmusic-consent", sounds]);
    shoot("song-consent");
    await ctlOk("click", "[data-action=retryPlayer]");
    await questionOpens();
    if (!shares) {
      await ctlOk("click", "[data-action=signInCancel]");
      return void (await closes());
    }
    await answers("yes");
    await closes();
    await plays("lineasong01"); // with nothing else pressed
    expect(ytmusic.answered().slice(before)).toEqual(["yes"]);
  }, 120_000);

  test.if(shares)("from_the_bar_the_window_makes_room_for_the_question_and_is_the_bar_again", async () => {
    /** The window's size once the bar is at rest in it: on the way there the window is bigger than what it shows. */
    const bar = async (what: string) => {
      const sized = async () => (({ width, height }) => `${width}x${height}`)((await ctlOk("window")) as { width: number; height: number });
      let now = "";
      await until(what, async () => (await surface()) === "bar" && (await evaluate("String(document.querySelector('[data-form-moving]') === null)")) === "true" && (now = await sized()).endsWith("x70"), 10_000).catch(async (error) => {
        throw new Error(`${error.message}; the window has ${await sized()}`);
      });
      return now;
    };
    await plays("lineasong01");
    await ctlOk("click", "[data-action=dock]");
    const before = await bar("the bar");
    // The page goes with what was answered, and the song is asked for again there.
    const left = said("signed out of YouTube Music");
    await invokes("music_sign_out");
    await until("signed out", async () => said("signed out of YouTube Music") > left);
    await ctlOk("action", "play");
    await questionOpens();
    expect(await surface()).toBe("home");
    await answers("yes");
    await closes();
    await plays("lineasong01");
    expect(await bar("the bar again")).toBe(before);
    await ctlOk("click", "[data-action=expand]");
    await until("a tall form", async () => (await surface()) !== "bar");
  }, 120_000);

  test("from_the_mini_player_the_window_makes_room_for_the_question_and_is_the_mini_player_again", async () => {
    const mini = (what: string) =>
      until(what, async () => {
        const { width, height } = (await ctlOk("window")) as { width: number; height: number };
        return (await surface()) === "nolyrics" && `${width}x${height}` === "320x488";
      }, 15_000);
    // The song is asked for again as the form changes, and its line says "No lyrics" until the question is back.
    const pressesAnswer = async () => {
      await until("the question's button", async () => (await evaluate("String(!!document.querySelector('[data-action=retryPlayer]'))")) === "true");
      await ctlOk("click", "[data-action=retryPlayer]");
    };
    await untilAsked();
    // With a song's square picture: by a clip's it would be one, which has a screen without lyrics too.
    const picture = `${process.env.LINEA_INNERTUBE_URL}/yt3/lineasong01=w544-h544-l90-rj`;
    await ctlOk("player", "choose", "--id", "lineasyncfx", "--title", "zzqx linea sem letra", "--channel", "Linea E2E", "--duration", "44000", "--song", "--thumbnail", picture);
    await questionOpens();
    await ctlOk("click", "[data-action=signInCancel]");
    await closes();
    // Signed out there was a silence, or not yet, as the song was chosen: after one it is on its way there by itself (`outOfHome`).
    await evaluate("(document.querySelector('[data-action=oneColumn]')?.click(), '')");
    await mini("the mini-player");
    await pressesAnswer();
    await questionOpens();
    expect(await surface()).toBe("home");
    await ctlOk("click", "[data-action=signInCancel]");
    await closes();
    await mini("the mini-player again, with no answer");
    if (shares) {
      await pressesAnswer();
      await questionOpens();
      await answers("yes");
      await closes();
      await plays("lineasyncfx");
      await mini("the mini-player again, with the song playing");
    }
  }, 120_000);

  test.if(shares)("a_list_pressed_waits_for_the_answer_and_one_that_does_not_stay_is_said", async () => {
    await untilAsked();
    ytmusic.options.consentLost = true;
    try {
      await opens();
      await questionOpens();
      await answers("yes");
      await until("it did not go through", async () => (await signIn()) === "failed");
      expect([await says("homeFailed"), await evaluate("window.__opened")]).toEqual([true, "on its way"]);
    } finally {
      ytmusic.options.consentLost = false;
    }
    await ctlOk("click", "[data-action=signInRetry]");
    await questionOpens();
    await answers("no");
    await closes();
    await until("the list", async () => (await evaluate("window.__opened")) === "opened");
    await until("its first song", async () => (await state()).player?.status.status === "playing");
    await until("the song's screen", async () => (await surface()) !== "home"); // it plays before the window is there
  }, 120_000);

  test.if(shares)("who_signs_in_instead_is_not_asked", async () => {
    await untilAsked();
    const before = ytmusic.answered().length;
    await sheetOpens();
    await ctlOk("player", "sheet", "document.querySelector('form').submit()");
    await closes();
    await until("the person's shelves", async () => (await titles()).includes("Ouça de novo"));
    await Bun.sleep(1_000);
    expect([await signIn(), ytmusic.answered().length]).toEqual(["closed", before]);
    ytmusic.options.needsConsent = false;
    signedInLog();
  }, 120_000);

  // On Windows the page's asks do not go by `fetch`: there is none of them to hold.
  test.if(process.platform !== "win32")("an_answer_from_before_the_question_that_comes_after_it_does_not_hide_it", async () => {
    ytmusic.options.needsConsent = false;
    await choosesAsked();
    await plays("lineasong01");
    await outOfHome(); // Home asks as it opens
    ytmusic.options.documentMs = 1_000;
    await evaluate("(window.__fetch = window.fetch, window.fetch = async (at, how) => { const answer = await window.__fetch(at, how); if (/music_home$/.test(String(at))) { await new Promise((goes) => setTimeout(goes, 2500)); window.__late = (window.__late ?? 0) + 1; } return answer; }, '')");
    try {
      await untilAsked();
      expect(await evaluate("String(window.__late ?? 0)")).toBe("0");
      await until("the late answer", async () => (await evaluate("String(window.__late ?? 0)")) !== "0", 10_000);
      await Bun.sleep(500);
      expect(await asked()).toBe(true);
    } finally {
      await evaluate("(window.fetch = window.__fetch, '')");
      [ytmusic.options.documentMs, ytmusic.options.needsConsent] = [0, false];
    }
  }, 120_000);

  /** Nothing said of it has the account, its shelves or an address. */
  function signedInLog() {
    for (const secret of ["fake-account", "Pessoa Inventada", "Ouça de novo", "signin?", "ServiceLogin"]) expect(log()).not.toContain(secret);
  }
});
