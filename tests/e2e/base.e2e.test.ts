// End-to-end over the control CLI, against a running dev build (`--features control`).
// Runs only with LINEA_E2E=1, normally through scripts/headless/run-linux.sh (Xvfb, no audio), with
// the lyric sources on a local fake (lyrics-fake.ts): its time limits measure the app.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { run } from "../../tools/linea-ctl";
import { startLyricsFake } from "./lyrics-fake";
import { okWith } from "./ctl-ok";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
/** `ctl` that must work: a failure says the app's answer. */
const ctlOk = okWith(ctl);

type State = { activeLine: number | null; lyrics: { status: string }; artwork?: { status: string; url: string | null } };
const state = async () => (await ctl("state")).output as State;

async function domContains(needles: string[], timeoutMs = 2_000): Promise<string> {
  const deadline = Date.now() + timeoutMs;
  let html = "";
  while (Date.now() < deadline) {
    html = ((await ctl("dom")).output as { html?: string })?.html ?? "";
    if (needles.every((n) => html.includes(n))) return html;
    await Bun.sleep(150);
  }
  return html;
}

describe.if(process.env.LINEA_E2E === "1")("base, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  beforeAll(() => {
    lyrics = startLyricsFake();
  });
  afterAll(() => lyrics?.stop());

  test("a known track shows lyrics in under 3 s with an active line", async () => {
    await ctl("fake", "--title", "the cure", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "60000");
    const started = Date.now();
    const waited = await ctl("wait", "--state", "found", "--timeout", "3000");
    expect(waited.code).toBe(0);
    expect(Date.now() - started).toBeLessThanOrEqual(3_000);
    expect((await state()).activeLine).not.toBeNull();
    const html = await domContains(['data-lyrics-state="found"', 'data-active="true"']);
    expect(html).toContain('data-lyrics-state="found"');
    expect(html).toContain('data-active="true"');
    // The fake's lyrics, never LRCLIB's (the ui e2e, run in the same app, may have fetched them first).
    expect(html).toContain("the cure line");
  }, 20_000);

  test("the cover comes from the local iTunes and is shown", async () => {
    // The runners point LINEA_ITUNES_URL at the lyrics fake, which answers the cover searches too.
    expect(process.env.LINEA_ITUNES_URL ?? process.env.LINEA_LRCLIB_URL).toBeTruthy();
    let artwork: State["artwork"];
    for (let i = 0; i < 50; i += 1) {
      artwork = (await state()).artwork;
      if (artwork?.status === "found") break;
      await Bun.sleep(100);
    }
    expect(artwork?.status).toBe("found");
    expect(artwork?.url).toStartWith(`${process.env.LINEA_LRCLIB_URL}/cover/`);
    // Through `artwork_data_url`, as a `data:` image (the CSP allows no other).
    const html = await domContains(['src="data:image/png;base64,']);
    expect(html).toContain('src="data:image/png;base64,');
  }, 20_000);

  test("pause freezes the active line", async () => {
    await ctl("action", "pause");
    const first = (await ctl("state")).output as Record<string, unknown>;
    const before = (first as State).activeLine;
    await Bun.sleep(2_000);
    const second = (await ctl("state")).output as Record<string, unknown>;
    if ((second as State).activeLine !== before) {
      const brief = (s: Record<string, unknown>) => JSON.stringify({ np: s.nowPlaying, pos: s.positionMs, line: s.activeLine, lyrics: (s.lyrics as { status: string; document?: { trackTitle?: string } }).status, doc: (s.lyrics as { document?: { trackTitle?: string } }).document?.trackTitle });
      console.log("DEBUG before", brief(first));
      console.log("DEBUG after", brief(second));
    }
    expect((second as State).activeLine).toBe(before);
  }, 10_000);

  test("seek to 0 is before the first verse", async () => {
    await ctl("action", "seek", "0");
    expect((await state()).activeLine).toBeNull();
  }, 10_000);

  test("an unknown track ends in not-found", async () => {
    await ctl("fake", "--title", "zzqx linea sem letra", "--artist", "Ninguém", "--duration", "180000", "--position", "0");
    const waited = await ctl("wait", "--state", "not-found", "--timeout", "3500");
    expect(waited.code).toBe(0);
    const html = await domContains(['data-lyrics-state="not-found"']);
    expect(html).toContain('data-lyrics-state="not-found"');
  }, 20_000);

  test("an action with nothing playing is refused", async () => {
    await ctlOk("fake", "--clear");
    const refused = await ctl("action", "pause");
    expect(refused.code).toBe(1);
    expect(refused.output).toEqual({ error: "not applied" });
  }, 10_000);
});
