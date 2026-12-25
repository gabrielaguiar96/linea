import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const WORKFLOWS = join(import.meta.dir, "../../.github/workflows");

// GitHub keeps 10 GB of a repository's caches and drops what was used the longest ago. With one of some 800 MB for each job
// there was never one left for the next run, and every machine compiled every dependency again (2026-12-25).
test("each_cache_of_dependencies_is_kept_by_one_job_and_taken_by_the_others", () => {
  type Step = { uses?: string; with?: Record<string, unknown> };
  type Env = Record<string, string>;
  type Job = { env?: Env; steps?: Step[]; strategy?: { matrix?: { include?: Record<string, string>[] } } };
  const [kept, taken]: string[][] = [[], []];
  // rust-cache tells caches apart by these of the environment too: a job with another value would never find the one it names.
  const told: Record<string, Set<string>> = {};
  for (const file of readdirSync(WORKFLOWS)) {
    const { env, jobs } = Bun.YAML.parse(readFileSync(join(WORKFLOWS, file), "utf8")) as { env?: Env; jobs: Record<string, Job> };
    for (const [name, job] of Object.entries(jobs)) {
      for (const step of job.steps ?? []) {
        if (!step.uses?.startsWith("Swatinem/rust-cache@")) continue;
        const { "shared-key": key, "save-if": saves } = step.with ?? {};
        expect([file, name, typeof key]).toEqual([file, name, "string"]);
        const machines = job.strategy?.matrix?.include ?? [{}];
        const keys = machines.map((machine) => (key as string).replace(/\$\{\{ matrix\.(\w+) \}\}/g, (_, word) => machine[word]));
        const cargos = Object.entries({ ...env, ...job.env }).filter(([word]) => /^(CARGO|CC|CFLAGS|CXX|CMAKE|RUST)/.test(word));
        for (const one of keys) (told[one] ??= new Set()).add(JSON.stringify(cargos.sort()));
        (saves === false ? taken : kept).push(...keys);
      }
    }
  }
  expect(Object.entries(told).filter(([, ways]) => ways.size > 1)).toEqual([]);
  expect(kept.length).toBeGreaterThan(0);
  expect(kept.sort()).toEqual([...new Set(kept)]);
  expect(taken.filter((key) => !kept.includes(key))).toEqual([]);
});
