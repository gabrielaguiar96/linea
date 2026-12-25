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
/** What there is of the load, from byte `at` of source `n` on. */
const heard = (page: Page, { load = 1, n = 0, at = 0 as number | null, most = MB, pieces = 4 } = {}) => page.eval((l) => JSON.parse(JSON.stringify(l.audio(load, n, at, most, pieces))) as Heard);
const given = (page: Page, asked = {}) => heard(page, asked).parts.map((part) => [part.stream, part.at, ...Buffer.from(part.bytes, "base64")]);
const goesOn = async (page: Page) => {
  page.eval((l) => l.load(TWO, true, 0, 2));
  await page.until("the next one", (s) => playing(s) && s.song?.videoId === TWO);
};
const on = async (id = ONE) => {
  const page = await openPage();
  page.eval((l) => l.load(id, true, 0, 1));
  await page.until("the song", playing);
  return page;
};

test("the_songs_audio_is_copied_with_what_it_came_with", async () => {
  const page = await on();
  const sb = buffer(page);
  sb.timestampOffset = 1.5;
  sb.appendBuffer(bytes(1, 2, 3));
  sb.appendBuffer(bytes(9, 4, 5, 9).subarray(1, 3)); // a view of more
  sb.appendBuffer(bytes(6).buffer);
  const { shut, last, parts } = heard(page);
  expect([shut, last]).toEqual([null, { stream: 1, over: false }]);
  expect(parts[0]).toEqual({ stream: 1, mime: OPUS, at: 0, offsetMs: 1500, mode: "segments", restart: false, nowId: ONE, nowAd: false, bytes: "AQID" });
  expect(parts.map(({ at, bytes }) => [at, bytes])).toEqual([[0, "AQID"], [3, "BAU="], [5, "Bg=="]]);
});

test("what_was_not_said_to_be_taken_is_given_again_and_no_more_than_was_asked_for", async () => {
  const page = await on();
  const sb = buffer(page);
  sb.abort(); // told of with what comes next, once
  sb.appendBuffer(bytes(1, 2, 3, 4, 5));
  for (const n of [6, 7, 8]) sb.appendBuffer(bytes(n));
  const restarts = (asked: object) => heard(page, asked).parts.map(({ at, restart }) => [at, restart]);
  for (let asked = 0; asked < 2; asked++) expect(restarts({ most: 5 })).toEqual([[0, true]]);
  expect(restarts({ n: 1, at: 5, pieces: 2 })).toEqual([[5, false], [6, false]]);
  expect(given(page, { n: 1, at: 7 })).toEqual([[1, 7, 8]]);
  expect(given(page)).toEqual([[1, 7, 8]]); // what was taken is gone
  expect(given(page, { n: 1, at: 8 })).toEqual([]);
});

/** An answer that is late is a question that was: it is of the load it names, or it does nothing. */
test("a_question_of_another_load_does_nothing", async () => {
  const page = await on();
  buffer(page).appendBuffer(bytes(1));
  await goesOn(page);
  const sb = buffer(page);
  sb.appendBuffer(bytes(2));
  for (const n of [1, 2, 9]) expect(heard(page, { load: 1, n, at: null })).toBeNull();
  sb.appendBuffer(bytes(3));
  expect(given(page, { load: 2 })).toEqual([[2, 0, 2], [2, 1, 3]]);
});

test("a_source_that_nobody_wants_any_more_is_over_and_its_next_one_is_not", async () => {
  const page = await on();
  const [one, two] = [buffer(page), buffer(page)];
  one.appendBuffer(bytes(1));
  two.appendBuffer(bytes(2));
  expect(heard(page, { n: 2, at: 0 }).last).toEqual({ stream: 2, over: false });
  one.appendBuffer(bytes(3)); // older than the one that is heard
  expect(given(page)).toEqual([[2, 0, 2]]);
  expect(heard(page, { n: 2, at: null })).toMatchObject({ last: { stream: 2, over: true }, parts: [] });
  two.appendBuffer(bytes(4));
  expect(given(page)).toEqual([]);
  buffer(page).appendBuffer(bytes(5));
  expect(heard(page, { n: 2, at: null })).toMatchObject({ last: { stream: 3, over: false }, parts: [{ stream: 3, at: 0 }] });
});

