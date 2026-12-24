import { expect, mock, test } from "bun:test";

/** A cover as `artwork_data_url` answers it, about as long as a real 600 × 600 one. */
const COVER = 200_000;
let asked: string[] = [];
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (_: string, { url }: { url: string }) => {
    asked.push(url);
    return `data:image/jpeg;base64,${"A".repeat(url.includes("thumb") ? 8_000 : COVER)}`;
  },
}));

const { artworkDataUrl, keptArtwork, KEPT_CHARS } = await import("./artwork");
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
  await Promise.all(thumbs.map(artworkDataUrl));
  asked = [];
  await Promise.all(thumbs.map(artworkDataUrl));
  expect(asked).toEqual([]);
});
