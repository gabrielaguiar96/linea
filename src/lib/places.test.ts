import { describe, expect, test } from "bun:test";
import { DOCK_DEFAULT_HEIGHT } from "./dock";
import { LYRICS } from "./look";
import { type Asked, type PlayingSurface, barLineAlpha, barTextWidth, listAlpha, placesOf } from "./places";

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
  ...more,
});
/** Each form at its own size. */
const FORMS = {
  column: asked("column", 600, 600),
  wide: asked("wide", 820, 560),
  youtube: asked("youtube", 960, 530),
  bar: asked("bar", 600, DOCK_DEFAULT_HEIGHT),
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

  test("the lyrics are as wide in em in every form at its own size: no line wraps again on the way", () => {
    for (const form of [FORMS.column, FORMS.wide, FORMS.youtube]) {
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
        const { ad, at, room } = placesOf({ ...form, ad: true, panel });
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
        expect(at.lyricsW).toBe(barTextWidth(width, hasTrack));
      }
    }
    expect(barTextWidth(320, true)).toBe(104);
  });

  test("an ad is there at every height above the bar's, over a list too", () => {
    for (const panel of [false, true]) {
      for (let height = 221; height <= 700; height += 1) {
        for (const form of [asked("column", 320, height), asked("column", 600, height), asked("wide", 900, height), asked("youtube", 960, height)]) {
          const { ad, at } = placesOf({ ...form, ad: true, panel });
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
