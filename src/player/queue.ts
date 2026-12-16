// Origem: lyric-overlay-plus 88cc64d6:src/lib/queue.ts (de `upcomingItems` fica só a conta do "a seguir"; a lista mostra a fila inteira)
import type { QueueItem } from "../lib/state";

/**
 * How many items come after the one playing: the N of "Up next · N".
 *
 * The old `upcomingItems` dropped the current item and everything before it from the list. Linea's
 * local queue keeps them on screen (a played item can be played again, moved or removed, and each
 * row's index is the one the queue commands take), so only the count is kept: the header says what
 * is still to come. With nothing playing, every item is still to come.
 */
export function upNextCount(queue: readonly QueueItem[], current: number | null): number {
  if (current === null || current < 0 || current >= queue.length) return queue.length;
  return queue.length - current - 1;
}

/**
 * The queue split for its sections: what played, what plays now and what is still to come (indexes,
 * the ones the queue commands take). With nothing playing, or an index outside the queue, every item
 * is still to come.
 */
export function queueSections(queue: readonly QueueItem[], current: number | null): { played: number[]; now: number | null; next: number[] } {
  const indexes = queue.map((_, i) => i);
  if (current === null || current < 0 || current >= queue.length) return { played: [], now: null, next: indexes };
  return { played: indexes.slice(0, current), now: current, next: indexes.slice(current + 1) };
}
