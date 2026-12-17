// The small glass pill over the lyrics that tells what the audio sync is doing.

import { type Locale, type StringKey, locale, t } from "./i18n";
import { APPROXIMATE_CUE_MS } from "./playhead";
import type { SyncStatus } from "./state";

/**
 * The band the pill reserves at the top of the lyrics' rectangle (`PILL.top` + `PILL.height` + air)
 * whenever there are lines, shown or not: the lyrics' scroller (which clips its lines) starts below it,
 * so no line is ever under the pill and the lines never jump when it comes or goes (`LyricLines`).
 */
export const SYNC_PILL_BAND = 42;

/** How long a cue shows: the old "approximate timing" pill's 4 s (`.ptc__approx`, `APPROXIMATE_CUE_MS`). */
export const SYNC_CUE_MS = APPROXIMATE_CUE_MS;

/**
 * The pill's text, or `null` for no pill. One rule for every surface that shows lyrics
 * (`PlayerLyrics` in the YouTube mode, `PlayingTwoCol` in the regular window):
 * - no lines: no pill;
 * - lyrics without timing (`synced: false`) while a sync runs: "Syncing to the audio" and its step
 *   (finding the video, downloading, preparing the model with its percent, listening), the drawing's
 *   "Sincronizando pelo áudio · ouvindo" (lote 2, frame 5); where it does not fit, the pill shows the step
 *   alone (`syncPillStep`, `SyncPill`);
 * - lyrics without timing whose sync has not started yet (`sync: null`): no pill, since every
 *   found lyrics get a sync (`start_pending_sync`, once the duration is known; without one for
 *   `DURATION_WAIT_MS`, the hub says `unavailable("no-duration")`) and "no timing" would flash
 *   before "Syncing…";
 * - lyrics without timing whose sync ended and left them so (`unavailable`, or a `corrected` whose
 *   times could not be applied): they have no timing, said plainly. Only an ended sync says it;
 * - timed lyrics: the sync's status, if there is one; an ended one is a cue (`syncPillIsCue`).
 * App.svelte computes it once (`cuedSyncPill`) and hands the same text to both surfaces.
 */
export function syncPill(hasLines: boolean, synced: boolean, sync: SyncStatus | null, loc: Locale = locale()): string | null {
  if (!hasLines) return null;
  if (!synced) {
    if (sync === null) return null;
    const step = syncStep(sync, loc);
    return step === null ? t("unsynced", loc) : `${t("syncing", loc)} · ${step}`;
  }
  if (sync === null) return null;
  const keys: Record<SyncStatus["status"], StringKey> = {
    "finding-audio": "syncFindingAudio",
    "downloading-audio": "syncDownloadingAudio",
    preparing: "syncPreparing",
    transcribing: "syncTranscribing",
    corrected: "syncCorrected",
    unavailable: "syncUnavailable",
  };
  return sync.status === "preparing" ? `${t(keys.preparing, loc)} ${Math.round(sync.percent)}%` : t(keys[sync.status], loc);
}

/**
 * The step alone of a pill that says "Syncing to the audio · <step>" (`syncPill`'s text ends with it), or
 * `null` for any other pill: what the pill shows where its whole text does not fit (`SyncPill`).
 */
export function syncPillStep(synced: boolean, sync: SyncStatus | null, loc: Locale = locale()): string | null {
  return synced ? null : syncStep(sync, loc);
}

/** The step of a running sync, or `null` once it has ended (corrected or unavailable). */
function syncStep(sync: SyncStatus | null, loc: Locale): string | null {
  switch (sync?.status) {
    case "finding-audio":
      return t("syncStepFinding", loc);
    case "downloading-audio":
      return t("syncStepDownloading", loc);
    case "preparing":
      return `${t("syncStepPreparing", loc)} ${Math.round(sync.percent)}%`;
    case "transcribing":
      return t("syncStepListening", loc);
    default:
      return null;
  }
}

/**
 * Whether the pill is a cue, shown for `SYNC_CUE_MS` and then gone, as the old "approximate timing"
 * pill was: the word of an ended sync over timed lyrics ("Synced to the audio", "Timing from the
 * lyrics source"), which tells something once and then leaves the lyrics alone. A running sync's
 * step stays while it runs, and lyrics without timing keep saying so (the reason their lines are grey).
 */
export function syncPillIsCue(synced: boolean, sync: SyncStatus | null): boolean {
  return synced && (sync?.status === "corrected" || sync?.status === "unavailable");
}

/** The pill `shownMs` after `text` first showed: a cue is gone after `SYNC_CUE_MS`. */
export function shownSyncPill(text: string | null, cue: boolean, shownMs: number): string | null {
  return text !== null && cue && shownMs >= SYNC_CUE_MS ? null : text;
}

/**
 * The pill's look: "working" while a sync runs, "done" once it corrected timed lyrics, "plain" for
 * everything else (no sync yet, no timing, an ended sync that changed nothing).
 */
export function syncPillKind(synced: boolean, sync: SyncStatus | null): "working" | "done" | "plain" {
  if (sync === null || sync.status === "unavailable") return "plain";
  if (sync.status === "corrected") return synced ? "done" : "plain";
  return "working";
}
