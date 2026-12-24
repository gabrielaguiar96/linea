// The song's audio, copied on its way to the page's own media source (audio.js), over the fake page and a media source
// made by hand. What the pieces are worth is audio.rs's.
import { describe, expect, test } from "bun:test";
import { FakeEvent } from "../../../tests/media/fake-dom";
import { FakeSourceBuffer, openPage, type Heard, type Page, type Snapshot } from "../../../tests/media/ytmusic-page";

const [ONE, TWO, AFTER_AD] = ["lineaplay01", "lineaplay02", "lineaadbef1"];
const OPUS = 'audio/webm; codecs="opus"';
const MB = 1024 * 1024;
const playing = (s: Snapshot) => s.song?.state === 1 && !s.song.ad;
const bytes = (...values: number[]) => new Uint8Array(values);
const buffer = (page: Page, mime = OPUS) => new page.window.MediaSource().addSourceBuffer(mime) as FakeSourceBuffer;
const heard = (page: Page, most = 1_000, pieces = 4) => page.eval((l) => JSON.parse(JSON.stringify(l.audio(most, pieces))) as Heard);
const given = (page: Page, most?: number, pieces?: number) => heard(page, most, pieces).parts.map((part) => [part.stream, part.at, ...Buffer.from(part.bytes, "base64")]);
const on = async (id = ONE) => {
  const page = await openPage();
  page.eval((l) => l.load(id, true, 0, 1));
  await page.until("the song", playing);
  return page;
};

test("the_songs_audio_is_copied_with_what_it_came_with_and_given_once", async () => {
  const page = await on();
  const sb = buffer(page);
  sb.timestampOffset = 1.5;
  sb.appendBuffer(bytes(1, 2, 3));
  sb.appendBuffer(bytes(9, 4, 5, 9).subarray(1, 3)); // a view of more
  sb.appendBuffer(bytes(6).buffer);
  const { document, shut, parts } = heard(page);
  expect(document).toBeGreaterThan(0);
  expect(shut).toBeNull();
  expect(parts[0]).toEqual({ stream: 1, id: ONE, mime: OPUS, at: 0, offsetMs: 1500, mode: "segments", restart: false, nowId: ONE, nowAd: false, bytes: "AQID" });
  expect(parts.map(({ at, bytes }) => [at, bytes])).toEqual([[0, "AQID"], [3, "BAU="], [5, "Bg=="]]);
  expect(heard(page).parts).toEqual([]);
});

test("no_more_is_given_than_was_asked_for_and_the_rest_waits", async () => {
  const page = await on();
  const sb = buffer(page);
  sb.abort(); // told of with what comes next, once
  sb.appendBuffer(bytes(1, 2, 3, 4, 5));
  for (const n of [6, 7, 8]) sb.appendBuffer(bytes(n));
  const first = heard(page, 3).parts;
  expect(first.map(({ at, bytes, restart }) => [at, bytes, restart])).toEqual([[0, "AQID", true]]);
  expect(heard(page, 100, 2).parts.map(({ at, restart }) => [at, restart])).toEqual([[3, false], [5, false]]);
  expect(given(page)).toEqual([[1, 6, 7], [1, 7, 8]]);
});

test("the_pages_own_call_is_as_it_was_whatever_happens_here", async () => {
  const page = await on();
  const sb = buffer(page);
  const data = bytes(1);
  expect((sb as any).appendBuffer(data, "more")).toBe("the browser's");
  expect(sb.given).toEqual([[data, "more"]]);
  expect(sb.given[0][0]).toBe(data);
  // Refused by the browser: its own error comes out, and nothing was copied.
  const refuses = new DOMException("full", "QuotaExceededError");
  sb.refuses = refuses;
  expect(() => sb.appendBuffer(bytes(2))).toThrow(refuses);
  sb.refuses = null;
  expect(given(page)).toEqual([[1, 0, 1]]);
  // The page's player breaks under the copy: the page never knows, and the stream ends rather than have a hole.
  page.player.getVideoData = () => {
    throw new Error("changed");
  };
  expect(sb.appendBuffer(bytes(3))).toBe("the browser's");
  expect(buffer(page)).toBeInstanceOf(FakeSourceBuffer);
  page.player.getVideoData = () => ({ video_id: ONE });
  sb.appendBuffer(bytes(4));
  expect(page.window.__linea.audio(1_000, 4).parts).toEqual([]);
});

/** Whose a buffer is, is decided as it is made. */
describe("only_the_song_is_copied", () => {
  const cases: [string, (page: Page) => Promise<FakeSourceBuffer> | FakeSourceBuffer, boolean][] = [
    ["the song", (page) => buffer(page), true],
    ["its picture", (page) => buffer(page, 'video/webm; codecs="vp9"'), false],
    ["an ad", (page) => (page.player.classList.add("ad-showing"), buffer(page)), false],
    ["an ad that ended meanwhile", (page) => {
      page.player.classList.add("ad-showing");
      const sb = buffer(page);
      page.player.classList.remove("ad-showing");
      return sb;
    }, false],
    ["another song of the page's", (page) => {
      const { getVideoData } = page.player;
      page.player.getVideoData = () => ({ video_id: TWO });
      const sb = buffer(page);
      page.player.getVideoData = getVideoData;
      return sb;
    }, false],
    ["the one before", async (page) => {
      const sb = buffer(page);
      page.eval((l) => l.load(TWO, true, 0, 2));
      await page.until("the next one", (s) => playing(s) && s.song?.videoId === TWO);
      return sb;
    }, false],
    ["one of a song that Linea stopped", (page) => {
      const sb = buffer(page);
      page.eval((l) => l.stop());
      return sb;
    }, false],
  ];
  for (const [name, make, copied] of cases) {
    test(name, async () => {
      const page = await on();
      const sb = await make(page);
      sb.appendBuffer(bytes(7));
      expect(given(page)).toEqual(copied ? [[1, 0, 7]] : []);
    });
  }
});

