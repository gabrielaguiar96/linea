import { describe, expect, test } from "bun:test";
import { HOME } from "../home/home";
import { DOCK_DEFAULT_HEIGHT } from "./dock";
import { LYRICS, VOLUME_PILL } from "./look";
import { type Asked, type PlayingSurface, barLineAlpha, barTextWidth, chromeAlpha, homeAlpha, listAlpha, lyricsBesideHome, pillOver, placesOf } from "./places";

const asked = (surface: PlayingSurface, width: number, height: number, more: Partial<Asked> = {}): Asked => ({
  surface,
  width,
  height,
  hasTrack: true,
  hasDetail: true,
  alert: false,
  band: true,
  line: true,
  next: true,
  panel: false,
  ad: false,
  adRoom: null,
  ratio: 16 / 9,
  volume: true,
  rate: false,
  queue: true,
  ...more,
});
/** With an ad, and the room the window makes for it where it does. */
const inAd = (form: Asked, panel = false): Asked => {
  const adRoom = form.surface === "immersive" || form.surface === "clipColumn" ? { panel } : null;
  return { ...form, ad: true, panel, adRoom };
};
/** Each form at its own size. */
const FORMS = {
  column: asked("column", 600, 600),
  wide: asked("wide", 820, 560),
  immersive: asked("immersive", 800, 450),
  clipColumn: asked("clipColumn", 600, 716),
  youtube: asked("youtube", 960, 530),
  bar: asked("bar", 600, DOCK_DEFAULT_HEIGHT),
  home: asked("home", 712, 470),
};

