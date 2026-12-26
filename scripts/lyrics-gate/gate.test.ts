import { expect, test } from "bun:test";
import { answers, sourceOf } from "./sources";
import { confused, outcome, type Row } from "./table";

const row = (more: Partial<Row>): Row => ({
  id: "1", kind: "", holdout: false, title: "Song", artist: "Artist", song: "Song", by: "Artist", verdict: "certa", like: 90, origin: "lrclib",
  foundTitle: "Song", foundArtist: "Artist", synced: true, timing: "provider", sameLength: true, lengthMs: 1, catalogMs: 1, identity: "a", failed: false, elapsedMs: 1, ...more,
});

test("only an answer to the question is kept", () => {
  for (const [status, body] of [[429, "{}"], [503, "{}"], [200, "<html>"], [200, '{"code":405}']] as const) expect(answers(status, body)).toBe(false);
  for (const [status, body] of [[200, "[]"], [200, '{"code":200}'], [404, '{"code":404}'], [400, '{"error":"duration"}']] as const) expect(answers(status, body)).toBe(true);
});

test("each question goes to its source", () => {
  expect(["/api/get?track_name=a", "/api/search?q=a", "/api/search/get?s=a", "/api/song/lyric?id=1", "/youtubei/v1/next"].map(sourceOf)).toEqual(["lrclib", "lrclib", "netease", "netease", "music"]);
});

test("what the person sees, and the songs taken for one", () => {
  expect(outcome(row({}))).toBe("certa, tempo da mesma gravação");
  expect(outcome(row({ sameLength: false }))).toBe("certa, tempo de outra gravação");
  expect(outcome(row({ synced: false }))).toBe("certa, sem destacar verso");
  expect(outcome(row({ verdict: "de outra música" }))).toBe("de outra música");
  expect(confused([row({}), row({ id: "2" }), row({ id: "3", song: "Other" })]).map(([a, b]) => [a.id, b.id])).toEqual([["1", "3"], ["2", "3"]]);
});
