// The audio sync of a song that Linea's own player plays, from what the YouTube Music page loads for itself: the page is
// a local fake that puts real WebM/Opus in a real media source, the lyrics are 3 s late, and the real speech server and
// model say where each line is. Its own app instance, on Linux, with the same setup as sync.e2e.test.ts, but with
// GStreamer's plugins (base, good, bad), which play the page's audio to nowhere:
//   LINEA_E2E=1 LINEA_E2E_PAGE_AUDIO=1 LINEA_LRCLIB_URL=http://127.0.0.1:17910 LINEA_NETEASE_URL=http://127.0.0.1:17910 \
//     LINEA_YTMUSIC_URL=http://127.0.0.1:17911 LINEA_E2E_RUNTIME_DIR=<dir> \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/page-audio.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { startLrclibFake } from "../media/lrclib-fake";
import { PAGE_CATALOG, startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { okWith } from "./ctl-ok";

const ctlOk = okWith((...argv: string[]) => run(argv, { port: Number(process.env.LINEA_CONTROL_PORT ?? 17900) }));
const FIXTURES = join(import.meta.dir, "../media/fixtures");
const LRC = readFileSync(join(FIXTURES, "sync-fixture.lrc"), "utf8");
const CORRECTED_WITHIN_MS = 60_000;
/** At 10 s the audio is on line 1; the lyrics alone say line 0, and an ad's audio (5 s late) too. */
const [AT_MS, LINE] = [10_000, 1];

type State = { activeLine: number | null; positionMs: number | null; nowPlaying: { videoId?: string | null } | null; lyrics: { status: string; sync: { status: string; reason?: string } | null }; player: { queue: unknown[]; status: { status: string; reason?: string } } | null };
const state = async () => (await ctlOk("state")) as State;
const log = () => {
  const file = join(process.env.LINEA_CACHE_DIR ?? "", "app.log");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
};
const shows = async (selector: string) => ((await ctlOk("eval", `String(document.querySelector(${JSON.stringify(selector)}) !== null)`)) as { value: string }).value === "true";
const until = async (what: string, passes: (now: State) => boolean | Promise<boolean>, limitMs: number) => {
  const from = Date.now();
  for (;;) {
    const now = await state();
    if (await passes(now)) return Date.now() - from;
    if (Date.now() - from > limitMs) throw new Error(`${what}: not in ${limitMs} ms; ${JSON.stringify(now.lyrics.sync)}\n${log().split("\n").slice(-40).join("\n")}`);
    await Bun.sleep(100);
  }
};

describe.if(process.env.LINEA_E2E_PAGE_AUDIO === "1")("the audio of the page that plays, in the background", () => {
  let page: YtmusicFake;
  beforeAll(async () => {
    expect(process.platform).toBe("linux");
    for (const name of ["LINEA_LRCLIB_URL", "LINEA_YTMUSIC_URL", "LINEA_E2E_RUNTIME_DIR"]) expect(process.env[name]).toBeTruthy();
    page = startYtmusicFake(Number(new URL(process.env.LINEA_YTMUSIC_URL!).port), { playerAtMs: 1_500 });
    await ctlOk("player", "autoplay", "off"); // the last of the queue is the one just added
  });
  afterAll(() => page?.stop());

  /** Plays `videoId`, waits for its lyrics, and does the rest with them there; gives what the log says of it all. */
  const plays = async (videoId: string, rest: () => Promise<unknown>) => {
    const video = PAGE_CATALOG.videos.find((one) => one.videoId === videoId)!;
    const before = log().length;
    const lrclib = startLrclibFake(Number(new URL(process.env.LINEA_LRCLIB_URL!).port), { title: video.title, artist: video.channel, durationMs: video.durationS * 1000, lrc: LRC });
    try {
      await ctlOk("player", "add", "--id", videoId, "--title", video.title, "--channel", video.channel, "--duration", String(video.durationS * 1000));
      await ctlOk("player", "play", String((await state()).player!.queue.length - 1));
      await until("the lyrics", (now) => now.nowPlaying?.videoId === videoId && now.lyrics.status === "found", 30_000);
      await rest();
      return log().slice(before);
    } finally {
      lrclib.stop();
    }
  };
  /** Waits for the lyrics on the screen to be corrected, and says after how long. */
  const corrected = async () => {
    const ms = await until("corrected", (now) => {
      if (now.lyrics.sync?.status === "unavailable") throw new Error(`${now.lyrics.sync.reason}\n${log().split("\n").slice(-40).join("\n")}`);
      return now.lyrics.sync?.status === "corrected";
    }, CORRECTED_WITHIN_MS);
    await ctlOk("action", "pause");
    await ctlOk("action", "seek", String(AT_MS));
    await until("the seek", (now) => Math.abs((now.positionMs ?? 0) - AT_MS) <= 300, 10_000);
    expect((await state()).activeLine).toBe(LINE);
    return ms;
  };

  // The first song: the session begins with it, and the page only opens then.
  test("with_nothing_to_download_the_page_alone_corrects_the_lyrics_and_never_with_its_ad", async () => {
    // No audio was given to the sync (LINEA_SYNC_OFFLINE=1): as with a yt-dlp that YouTube refuses.
    const said = await plays("lineasings2", async () => console.log(`MEASURE page audio alone, after an ad: corrected ${await corrected()} ms after the lyrics`));
    expect(said).toContain("sync page audio started");
    expect(said).not.toContain("sync audio download");
  }, 150_000);

  // The same song, and so the same session: it goes on listening while the screen says what failed.
  test("a_song_that_failed_and_is_tried_again_is_corrected_by_the_page", async () => {
    const said = await plays("lineasings3", async () => {
      await until("the refusal", (now) => now.player?.status.reason === "ytmusic-refused", 60_000);
      expect((await state()).lyrics.sync?.status).not.toBe("unavailable");
      // The screen follows the state, a tick or two behind it.
      const shown = await until("the button", () => shows("[data-action=retryPlayer]"), 5_000);
      console.log(`MEASURE the way to try again is on the screen ${shown} ms after the failure`);
      await ctlOk("click", "[data-action=retryPlayer]");
      await corrected();
    });
    expect(said).toContain("sync page audio started");
  }, 150_000);

  // Its audio cannot be placed, and there is no other: that is said, and not that it is being looked for as long as it plays.
  test("a_song_whose_audio_is_of_no_use_is_said_to_have_no_sync", async () => {
    const said = await plays("lineasings4", async () => {
      await until("the song", (now) => now.player?.status.status === "playing" && (now.positionMs ?? 0) > 0, 30_000);
      await until("the end of the wait", (now) => now.lyrics.sync?.status === "unavailable", 10_000);
      expect((await state()).player?.status.status).toBe("playing");
    });
    expect(said).toContain("this source ends here");
  }, 60_000);

  // The page plays it with no source of its own, and there is no download: the screen does not say "syncing" to its end.
  test("a_song_that_plays_with_no_audio_to_copy_is_said_to_have_no_sync", async () => {
    const said = await plays("lineaplay01", async () => {
      await until("the song", (now) => now.player?.status.status === "playing" && (now.positionMs ?? 0) > 0, 30_000);
      console.log(`MEASURE no source: the wait ended ${await until("the end of the wait", (now) => now.lyrics.sync?.status === "unavailable", 10_000)} ms into the song`);
      expect((await state()).player?.status.status).toBe("playing");
    });
    expect(said).toContain("it plays with no source");
  }, 60_000);

  test("the_page_and_the_download_correct_them_together", async () => {
    // A pipe: the download takes as long as the test wants, until the page has given enough to be heard.
    const dir = mkdtempSync(join(tmpdir(), "linea-download-"));
    const download = join(dir, "download.m4a");
    expect(Bun.spawnSync(["mkfifo", download]).exitCode).toBe(0);
    await ctlOk("player", "audio", "lineasings1", download);
    const before = log().length;
    const said = await plays("lineasings1", async () => {
      await until("the page's audio", () => /sync page audio started[^]*status=Transcribing/.test(log().slice(before)), 30_000);
      expect(log().slice(before)).not.toContain("sync audio decoded");
      await Bun.write(download, Bun.file(join(FIXTURES, "sync-fixture.m4a")));
      console.log(`MEASURE page audio and download: corrected ${await corrected()} ms after the download`);
    }).finally(() => rmSync(dir, { recursive: true, force: true }));
    // The two were compared, each with audio of its own.
    expect(said).toContain("sync audio decoded");
    expect(said).toContain("sync page audio is where the download has it");
  }, 150_000);
});