describe("where the pieces are", () => {
  test("every form gives every piece a place, so none leaves and comes back", () => {
    const names = Object.keys(placesOf(FORMS.column).at).sort();
    for (const form of Object.values(FORMS)) {
      const { at } = placesOf(form);
      expect(Object.keys(at).sort()).toEqual(names);
      expect(Object.values(at).every(Number.isFinite)).toBe(true);
    }
  });

  test("at Home the song is the bar at its foot, and with none there the pieces go", () => {
    for (const width of [360, 712, 1280]) {
      const { at, lyrics, ad } = placesOf(asked("home", width, 470));
      expect([lyrics, ad]).toEqual([null, null]);
      const top = 470 - HOME.bar;
      expect([at.progressX, at.progressY, at.progressW]).toEqual([0, top, width]);
      for (const [y, h] of [["coverY", "coverH"], ["titleY", "titlePx"], ["artistY", "artistPx"]]) {
        expect(at[y]).toBeGreaterThan(top);
        expect(at[y] + at[h]).toBeLessThan(470);
      }
      expect(at.coverX + at.coverW).toBeLessThan(at.titleX);
      expect(at.titleX + at.titleW).toBeLessThan(at.speakerX);
      expect(at.titleW).toBeGreaterThan(60);
    }
    const none = placesOf(asked("home", 712, 470, { homeSong: false })).at;
    for (const piece of ["coverA", "title", "artist", "progress", "transport", "speaker", "queue"]) expect(none[piece]).toBe(0);
  });

  test("neither the lyrics nor the bar's line are seen with Home's shelves", () => {
    for (let home = 0; home <= 1; home += 0.05) {
      for (const [lyrics, line] of [
        [lyricsBesideHome(0, home), 0],
        [lyricsBesideHome(1 - home, home) * listAlpha(1 - home), barLineAlpha(1 - home) * chromeAlpha(home)],
      ]) {
        expect(Math.min(lyrics + line, homeAlpha(home))).toBe(0);
      }
    }
    // And the bar's line is whole as it lands there.
    expect(barLineAlpha(0.99) * chromeAlpha(0.01)).toBeGreaterThan(0.95);
  });

  test("the lyrics are as wide in em in every form at its own size: no line wraps again on the way", () => {
    for (const form of [FORMS.column, FORMS.wide, FORMS.clipColumn, FORMS.youtube]) {
      const { lyrics } = placesOf(form);
      const text = lyrics!.width - lyrics!.padX - lyrics!.right;
      expect(text / lyrics!.fontPx).toBeCloseTo(LYRICS.em, 9);
    }
  });

  test("in one column the text is in the middle of the window, and beside a cover or a clip at its start", () => {
    for (const width of [320, 380, 600, 639]) {
      const { lyrics, at } = placesOf({ ...FORMS.column, width });
      expect(lyrics).toMatchObject({ centred: true, width });
      expect(at.centre).toBe(1);
      expect(at.textX + at.textW / 2).toBeCloseTo(width / 2, 9);
      expect(at.textX).toBeGreaterThanOrEqual(LYRICS.columnPadX);
      expect(at.textW / at.textPx).toBeCloseTo(LYRICS.em, 9);
    }
    for (const form of [FORMS.wide, FORMS.youtube]) expect(placesOf(form)).toMatchObject({ lyrics: { centred: false }, at: { centre: 0 } });
  });

  test("every piece is inside the window", () => {
    for (const form of Object.values(FORMS)) {
      const { at } = placesOf(form);
      const boxes = [
        [at.coverX, at.coverY, at.coverW, at.coverH],
        [at.titleX, at.titleY, at.titleW, at.titlePx],
        [at.progressX, at.progressY, at.progressW, at.progressH],
        [at.transportX, at.transportY - at.transportH / 2, 0, at.transportH],
        [at.lyricsX, at.lyricsY, at.lyricsW, at.lyricsH],
      ];
      for (const [x, y, width, height] of boxes) {
        expect({ surface: form.surface, x: x >= 0 && x + width <= at.w, y: y >= 0 && y + height <= at.h }).toEqual({ surface: form.surface, x: true, y: true });
      }
    }
  });

  test("the column's block and the controls under the clip are where their drawings put them", () => {
    const column = placesOf(FORMS.column).at;
    expect([column.progressX, column.progressY, column.progressW]).toEqual([20, 517, 560]);
    expect([column.transportX, column.transportY]).toEqual([300, 566]);
    const clip = placesOf(FORMS.youtube).at;
    expect([clip.coverX, clip.coverY, clip.coverW, clip.coverH]).toEqual([16, 48, 582, 327]);
    // Under the clip as under the cover: the title, the progress and the transport in the middle.
    expect([clip.progressX, clip.progressY]).toEqual([16, 445]);
    expect(clip.transportX).toBe(16 + 582 / 2);
  });

  test("with the lyrics under it the clip changes only the picture and the lyrics: the rest goes down with the border", () => {
    const [cover, clip] = [placesOf(FORMS.column), placesOf(FORMS.clipColumn)];
    const lower = 716 - 600;
    for (const [name, value] of Object.entries(cover.at)) {
      if (/^(cover|shadow|sheet|clip$|ad|lyrics|text|line|pill|h$|topShade|shade|melt|captionButton)/.test(name)) continue;
      expect([name, clip.at[name]]).toEqual([name, value + (/Y$/.test(name) ? lower : 0)]);
    }
    expect(clip.pill).toEqual(cover.pill);
    // The video on top, from edge to edge, the lyrics right under it, in the middle as in the cover's column, and the ad in the video's place.
    expect([clip.at.coverX, clip.at.coverY, clip.at.coverW, clip.at.coverH, clip.at.coverR]).toEqual([0, 0, 600, 338, 0]);
    expect([clip.at.lyricsX, clip.at.lyricsY, clip.at.lyricsW, clip.at.lyricsH, clip.at.textPx, clip.at.centre]).toEqual([0, 338, 600, 243, 32, 1]);
    expect([clip.at.topShade, clip.at.footShade, clip.at.melt, clip.at.caption, clip.at.captionButton]).toEqual([1, 0, 1, 0, 1]);
    expect(clip.ad).toEqual({ x: 0, y: 0, width: 600, height: 338 });
    expect(clip.room).toEqual({ x: 0, y: 338, width: 600, height: 231 });
    expect(clip.player).toMatchObject({ mode: "column", strip: { x: 0, y: 581, width: 600, height: 135 }, bands: [] });
  });

  test("with the lyrics on it the clip is the window, and each piece is where the cover's column has it", () => {
    const [cover, clip] = [placesOf({ ...FORMS.column, width: 800, height: 450 }), placesOf(FORMS.immersive)];
    for (const [name, value] of Object.entries(cover.at)) {
      if (/^(cover|shadow|sheet|clip$|ad|text|artist$|times$|topShade|footShade|shade|caption)/.test(name)) continue;
      expect([name, clip.at[name]]).toEqual([name, value]);
    }
    expect([clip.at.coverX, clip.at.coverY, clip.at.coverW, clip.at.coverH]).toEqual([0, 0, 800, 450]);
    expect([clip.at.topShade, clip.at.footShade, clip.at.melt, clip.at.caption, clip.at.captionButton]).toEqual([1, 1, 0, 1, 1]);
    // Two lines at the foot of the video, over the title: 28 px and, 14 px over it, 17 px.
    expect([clip.at.textX, clip.at.textW, clip.at.textPx, clip.lyrics]).toEqual([60, 680, 28, null]);
    expect(clip.caption!.base + 4 + 17 * 1.25 + 14).toBeCloseTo(450 - 135, 9);
    // The queue and the search are over the clip where the cover's column has them.
    expect(placesOf({ ...FORMS.immersive, panel: true }).room).toEqual(cover.room);
  });

  test("in an ad nothing is over the video, with the lyrics on it and under it, and it stays where it was", () => {
    for (const [surface, width, height, plain, panel] of [
      ["immersive", 800, 647, FORMS.immersive, false],
      ["immersive", 800, 467, FORMS.immersive, true],
      ["clipColumn", 600, 764, FORMS.clipColumn, false],
      ["clipColumn", 600, 764, FORMS.clipColumn, true],
    ] as const) {
      const { at, ad, room, pill } = placesOf(inAd(asked(surface, width, height), panel));
      const [was] = [placesOf(plain).at];
      expect([at.up, at.topShade, at.footShade, at.melt, at.caption]).toEqual([48, 0, 0, 0, 0]);
      if (!(surface === "immersive" && panel)) expect([at.coverX, at.coverY - at.up, at.coverW, at.coverH]).toEqual([was.coverX, 0, was.coverW, was.coverH]);
      const foot = ad!.y + ad!.height;
      expect(ad!.y).toBeGreaterThanOrEqual(48);
      for (const top of [at.titleY, at.progressY, at.transportY - 18]) expect(top).toBeGreaterThanOrEqual(foot);
      expect(ad!.x + ad!.width <= room.x || foot <= room.y || !panel).toBe(true);
      expect(at.transportY - VOLUME_PILL.height / 2).toBeGreaterThan(foot);
      expect(pill.width).toBeGreaterThan(0);
    }
    // Until the window has made room everything is where it was: what is over whom is the page's (`layers.ts`).
    expect(placesOf({ ...FORMS.immersive, ad: true }).at).toEqual(placesOf(FORMS.immersive).at);
  });

  test("a clip of another shape is whole in the middle of the window", () => {
    const { at } = placesOf({ ...FORMS.immersive, ratio: 4 / 3 });
    expect([at.coverX, at.coverY, at.coverW, at.coverH]).toEqual([100, 0, 600, 450]);
  });

  test("a wide window with no room for its cover is a column", () => {
    expect(placesOf(asked("wide", 900, 300)).shown).toBe("column");
    // So low, the type gives way until a line on two rows fits under the pill's band; from there up it is the widest one.
    for (const [height, px] of [[300, 31], [310, 36], [320, 40], [600, 40]] as const) {
      const { lyrics } = placesOf(asked("wide", 900, height));
      if (lyrics?.centred) expect([height, Math.round(lyrics.fontPx)]).toEqual([height, px]);
    }
    expect(placesOf(asked("column", 320, 300)).lyrics!.fontPx).toBe(24);
  });

  test("an ad is whole in every tall form, in the clip's place, the cover's or the lyrics', and the bar only says it", () => {
    for (const panel of [false, true]) {
      for (const [name, form] of Object.entries(FORMS)) {
        const { ad, at, room } = placesOf(inAd(name === "immersive" ? { ...form, height: panel ? 467 : 647 } : form, panel));
        if (name === "home") continue; // Home has its own (`adBox`)
        if (name === "bar") {
          expect([ad, at.h]).toEqual([null, DOCK_DEFAULT_HEIGHT]);
          continue;
        }
        expect(ad!.width).toBeGreaterThanOrEqual(name === "column" && panel ? 280 : 300);
        expect(ad!.x >= 0 && ad!.y >= 0 && ad!.x + ad!.width <= at.w && ad!.y + ad!.height <= at.titleY).toBe(true);
        // What is searched is never under it.
        if (panel) expect(ad!.x + ad!.width <= room.x || ad!.y + ad!.height <= room.y).toBe(true);
      }
    }
    const { at } = placesOf({ ...FORMS.column, ad: true });
    expect(at.adW / at.adH).toBeCloseTo(16 / 9, 9);
    // The lyrics wait where they are, out of sight; beside it they stay.
    expect([at.lyrics, placesOf({ ...FORMS.wide, ad: true }).at.lyrics]).toEqual([0, 1]);
    expect({ ...at, lyrics: 1 } as typeof at).toEqual(placesOf(FORMS.column).at);
  });

  test("the bar's next line is never over the progress: a bar too low for it has only the current one", () => {
    for (let height = 54; height <= 90; height += 1) {
      const { at, next } = placesOf(asked("bar", 600, height));
      const bottom = at.lineY + 17 * 1.2 + (next ? 2 + 13 * 1.3 : 0);
      expect({ height, clear: bottom <= at.progressY }).toEqual({ height, clear: true });
      // In the middle of the bar, one line or two.
      expect((at.lineY + bottom) / 2).toBeCloseTo(height / 2, 9);
    }
    expect([54, 57, 58, 70].map((height) => placesOf(asked("bar", 600, height)).next)).toEqual([false, false, true, true]);
  });

  test("the bar's line is cut by the room it is drawn in, at any width, with a track or none", () => {
    for (const width of [320, 360, 420, 600, 820]) {
      for (const hasTrack of [true, false]) {
        const { at } = placesOf({ ...asked("bar", width, 70), hasTrack });
        expect(at.lyricsW).toBe(barTextWidth(width, hasTrack, true, false));
      }
    }
    expect(barTextWidth(320, true, false, false)).toBe(104);
  });

  test("an ad is there at every height above the bar's, over a list too", () => {
    for (const panel of [false, true]) {
      for (let height = 221; height <= 700; height += 1) {
        for (const form of [asked("column", 320, height), asked("column", 600, height), asked("clipColumn", 600, height), asked("clipColumn", 320, height), asked("immersive", 800, height), asked("immersive", 320, height), asked("wide", 900, height), asked("youtube", 960, height)]) {
          const { ad, at } = placesOf(inAd(form, panel));
          expect(ad!.height).toBeGreaterThanOrEqual(35);
          expect(ad!.y + ad!.height).toBeLessThanOrEqual(at.titleY);
        }
      }
    }
  });

  test("on the way to the bar there is always a whole current line", () => {
    for (let bar = 0; bar <= 1; bar += 0.05) expect(Math.max(listAlpha(bar), barLineAlpha(bar))).toBeCloseTo(1, 9);
  });
});

