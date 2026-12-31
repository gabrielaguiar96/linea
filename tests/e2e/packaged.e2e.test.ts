// What a packaged Linux app must do on a system that has nothing but what the package brought or asked for
// (scripts/release/verify-linux-clean.sh): open, play a song of its player that is heard, know its own session, and play, in
// the webview of the YouTube Music page, each format that page gives: Opus and AAC, heard, and a clip's VP9, AV1 and H.264,
// seen. It needs the sound server that script has beside it: what comes out of it is in /sound/heard.
//   LINEA_E2E=1 LINEA_E2E_PACKAGED=1 LINEA_HEADLESS_SOUND=/sound/pulse GST_DEBUG=GST_ELEMENT_FACTORY:4 GST_DEBUG_NO_COLOR=1 \
//     LINEA_YTMUSIC_URL=http://127.0.0.1:17915 LINEA_APP_BIN=<package> \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/packaged.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { closeSync, fstatSync, openSync, readdirSync, readFileSync, readSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { PAGE_CATALOG, startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { okWith } from "./ctl-ok";

const ctlOk = okWith((...argv: string[]) => run(argv, { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) }));
const FIXTURES = join(import.meta.dir, "../media/fixtures");
type State = { positionMs: number | null; nowPlaying: { source: string; videoId?: string | null } | null; player: { status: { status: string; reason?: string } } | null };
const state = async () => (await ctlOk("state")) as State;
const inPage = async (expression: string) => ((await ctlOk("player", "page", expression)) as { value: unknown }).value;
const until = async <T>(what: string, read: () => Promise<T> | T, passes: (now: T) => boolean, limitMs: number): Promise<T> => {
  const from = Date.now();
  for (;;) {
    const now = await read();
    if (passes(now)) return now;
    if (Date.now() - from > limitMs) throw new Error(`${what}: not in ${limitMs} ms; ${JSON.stringify(now)}`);
    await Bun.sleep(200);
  }
};

/** What came out of the computer: 8000 samples a second, of 16 bits. */
const HEARD = "/sound/heard";
const RATE = 8_000;
/** How much of the last half second heard is a tone of `hz`: 1 is that tone alone, 0 is silence or anything else. */
function toneHeard(hz: number): number {
  const bytes = Buffer.alloc(RATE);
  const file = openSync(HEARD, "r");
  try {
    readSync(file, bytes, 0, bytes.length, Math.max(0, (fstatSync(file).size & ~1) - bytes.length));
  } finally {
    closeSync(file);
  }
  let [cos, sin, energy] = [0, 0, 0];
  const samples = bytes.length / 2;
  for (let n = 0; n < samples; n += 1) {
    const sample = bytes.readInt16LE(n * 2);
    cos += sample * Math.cos((2 * Math.PI * hz * n) / RATE);
    sin += sample * Math.sin((2 * Math.PI * hz * n) / RATE);
    energy += sample * sample;
  }
  // (Under some -50 dB there is nothing to hear.)
  return energy / samples < 100 ** 2 ? 0 : (2 * (cos * cos + sin * sin)) / (samples * energy);
}
const hears = (hz: number) => until(`a tone of ${hz} Hz heard`, () => toneHeard(hz), (share) => share > 0.8, 20_000);

/** `tone`: what a sound is heard as. The others are the test pattern of scripts/fixtures/make-clips.sh. */
const FORMATS = [
  { file: "tone-60.webm", type: 'audio/webm; codecs="opus"', tone: 440 },
  { file: "tone-aac.mp4", type: 'audio/mp4; codecs="mp4a.40.2"', tone: 880 },
  { file: "clip-vp9.webm", type: 'video/webm; codecs="vp9"' },
  { file: "clip-av1.mp4", type: 'video/mp4; codecs="av01.0.00M.08"' },
  { file: "clip-h264.mp4", type: 'video/mp4; codecs="avc1.64001E"' },
];
/** Where the pattern never changes: x, y, and its red, green and blue. */
const PATTERN = [[52, 30, 255, 0, 255], [72, 30, 0, 0, 255], [92, 30, 255, 255, 0], [112, 30, 0, 255, 0], [152, 30, 255, 255, 255]];

