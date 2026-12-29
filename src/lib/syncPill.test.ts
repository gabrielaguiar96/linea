import { describe, expect, test } from "bun:test";
import { PILL } from "./look";
import { type PillInput, pillFace, SYNC_CUE_MS, SYNC_PILL_BAND, shownSyncPill, syncPill, syncPillIsCue, syncPillKind, syncPillLabel, syncPillPercent } from "./syncPill";

describe("syncPill", () => {
  const RUNNING = [{ status: "finding-audio" }, { status: "downloading-audio" }, { status: "preparing", percent: 41.6 }, { status: "transcribing" }] as const;

  test("a running sync says only that it is syncing, over lyrics with or without timing", () => {
    // The owner's decisions: "Sincronizando", the step out of the text (2026-12-17), and nothing of the first time's
    // download, which means nothing to who listens (2026-12-27).
    for (const sync of RUNNING) {
      for (const synced of [false, true]) {
        expect(syncPill(true, synced, sync, "pt-BR")).toBe("Sincronizando");
        expect(syncPill(true, synced, sync, "en")).toBe("Syncing");
      }
    }
  });

  test("the step is in the label, the whole sentence the text stands for", () => {
    expect(syncPillLabel(false, { status: "finding-audio" }, "pt-BR")).toBe("Sincronizando pelo áudio · procurando o vídeo");
    expect(syncPillLabel(false, { status: "downloading-audio" }, "pt-BR")).toBe("Sincronizando pelo áudio · baixando");
    expect(syncPillLabel(true, { status: "preparing", percent: 41.6 }, "pt-BR")).toBe("Sincronizando pelo áudio · preparando 42%");
    expect(syncPillLabel(false, { status: "transcribing" }, "pt-BR")).toBe("Sincronizando pelo áudio · ouvindo");
    expect(syncPillLabel(true, { status: "transcribing" }, "en")).toBe("Syncing to the audio · listening");
    // A done sync's label says what it did; a pill whose text says it all has none.
    expect(syncPillLabel(true, { status: "corrected" }, "pt-BR")).toBe("Sincronizada pelo áudio");
    expect(syncPillLabel(true, { status: "unavailable", reason: "no-equivalent" }, "en")).toBeNull();
    expect(syncPillLabel(false, { status: "corrected" }, "en")).toBeNull();
    expect(syncPillLabel(false, { status: "unavailable", reason: "no-equivalent" }, "en")).toBeNull();
    expect(syncPillLabel(false, null, "en")).toBeNull();
  });

  test("the ring fills to the percent the sync knows, and spins without one", () => {
    expect(syncPillPercent({ status: "preparing", percent: 41.6 })).toBe(41.6);
    expect(syncPillPercent({ status: "preparing", percent: 130 })).toBe(100);
    expect(syncPillPercent({ status: "preparing", percent: -3 })).toBe(0);
    for (const sync of [{ status: "finding-audio" }, { status: "downloading-audio" }, { status: "transcribing" }, { status: "corrected" }] as const) {
      expect(syncPillPercent(sync)).toBeNull();
    }
    expect(syncPillPercent(null)).toBeNull();
  });

  test("plain lyrics whose sync ended without timing them say plainly they have no timing", () => {
    expect(syncPill(true, false, { status: "unavailable", reason: "no-equivalent" }, "pt-BR")).toBe("Esta letra não tem tempo");
    expect(syncPill(true, false, { status: "corrected" }, "en")).toBe("These lyrics have no timing");
  });

  test("plain lyrics whose sync has not started yet show no pill, never a flash of 'no timing'", () => {
    expect(syncPill(true, false, null, "en")).toBeNull();
    // The order the app sees: the lyrics land, then the sync's first status.
    const seen = [null, { status: "finding-audio" } as const].map((sync) => syncPill(true, false, sync, "en"));
    expect(seen).toEqual([null, "Syncing"]);
  });

  test("timed lyrics show the sync's word, and nothing without one", () => {
    expect(syncPill(true, true, null, "en")).toBeNull();
    expect(syncPill(true, true, { status: "corrected" }, "pt-BR")).toBe("Sincronizada");
    expect(syncPill(true, true, { status: "corrected" }, "en")).toBe("Synced");
    expect(syncPill(true, true, { status: "unavailable", reason: "no-equivalent" }, "pt-BR")).toBe("Letra sem ajuste de tempo");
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
    expect(text).toBe("Lyrics timing not adjusted");
    expect(syncPill(true, true, { status: "unavailable", reason: "robot" }, "pt-BR")).toBe("Letra sem ajuste de tempo");
    expect(shownSyncPill(text, true, 0)).toBe(text);
    expect(shownSyncPill(text, true, SYNC_CUE_MS - 1)).toBe(text);
    expect(shownSyncPill(text, true, SYNC_CUE_MS)).toBeNull();
  });

  test("a running sync's pill and plain lyrics' 'no timing' stay while they hold", () => {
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

describe("pillFace", () => {
  const face = (input: Partial<PillInput>) => pillFace({ lines: ["a line"], synced: true, sync: null, onClip: null, ...input }, "pt-BR");
  const none = (cause: "stalled" | "not-found", retrying = false) => ({ phase: "none", cause, retrying }) as NonNullable<PillInput["onClip"]>;

  test("over a list it is the sync's pill, and says nothing of lyrics that are not there: the list's screen does", () => {
    expect(face({ sync: { status: "preparing", percent: 40 } })).toEqual({ text: "Sincronizando", kind: "working", label: "Sincronizando pelo áudio · preparando 40%", percent: 40, cue: false, retry: false });
    expect(face({ sync: { status: "corrected" } })).toMatchObject({ text: "Sincronizada", kind: "done", cue: true });
    expect(face({ synced: false, sync: { status: "unavailable", reason: "no-equivalent" } })).toMatchObject({ text: "Esta letra não tem tempo", cue: false });
    expect(face({ lines: [] })).toBeNull();
  });

  test("on the clip it says what the list's screen would", () => {
    const resolving = { phase: "resolving", cause: null, retrying: false } as unknown as NonNullable<PillInput["onClip"]>;
    expect(face({ lines: [], onClip: resolving })).toMatchObject({ kind: "working", cue: false, retry: false });
    // Told once: the clip is then left alone.
    expect(face({ lines: [], onClip: none("not-found") })).toMatchObject({ kind: "plain", cue: true, retry: false });
    expect(face({ synced: false, sync: { status: "unavailable", reason: "no-equivalent" }, onClip: resolving })).toMatchObject({ text: "Esta letra não tem tempo", cue: true });
    // It stays, with its button; pressed, it only says that it tries.
    expect(face({ lines: [], onClip: none("stalled") })).toMatchObject({ kind: "plain", cue: false, retry: true });
    expect(face({ lines: [], onClip: none("stalled", true) })).toMatchObject({ kind: "working", cue: false, retry: false });
  });
});
