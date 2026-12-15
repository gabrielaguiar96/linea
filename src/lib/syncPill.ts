// The small glass pill over the lyrics that tells what the audio sync is doing.

import { type Locale, type StringKey, locale, t } from "./i18n";
import type { SyncStatus } from "./state";

/**
 * What the lyrics leave free at the top of their rectangle while the pill shows, so the first line
 * at rest never sits under it: the pill's 10 px from the top, its ~24 px box, and 10 px of air.
 */
export const SYNC_PILL_CLEARANCE = 44;

/**
 * The pill's text, or `null` for no pill. One rule for every surface that shows lyrics
 * (`PlayerLyrics` in the YouTube mode, `PlayingTwoCol` in the regular window):
 * - no lines: no pill;
 * - lyrics without timing (`synced: false`) while a sync runs: "Syncing to the audio…" and its step
 *   (finding the video, downloading, preparing the model with its percent, listening);
 * - lyrics without timing whose sync has not started yet (`sync: null`): no pill, since every
 *   found lyrics get a sync (`start_pending_sync`, once the duration is known) and "no timing"
 *   would flash before "Syncing…";
 * - lyrics without timing whose sync ended and left them so (`unavailable`, or a `corrected` whose
 *   times could not be applied): they have no timing, said plainly. Only an ended sync says it;
 * - timed lyrics: the sync's status, if there is one.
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
