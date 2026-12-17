import { describe, expect, test } from "bun:test";
import { PILL } from "./look";
import { SYNC_CUE_MS, SYNC_PILL_BAND, shownSyncPill, syncPill, syncPillIsCue, syncPillKind, syncPillStep } from "./syncPill";

describe("syncPill", () => {
  test("plain lyrics while a sync runs say it is syncing and the step", () => {
    // The drawing's copy (lote 2, frame 5): "Sincronizando pelo áudio · ouvindo".
    expect(syncPill(true, false, { status: "finding-audio" }, "pt-BR")).toBe("Sincronizando pelo áudio · procurando o vídeo");
    expect(syncPill(true, false, { status: "downloading-audio" }, "pt-BR")).toBe("Sincronizando pelo áudio · baixando");
    expect(syncPill(true, false, { status: "preparing", percent: 41.6 }, "pt-BR")).toBe("Sincronizando pelo áudio · preparando o modelo 42%");
    expect(syncPill(true, false, { status: "transcribing" }, "pt-BR")).toBe("Sincronizando pelo áudio · ouvindo");
    expect(syncPill(true, false, { status: "transcribing" }, "en")).toBe("Syncing to the audio · listening");
  });

  test("the step alone is the end of that text, and only that text has one", () => {
    const syncs = [{ status: "finding-audio" }, { status: "downloading-audio" }, { status: "preparing", percent: 41.6 }, { status: "transcribing" }] as const;
    for (const loc of ["pt-BR", "en"] as const) {
      for (const sync of syncs) {
        const step = syncPillStep(false, sync, loc);
        expect(step).not.toBeNull();
        expect(syncPill(true, false, sync, loc)?.endsWith(` · ${step}`)).toBe(true);
      }
    }
    expect(syncPillStep(false, { status: "preparing", percent: 41.6 }, "pt-BR")).toBe("preparando o modelo 42%");
    // No step: no sync yet, an ended one, or timed lyrics (their pill is one phrase).
    expect(syncPillStep(false, null, "en")).toBeNull();
    expect(syncPillStep(false, { status: "unavailable", reason: "no-equivalent" }, "en")).toBeNull();
    expect(syncPillStep(true, { status: "transcribing" }, "en")).toBeNull();
  });

  test("plain lyrics whose sync ended without timing them say plainly they have no timing", () => {
    expect(syncPill(true, false, { status: "unavailable", reason: "no-equivalent" }, "pt-BR")).toBe("Esta letra não tem tempo");
    expect(syncPill(true, false, { status: "corrected" }, "en")).toBe("These lyrics have no timing");
  });

  test("plain lyrics whose sync has not started yet show no pill, never a flash of 'no timing'", () => {
    expect(syncPill(true, false, null, "en")).toBeNull();
    // The order the app sees: the lyrics land, then the sync's first status.
    const seen = [null, { status: "finding-audio" } as const].map((sync) => syncPill(true, false, sync, "en"));
    expect(seen).toEqual([null, "Syncing to the audio · finding the video"]);
  });

  test("timed lyrics show the sync's status, and nothing without one", () => {
    expect(syncPill(true, true, null, "en")).toBeNull();
    expect(syncPill(true, true, { status: "downloading-audio" }, "en")).toBe("Downloading the audio to sync…");
    expect(syncPill(true, true, { status: "preparing", percent: 7 }, "en")).toBe("Preparing the sync 7%");
    expect(syncPill(true, true, { status: "corrected" }, "pt-BR")).toBe("Sincronizada pelo áudio");
  });

  test("no lines, no pill", () => {
    expect(syncPill(false, false, { status: "transcribing" }, "en")).toBeNull();
  });
});

describe("the pill's cue", () => {
  test("an ended sync over timed lyrics is a cue: it shows 4 s, as the old 'approximate timing' pill", () => {
    expect(SYNC_CUE_MS).toBe(4_000);
    expect(syncPillIsCue(true, { status: "corrected" })).toBe(true);
    expect(syncPillIsCue(true, { status: "unavailable", reason: "no-equivalent" })).toBe(true);
    const text = syncPill(true, true, { status: "unavailable", reason: "no-equivalent" }, "en");
    expect(text).toBe("Timing from the lyrics source");
    expect(shownSyncPill(text, true, 0)).toBe(text);
    expect(shownSyncPill(text, true, SYNC_CUE_MS - 1)).toBe(text);
    expect(shownSyncPill(text, true, SYNC_CUE_MS)).toBeNull();
  });

  test("a running sync's step and plain lyrics' 'no timing' stay while they hold", () => {
    for (const sync of [{ status: "finding-audio" }, { status: "downloading-audio" }, { status: "preparing", percent: 3 }, { status: "transcribing" }] as const) {
      expect(syncPillIsCue(true, sync)).toBe(false);
      expect(syncPillIsCue(false, sync)).toBe(false);
    }
    expect(syncPillIsCue(false, { status: "unavailable", reason: "no-duration" })).toBe(false);
    expect(syncPillIsCue(false, { status: "corrected" })).toBe(false);
    const text = syncPill(true, false, { status: "unavailable", reason: "no-duration" }, "en");
    expect(text).toBe("These lyrics have no timing");
    expect(shownSyncPill(text, false, 60_000)).toBe(text);
    expect(shownSyncPill(null, true, 0)).toBeNull();
  });

  test("the_pill_says_working_or_done", () => {
    expect(syncPillKind(false, { status: "transcribing" })).toBe("working");
    expect(syncPillKind(true, { status: "corrected" })).toBe("done");
    expect(syncPillKind(true, { status: "unavailable", reason: "no-equivalent" })).toBe("plain");
    expect(syncPillKind(false, { status: "unavailable", reason: "no-equivalent" })).toBe("plain");
  });

  test("the_reserved_band_holds_the_pill", () => {
    expect(SYNC_PILL_BAND).toBe(42);
    expect(SYNC_PILL_BAND).toBeGreaterThanOrEqual(PILL.top + PILL.height + 8);
  });
});
