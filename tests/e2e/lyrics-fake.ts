// The lyrics of the base and ui e2e, from a local LRCLIB fake (tests/media/lrclib-fake.ts): the
// app runs with LINEA_LRCLIB_URL and LINEA_NETEASE_URL pointing at it for its whole life, so "found
// in under 3 s" and "not-found" measure the app, never the network. Each e2e file starts it for
// its own tests (bun runs the files one after the other); a missing URL fails them.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { type FakeLyrics, startLrclibFake } from "../media/lrclib-fake";

/** One line every 4 s from 5 s to 209 s: 0 is before the first verse, 15 s and 60 s are on a line. */
export const THE_CURE: FakeLyrics = {
  title: "the cure",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  cover: [
    [92, 48, 132],
    [22, 14, 44],
  ],
  lrc: Array.from({ length: 52 }, (_, i) => {
    const s = 5 + 4 * i;
    return `[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00] the cure line ${i + 1}`;
  }).join("\n"),
};

/** The light cover's track of the Mac captures (`scripts/macos/capture-modes.sh`): the same timing. */
export const SHAKE_IT_OFF: FakeLyrics = {
  title: "Shake It Off",
  artist: "Taylor Swift",
  durationMs: 214_000,
  cover: [
    [246, 242, 228],
    [214, 222, 186],
  ],
  lrc: Array.from({ length: 52 }, (_, i) => {
    const s = 5 + 4 * i;
    return `[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00] shake it off line ${i + 1}`;
  }).join("\n"),
};

/** A line every 0.3 s, quicker than the step from one to the next takes (`src/lib/lineStep.ts`). */
export const QUICK_SONG: FakeLyrics = {
  title: "quick song",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  lrc: Array.from({ length: 200 }, (_, i) => `[${String(Math.floor((5 + 0.3 * i) / 60)).padStart(2, "0")}:${((5 + 0.3 * i) % 60).toFixed(2).padStart(5, "0")}] quick line ${i + 1}`).join("\n"),
};

/** Three lines, then 27 s with nobody singing: the interlude's dots are a line of their own. */
export const INTERLUDE_SONG: FakeLyrics = {
  title: "interlude song",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  lrc: [5, 9, 13, 40, 44, 48].map((s, i) => `[00:${String(s).padStart(2, "0")}.00] interlude song line ${i + 1}`).join("\n"),
};

/** Lyrics without timing (LRCLIB gives only `plainLyrics`): the window says the sync's state. */
export const PLAIN_SONG: FakeLyrics = {
  title: "plain song",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  plain: true,
  lrc: Array.from({ length: 12 }, (_, i) => `[00:${String(5 + 4 * i).padStart(2, "0")}.00] plain song line ${i + 1}`).join("\n"),
};

/** Lyrics without timing for a player that never reports a duration (ui.e2e: a title of its own, so
 *  the hub takes it for a new track and not for "plain song" back within its gone window). */
export const PLAIN_NO_DURATION: FakeLyrics = { ...PLAIN_SONG, title: "plain song no duration", lrc: PLAIN_SONG.lrc.replaceAll("plain song", "plain song no duration") };

/** "Try again" (ui.e2e): LRCLIB is down for it (a 503 on every lookup) until the test lets it up
 *  (`release`), so the lyrics did not load and wait for a retry for as long as the test needs, whatever
 *  the app's own retries do meanwhile. */
export const FLAKY_SONG: FakeLyrics = {
  title: "flaky song",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  down: true,
  lrc: THE_CURE.lrc.replaceAll("the cure", "flaky song"),
};

/** Lines of four lengths, 39 to 102 characters (ui.e2e): at the column's 40 px they wrap on a different
 *  number of rows at 600 and at 700 px wide, so a width-only resize moves the lines above the current one. */
export const WRAP_SONG: FakeLyrics = {
  title: "wrap song",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  lrc: Array.from({ length: 52 }, (_, i) => {
    const s = 5 + 4 * i;
    // A word of another length in each line, so a few px of width more or less wrap some of them otherwise.
    const text = `wrap song line ${i + 1} o${"o".repeat(i % 14)}h ${"and the words run on ".repeat(1 + (i % 4)).trim()}`;
    return `[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00] ${text}`;
  }).join("\n"),
};

/** A line of each kind near 60 s, one every 4 s: one word, a line that wraps, right to left (wrapped too), and dots. */
export const ROWS_SONG: FakeLyrics = {
  title: "rows song",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  lrc: Array.from({ length: 24 }, (_, i) => {
    const s = 5 + 4 * i;
    const text = ["oh", "the words of this line run on past the end of it", "كلمات هذا السطر تمتد إلى ما بعد نهايته ثم تعود", "and a middling line"][i % 4];
    return `[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00] ${text}`;
  }).join("\n"),
};

/** A song without lyrics whose lookup is slow (1.5 s, past the mini-player's 600 ms debounce): ui.e2e. */
export const SLOW_NO_LYRICS: FakeLyrics = { title: "slow song without lyrics", artist: "Olivia Rodrigo", durationMs: 214_000, lrc: "", delayMs: 1_500, absent: true };

