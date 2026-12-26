import { afterEach, beforeEach, describe, expect, mock, test } from "bun:test";

/** A cover as `artwork_data_url` answers it, about as long as a real 600 × 600 one. */
const COVER = 200_000;
let asked: string[] = [];
/** With it, a cover comes only when the test says so, by its URL. */
let held: Map<string, () => void> | null = null;
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (_: string, { url }: { url: string }) => {
    asked.push(url);
    if (held) await new Promise<void>((come) => held?.set(url, come));
    return `data:image/jpeg;base64,${"A".repeat(url.includes("thumb") ? 8_000 : COVER)}`;
  },
}));

const { artworkDataUrl, artworkFor, keptArtwork, KEPT_CHARS } = await import("./artwork");
const cover = (n: number) => `https://is1-ssl.mzstatic.com/${n}.jpg`;

test("an_evening_of_covers_is_not_kept_in_memory", async () => {
  for (let n = 0; n < 200; n++) await artworkDataUrl(cover(n));
  expect(keptArtwork()).toBeLessThanOrEqual(KEPT_CHARS);
  // The last ones are still there; the first is asked for again, from the disk.
  asked = [];
  await artworkDataUrl(cover(199));
  expect(asked).toEqual([]);
  await artworkDataUrl(cover(0));
  expect(asked).toEqual([cover(0)]);
});

test("a_cover_still_in_use_outlives_the_ones_only_passed_by", async () => {
  for (let n = 300; n < 400; n++) {
    await artworkDataUrl(cover(300));
    await artworkDataUrl(cover(n));
  }
  asked = [];
  await artworkDataUrl(cover(300));
  expect(asked).toEqual([]);
});

test("a_long_queue_opened_again_has_all_its_thumbnails", async () => {
  const thumbs = Array.from({ length: 200 }, (_, n) => `https://i.ytimg.com/thumb${n}.jpg`);
  await Promise.all(thumbs.map((url) => artworkDataUrl(url)));
  asked = [];
  await Promise.all(thumbs.map((url) => artworkDataUrl(url)));
  expect(asked).toEqual([]);
});

describe("with more pictures asked for than come at a time", () => {
  const later = () => new Promise((done) => setTimeout(done));
  const names = (from: number, count: number) => Array.from({ length: count }, (_, n) => `https://i.ytimg.com/thumb-${from + n}.jpg`);
  /** Everything held comes, and what waited for it, until nothing is left. */
  const letGo = async () => {
    while (held!.size > 0) {
      for (const [url, come] of held!) {
        held!.delete(url);
        come();
      }
      await later();
    }
  };
  beforeEach(() => {
    asked = [];
    held = new Map();
  });
  afterEach(async () => {
    await letGo();
    held = null;
  });

  test("the_song_that_plays_waits_for_none_of_them", async () => {
    const list = names(1000, 24);
    for (const url of list) artworkFor(url, () => {});
    await later();
    expect(asked).toEqual(list.slice(0, 6));
    let mine: string | null = null;
    artworkFor(cover(1000), (dataUrl) => (mine = dataUrl), true);
    // One of the list's own, still in line, becomes the song that plays.
    artworkFor(list[20], () => {}, true);
    await later();
    expect(asked.slice(6)).toEqual([cover(1000), list[20]]);
    held!.get(cover(1000))!();
    held!.delete(cover(1000));
    await later();
    expect(mine).not.toBeNull();
    // The two above the limit give their place to nobody: the list goes on six at a time.
    expect(asked).toHaveLength(8);
    await letGo();
    expect([...asked].sort()).toEqual([...list, cover(1000)].sort());
  });

  test("a_list_that_was_left_is_not_downloaded_and_comes_when_it_is_back", async () => {
    const list = names(2000, 20);
    const landed: string[] = [];
    const leaves = list.map((url) => artworkFor(url, () => landed.push(url)));
    // Somebody else wants one of them too.
    artworkFor(list[10], () => landed.push("also"));
    for (const leave of leaves) leave();
    // Back at once, and gone again.
    artworkFor(list[11], () => landed.push("back"))();
    // And back to stay.
    artworkFor(list[12], () => landed.push("stays"));
    await later();
    await letGo();
    expect(asked).toEqual([...list.slice(0, 6), list[10], list[12]]);
    expect(landed).toEqual(["also", "stays"]);
    artworkFor(list[15], () => landed.push(list[15]));
    await later();
    await letGo();
    expect(landed).toEqual(["also", "stays", list[15]]);
  });
});
