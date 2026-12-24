// What a packaged Linux app must do on a system that has nothing but what the package brought or asked for
// (scripts/release/verify-linux-clean.sh): open, play a song of its player, know its own session, and decode, in the
// webview of the YouTube Music page, the formats that page plays in: Opus, and a clip's VP9 and AV1.
//   LINEA_E2E=1 LINEA_E2E_PACKAGED=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 LINEA_APP_BIN=<package> \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/packaged.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { PAGE_CATALOG, startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { okWith } from "./ctl-ok";

const ctlOk = okWith((...argv: string[]) => run(argv, { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) }));
const FIXTURES = join(import.meta.dir, "../media/fixtures");
type State = { positionMs: number | null; nowPlaying: { source: string; videoId?: string | null } | null; player: { status: { status: string; reason?: string } } | null };
const state = async () => (await ctlOk("state")) as State;
const inPage = async (expression: string) => ((await ctlOk("player", "page", expression)) as { value: unknown }).value;
const until = async <T>(what: string, read: () => Promise<T>, passes: (now: T) => boolean, limitMs: number): Promise<T> => {
  const from = Date.now();
  for (;;) {
    const now = await read();
    if (passes(now)) return now;
    if (Date.now() - from > limitMs) throw new Error(`${what}: not in ${limitMs} ms; ${JSON.stringify(now)}`);
    await Bun.sleep(200);
  }
};

const FORMATS = [
  { file: "sync-fixture.webm", type: 'audio/webm; codecs="opus"' },
  { file: "clip-vp9.webm", type: 'video/webm; codecs="vp9"' },
  { file: "clip-av1.mp4", type: 'video/mp4; codecs="av01.0.00M.08"' },
];

describe.if(process.env.LINEA_E2E_PACKAGED === "1")("a packaged app on a clean system", () => {
  let page: YtmusicFake;
  beforeAll(() => {
    page = startYtmusicFake(Number(new URL(process.env.LINEA_YTMUSIC_URL!).port));
  });
  afterAll(() => page?.stop());

  test("it_plays_a_song_and_knows_its_own_session", async () => {
    const song = PAGE_CATALOG.videos.find((one) => one.videoId === "lineaplong1")!;
    await ctlOk("player", "add", "--id", song.videoId, "--title", song.title, "--channel", song.channel, "--duration", String(song.durationS * 1000));
    await ctlOk("player", "play", "0");
    await until("the song", state, (now) => now.player?.status.status === "playing" && (now.positionMs ?? 0) > 1_000, 60_000);
    // The system's own reader sees the page's session too, by the executable's path, which an AppImage has anew at each start.
    for (let look = 0; look < 15; look += 1) {
      expect((await state()).nowPlaying).toMatchObject({ source: "linea:youtube", videoId: song.videoId });
      await Bun.sleep(200);
    }
  }, 90_000);

  for (const { file, type } of FORMATS) {
    test(`the_page_decodes ${file}`, async () => {
      expect(await inPage(`String(MediaSource.isTypeSupported(${JSON.stringify(type)}))`)).toBe("true");
      const bytes = readFileSync(join(FIXTURES, file)).toString("base64");
      await inPage(`(() => {
        const source = new MediaSource();
        const media = Object.assign(document.createElement("${type.startsWith("audio") ? "audio" : "video"}"), { muted: true });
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
      // It goes on only once decoded: with no decoder, the element stays at 0 or fails.
      const read = async () => JSON.parse(String(await inPage("JSON.stringify({ at: lineaDecodes.currentTime, error: lineaDecodes.error?.message ?? lineaDecodes.said ?? null })"))) as { at: number; error: string | null };
      const now = await until(`${file} decoded`, read, (one) => one.error !== null || one.at > 1.5, 20_000);
      expect(now.error).toBeNull();
      await inPage("(lineaDecodes.remove(), 'gone')");
    }, 40_000);
  }
});
