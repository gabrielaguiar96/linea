import { afterAll, describe, expect, test } from "bun:test";
import { startLrclibFake } from "./lrclib-fake";

// Not the bridge's (17931): a Linea may be open on this machine.
const PORT = 17939;
const fake = startLrclibFake(PORT, [
  { title: "Plain", artist: "A", durationMs: 1000, lrc: "" },
  { title: "Photo", artist: "B", durationMs: 1000, lrc: "", coverFile: "tests/fixtures/covers/dirty-wings.jpg" },
  { title: "Held", artist: "C", durationMs: 1000, lrc: "[00:01.00] held line", down: true },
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

describe("lrclib fake down until released", () => {
  const get = () => fetch(`http://127.0.0.1:${PORT}/api/get?track_name=Held&artist_name=C`);

  test("a_down_track_fails_every_lookup_until_the_test_releases_it", async () => {
    // However many lookups come (the app's own retries, the button's), each is a 503 while it is down.
    for (let i = 0; i < 3; i += 1) expect((await get()).status).toBe(503);
    expect(fake.hits()).toBe(0);
    fake.release("Held");
    const res = await get();
    expect(res.status).toBe(200);
    expect(((await res.json()) as { syncedLyrics: string }).syncedLyrics).toBe("[00:01.00] held line");
    expect(fake.hits()).toBe(1);
  });

  test("releasing_a_track_the_fake_does_not_know_throws", () => {
    expect(() => fake.release("Nope")).toThrow("Nope");
  });
});
