import { describe, expect, test } from "bun:test";
import { syncPill } from "./syncPill";

describe("syncPill", () => {
  test("plain lyrics while a sync runs say it is syncing and the step", () => {
    expect(syncPill(true, false, { status: "finding-audio" }, "pt-BR")).toBe("Sincronizando com o áudio… · procurando o vídeo");
    expect(syncPill(true, false, { status: "downloading-audio" }, "pt-BR")).toBe("Sincronizando com o áudio… · baixando");
    expect(syncPill(true, false, { status: "preparing", percent: 41.6 }, "pt-BR")).toBe("Sincronizando com o áudio… · preparando o modelo 42%");
    expect(syncPill(true, false, { status: "transcribing" }, "pt-BR")).toBe("Sincronizando com o áudio… · ouvindo");
    expect(syncPill(true, false, { status: "transcribing" }, "en")).toBe("Syncing to the audio… · listening");
  });

  test("plain lyrics whose sync ended without timing them say plainly they have no timing", () => {
    expect(syncPill(true, false, { status: "unavailable", reason: "no-equivalent" }, "pt-BR")).toBe("Esta letra não tem tempo");
    expect(syncPill(true, false, { status: "corrected" }, "en")).toBe("These lyrics have no timing");
  });

  test("plain lyrics whose sync has not started yet show no pill, never a flash of 'no timing'", () => {
    expect(syncPill(true, false, null, "en")).toBeNull();
    // The order the app sees: the lyrics land, then the sync's first status.
    const seen = [null, { status: "finding-audio" } as const].map((sync) => syncPill(true, false, sync, "en"));
    expect(seen).toEqual([null, "Syncing to the audio… · finding the video"]);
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
