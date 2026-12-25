// A suite divided among machines: `LINEA_E2E_PART=2/4` runs the second of four parts of a file's tests, and unset, all of
// them. The tests are dealt in the order they are written, one to each part and then back from the last (1 2 3 4 4 3 2 1), so
// each is in exactly one, and neighbours, which tend to take as long as each other, are apart; one that a system leaves out
// (`test.if`) is dealt all the same, which keeps the parts the same on every system. Only for a suite whose tests each start
// from nothing (`reset()`): no test may count on the one before it.
import { test } from "bun:test";

export type Part = { index: number; of: number };

export function partOf(said: string | undefined): Part | null {
  if (said === undefined) return null;
  const [, index, of] = (/^([1-9]\d?)\/([1-9]\d?)$/.exec(said) ?? []).map(Number);
  if (!index || !of || index > of) throw new Error(`LINEA_E2E_PART must be like 2/4 (got ${JSON.stringify(said)})`);
  return { index, of };
}

type Body = () => void | Promise<unknown>;
type Define = (name: string, body: Body, limit?: number) => void;
type Test = Define & { if: (condition: boolean) => Define };
type Runner = { (name: string, body: Body, limit?: number): void; skip: Define };

/** `test`, for the tests of this part; those of the others are said as skipped. */
export function partedTest(part: Part | null = partOf(process.env.LINEA_E2E_PART), run: Runner = test as unknown as Runner): Test {
  let dealt = 0;
  const next = (of: number) => {
    const at = dealt++ % (2 * of);
    return at < of ? at + 1 : 2 * of - at;
  };
  const when = (condition: boolean): Define => (name, body, limit) => {
    const mine = part === null || next(part.of) === part.index;
    (mine && condition ? run : run.skip)(name, body, limit);
  };
  return Object.assign(when(true), { if: when });
}