/** Lyrics written for the tests, one line every 4 s from 5 s on, the verse over and over: `lines`, of 96 s. */
function readSong(title: string, artist: string, cover: FakeLyrics["cover"], verse: string[]): FakeLyrics {
  const lines = Array.from({ length: 24 }, (_, i) => {
    const s = 5 + 4 * i;
    return `[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00] ${verse[i % verse.length]}`;
  });
  return { title, artist, durationMs: 214_000, cover, lrc: lines.join("\n") };
}

/** The three languages whose lines have how they read under them. The Chinese one has words whose characters read otherwise
 *  alone (银行, 长大, 音乐, 重来), and the Korean one sounds that change where syllables meet (밤바람, 같이, 좋아, 달님). */
export const JAPANESE_SONG: FakeLyrics = readSong("夜の海", "リネア", [[38, 74, 128], [12, 20, 48]], [
  "夜の海を歩いていた",
  "君の声が聞こえるまで",
  "東京の空に星はなくて",
  "それでも僕は手を伸ばす",
  "ラジオから流れるメロディー",
  "明日もきっと会えるから",
]);
export const CHINESE_SONG: FakeLyrics = readSong("城市的雨", "林内亚", [[122, 48, 56], [40, 16, 28]], [
  "银行门口的雨还在下",
  "我们都已经长大了",
  "音乐停在最后一个字",
  "如果可以重来一次",
  "我会慢慢走到你身边",
  "告诉你什么是快乐",
]);
export const KOREAN_SONG: FakeLyrics = readSong("밤바람", "리네아", [[44, 104, 92], [14, 36, 36]], [
  "밤바람이 불어오면",
  "우리 같이 걸을까",
  "나는 네가 정말 좋아",
  "달님에게 물어봤어",
  "꽃잎이 떨어지는 길에서",
  "내일도 너를 만나고 싶어",
]);

/** In the person's own language: it has no translation. */
export const PORTUGUESE_SONG: FakeLyrics = readSong("o mar da noite", "Linea", [[64, 84, 110], [18, 24, 40]], [
  "eu andava pelo mar da noite",
  "até ouvir a sua voz",
  "não há estrelas no céu da cidade",
  "mesmo assim eu estendo a mão",
  "uma melodia que sai do rádio",
  "porque amanhã a gente se vê",
]);

/** A test video of the YouTube player's fakes: a line every 2 s. */
export function lineaE2ELyrics(title: string, durationS: number, artist = "Linea E2E"): FakeLyrics {
  const lines = [];
  for (let s = 1; s < durationS; s += 2) lines.push(`[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00] ${title.toLowerCase()} line ${(s + 1) / 2}`);
  return { title, artist, durationMs: durationS * 1000, lrc: lines.join("\n") };
}

/** The sync fixture's lyrics without timing (`tests/media/fixtures/`): the sync times them from its audio. */
export const PLAIN_SYNC_FIXTURE: FakeLyrics = {
  title: "Linea sync fixture",
  artist: "Linea E2E",
  durationMs: 44_000,
  plain: true,
  lrc: readFileSync(join(import.meta.dir, "../media/fixtures/sync-fixture.lrc"), "utf8"),
};

/**
 * What the Mac captures play (`scripts/macos/capture-modes.sh`): the dark and the light cover's
 * tracks, the two of Linea's own player and the sync fixture without timing (the "Syncing to the
 * audio…" pill). Anything else, such as its "zzqx linea sem letra", is not found, which is the
 * no-lyrics capture.
 */
export const CAPTURE_TRACKS: FakeLyrics[] = [
  // Only here the covers are the CC BY ones (tests/fixtures/covers/ATTRIBUTION.md); the e2e's own
  // THE_CURE keeps the generated PNG (base.e2e.test.ts looks for `data:image/png;base64,`).
  { ...THE_CURE, coverFile: "tests/fixtures/covers/dirty-wings.jpg" },
  { ...SHAKE_IT_OFF, coverFile: "tests/fixtures/covers/the-beautiful-machine.jpg" },
  lineaE2ELyrics("Linea player long", 120),
  lineaE2ELyrics("Linea player two", 20),
  PLAIN_SYNC_FIXTURE,
  JAPANESE_SONG,
  CHINESE_SONG,
  KOREAN_SONG,
];

/** With no times: what the sync says of them stays on the screen, beside what the translation says. */
export const KOREAN_PLAIN_SONG: FakeLyrics = { ...KOREAN_SONG, title: "a letter with no clock", plain: true };

/** The songs of the base and ui e2e. The translation's fake finds each by its place here, as this one numbers them. */
export const E2E_TRACKS: FakeLyrics[] = [THE_CURE, PLAIN_SONG, PLAIN_NO_DURATION, FLAKY_SONG, SLOW_NO_LYRICS, WRAP_SONG, QUICK_SONG, INTERLUDE_SONG, JAPANESE_SONG, CHINESE_SONG, KOREAN_SONG, PORTUGUESE_SONG, KOREAN_PLAIN_SONG];

/** Starts the fake where the app reads its lyrics; throws when the app was not pointed at one. */
export function startLyricsFake(): { hits: () => number; release: (title: string) => void; stop: () => void } {
  const lrclib = process.env.LINEA_LRCLIB_URL;
  const netease = process.env.LINEA_NETEASE_URL;
  if (!lrclib || netease !== lrclib) {
    throw new Error("run the app with LINEA_LRCLIB_URL and LINEA_NETEASE_URL at the same local fake (AGENTS.md)");
  }
  return startLrclibFake(Number(new URL(lrclib).port), E2E_TRACKS);
}
