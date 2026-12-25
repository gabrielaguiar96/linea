// When the page asks for a better picture (picture.js), alone: what it is asked, by the times measured on the real page.
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const { picture, bestOf } = new Function(`${readFileSync(join(import.meta.dir, "picture.js"), "utf8")}; return { picture, bestOf };`)() as {
  picture: (was: any, see: object, at: number) => any;
  bestOf: (resolution: string | null | undefined) => string | null;
};
const [SMALL, BIG, BIGGER] = [240 * 135, 750 * 422, 1228 * 691];
const [UP, AUTO] = [["tiny", "hd1080"], ["auto", "auto"]];

/** A clip loaded small, which the player fetches in 360p. `see` changes as the test says; every 250 ms it is read. */
const loaded = (over: object = {}) => {
  const see = { load: 1, px: SMALL, plays: true, ad: false, fetched: "medium" as string | undefined, best: () => "hd1080" as string | null, ...over };
  let [was, at] = [null as any, 0];
  const asks: [number, string[]][] = [];
  const run = (ms: number) => {
    for (const end = at + ms; at < end; at += 250) {
      const { range, ...next } = picture(was, see, at);
      was = next;
      if (range) asks.push([at, range]);
    }
    return asks.splice(0).map(([, range]) => range);
  };
  run(250); // as it is loaded
  return { see, run, asks };
};

test("a_page_that_grew_asks_once_and_goes_back_to_auto_as_the_player_fetches_it", () => {
  const { see, run } = loaded();
  expect(run(10_000)).toEqual([]);
  see.px = BIG;
  expect(run(1_000)).toEqual([]); // not at rest yet
  expect(run(3_000)).toEqual([UP]);
  see.fetched = "hd1080";
  expect(run(250)).toEqual([AUTO]);
  expect(run(60_000)).toEqual([]);
});

test("nothing_is_asked_while_the_border_is_dragged", () => {
  const { see, run } = loaded();
  for (let px = SMALL; px < BIGGER; px += 30_000) {
    see.px = px;
    expect(run(750)).toEqual([]);
  }
  expect(run(1_250)).toEqual([UP]);
});

test("after_a_while_it_is_auto_again_whatever_came_and_only_another_growth_asks_anew", () => {
  const { see, run, asks } = loaded();
  see.px = BIG;
  run(1_250);
  expect(run(7_750)).toEqual([]);
  expect(run(500)).toEqual([AUTO]);
  expect(run(60_000)).toEqual([]);
  see.px = BIGGER;
  expect(run(2_000)).toEqual([UP]);
  expect(asks).toEqual([]);
});

test("it_is_never_for_less_nor_for_what_is_there", () => {
  const { see, run } = loaded({ px: BIGGER, fetched: "hd1080" });
  run(1_000);
  see.px = SMALL;
  see.best = () => "medium";
  expect(run(5_000)).toEqual([]);
  see.px = BIGGER;
  see.best = () => "hd1080";
  expect(run(5_000)).toEqual([]);
  // Less by then, by the player's own choice.
  see.px = SMALL;
  run(5_000);
  [see.px, see.fetched] = [BIGGER, "medium"];
  expect(run(5_000)).toEqual([UP]);
});

test("not_with_an_ad_nor_with_the_clip_out_of_sight_but_after_them", () => {
  const { see, run } = loaded({ plays: false });
  see.px = BIG;
  expect(run(30_000)).toEqual([]);
  see.plays = true;
  expect(run(500)).toEqual([UP]);
  [see.ad, see.plays] = [true, false];
  expect(run(500)).toEqual([AUTO]);
  expect(run(10_000)).toEqual([]);
  [see.ad, see.plays] = [false, true];
  expect(run(500)).toEqual([UP]);
});

test("the_next_song_is_loaded_in_auto_at_the_size_of_then", () => {
  const { see, run } = loaded();
  see.px = BIG;
  expect(run(1_500)).toEqual([UP]);
  see.load = 2;
  expect(run(250)).toEqual([AUTO]);
  expect(run(10_000)).toEqual([]);
});

test("a_player_that_does_not_say_is_left_alone", () => {
  for (const [fetched, best] of [[undefined, "hd1080"], ["unknown", "hd1080"], ["medium", null]] as const) {
    const { see, run } = loaded({ fetched, best: () => best });
    see.px = BIG;
    expect(run(20_000)).toEqual([]);
  }
});

test("the_best_is_what_youtube_calls_the_players_own", () => {
  const of = (size: string) => bestOf(`640x360@24 / ${size}@24`);
  expect(["640x360", "1280x720", "1920x1080", "3840x2160"].map(of)).toEqual(["medium", "hd720", "hd1080", "hd2160"]);
  expect(["1920x800", "1440x1080", "1080x1920", "1920x1088"].map(of)).toEqual(["hd1080", "hd1080", "hd1080", "hd1080"]);
  expect([null, undefined, "", "0x0 ", "640x360@24"].map(bestOf)).toEqual([null, null, null, null, null]);
});
