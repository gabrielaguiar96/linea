/** The lines under each line of the lyrics, by its id, in the order they stack: how it reads in Latin letters, then what it
 *  says in the person's language. */
export type AuxLines = Record<string, string[]>;

type ByLine = Record<string, string> | null | undefined;

/** `romanization` and `translation` as the surfaces take them. `prev` when nothing changed, so the list does not render again
 *  at each state (4 Hz); `null` with nothing to show. */
export function auxLines(prev: AuxLines | null, romanization: ByLine, translation: ByLine): AuxLines | null {
  const next: AuxLines = {};
  for (const lines of [romanization, translation]) {
    for (const [id, text] of Object.entries(lines ?? {})) (next[id] ??= []).push(text);
  }
  const ids = Object.keys(next);
  if (ids.length === 0) return null;
  const same = prev !== null && Object.keys(prev).length === ids.length && ids.every((id) => prev[id]?.length === next[id].length && next[id].every((text, i) => prev[id][i] === text));
  return same ? prev : next;
}
