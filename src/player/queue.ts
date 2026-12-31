// Origem: lyric-overlay-plus 88cc64d6:src/lib/queue.ts (de `upcomingItems` fica só a conta do "a seguir"; a lista mostra a fila inteira)
import type { StringKey } from "../lib/i18n";
import { LIST } from "../lib/look";
import type { PlayerStatus, QueueItem, Unplayable, WirePlayer } from "../lib/state";
import { THUMB } from "./thumb";

/** Why an item cannot play, as said under it in the queue and, for the current item, in the strip under the video. */
export const UNPLAYABLE_REASONS: Record<Unplayable, StringKey> = {
  invalid: "unplayableInvalid",
  html5: "unplayableHtml5",
  "not-found": "unplayableNotFound",
  "embed-blocked": "unplayableEmbedBlocked",
};

/** What each failure of the YouTube Music page says (`Failure::reason`, `ytmusic-crashed` and the queue's own
 *  `UNPLAYABLE_RUN`, Rust), and `sound-gone`, the computer's own sound, in the video's place and with "Try again"; any other (an error code nobody knows,
 *  `player-error-<n>`) says only that the player failed, in the strip. */
export const PAGE_FAILURES: Partial<Record<string, StringKey>> = {
  "ytmusic-offline": "ytmusicOffline",
  "ytmusic-changed": "ytmusicChanged",
  "ytmusic-refused": "ytmusicRefused",
  "ytmusic-crashed": "ytmusicCrashed",
  "ytmusic-consent": "consentAsked",
  "unplayable-run": "ytmusicRefusedRun",
  "sound-gone": "soundGone",
};

/** What the button beside a failure says: playing again leads to YouTube's question, when that is what holds the song. */
export const againKey = (status: PlayerStatus | undefined): StringKey => (status?.status === "failed" && status.reason === "ytmusic-consent" ? "consentAnswer" : "retry");

/** An item's title and channel to show: `null` where there is none, or only the video's id stands for it, which says
 *  nothing to a person. */
export function shownText(item: Pick<QueueItem, "videoId">, text: string | null | undefined): string | null {
  const shown = text?.trim() ?? "";
  return shown === "" || shown === item.videoId ? null : shown;
}

/** How many items come after the one playing, chosen or automatic. */
export function upNextCount(queue: readonly QueueItem[], current: number | null): number {
  return queueSections(queue, current).next.length;
}

/** The current index when it points inside the queue, `null` otherwise (nothing playing, or a stale index). */
function currentInQueue(queue: readonly QueueItem[], current: number | null): number | null {
  return current !== null && current >= 0 && current < queue.length ? current : null;
}

/**
 * The queue split for its sections: what played, what plays now, what the person chose to come and, after it, the last
 * `automatic` ones, similar songs (indexes, the ones the queue commands take). With nothing playing, or an index outside
 * the queue, every item is still to come.
 */
export function queueSections(queue: readonly QueueItem[], current: number | null, automatic = 0): { played: number[]; now: number | null; next: number[]; automatic: number[] } {
  const indexes = queue.map((_, i) => i);
  const at = currentInQueue(queue, current);
  const waits = at === null ? 0 : at + 1;
  const from = Math.max(waits, queue.length - automatic);
  return { played: indexes.slice(0, at ?? 0), now: at, next: indexes.slice(waits, from), automatic: indexes.slice(from) };
}

/** What Linea's player says of the songs that go on after the chosen ones. */
export type Radio = Pick<WirePlayer, "autoplay" | "automatic" | "radio">;

/** What the "Autoplay" section says while it has no song; `null`: it is off, or not looking for any yet. */
export function radioNote({ autoplay, automatic, radio }: Radio): StringKey | null {
  if (!autoplay || automatic > 0 || radio === "idle") return null;
  return { loading: "radioLoading", empty: "radioEmpty", failed: "ytmusicOffline" }[radio] as StringKey;
}

/** A queue section's heading (`QueuePanel`): its line and the padding above and below it, 31 px. */
export const QUEUE_HEADING = LIST.sectionPadTop + LIST.sectionLine + LIST.sectionPadBottom;
/** A queue row (`QueueRow`): the 56 px picture and the padding above and below it, 68 px. */
export const QUEUE_ROW = THUMB.song.height + 2 * LIST.rowPadY;

/**
 * Below the video, the room above the queue's first heading, as drawn: lote 2, frame 6 puts the heading's
 * caps 52 px under the times' baseline, 33 more than the panel's top gives. Only what the panel's height
 * leaves over that heading and one whole row, so the list stays usable. Beside the video the panel starts under the top bar, with none.
 */
export const QUEUE_LEAD_BELOW = 33;

/** The room above the queue's first heading in a panel `panelHeight` tall, by the layout. */
export function queueLead(mode: "beside" | "below" | "column" | "over", panelHeight: number): number {
  if (mode !== "below") return 0;
  return Math.max(0, Math.min(QUEUE_LEAD_BELOW, Math.floor(panelHeight - QUEUE_HEADING - QUEUE_ROW)));
}
