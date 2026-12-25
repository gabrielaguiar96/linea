import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { type Part, partOf, partedTest } from "./parts";

/** The tests of a suite of seven that a part runs, where the third is of another system. */
function ran(part: Part | null, thirdHere = false) {
  const [done, skipped]: string[][] = [[], []];
  const suite = partedTest(part, Object.assign((name: string) => void done.push(name), { skip: (name: string) => void skipped.push(name) }));
  for (const name of ["a", "b", "c", "d", "e", "f", "g"]) (name === "c" ? suite.if(thirdHere) : suite)(name, () => {});
  expect([...done, ...skipped].sort()).toEqual(["a", "b", "c", "d", "e", "f", "g"]);
  return done;
}

test("each_test_is_in_exactly_one_part", () => {
  for (const of of [1, 2, 3, 4, 7, 9]) {
    const parts = Array.from({ length: of }, (_, i) => ran({ index: i + 1, of }, true));
    expect(parts.flat().sort()).toEqual(["a", "b", "c", "d", "e", "f", "g"]);
  }
});

test("a_test_of_another_system_moves_no_other_one", () => {
  expect(ran({ index: 2, of: 2 }, true)).toEqual(["b", "c", "f", "g"]);
  expect(ran({ index: 2, of: 2 })).toEqual(["b", "f", "g"]);
  expect(ran({ index: 1, of: 2 }, true)).toEqual(["a", "d", "e"]);
  expect(ran({ index: 1, of: 2 })).toEqual(["a", "d", "e"]);
});

test("no_part_is_the_whole_suite", () => {
  expect(ran(partOf(undefined), true)).toHaveLength(7);
});

test("a_part_that_is_none_is_an_error", () => {
  for (const said of ["", "0/2", "3/2", "1", "1/0", "1/2/3", " 1/2", "a/b"]) expect(() => partOf(said)).toThrow("LINEA_E2E_PART");
  expect(partOf("2/4")).toEqual({ index: 2, of: 4 });
});

// A part with no machine is a part of the suite nobody runs.
test("the_workflow_runs_every_part_once_on_each_system", () => {
  type Job = { strategy?: { matrix: { include: { part?: string }[] } } };
  const { jobs } = Bun.YAML.parse(readFileSync(join(import.meta.dir, "../../.github/workflows/player.yml"), "utf8")) as { jobs: Record<string, Job> };
  for (const system of ["linux", "macos", "windows"]) {
    const parts = jobs[`player-${system}`].strategy!.matrix.include.flatMap(({ part }) => part ?? []).map((part) => partOf(part)!);
    const { of } = parts[0];
    expect([system, parts]).toEqual([system, Array.from({ length: of }, (_, i) => ({ index: i + 1, of }))]);
  }
});
