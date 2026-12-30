// What Linea's script leaves to be seen, and what only a real page does with its scroll, in a real browser with no window: the fake YouTube Music, whose player sits under
// an ancestor with a `transform`, and Linea's script in it. A DOM made by hand cannot tell (fake-dom.ts); the
// three webviews are the app's own e2e. Linux only, where Chrome is (the CI's machines have it): nothing is
// started on a person's Mac.
import { afterAll, beforeAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { launchChrome, OPENS_MS, type Browser } from "./cdp";
import { startYtmusicFake, type YtmusicFake } from "./ytmusic-fake";
import { PAGE_JS, type Answer, type Snapshot } from "./ytmusic-page";

const HAS_CHROME = process.platform === "linux" && Bun.which(process.env.CHROME ?? "google-chrome") !== null;
const WIDTH = 640;
setDefaultTimeout(30_000); // the browser's own limits say what went wrong (`until`, cdp.ts)

/** What is on top at a grid of points over the whole window, each once. */
const ON_TOP = `(() => {
  const names = new Set();
  for (let x = 5; x < innerWidth; x += innerWidth / 12) for (let y = 5; y < innerHeight; y += innerHeight / 12) {
    const el = document.elementFromPoint(x, y);
    names.add(el ? el.tagName.toLowerCase() + (el.className ? "." + el.className : "") : "nothing");
  }
  return [...names].sort();
})()`;
/** Everything that is drawn: visible, with a size, in the window or not. */
const DRAWN = `[...document.body.querySelectorAll("*")].filter((el) => getComputedStyle(el).visibility === "visible" && el.getBoundingClientRect().width > 0).map((el) => el.className || el.tagName.toLowerCase()).sort()`;

describe.skipIf(!HAS_CHROME)("only the video, in a real browser", () => {
  let fake: YtmusicFake;
  let browser: Browser;
  let before: string[];
  const linea = <T>(call: string) => browser.evaluate<T>(`window.__linea.${call}`, true);
  const until = async (what: string, passes: (snapshot: Snapshot) => boolean) => {
    for (let waited = 0; waited < 10_000; waited += 100) {
      const snapshot = await linea<Snapshot>("snapshot()");
      if (snapshot && passes(snapshot)) return snapshot;
      await Bun.sleep(100);
    }
    throw new Error(`${what}: ${JSON.stringify(await linea("snapshot()"))}`);
  };
  const loads = (id: string, loadId: number) => linea(`load(${JSON.stringify(id)}, true, 0, ${loadId})`);

  beforeAll(async () => {
    fake = startYtmusicFake(0);
    browser = await launchChrome(fake.url, { headless: true, size: [WIDTH, 480], script: `window.__LINEA_ORIGIN = ${JSON.stringify(fake.url)};${PAGE_JS}` });
    for (let tries = 0; tries < 50 && !(await linea<Snapshot>("snapshot()"))?.ready; tries += 1) await Bun.sleep(100);
  }, OPENS_MS + 30_000);
  afterAll(async () => {
    await browser?.close();
    fake?.stop();
  });

  test("before_it_the_page_is_there_and_after_it_only_the_video_fills_the_window", async () => {
    before = (await browser.evaluate<string[]>(DRAWN))!;
    expect(before).toContain("chrome");
    await loads("lineaplay01", 1);
    await linea("only(true, [10, 10, 10, 10], true)");
    await until("a frame", (s) => s.song?.frame === true);
    expect(await browser.evaluate<string[]>(DRAWN)).toEqual(["html5-video-container", "video"]);
    // Down to the corners, whatever the ancestor's transform.
    expect(await browser.evaluate(`(({ x, y, width, height }) => [x, y, width - innerWidth, height - innerHeight])(document.querySelector("video").getBoundingClientRect())`)).toEqual([0, 0, 0, 0]);
    expect(await browser.evaluate<string[]>(ON_TOP)).toEqual(["video"]);
    expect(await browser.evaluate(`getComputedStyle(document.getElementById("movie_player")).clipPath`)).toBe("inset(0px round 10px)");
    expect(await browser.evaluate(`[document.documentElement, document.body, document.getElementById("movie_player")].map((el) => getComputedStyle(el).backgroundColor)`)).toEqual(Array(3).fill("rgba(0, 0, 0, 0)"));
  });

  test("it_stays_so_when_the_page_goes_home_and_moves_its_player", async () => {
    const parent = `document.querySelector("ytmusic-player").parentElement.className`;
    const from = await browser.evaluate(parent);
    await linea("home(true)");
    expect(await browser.evaluate(parent)).not.toBe(from);
    expect(await browser.evaluate<string[]>(ON_TOP)).toEqual(["video"]);
    expect((await linea<Snapshot>("snapshot()"))!.only).toBe(true);
  });

  test("a_clip_is_whole_in_whatever_mode_the_page_is_and_whatever_hides_its_place", async () => {
    const box = `(({ width, height }) => [width - innerWidth, height - innerHeight])(document.querySelector("video").getBoundingClientRect())`;
    for (const [mode, hide] of [["ATV_PREFERRED", ""], ["OMV_PREFERRED", ""], ["ATV_PREFERRED", "ytmusic-app, ytmusic-player { display: none } #song-video { content-visibility: hidden }"]]) {
      await browser.evaluate(`(document.querySelector("ytmusic-player").setAttribute("playback-mode", "${mode}"), document.head.append(Object.assign(document.createElement("style"), { id: "hides", textContent: ${JSON.stringify(hide)} })))`);
      expect(await browser.evaluate(box)).toEqual([0, 0]);
      expect(await browser.evaluate<string[]>(ON_TOP)).toEqual(["video"]);
      expect((await linea<Snapshot>("snapshot()"))!.only).toBe(true);
      await browser.evaluate(`document.getElementById("hides").remove()`);
    }
    // One that is not drawn is not told as there: Linea's cover shows, never an empty place.
    await browser.evaluate(`document.getElementById("movie_player").style.setProperty("display", "none", "important")`);
    expect((await linea<Snapshot>("snapshot()"))!.only).toBe(false);
    await browser.evaluate(`document.getElementById("movie_player").style.removeProperty("display")`);
    expect((await linea<Snapshot>("snapshot()"))!.only).toBe(true);
  });

  test("the_next_song_is_not_seen_until_its_first_frame", async () => {
    const opacity = `getComputedStyle(document.getElementById("movie_player")).opacity`;
    expect(await browser.evaluate(opacity)).toBe("1");
    await loads("lineaplay02", 2);
    expect(await browser.evaluate(opacity)).toBe("0.001");
    await until("a frame", (s) => s.song?.loadId === 2 && s.song.frame);
    expect(await browser.evaluate(opacity)).toBe("1");
  });

  test("an_ad_shows_with_its_button_and_the_button_gets_the_click", async () => {
    await loads("lineaadbef1", 3);
    await until("the ad", (s) => s.song?.ad === true);
    expect(await browser.evaluate(`getComputedStyle(document.getElementById("movie_player")).opacity`)).toBe("1");
    const drawn = await browser.evaluate<string[]>(DRAWN);
    expect(drawn).toContain("ytp-ad-skip-button");
    expect(drawn).not.toContain("chrome");
    const clicked = `(() => {
      const { x, y, width, height } = document.querySelector(".ytp-ad-skip-button").getBoundingClientRect();
      const there = document.elementFromPoint(x + width / 2, y + height / 2);
      there.click();
      return there.className;
    })()`;
    expect(await browser.evaluate(clicked)).toBe("ytp-ad-skip-button");
    await until("the song", (s) => s.song?.ad === false && s.song.state === 1 && s.song.frame);
    expect(await browser.evaluate<string[]>(DRAWN)).toEqual(["html5-video-container", "video"]);
  });

  test("the_pages_own_cards_are_empty_and_keep_what_they_are_given_and_no_other_element_is_touched", async () => {
    const made = await browser.evaluate<unknown[]>(`["ytmusic-player-queue-item", "ytmusic-two-row-item-renderer", "ytmusic-player-queue"].map((name) => {
      customElements.define(name, class extends HTMLElement { connectedCallback() { this.append("built"); } });
      const one = Object.assign(document.createElement(name), { data: { of: name } });
      document.body.append(one);
      const got = [one.textContent, one.data.of, one.matches(":defined")];
      one.remove();
      return got;
    })`);
    expect(made).toEqual([["", "ytmusic-player-queue-item", true], ["", "ytmusic-two-row-item-renderer", true], ["built", "ytmusic-player-queue", true]]);
  });

  test("the_pages_own_screens_have_no_place_and_the_player_has_wherever_it_is", async () => {
    const places = `["ytmusic-browse-response", "ytmusic-carousel-shelf-renderer", "nav", "#movie_player"].map((of) => document.querySelector(of).getClientRects().length)`;
    expect(await browser.evaluate(places)).toEqual([0, 0, 1, 1]);
    await browser.evaluate(`(window.wasIn = document.querySelector("ytmusic-player").parentElement, document.querySelector("ytmusic-browse-response").append(document.querySelector("ytmusic-player")))`);
    expect(await browser.evaluate<string[]>(ON_TOP)).toEqual(["video"]);
    await browser.evaluate(`window.wasIn.append(document.querySelector("ytmusic-player"))`);
    expect(await browser.evaluate<string[]>(ON_TOP)).toEqual(["video"]);
  });

  test("the_homes_next_shelves_come_to_the_last_with_the_song_going_on", async () => {
    const answerOf = async (n: number) => {
      for (let waited = 0; waited < 10_000; waited += 100) {
        const answer = (await linea<Answer>(`answers(${n})`))!;
        if (answer.state !== "waiting") return answer;
        await Bun.sleep(100);
      }
      throw new Error("no answer");
    };
    const shelvesIn = ({ answer }: Answer) => answer.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents.length;
    await loads("lineaplay01", 4);
    await until("the song", (s) => s.song?.loadId === 4 && s.song.state === 1);
    const parts = [await answerOf((await linea<number>("home(false)"))!)];
    while (parts.at(-1)!.more) parts.push(await answerOf((await linea<number>("more()"))!));
    expect(parts.map((part) => part.state)).toEqual(["done", "done", "done"]);
    expect(parts.slice(1).map(shelvesIn)).toEqual([3, 1]);
    // The page reads what it is answered as soon as it comes, and so does Linea.
    expect((await answerOf((await linea<number>("home(true)"))!)).state).toBe("done");
    const { song, only } = (await linea<Snapshot>("snapshot()"))!;
    expect([song!.loadId, song!.state, only]).toEqual([4, 1, true]);
    expect(await browser.evaluate<string[]>(ON_TOP)).toEqual(["video"]);
    // The page puts the list's first song over it, silenced.
    expect((await answerOf((await linea<number>("open('PLlineaplaylist')"))!)).state).toBe("done");
  }, 20_000);

  test("off_the_page_is_back_as_it_was", async () => {
    await linea("only(false, [0, 0, 0, 0])");
    // Its player too: a popover that is not open would not be drawn at all.
    expect(before).toEqual(expect.arrayContaining(["html5-video-player", "video"]));
    const shelf = "ytmusic-carousel-shelf-renderer"; // more of them than before
    expect((await browser.evaluate<string[]>(DRAWN))!.filter((name) => name !== shelf)).toEqual(before.filter((name) => name !== shelf));
    expect(fake.sounds().map((s) => (s.ad ? "ad" : s.videoId))).toEqual(["lineaplay01", "lineaplay02", "ad", "lineaadbef1", "lineaplay01"]);
  });
});
