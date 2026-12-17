import { afterAll, describe, expect, test } from "bun:test";
import { startLrclibFake } from "./lrclib-fake";

const PORT = 47931;
const fake = startLrclibFake(PORT, [
  { title: "Plain", artist: "A", durationMs: 1000, lrc: "" },
  { title: "Photo", artist: "B", durationMs: 1000, lrc: "", coverFile: "tests/fixtures/covers/dirty-wings.jpg" },
]);
afterAll(() => fake.stop());

describe("lrclib fake covers", () => {
  test("a_track_without_coverFile_gets_the_generated_png", async () => {
    const res = await fetch(`http://127.0.0.1:${PORT}/cover/0/100x100bb.png`);
    expect(res.headers.get("content-type")).toBe("image/png");
  });

  test("coverFile_is_served_as_jpeg", async () => {
    const res = await fetch(`http://127.0.0.1:${PORT}/cover/1/100x100bb.png`);
    expect(res.headers.get("content-type")).toBe("image/jpeg");
    const bytes = new Uint8Array(await res.arrayBuffer());
    expect([bytes[0], bytes[1]]).toEqual([0xff, 0xd8]);
  });

  test("a_missing_coverFile_fails_at_setup_with_its_name", () => {
    expect(() => startLrclibFake(PORT + 1, { title: "X", artist: "Y", durationMs: 1, lrc: "", coverFile: "tests/fixtures/covers/nope.jpg" })).toThrow("nope.jpg");
  });
});
