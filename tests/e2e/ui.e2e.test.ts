// The floating window in the background (Xvfb, no audio), driven by the control CLI only:
// sizes pick the surfaces, the buttons drive the player, the active line follows the clock.
// Runs with LINEA_E2E=1 through scripts/headless/run-linux.sh, like base.e2e.test.ts.
import { describe, expect, test } from "bun:test";
import { run } from "../../tools/linea-ctl";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 47900);
const ctl = (...argv: string[]) => run(argv, { port });
type State = { nowPlaying: { title: string; playing: boolean } | null; lyrics: { status: string } };
const state = async () => (await ctl("state")).output as State;
const dom = async () => ((await ctl("dom")).output as { html?: string })?.html ?? "";
const windowSize = async () => (await ctl("window")).output as { width: number; height: number };

async function until(condition: () => Promise<boolean>, timeoutMs: number): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}

const surfaceIs = (surface: string) => until(async () => (await dom()).includes(`data-surface="${surface}"`), 3_000);
const activeLine = async () => /data-line="([^"]+)"[^>]*data-active="true"/.exec(await dom())?.[1] ?? null;

async function play(title: string, positionMs: number, status = "found") {
  await ctl("fake", "--title", title, "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", String(positionMs));
  expect((await ctl("wait", "--state", status, "--timeout", "8000")).code).toBe(0);
}

describe.if(process.env.LINEA_E2E === "1" && process.platform === "linux")("floating window, in the background", () => {
  test("each_size_shows_its_surface", async () => {
    await play("the cure", 60_000);
    for (const [size, surface] of [["420x640", "column"], ["820x480", "wide"], ["600x90", "bar"], ["600x600", "column"]] as const) {
      expect((await ctl("window", "--size", size)).code).toBe(0);
      expect(await surfaceIs(surface)).toBe(true);
    }
  }, 30_000);

  test("no lyrics turns the window into the fixed mini-player, and back", async () => {
    await play("zzqx linea sem letra", 0, "not-found");
    expect(await surfaceIs("nolyrics")).toBe(true);
    expect(await until(async () => {
      const { width, height } = await windowSize();
      return width === 320 && height === 590;
    }, 3_000)).toBe(true);
    await play("the cure", 60_000);
    expect(await until(async () => {
      const { width, height } = await windowSize();
      return width === 600 && height === 600;
    }, 3_000)).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
  }, 30_000);

  test("transport_buttons_drive_the_player", async () => {
    await play("the cure", 60_000);
    expect((await state()).nowPlaying?.playing).toBe(true);
    expect((await ctl("click", "[data-action=playPause]")).code).toBe(0);
    expect(await until(async () => (await state()).nowPlaying?.playing === false, 2_000)).toBe(true);
    expect((await ctl("click", "[data-action=playPause]")).code).toBe(0);
    expect(await until(async () => (await state()).nowPlaying?.playing === true, 2_000)).toBe(true);
  }, 20_000);

  test("active_line_follows_the_clock", async () => {
    await play("the cure", 15_000);
    let first: string | null = null;
    expect(await until(async () => (first = await activeLine()) !== null, 3_000)).toBe(true);
    expect(await until(async () => {
      const now = await activeLine();
      return now !== null && now !== first;
    }, 10_000)).toBe(true);
  }, 20_000);
});
