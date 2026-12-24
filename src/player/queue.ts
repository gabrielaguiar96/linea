// Origem: lyric-overlay-plus 88cc64d6:src/lib/queue.ts (de `upcomingItems` fica só a conta do "a seguir"; a lista mostra a fila inteira)
import type { StringKey } from "../lib/i18n";
import { LIST } from "../lib/look";
import type { QueueItem, Unplayable, WirePlayer } from "../lib/state";
import { THUMB } from "./thumb";

/** Why an item cannot play, as said under it in the queue and, for the current item, in the strip under the video. */
export const UNPLAYABLE_REASONS: Record<Unplayable, StringKey> = {
  invalid: "unplayableInvalid",
  html5: "unplayableHtml5",
  "not-found": "unplayableNotFound",
  "embed-blocked": "unplayableEmbedBlocked",
};

/** What each failure says with the YouTube Music page as the player (`Failure::reason`, `ytmusic-crashed` and the
 *  queue's own `UNPLAYABLE_RUN`, Rust), in the video's place and with "Try again"; any other is the frame's, said in the
 *  strip. */
export const PAGE_FAILURES: Partial<Record<string, StringKey>> = {
  "ytmusic-offline": "ytmusicOffline",
  "ytmusic-changed": "ytmusicChanged",
  "ytmusic-refused": "ytmusicRefused",
  "ytmusic-crashed": "ytmusicCrashed",
  "unplayable-run": "ytmusicRefusedRun",
};

/** How many items come after the one playing: the N of "Up next · N" (`queueSections`' `next`). */
export function upNextCount(queue: readonly QueueItem[], current: number | null): number {
  return queueSections(queue, current).next.length;
}

/**
 * Whether the player was asked for a video: a current item, or a player that is past idle. Before that the
 * YouTube mode shows the empty cover in the video's place (never over a player: none is mounted), and with
 * an empty queue it opens on the search.
 */
export function videoAsked(player: Pick<WirePlayer, "current" | "status"> | null): boolean {
  return player !== null && (player.current !== null || player.status.status !== "idle");
}

/** The tab the YouTube mode opens on: the search when there is nothing in the queue to play, the lyrics otherwise. */
export function openingPanel(player: Pick<WirePlayer, "queue" | "current" | "status"> | null): "lyrics" | "search" {
  return (player?.queue.length ?? 0) === 0 && !videoAsked(player) ? "search" : "lyrics";
}

/** The current index when it points inside the queue, `null` otherwise (nothing playing, or a stale index). */
function currentInQueue(queue: readonly QueueItem[], current: number | null): number | null {
  return current !== null && current >= 0 && current < queue.length ? current : null;
}

/**
 * The queue split for its sections: what played, what plays now and what is still to come (indexes,
 * the ones the queue commands take). With nothing playing, or an index outside the queue, every item
 * is still to come.
 */
export function queueSections(queue: readonly QueueItem[], current: number | null): { played: number[]; now: number | null; next: number[] } {
  const indexes = queue.map((_, i) => i);
  const at = currentInQueue(queue, current);
  if (at === null) return { played: [], now: null, next: indexes };
  return { played: indexes.slice(0, at), now: at, next: indexes.slice(at + 1) };
}

/** A queue section's heading (`QueuePanel`): its line and the padding above and below it, 31 px. */
export const QUEUE_HEADING = LIST.sectionPadTop + LIST.sectionLine + LIST.sectionPadBottom;
/** A queue row (`QueueRow`): the 72 px thumbnail and the padding above and below it, 88 px. */
export const QUEUE_ROW = THUMB.height + 2 * LIST.rowPadY;

/**
 * Below the video, the room above the queue's first heading, as drawn: lote 2, frame 6 puts the heading's
 * caps 52 px under the times' baseline, 33 more than the panel's top gives. Only what the panel's height
 * leaves over that heading and one whole row, so the list stays usable: 27 at the mode's 146 px minimum
 * (`BELOW_PANEL_MIN`). Beside the video the panel starts under the top bar, with none.
 */
export const QUEUE_LEAD_BELOW = 33;

/** The room above the queue's first heading in a panel `panelHeight` tall, by the layout. */
export function queueLead(mode: "beside" | "below", panelHeight: number): number {
  if (mode !== "below") return 0;
  return Math.max(0, Math.min(QUEUE_LEAD_BELOW, Math.floor(panelHeight - QUEUE_HEADING - QUEUE_ROW)));
}
