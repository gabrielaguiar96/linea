// Spike (throwaway): does MediaRemote carry the date at which Chrome's elapsed time was valid
// (MPNowPlayingInfoPropertyCurrentPlaybackDate), and does using it remove the per-event lag that
// the `timestamp` reference leaves (246–674 ms, docs/heranca.md)? Chrome publishes the position at
// `last_updated_time` and that time as the playback date (Chromium
// components/system_media_controls/mac/now_playing_info_center_delegate.mm).
// Needs an adapter patched to emit every NSDate of the info dictionary as `date:<key>` (micros)
// and `rawKeys` (see .github/workflows/spike-mrdate.yml). Usage: LINEA_MEDIAREMOTE_DIR=... bun scripts/spikes/mediaremote-date.ts
import { launchChrome } from "../../tests/media/cdp";
import { startToneServer } from "../../tests/media/tone-server";

type Payload = Record<string, unknown>;
const dir = process.env.LINEA_MEDIAREMOTE_DIR;
if (!dir) throw new Error("LINEA_MEDIAREMOTE_DIR is required");

const tone = startToneServer();
const browser = await launchChrome(tone.url("date probe", "Linea"));
const adapter = Bun.spawn(["/usr/bin/perl", `${dir}/mediaremote-adapter.pl`, `${dir}/MediaRemoteAdapter.framework`, "stream", "--no-diff", "--micros", "--no-artwork"], { stdout: "pipe", stderr: "inherit" });

let latest: Payload | null = null;
let events = 0;
(async () => {
  const decoder = new TextDecoder();
  let buffer = "";
  for await (const chunk of adapter.stdout) {
    buffer += decoder.decode(chunk);
    let newline = buffer.indexOf("\n");
    while (newline >= 0) {
      const line = buffer.slice(0, newline);
      buffer = buffer.slice(newline + 1);
      newline = buffer.indexOf("\n");
      try {
        const message = JSON.parse(line);
        if (message.type !== "data" || !message.payload) continue;
        latest = message.payload;
        events += 1;
        const dates = Object.fromEntries(Object.entries(latest!).filter(([k]) => k.startsWith("date:") || k === "timestampEpochMicros"));
        console.log(`event ${events} at ${Date.now()}: elapsed ${latest!.elapsedTimeMicros} rate ${latest!.playbackRate} playing ${latest!.playing} ${JSON.stringify(dates)}`);
        if (events === 1) console.log(`rawKeys: ${latest!.rawKeys}`);
      } catch {}
    }
  }
})();

const media = () => browser.evaluate<string>("document.querySelector('audio') ? 'ok' : null");
for (let i = 0; i < 150; i += 1) {
  const reading = await browser.media();
  if (reading && !reading.paused) break;
  if (await media()) await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
  await Bun.sleep(200);
}

/** Where a reference says the track is at `wallMs`, for each candidate reference date. */
function predictions(p: Payload, wallMs: number): Record<string, number> {
  const elapsedMs = Number(p.elapsedTimeMicros) / 1000;
  const rate = p.playing === false ? 0 : Number(p.playbackRate ?? 1);
  const out: Record<string, number> = {};
  for (const [key, value] of Object.entries(p)) {
    if (key === "timestampEpochMicros" || key.startsWith("date:")) out[key] = elapsedMs + (wallMs - Number(value) / 1000) * rate;
  }
  return out;
}

const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
async function phase(label: string, ms: number) {
  const errors: Record<string, number[]> = {};
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const reading = await browser.media();
    if (reading && !reading.paused && latest) {
      for (const [key, predicted] of Object.entries(predictions(latest, reading.wallMs))) (errors[key] ??= []).push(predicted - reading.positionMs);
    }
    await Bun.sleep(250);
  }
  const summary = Object.entries(errors).map(([k, xs]) => `${k}=${Math.round(median(xs))}ms(n=${xs.length})`).join(" ");
  console.log(`PHASE ${label}: ${summary}`);
}

const seek = (s: number) => browser.evaluate(`(a => { a.currentTime = ${s}; return 'ok'; })(document.querySelector('audio'))`);
await phase("playing", 6000);
for (const [i, s] of [30, 90, 15, 120].entries()) {
  await seek(s);
  await Bun.sleep(1500);
  await phase(`after seek ${i + 1} to ${s}s`, 5000);
}
await browser.evaluate("document.querySelector('audio').pause() || 'ok'");
await Bun.sleep(2000);
await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
await Bun.sleep(1500);
await phase("after pause+play", 5000);
await browser.evaluate("document.querySelector('audio').pause() || 'ok'");
await Bun.sleep(1500);
await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
await Bun.sleep(1500);
await phase("after pause+play 2", 5000);

adapter.kill();
await browser.close();
tone.stop();
process.exit(0);