describe("the queue and the volume, at the ends of the transport's row", () => {
  const TALL = 24;
  /** What each piece takes of its row, left to right: the ink of the queue, the three buttons and the speaker. */
  const row = ({ at }: ReturnType<typeof placesOf>) => {
    const [side, reach] = [at.play / 2, at.play / 2 + at.gap + at.skip];
    return {
      queue: [at.queueX + at.queueSize / 12, at.queueX + (at.queueSize * 11) / 12],
      transport: [at.transportX - reach, at.transportX + reach],
      pause: [at.transportX - side, at.transportX + side],
      speaker: [at.speakerX - (at.speakerSize * 18.1) / 24, at.speakerX],
    };
  };
  const pillOf = ({ at, pill }: ReturnType<typeof placesOf>) => ({ left: at.speakerX + 10 - pill.width, right: at.speakerX + 10, top: at.transportY - 18, bottom: at.transportY + 18 });

  test("as drawn, in the three forms at the drawing's sizes", () => {
    const column = placesOf(asked("column", 348, 360));
    expect([column.at.transportX, column.at.transportY, column.at.queueX, column.at.speakerX, column.at.speakerSize]).toEqual([174, 326, 18, 328, TALL]);
    expect(column.pill).toEqual({ width: 135, covers: "next", text: false });
    const wide = placesOf(asked("wide", 712, 520));
    expect([wide.at.transportX, wide.at.transportY, wide.at.queueX, wide.at.speakerX]).toEqual([167, 452, 35, 297]);
    expect(wide.pill).toEqual({ width: 111, covers: "next", text: false });
    const bar = placesOf(asked("bar", 712, 70));
    expect([bar.at.transportX, bar.at.speakerX, bar.at.speakerSize, bar.at.titleW, bar.at.progressW]).toEqual([624, 567, 20, 460, 460]);
    expect([bar.pill, bar.at.queue]).toEqual([{ width: 160, covers: null, text: false }, 0]);
  });

  const SIZES = {
    column: [320, 348, 400, 480, 639].flatMap((width) => [300, 360, 700].map((height) => [width, height])),
    wide: Array.from({ length: 60 }, (_, i) => 640 + 20 * i).flatMap((width) => Array.from({ length: 12 }, (_, i) => [width, 340 + 60 * i])),
    clipColumn: [320, 400, 480, 519, 520, 600, 639].flatMap((width) => Array.from({ length: 14 }, (_, i) => [width, 300 + 50 * i])),
    immersive: [320, 500, 640, 800, 1200, 1900].flatMap((width) => [230, 360, 450, 647, 1000].map((height) => [width, height])),
    youtube: Array.from({ length: 60 }, (_, i) => 640 + 20 * i).flatMap((width) => Array.from({ length: 12 }, (_, i) => [width, 423 + 50 * i])),
    bar: [320, 360, 420, 600, 712, 1200].flatMap((width) => [54, 70, 90].map((height) => [width, height])),
  };
  test("an ad is under no pill, with the clip's place or none", () => {
    for (const [surface, sizes] of Object.entries(SIZES) as [PlayingSurface, number[][]][]) {
      for (const [width, height] of sizes) {
        const placed = placesOf(inAd(asked(surface, width, height)));
        if (!placed.ad) continue;
        const pill = pillOf(placed);
        const clear = pill.top >= placed.ad.y + placed.ad.height || pill.left >= placed.ad.x + placed.ad.width;
        expect({ surface, width, height, clear }).toEqual({ surface, width, height, clear: true });
      }
    }
  });
  test("at every size nothing of the row is over the rest, and the open pill leaves the pause and the video alone", () => {
    for (const [surface, sizes] of Object.entries(SIZES) as [PlayingSurface, number[][]][]) {
      for (const [width, height] of sizes) {
        const placed = placesOf(asked(surface, width, height));
        const { queue, transport, pause, speaker } = row(placed);
        if (!placed.at.speaker) {
          expect([surface, width < 356]).toEqual(["bar", true]);
          continue;
        }
        const caption = [placed.at.captionX + placed.at.queueSize / 12, placed.at.captionX + (placed.at.queueSize * 11) / 12];
        const pieces = [...(placed.at.queue ? [queue] : []), ...(placed.at.captionButton ? [caption] : []), transport, speaker].sort((a, b) => a[0] - b[0]);
        const pill = pillOf(placed);
        const clear = {
          apart: pieces.every((piece, i) => i === 0 || piece[0] - pieces[i - 1][1] >= 10 - 1e-9),
          inside: pieces[0][0] >= 0 && pieces.at(-1)![1] <= width && pill.right <= width && pill.bottom <= height,
          title: placed.shown === "column" || surface === "clipColumn" || surface === "immersive" || placed.at.titleY + 20 < pill.top || placed.at.titleX + placed.at.titleW <= pieces[0][0],
          pause: pill.right <= pause[0] || pill.left - pause[1] >= 14 - 1e-9 || (placed.pill.covers === "play" && placed.at.progressW < 236 && pill.left > transport[0] + placed.at.skip),
          wideEnough: placed.pill.width >= 104 - 1e-9,
          // With the lyrics on the clip all of it is over the video, but in an ad.
          video: surface === "immersive" || placed.player === null || pill.top >= placed.player.video.y + placed.player.video.height || pill.left >= placed.player.video.x + placed.player.video.width,
          // The text it goes over shows enough to be read, or leaves.
          text: placed.pill.covers === "queue" || placed.shown === "bar" ? placed.pill.text === pill.left - placed.at.titleX < 48 && pill.left >= placed.at.titleX - 1e-9 : !placed.pill.text,
          // What it goes over leaves; what stays is not touched.
          covers: placed.pill.covers === "play" ? pill.left < pause[1] + 14 : placed.pill.covers === "next" ? pill.left < transport[1] + 8 : pill.left >= transport[1] || pill.right <= transport[0],
        };
        expect({ surface, width, height, shown: placed.shown, pill: placed.pill.width, ...clear }).toEqual({ surface, width, height, shown: placed.shown, pill: placed.pill.width, apart: true, inside: true, title: true, pause: true, wideEnough: true, video: true, text: true, covers: true });
      }
    }
  });

  test("with no volume the play stays where it is, the queue too, and the bar's text has the room", () => {
    for (const form of Object.values(FORMS)) {
      const [has, none] = [placesOf(form).at, placesOf({ ...form, volume: false }).at];
      expect([none.speaker, none.transportX, none.queue]).toEqual([0, has.transportX, has.queue]);
      if (form.surface !== "bar") expect(none.queueX).toBe(has.queueX);
    }
    expect(barTextWidth(712, true, false, false) - barTextWidth(712, true, true, false)).toBe(36);
    expect(placesOf({ ...FORMS.bar, hasTrack: false }).at.speaker).toBe(0);
    // Nor in a bar where the line would be left with less than the narrowest one gives it.
    for (let width = 320; width <= 420; width += 1) expect(barTextWidth(width, true, true, false)).toBeGreaterThanOrEqual(104);
    expect([355, 356].map((width) => placesOf(asked("bar", width, 70)).at.speaker)).toEqual([0, 1]);
  });
});

