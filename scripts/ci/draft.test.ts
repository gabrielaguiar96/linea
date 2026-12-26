import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const WORKFLOWS = join(import.meta.dir, "../../.github/workflows");
type Job = { if?: string; needs?: string | string[] };
type Workflow = { concurrency: { group: string }; on: Record<string, { types?: string[] } | null>; jobs: Record<string, Job> };

/** What no pull request waits for: GitHub's Macs are few, so these run on `main`, and before the merge on a Mac of ours. */
const ON_MAIN = ["asr/asr-macos", "player/build-macos"];
/** What every push runs. The rest waits for a pull request marked ready, which is the only kind that can be merged. */
const EVERY_PUSH = ["ci/web", "ci/types", "ci/server", "ci/core", "ci/app-lint", "ci/app-tests", "extension/extension-package"];

test("a_draft_runs_only_what_is_quick_and_one_marked_ready_runs_it_all", () => {
  const always: string[] = [];
  const later: string[] = [];
  for (const file of readdirSync(WORKFLOWS)) {
    const { concurrency, on, jobs } = Bun.YAML.parse(readFileSync(join(WORKFLOWS, file), "utf8")) as Workflow;
    if (!on || !("pull_request" in on)) continue;
    // By itself GitHub does not start one that is marked ready.
    expect([file, on.pull_request?.types]).toEqual([file, ["opened", "synchronize", "reopened", "ready_for_review"]]);
    // One group for both, and the run of a push still a draft cancels the one of the mark that came with it.
    expect([file, concurrency.group]).toEqual([file, expect.stringContaining("github.event.pull_request.draft")]);
    const waits = (name: string): boolean => {
      const { if: condition = "", needs = [] } = jobs[name];
      if (condition.includes("!github.event.pull_request.draft") || /^github\.event_name (== 'workflow_dispatch'|!= 'pull_request')$/.test(condition)) return true;
      return [needs].flat().some(waits) && !condition.includes("always()");
    };
    always.push(...Object.keys(jobs).filter((name) => !waits(name)).map((name) => `${file.replace(".yml", "")}/${name}`));
    later.push(...Object.keys(jobs).filter((name) => jobs[name].if === "github.event_name != 'pull_request'").map((name) => `${file.replace(".yml", "")}/${name}`));
    // It runs after the merge, or nowhere.
    if (later.some((name) => name.startsWith(`${file.replace(".yml", "")}/`))) expect([file, "push" in on]).toEqual([file, true]);
  }
  expect(later.sort()).toEqual(ON_MAIN);
  expect(always.sort()).toEqual(EVERY_PUSH.sort());
});