test("a_buffer_used_again_says_so_with_each_piece", async () => {
  const page = await on();
  const sb = buffer(page);
  sb.appendBuffer(bytes(1));
  page.player.classList.add("ad-showing");
  sb.appendBuffer(bytes(2));
  page.player.classList.remove("ad-showing");
  page.player.getVideoData = () => ({ video_id: TWO });
  sb.appendBuffer(bytes(3));
  expect(heard(page).parts.map(({ nowId, nowAd }) => [nowId, nowAd])).toEqual([[ONE, false], [ONE, true], [TWO, false]]);
});

test("a_song_before_its_ad_has_nothing_and_after_it_its_own", async () => {
  const page = await openPage();
  page.eval((l) => l.load(AFTER_AD, true, 0, 1));
  await page.until("the ad", (s) => s.song?.ad === true);
  buffer(page).appendBuffer(bytes(1));
  await page.until("the song", playing);
  buffer(page).appendBuffer(bytes(2));
  expect(given(page)).toEqual([[2, 0, 2]]);
});

test("what_nobody_takes_is_kept_up_to_a_limit_and_then_the_stream_is_over", async () => {
  const page = await on();
  const [one, two] = [buffer(page), buffer(page)];
  for (let n = 0; n < 3; n++) one.appendBuffer(new Uint8Array(MB));
  two.appendBuffer(bytes(5));
  one.appendBuffer(new Uint8Array(MB)); // past it
  one.appendBuffer(bytes(6)); // and there is room again
  expect(given(page)).toEqual([[2, 0, 5]]);
  two.appendBuffer(bytes(7));
  expect(given(page)).toEqual([[2, 1, 7]]);
});

test("what_nobody_took_of_a_song_leaves_the_next_one_all_the_room", async () => {
  const page = await on();
  buffer(page).appendBuffer(new Uint8Array(3 * MB));
  page.eval((l) => l.load(TWO, true, 0, 2));
  await page.until("the next one", (s) => playing(s) && s.song?.videoId === TWO);
  const sb = buffer(page);
  for (let n = 0; n < 2; n++) sb.appendBuffer(new Uint8Array(MB));
  expect(heard(page, 4 * MB).parts.map(({ stream, at }) => [stream, at])).toEqual([[2, 0], [2, MB]]);
});

test("with_nobody_to_hear_it_nothing_is_kept", async () => {
  const page = await on();
  const [one, two] = [buffer(page), buffer(page)];
  one.appendBuffer(bytes(1));
  two.appendBuffer(bytes(2));
  page.eval((l) => l.deaf());
  one.appendBuffer(bytes(3));
  // Asked for again: what went by is missing, and `at` says it.
  expect(given(page)).toEqual([]);
  one.appendBuffer(bytes(4));
  two.appendBuffer(bytes(5));
  buffer(page).appendBuffer(bytes(6));
  expect(given(page)).toEqual([[2, 1, 5], [3, 0, 6]]);
  // The next song is copied from its start.
  page.eval((l) => l.deaf());
  page.eval((l) => l.load(TWO, true, 0, 2));
  await page.until("the next one", (s) => playing(s) && s.song?.videoId === TWO);
  buffer(page).appendBuffer(bytes(8));
  expect(given(page)).toEqual([[4, 0, 8]]);
});

test("another_format_is_told_from_the_piece_it_begins_in", async () => {
  const page = await on();
  const sb = buffer(page);
  sb.appendBuffer(bytes(1));
  sb.changeType('audio/mp4; codecs="mp4a.40.2"');
  sb.appendBuffer(bytes(2));
  expect(heard(page).parts.map(({ mime, restart }) => [mime.slice(0, 10), restart])).toEqual([["audio/webm", false], ["audio/mp4;", true]]);
});

test("a_song_that_cannot_be_copied_is_said_to_be", async () => {
  const page = await on();
  const video = page.player.querySelector("video") as any;
  video.srcObject = new page.window.MediaSourceHandle();
  expect(heard(page).shut).toBe("worker");
  video.srcObject = new page.window.MediaSource();
  expect(heard(page).shut).toBeNull();
  page.dom.root.dispatchEvent(new FakeEvent("encrypted"));
  expect(heard(page).shut).toBe("protected");
  page.eval((l) => l.load(TWO, true, 0, 2));
  expect(heard(page).shut).toBeNull();
});

test("a_browser_with_no_media_source_has_nothing_to_copy", async () => {
  const page = await openPage({}, true, undefined, false, { MediaSource: undefined, SourceBuffer: undefined, MediaSourceHandle: undefined });
  page.eval((l) => l.load(ONE, true, 0, 1));
  await page.until("the song", playing);
  expect(heard(page)).toMatchObject({ shut: null, parts: [] });
});