describe("like and dislike", () => {
  /** The ink of each, as drawn: a hand is 18 of the 24 of its box. */
  const inks = ({ at }: ReturnType<typeof placesOf>) => {
    const ink = (at.rateSize * 18) / 24;
    const like = at.rateX - 2 * ink - at.rateApart - at.rateSize / 4;
    return [like, like + ink, at.rateX - ink, at.rateX, at.rateY];
  };
  const rated = (surface: PlayingSurface, width: number, height: number, more: Partial<Asked> = {}) => placesOf(asked(surface, width, height, { rate: true, ...more }));
  const close = (got: number[], want: number[]) => got.forEach((value, i) => expect(value, `${i} of ${got}`).toBeCloseTo(want[i], 1));

  test("as in the approved drawing, in every form", () => {
    // Where the text ends, and the middle of the two: measured in the drawing (2026-12-29).
    close([...inks(rated("column", 600, 600)).slice(3), rated("column", 600, 600).at.titleW], [580, 485, 491.5]);
    // The clip in one column has them where the cover's has: at the end of the title's row, over the clip or under it.
    close([...inks(rated("immersive", 800, 450)).slice(3), rated("immersive", 800, 450).at.titleW], [780, 335, 691.5]);
    close([...inks(rated("clipColumn", 600, 716)).slice(3), rated("clipColumn", 600, 716).at.titleW], [580, 601, 491.5]);
    close([...inks(rated("wide", 820, 560)).slice(3), rated("wide", 820, 560).at.titleW], [348, 406, 231.5]);
    close([...inks(rated("youtube", 960, 530)).slice(3), rated("youtube", 960, 530).at.titleW], [598, 412, 513.5]);
    close([...inks(rated("youtube", 799, 423)).slice(3), rated("youtube", 799, 423).at.titleW], [251.1, 353, 169.8]);
    close(inks(rated("bar", 712, 70)).slice(3), [523.9, 35]);
  });

  test("with none, the text goes where it always did, and nothing else moves", () => {
    // Home's bar has none.
    expect(placesOf({ ...FORMS.home, rate: true }).at).toEqual(placesOf(FORMS.home).at);
    for (const form of Object.values(FORMS).filter(({ surface }) => surface !== "home")) {
      const [has, none] = [placesOf({ ...form, rate: true }).at, placesOf(form).at];
      expect([has.rate, none.rate]).toEqual([1, 0]);
      expect(has.titleW).toBeLessThan(none.titleW);
      const { titleW, artistW, rate, lyricsW, progressW, ...rest } = none;
      expect(has).toMatchObject(form.surface === "bar" ? rest : { ...rest, lyricsW, progressW });
    }
  });

  test("they end with the progress, 16 px from the text, and touch neither the queue nor the speaker", () => {
    for (const [surface, width, height] of [["column", 320, 300], ["column", 639, 700], ["wide", 700, 390], ["wide", 1440, 900], ["youtube", 960, 530], ["youtube", 480, 423], ["youtube", 1440, 900]] as const) {
      const placed = rated(surface, width, height);
      const { at } = placed;
      const [left, , , right] = inks(placed);
      const row = placed.player?.stripShape === "row";
      const end = row ? at.queueX + at.queueSize / 12 - 24 : at.progressX + at.progressW;
      expect(right, `${surface} ${width}`).toBeCloseTo(end, 0);
      expect(left - (at.titleX + at.titleW)).toBeGreaterThanOrEqual(16 - 1e-9);
      expect(at.titleW).toBeGreaterThan(0);
    }
  });

  test("a bar narrower than 430 px has none, with a volume or not, and its text all their room", () => {
    for (const volume of [true, false]) {
      expect([429, 430].map((width) => rated("bar", width, 70, { volume }).at.rate)).toEqual([0, 1]);
      expect(barTextWidth(429, true, volume, true)).toBe(barTextWidth(429, true, volume, false));
      for (let width = 430; width <= 900; width += 1) expect(barTextWidth(width, true, volume, true)).toBeGreaterThanOrEqual(104);
    }
    expect(rated("bar", 712, 70, { hasTrack: false }).at.rate).toBe(0);
    const { at } = rated("bar", 600, 70);
    expect([at.titleW, at.progressW, at.lyricsW]).toEqual([1, 1, 1].map(() => barTextWidth(600, true, true, true)));
    // Between the text and the speaker's ink.
    expect(inks(rated("bar", 600, 70))[0]).toBeGreaterThan(at.titleX + at.titleW);
    expect(at.speakerX - (at.speakerSize * 18.1) / 24 - at.rateX).toBeCloseTo(28, 9);
  });
});

test("the_volumes_pill_is_never_under_its_least_however_little_its_row_has", () => {
  expect(pillOver(300, 40)).toEqual({ width: VOLUME_PILL.most, text: false });
  expect(pillOver(150, 40).width).toBe(150 + VOLUME_PILL.past - 40); // down to where the text begins
  for (const speaker of [120, 60, 0]) expect(pillOver(speaker, 40)).toEqual({ width: VOLUME_PILL.least, text: true });
});
