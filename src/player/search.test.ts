import { describe, expect, test } from "bun:test";
import type { SearchResult } from "../lib/state";
import { createSearchSession, type SearchView } from "./search";

const RESULT: SearchResult = { videoId: "OA2YUsJyQI0", title: "the cure", channel: "Olivia Rodrigo", durationMs: 214_000, thumbnailUrl: null, kind: "video" };

describe("search session", () => {
  test("the_search_survives_a_tab_switch", async () => {
    const asked: string[] = [];
    const session = createSearchSession(async (query) => {
      asked.push(query);
      return [RESULT];
    });
    // The search tab mounts, searches, then the person goes to the lyrics: the tab unmounts.
    let shown: SearchView | null = null;
    const leave = session.subscribe((view) => (shown = view));
    session.setQuery("  the cure ");
    await session.run();
    expect(shown!.results).toEqual([RESULT]);
    leave();
    // Back on the search tab: the same query and results, and no new search.
    let back: SearchView | null = null;
    session.subscribe((view) => (back = view));
    expect(back!.query).toBe("  the cure ");
    expect(back!.results).toEqual([RESULT]);
    expect(asked).toEqual(["the cure"]);
  });

  test("a_cleared_search_is_as_new_and_what_was_on_its_way_does_not_land", async () => {
    let answer: (results: SearchResult[]) => void = () => {};
    const session = createSearchSession((_query) => new Promise((resolve) => (answer = resolve)));
    session.setQuery("first");
    const run = session.run();
    session.clear();
    answer([RESULT]);
    await run;
    expect(session.get()).toEqual({ query: "", results: null, error: null, searching: false });
  });

  test("a_search_that_failed_goes_again_with_what_it_had", async () => {
    const asked: string[] = [];
    let fails = true;
    const session = createSearchSession(async (query) => {
      asked.push(query);
      if (fails) throw "network";
      return [RESULT];
    });
    session.setQuery("the cure");
    await session.run();
    expect(session.get()).toMatchObject({ error: "network", results: null });
    session.setQuery(""); // the field emptied over the error
    fails = false;
    await session.retry();
    expect(session.get()).toEqual({ query: "the cure", results: [RESULT], error: null, searching: false });
    session.setQuery("another"); // what is written now is what goes
    await session.retry();
    expect(asked).toEqual(["the cure", "the cure", "another"]);
  });

  test("only the last search lands", async () => {
    const answers: ((results: SearchResult[]) => void)[] = [];
    const session = createSearchSession((_query) => new Promise((resolve) => answers.push(resolve)));
    session.setQuery("first");
    const first = session.run();
    session.setQuery("second");
    const second = session.run();
    answers[1]([{ ...RESULT, videoId: "second" }]);
    await second;
    answers[0]([{ ...RESULT, videoId: "first" }]);
    await first;
    expect(session.get().results?.map((r) => r.videoId)).toEqual(["second"]);
    expect(session.get().searching).toBe(false);
  });

  test("an error is the command's code and clears the results", async () => {
    let fail = false;
    const session = createSearchSession(async () => {
      if (fail) throw "changed";
      return [RESULT];
    });
    session.setQuery("q");
    await session.run();
    fail = true;
    await session.run();
    expect(session.get()).toMatchObject({ results: null, error: "changed", searching: false });
  });

  test("an empty query and the rig never search", async () => {
    let calls = 0;
    const live = createSearchSession(async () => {
      calls += 1;
      return [];
    });
    live.setQuery("   ");
    await live.run();
    const rig = createSearchSession(null, { query: "the cure", results: [RESULT] });
    await rig.run();
    expect(calls).toBe(0);
    expect(rig.get()).toMatchObject({ query: "the cure", results: [RESULT], searching: false });
  });

  test("the_rig_can_start_searching_or_failed", () => {
    expect(createSearchSession(null, { query: "x", searching: true }).get().searching).toBe(true);
    expect(createSearchSession(null, { error: "network" }).get().error).toBe("network");
    expect(createSearchSession(null, null).get()).toEqual({ query: "", results: null, error: null, searching: false });
  });
});
