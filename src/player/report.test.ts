import { describe, expect, test } from "bun:test";
import { type FrameSnapshot, toReport } from "./report";

const snap = (over: Partial<FrameSnapshot> = {}): FrameSnapshot => ({
  videoId: "OA2YUsJyQI0",
  state: 1,
  currentTimeS: 61.2346,
  durationS: 214.5,
  nowMs: 1_765_000_000_123,
  error: null,
  title: "the cure",
  author: "Olivia Rodrigo",
  ...over,
});

describe("toReport", () => {
  test("state_and_clock_come_from_the_snapshot", () => {
    expect(toReport(snap())).toEqual({
      videoId: "OA2YUsJyQI0",
      state: "playing",
      positionMs: 61_235,
      positionAtMs: 1_765_000_000_123,
      durationMs: 214_500,
      error: null,
      errorCode: null,
      ratePermille: null,
      loadId: 0,
      ends: 0,
      title: "the cure",
      author: "Olivia Rodrigo",
    });
    const states = [-1, 0, 1, 2, 3, 5].map((state) => toReport(snap({ state })).state);
    expect(states).toEqual(["unstarted", "ended", "playing", "paused", "buffering", "cued"]);
  });

  test("buffering_is_not_playing", () => {
    const report = toReport(snap({ state: 3 }));
    expect(report.state).toBe("buffering");
    expect(report.state).not.toBe("playing");
    // A state the API does not document reads as not started, never as playing.
    expect(toReport(snap({ state: 4 })).state).toBe("unstarted");
  });

  // embed.md, "Anúncio": no ad was seen in 96 embeds (Linux, Mac, Windows), so no ad rule was
  // measured. The frame's reading during an ad is the content's own (the content's id and its
  // `getCurrentTime()`, 0 before a pre-roll ends), and it passes through as it is: the ad never
  // moves the clock, and the state maps like any other.
  test("an_ad_keeps_the_content_position", () => {
    const duringAd = toReport(snap({ state: 1, currentTimeS: 0, durationS: 214.5 }));
    expect(duringAd).toMatchObject({ videoId: "OA2YUsJyQI0", state: "playing", positionMs: 0, durationMs: 214_500 });
    const buffering = toReport(snap({ state: 3, currentTimeS: 0 }));
    expect(buffering).toMatchObject({ state: "buffering", positionMs: 0 });
  });

  test("error_codes_pass_through", () => {
    for (const code of [2, 5, 100, 101, 150, 153]) expect(toReport(snap({ error: code, state: -1 })).error).toBe(code);
    expect(toReport(snap()).error).toBeNull();
  });

  test("the_anti_bot_error_code_and_the_rate_pass_through", () => {
    expect(toReport(snap({ error: 150, errorCode: "auth", state: -1 }))).toMatchObject({ error: 150, errorCode: "auth" });
    expect(toReport(snap({ errorCode: "" })).errorCode).toBeNull();
    expect(toReport(snap({ errorCode: "x".repeat(65) })).errorCode).toBeNull();
    expect(toReport(snap({ rate: 2 })).ratePermille).toBe(2_000);
    expect(toReport(snap({ rate: 0.25 })).ratePermille).toBe(250);
    for (const rate of [0, -1, Number.NaN, Number.POSITIVE_INFINITY, null, undefined]) expect(toReport(snap({ rate })).ratePermille).toBeNull();
  });

  test("the_load_tag_and_the_ends_pass_as_whole_numbers", () => {
    expect(toReport(snap({ error: 150, loadId: 7, state: -1 }))).toMatchObject({ loadId: 7, ends: 0 });
    expect(toReport(snap({ state: 0, loadId: 7, ends: 2 }))).toMatchObject({ state: "ended", loadId: 7, ends: 2 });
    // Without one, it is of no load: the Rust player drops it.
    for (const bad of [-1, 1.5, Number.NaN, null, undefined]) expect(toReport(snap({ loadId: bad, ends: bad }))).toMatchObject({ loadId: 0, ends: 0 });
  });

  test("no duration is null, and the position is never negative", () => {
    expect(toReport(snap({ durationS: 0 })).durationMs).toBeNull();
    expect(toReport(snap({ durationS: -1 })).durationMs).toBeNull();
    expect(toReport(snap({ currentTimeS: -0.2 })).positionMs).toBe(0);
    expect(toReport(snap({ currentTimeS: Number.NaN })).positionMs).toBe(0);
    expect(toReport(snap({ title: "", author: "" }))).toMatchObject({ title: null, author: null });
  });
});
