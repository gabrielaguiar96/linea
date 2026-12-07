// Acceptance of the platform source against a real browser playing a tone (spec 7.4): metadata, clock,
// control and seek. Runs only with LINEA_MEDIA_E2E=1: on Linux inside scripts/headless/run-media-linux.sh
// (virtual display, private D-Bus, no audio); on the Mac and Windows CI machines directly.
// Needs the probe: cargo build -p linea-media --example probe
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { join } from "node:path";
import { launchChrome, type Browser } from "./cdp";
import { startToneServer } from "./tone-server";

type NowPlaying = { source: string; title: string; artist: string; positionMs: number; positionAtMs: number; playing: boolean };
type Line = { wallMs: number; nowPlaying: NowPlaying | null };

const PROBE = process.env.LINEA_PROBE ?? join(import.meta.dir, "../../target/debug/examples", process.platform === "win32" ? "probe.exe" : "probe");
const PREFIX: Record<string, string> = { linux: "mpris:", win32: "gsmtc:", darwin: "mediaremote:" };
/**
 * On the Mac, MediaRemote reports Chrome's position late by a fixed amount that changes at each event
 * (measured 246–427 ms playing, 166–674 ms after a seek; `get` returns the same). The owner ruled
 * (2026-12-07) that the audio calibration (plan 4) absorbs it, re-calibrating after seeks and pauses.
 * Here the Mac clock must be stable and bounded, not exact.
 */
const MAC = process.platform === "darwin";
const MAC_MAX_LAG_MS = 2_000; // the spike once saw 1.6 s after a seek
const STABLE_SPREAD_MS = 100;

const lines: Line[] = [];
let browser: Browser;
let tone: ReturnType<typeof startToneServer>;
let watcher: ReturnType<typeof Bun.spawn> | undefined;

const latest = () => lines.at(-1)?.nowPlaying ?? null;
/** Where the probe says the track is at `wallMs`. */
const probeAt = (np: NowPlaying, wallMs: number) => (np.playing ? np.positionMs + (wallMs - np.positionAtMs) : np.positionMs);
const act = (...args: string[]) => Bun.spawnSync([PROBE, "act", ...args]).exitCode;
const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const p95 = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length * 0.95)];
const p05 = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length * 0.05)];
/** How much a signed error moves: a lag that flips sign or drifts shows here, not in |error|. */
const spread = (signed: number[]) => p95(signed) - p05(signed);

async function until(condition: () => boolean | Promise<boolean>, timeoutMs: number): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}

/** Probe minus browser clock (ms; positive = the probe is ahead), sampled every 250 ms for `ms`. */
async function clockErrors(ms: number): Promise<number[]> {
  const errors: number[] = [];
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const reading = await browser.media();
    const np = latest();
    if (reading && np && !reading.paused) errors.push(probeAt(np, reading.wallMs) - reading.positionMs);
    await Bun.sleep(250);
  }
  return errors;
}

describe.if(process.env.LINEA_MEDIA_E2E === "1")("system source, real player", () => {
  beforeAll(async () => {
    tone = startToneServer();
    browser = await launchChrome(tone.url("the cure", "Olivia Rodrigo"));
    await until(async () => (await browser.media()) !== null, 20_000);
    if ((await browser.media())?.paused) await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
    watcher = Bun.spawn([PROBE, "watch", "300"], { stdin: "pipe", stdout: "pipe", stderr: "inherit" });
    (async () => {
      const decoder = new TextDecoder();
      let buffer = "";
      for await (const chunk of watcher.stdout as ReadableStream<Uint8Array>) {
        buffer += decoder.decode(chunk, { stream: true });
        for (let nl = buffer.indexOf("\n"); nl >= 0; nl = buffer.indexOf("\n")) {
          const line = buffer.slice(0, nl).trim();
          buffer = buffer.slice(nl + 1);
          if (line) lines.push(JSON.parse(line));
        }
      }
    })();
  }, 60_000);

  afterAll(async () => {
    // Closing stdin ends the probe cleanly, so its source drops (on the Mac, the adapter too).
    (watcher?.stdin as { end?: () => void } | undefined)?.end?.();
    await Promise.race([watcher?.exited, Bun.sleep(3_000)]);
    watcher?.kill();
    await browser?.close();
    tone?.stop();
  });

  test("system_source_reads_the_browser", async () => {
    const seen = await until(() => latest()?.title === "the cure" && latest()?.playing === true, 15_000);
    expect(seen).toBe(true);
    expect(latest()).toMatchObject({ title: "the cure", artist: "Olivia Rodrigo", playing: true });
    expect(latest()?.source.startsWith(PREFIX[process.platform])).toBe(true);
  }, 20_000);

  test("clock_matches_the_reference", async () => {
    const signed = await clockErrors(20_000);
    const errors = signed.map(Math.abs);
    console.log(`clock ${process.platform}: median ${median(errors).toFixed(0)} ms, p95 ${p95(errors).toFixed(0)} ms, signed median ${median(signed).toFixed(0)} ms, n=${errors.length}`);
    expect(errors.length).toBeGreaterThan(40);
    if (MAC) {
      expect(spread(signed)).toBeLessThanOrEqual(STABLE_SPREAD_MS);
      expect(median(errors)).toBeLessThanOrEqual(MAC_MAX_LAG_MS);
    } else {
      expect(median(errors)).toBeLessThanOrEqual(200);
    }
  }, 30_000);

  test("act_pause_and_play_reach_the_player", async () => {
    expect(act("pause")).toBe(0);
    expect(await until(async () => (await browser.media())?.paused === true, 2_000)).toBe(true);
    expect(await until(() => latest()?.playing === false, 2_000)).toBe(true);
    expect(act("play")).toBe(0);
    expect(await until(async () => (await browser.media())?.paused === false, 2_000)).toBe(true);
    expect(await until(() => latest()?.playing === true, 2_000)).toBe(true);
  }, 20_000);

  test("seek_is_exact_within_3s", async () => {
    expect(act("seek", "60000")).toBe(0);
    await Bun.sleep(3_000);
    const reading = await browser.media();
    const np = latest();
    expect(reading).not.toBeNull();
    expect(np).not.toBeNull();
    expect(Math.abs(reading!.positionMs - 63_000)).toBeLessThanOrEqual(1_000);
    const error = Math.abs(probeAt(np!, reading!.wallMs) - reading!.positionMs);
    const after = await clockErrors(5_000);
    console.log(`seek ${process.platform}: error at +3 s ${error.toFixed(0)} ms; next 5 s signed median ${median(after).toFixed(0)} ms`);
    expect(after.length).toBeGreaterThan(10);
    if (MAC) {
      expect(spread(after)).toBeLessThanOrEqual(STABLE_SPREAD_MS);
      expect(error).toBeLessThanOrEqual(MAC_MAX_LAG_MS);
    } else {
      expect(error).toBeLessThanOrEqual(300);
    }
  }, 20_000);
});
