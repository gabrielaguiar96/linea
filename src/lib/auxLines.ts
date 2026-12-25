/** The lines under each line of the lyrics, by its id, in the order they stack: how it reads in Latin letters, and then,
 *  once there is one, its translation. */
export type AuxLines = Record<string, string[]>;

/** `romanization` as the surfaces take it. `prev` when nothing changed, so the list does not render again at each state
 *  (4 Hz); `null` with nothing to show. */
export function auxLines(prev: AuxLines | null, romanization: Record<string, string> | null | undefined): AuxLines | null {
  const read = Object.entries(romanization ?? {});
  if (read.length === 0) return null;
  const same = prev !== null && Object.keys(prev).length === read.length && read.every(([id, text]) => prev[id]?.length === 1 && prev[id][0] === text);
  return same ? prev : Object.fromEntries(read.map(([id, text]) => [id, [text]]));
}