describe.if(process.env.LINEA_E2E_PACKAGED === "1")("a packaged app on a clean system", () => {
  let page: YtmusicFake;
  beforeAll(() => {
    page = startYtmusicFake(Number(new URL(process.env.LINEA_YTMUSIC_URL!).port));
  });
  afterAll(() => page?.stop());
  const plays = async (id: string) => {
    const song = PAGE_CATALOG.videos.find((one) => one.videoId === id)!;
    await ctlOk("player", "clear");
    await ctlOk("player", "add", "--id", song.videoId, "--title", song.title, "--channel", song.channel, "--duration", String(song.durationS * 1000));
    await ctlOk("player", "play", "0");
    await until("the song", state, (now) => now.player?.status.status === "playing" && (now.positionMs ?? 0) > 1_000, 60_000);
  };

  test("it_plays_a_song_and_knows_its_own_session", async () => {
    await plays("lineaplong1");
    // The system's own reader sees the page's session too, by the executable's path, which an AppImage has anew at each start.
    for (let look = 0; look < 15; look += 1) {
      expect((await state()).nowPlaying).toMatchObject({ source: "linea:youtube", videoId: "lineaplong1" });
      await Bun.sleep(200);
    }
  }, 90_000);

  test("a_song_is_heard", async () => {
    await plays("lineasounds");
    await ctlOk("volume", "100");
    await hears(440);
    await ctlOk("player", "clear");
    await until("silence", () => toneHeard(440), (share) => share === 0, 20_000);
  }, 120_000);

  for (const { file, type, tone } of FORMATS) {
    test(`the_page_plays ${file}`, async () => {
      expect(await inPage(`String(MediaSource.isTypeSupported(${JSON.stringify(type)}))`)).toBe("true");
      const bytes = readFileSync(join(FIXTURES, file)).toString("base64");
      await inPage(`(() => {
        const source = new MediaSource();
        const media = Object.assign(document.createElement("${tone ? "audio" : "video"}"), { muted: ${!tone} });
        window.lineaDecodes = media;
        source.addEventListener("sourceopen", () => {
          const buffer = source.addSourceBuffer(${JSON.stringify(type)});
          buffer.addEventListener("updateend", () => source.readyState === "open" && source.endOfStream(), { once: true });
          buffer.appendBuffer(Uint8Array.from(atob("${bytes}"), (one) => one.charCodeAt(0)));
        }, { once: true });
        media.src = URL.createObjectURL(source);
        document.body.append(media);
        media.play().catch((error) => { media.said = String(error); });
        return "asked";
      })()`);
      if (tone) await hears(tone);
      // It goes on only once decoded: with no decoder, the element stays at 0 or fails.
      const read = async () => JSON.parse(String(await inPage("JSON.stringify({ at: lineaDecodes.currentTime, error: lineaDecodes.error?.message ?? lineaDecodes.said ?? null })"))) as { at: number; error: string | null };
      const now = await until(`${file} decoded`, read, (one) => one.error !== null || one.at > 2.5, 20_000);
      expect(now.error).toBeNull();
      if (!tone) {
        // Its picture is the pattern's, and nearly every frame of the 30 came (a busy machine may drop some).
        const seen = JSON.parse(String(await inPage(`(() => {
          const canvas = Object.assign(document.createElement("canvas"), { width: 160, height: 90 });
          const drawn = canvas.getContext("2d");
          drawn.drawImage(lineaDecodes, 0, 0, 160, 90);
          const { totalVideoFrames, droppedVideoFrames, corruptedVideoFrames } = lineaDecodes.getVideoPlaybackQuality();
          return JSON.stringify({
            size: [lineaDecodes.videoWidth, lineaDecodes.videoHeight], frames: totalVideoFrames, dropped: droppedVideoFrames, corrupted: corruptedVideoFrames,
            colors: ${JSON.stringify(PATTERN)}.map(([x, y]) => [...drawn.getImageData(x, y, 1, 1).data].slice(0, 3)),
          });
        })()`))) as { size: number[]; frames: number; dropped: number; corrupted: number; colors: number[][] };
        const off = Math.max(...PATTERN.flatMap(([, , ...color], at) => color.map((one, part) => Math.abs(one - seen.colors[at][part]))));
        expect({ ...seen, near: off < 40, enough: seen.frames - seen.dropped >= 15 }).toMatchObject({ size: [160, 90], corrupted: 0, near: true, enough: true });
      }
      await inPage("(lineaDecodes.pause(), lineaDecodes.remove(), 'gone')");
    }, 60_000);
  }

  // A sound of the page's own, as one of its buttons: WebKit reads it by another way than a media element's.
  test("the_page_decodes_a_sound_by_web_audio", async () => {
    const bytes = readFileSync(join(FIXTURES, "tone-aac.mp4")).toString("base64");
    await inPage(`(() => {
      window.lineaSound = null;
      new OfflineAudioContext(1, 1, 44100).decodeAudioData(Uint8Array.from(atob("${bytes}"), (one) => one.charCodeAt(0)).buffer)
        .then((sound) => { window.lineaSound = "s" + Math.round(sound.duration); }, (error) => { window.lineaSound = String(error); });
      return "asked";
    })()`);
    expect(await until("the sound", () => inPage("window.lineaSound"), (now) => now !== null, 20_000)).toBe("s3");
  }, 40_000);

  test("it_lacked_nothing_of_gstreamer", async () => {
    const log = readFileSync(join(process.env.LINEA_CACHE_DIR!, "app.log"), "utf8");
    const made = [...new Set([...log.matchAll(/creating element "([^"]+)"/g)].map((match) => match[1]))].sort();
    const loaded = new Set<string>();
    for (const id of readdirSync("/proc").filter((name) => /^\d+$/.test(name))) {
      try {
        for (const [, plugin] of readFileSync(`/proc/${id}/maps`, "utf8").matchAll(/\/gstreamer-1\.0\/libgst(\w+)\.so/g)) loaded.add(plugin);
      } catch {} // it ended meanwhile
    }
    console.log(`GStreamer: elements ${made.join(" ")}\nplugins ${[...loaded].sort().join(" ")}`);
    expect(made).toContain("pulsesink");
    // What decodes H.264 is FFmpeg's: the other one there may be is wrong in the B-frames (scripts/release/gstreamer-plugins.txt).
    expect(made).toContain("avdec_h264");
    expect(made).not.toContain("openh264dec");
    expect(log.match(/no such element factory "[^"]+"|GStreamer element \S+ not found/g) ?? []).toEqual([]);
  });
});