test("a_large_piece_is_cut_and_holds_nothing_of_the_pages", async () => {
  const page = await on();
  const data = new Uint8Array(600 * 1024).map((_, i) => i >> 12);
  buffer(page).appendBuffer(data.subarray(1));
  data.fill(0);
  const { parts } = heard(page);
  expect(parts.map(({ at }) => at)).toEqual([0, 256 * 1024, 512 * 1024]);
  expect(Buffer.concat(parts.map((part) => Buffer.from(part.bytes, "base64")))).toEqual(Buffer.from(new Uint8Array(600 * 1024).map((_, i) => i >> 12).subarray(1)));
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
  expect(heard(page)).toMatchObject({ last: { stream: 1, over: true }, parts: [] });
});

test("the_pages_own_functions_look_as_they_did", async () => {
  const [ours, theirs] = [await openPage(), await openPage({}, false)].map(({ window }) =>
    [[window.MediaSource, "addSourceBuffer"], ...["appendBuffer", "abort", "changeType"].map((name) => [window.SourceBuffer, name])].map(([type, name]) => {
      const run = type.prototype[name];
      return [run.name, run.length, "prototype" in run];
    }),
  );
  expect(ours).toEqual(theirs);
});

test("a_managed_media_source_is_copied_once", async () => {
  const page = await on();
  new page.window.ManagedMediaSource().addSourceBuffer(OPUS).appendBuffer(bytes(1));
  expect(given(page)).toEqual([[1, 0, 1]]);
});

test("nothing_of_a_picture_is_read", async () => {
  const page = await on();
  const sb = buffer(page, 'video/webm; codecs="vp9"');
  for (const name of ["timestampOffset", "mode"]) Object.defineProperty(sb, name, { get: () => { throw new Error(`${name} was read`); } });
  let read = 0;
  Object.defineProperty(sb, "mode", { get: () => (read++, "segments") });
  sb.appendBuffer(bytes(1));
  expect(read).toBe(0);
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
      const all = [1, 2].flatMap((load) => heard(page, { load })?.parts ?? []);
      expect(all.map(({ bytes }) => bytes)).toEqual(copied ? ["Bw=="] : []);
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
  expect(given(page)).toEqual([[1, 0, 2]]);
});

/** The room is one: an older source gives way to the one that came after it. */
test("what_nobody_takes_is_kept_up_to_a_limit_and_then_the_older_source_is_over", async () => {
  const page = await on();
  const one = buffer(page);
  for (let n = 0; n < 4; n++) one.appendBuffer(new Uint8Array(MB));
  const two = buffer(page);
  two.appendBuffer(bytes(5));
  one.appendBuffer(bytes(6)); // and there is room again
  expect(given(page)).toEqual([[2, 0, 5]]);
  two.appendBuffer(new Uint8Array(4 * MB));
  expect(heard(page)).toMatchObject({ last: { stream: 2, over: true }, parts: [] });
  const three = buffer(page);
  expect(heard(page).last).toEqual({ stream: 3, over: false });
  three.appendBuffer(bytes(5));
  expect(given(page)).toEqual([[3, 0, 5]]);
});

test("what_nobody_took_of_a_song_leaves_the_next_one_all_the_room", async () => {
  const page = await on();
  buffer(page).appendBuffer(new Uint8Array(3 * MB));
  await goesOn(page);
  const sb = buffer(page);
  for (let n = 0; n < 4; n++) sb.appendBuffer(new Uint8Array(MB));
  expect(heard(page, { load: 2, most: 4 * MB, pieces: 99 })).toMatchObject({ last: { stream: 2, over: false }, parts: { length: 16 } });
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
  // The browser's event does not bubble. An ad's says nothing of the song.
  page.player.classList.add("ad-showing");
  video.dispatchEvent(new FakeEvent("encrypted"));
  page.player.classList.remove("ad-showing");
  expect(heard(page).shut).toBeNull();
  const sb = buffer(page);
  video.dispatchEvent(new FakeEvent("encrypted"));
  sb.appendBuffer(bytes(1));
  expect(heard(page)).toMatchObject({ shut: "protected", last: { over: true }, parts: [] });
  page.eval((l) => l.load(TWO, true, 0, 2));
  expect(heard(page, { load: 2 }).shut).toBeNull();
});

test("a_browser_with_no_media_source_has_nothing_to_copy", async () => {
  const page = await openPage({}, true, undefined, false, { MediaSource: undefined, ManagedMediaSource: undefined, SourceBuffer: undefined, MediaSourceHandle: undefined });
  page.eval((l) => l.load(ONE, true, 0, 1));
  await page.until("the song", playing);
  expect(heard(page)).toMatchObject({ shut: null, parts: [] });
});
