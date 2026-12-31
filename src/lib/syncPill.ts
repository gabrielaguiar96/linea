// The small glass pill over the lyrics that tells what the audio sync is doing.

import { type Locale, locale, t } from "./i18n";
import { APPROXIMATE_CUE_MS } from "./playhead";
import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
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
 * (`Playing`), in the owner's words
 * (decision of 2026-12-17): a running sync says only "Syncing" ("Sincronizando"), a done one only
 * "Synced" ("Sincronizada"); the step and the source are in the pill's label (`syncPillLabel`) and the
 * percent in its ring (`syncPillPercent`), never in the text. Neither says what is downloaded nor its size, the first
 * time included (2026-12-27): it means nothing to who listens;
 * - no lines: no pill;
 * - a sync running (finding the video, downloading, preparing the model, listening), over lyrics with or
 *   without timing: "Syncing";
 * - lyrics without timing whose sync has not started yet (`sync: null`): no pill, since every
 *   found lyrics get a sync (`start_pending_sync`, once the duration is known; without one for
 *   `DURATION_WAIT_MS`, the hub says `unavailable("no-duration")`) and "no timing" would flash
 *   before "Syncing";
 * - a sync that ended for lack of room on the disk: that, whatever the lyrics, since only the person can mend it;
 * - lyrics without timing whose sync ended and left them so (`unavailable`, or a `corrected` whose
 *   times could not be applied): they are not synced, said plainly. Only an ended sync says it;
 * - timed lyrics whose sync corrected them: "Synced", a cue (`syncPillIsCue`). One that could not says nothing: the person
 *   can do nothing about it, and the log has why (the owner, 2026-12-29).
 * App.svelte computes it once (`cuedSyncPill`) and hands the same text to both surfaces.
 */
export function syncPill(hasLines: boolean, synced: boolean, sync: SyncStatus | null, loc: Locale = locale()): string | null {
  if (!hasLines || sync === null) return null;
  if (syncStep(sync, loc) !== null) return t("syncing", loc);
  if (lacksSpace(sync)) return t("syncNoSpace", loc);
  if (!synced) return t("unsynced", loc);
  return sync.status === "corrected" ? t("syncCorrected", loc) : null;
}

/**
 * The whole sentence the pill's short text stands for, as its `aria-label` and `title`, or `null` where
 * the text already says it all: a running sync's step ("Syncing to the audio · getting ready 42%"),
 * what a done sync did ("Synced to the audio"), and what to do about a full disk. Read with the same inputs as `syncPill`'s text.
 */
export function syncPillLabel(synced: boolean, sync: SyncStatus | null, loc: Locale = locale()): string | null {
  const step = syncStep(sync, loc);
  if (step !== null) return `${t("syncingFull", loc)} · ${step}`;
  if (lacksSpace(sync)) return t("syncNoSpaceFull", loc);
  return synced && sync?.status === "corrected" ? t("syncCorrectedFull", loc) : null;
}

/** The one reason a person is told (`linea_sync::session::SyncStatus`). */
function lacksSpace(sync: SyncStatus | null): boolean {
  return sync?.status === "unavailable" && sync.reason === "no-space";
}

/**
 * The percent a running sync knows (preparing the model), which the pill's ring shows filled to it, or
 * `null`, where the ring spins: one rule by the data.
 */
export function syncPillPercent(sync: SyncStatus | null): number | null {
  return sync?.status === "preparing" ? Math.min(100, Math.max(0, sync.percent)) : null;
}

/** The step of a running sync, or `null` once it has ended (corrected or unavailable) or before it starts. */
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
 * pill was: the word of an ended sync over timed lyrics ("Synced", "Your computer is out of space"),
 * which tells something once and then leaves the lyrics alone. A running sync's pill stays while it
 * runs, and lyrics without timing keep saying so (the reason their lines are grey).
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

/** What the pill is given: the lyrics there are and their sync; and, with the lyrics on the clip, which has no panel to say how
 *  they are, that too. */
export interface PillInput {
  /** The shown lines: a new array per track and per change of their times (`applyState` keeps it
   *  otherwise), so a cue starts again for each track even when its text is the same. */
  lines: readonly unknown[];
  synced: boolean;
  sync: SyncStatus | null;
  onClip: { phase: LyricsPhase; cause: NoLyricsCause; retrying: boolean } | null;
}

/** The pill as drawn. `cue`: it goes after `SYNC_CUE_MS`; `retry`: it has "Try again". */
export interface PillFace {
  text: string;
  kind: "working" | "done" | "plain";
  label: string | null;
  percent: number | null;
  cue: boolean;
  retry: boolean;
}

/**
 * The one pill of the window. Over a list it is the sync's (`syncPill`). With the lyrics on the clip it also says what the
 * list's own screen would: that they are looked for, that there are none or that they have no timing, which is told once and
 * leaves the clip alone, and that they did not load, which stays with its "Try again" until that is pressed.
 */
export function pillFace({ lines, synced, sync, onClip }: PillInput, loc: Locale = locale()): PillFace | null {
  const plain = { label: null, percent: null, cue: false, retry: false } as const;
  if (onClip !== null && lines.length === 0) {
    if (onClip.phase === "resolving") return { ...plain, text: t("loadingLyrics", loc), kind: "working" };
    if (onClip.phase !== "none") return null;
    if (onClip.cause === "stalled") {
      return onClip.retrying ? { ...plain, text: t("tryingAgain", loc), kind: "working" } : { ...plain, text: t("stalledTitle", loc), kind: "plain", retry: true };
    }
    return { ...plain, text: t("noLyricsShort", loc), kind: "plain", cue: true };
  }
  const text = syncPill(lines.length > 0, synced, sync, loc);
  if (text === null) return null;
  const kind = syncPillKind(synced, sync);
  return { text, kind, label: syncPillLabel(synced, sync, loc), percent: syncPillPercent(sync), cue: syncPillIsCue(synced, sync) || (onClip !== null && !synced && kind !== "working"), retry: false };
}
