import { describe, expect, test } from "bun:test";
import { type RGB, contrastRatio, over, relativeLuminance } from "./contrast";
import { DOCK } from "./dock";
import {
  BACKDROP_LOOKS,
  BOTTOM_BLOCK,
  BUSY_ACTION_ALPHA,
  COLUMN_BLOCK,
  type ContrastRole,
  IDLE,
  INACTIVE_FLOOR,
  LINE_LADDERS,
  LIST,
  NO_LYRICS,
  PILL,
  PROGRESS,
  REASON_INK,
  TOP_BAR,
  WIDE_COVER,
  auxLook,
  disabledInk,
  lineLook,
} from "./look";
import { TRANSPORT_METRICS } from "./transport";
import { WORD_TONE_ALPHAS } from "./wordHighlight";

/** The alpha of an `rgba(255,255,255,a)` string. */
const whiteAlpha = (css: string) => Number(/rgba\(255,\s*255,\s*255,\s*([\d.]+)\)/.exec(css)?.[1]);

/**
 * Every white alpha the screens ship with a contrast role (`data-contrast`), by where it is drawn: the veil
 * guarantees a role's floor only at or above the floor's alpha (`BackdropLook.floors`), so an alpha under
 * it would be text the veil never looked at (review I1).
 */
const SHIPPED: [string, number, ContrastRole][] = [
  ["top bar icons", TOP_BAR.alpha, "control"],
  ["bottom block artist (strip, no lyrics)", BOTTOM_BLOCK.artistAlpha, "meta"],
  ["column artist", COLUMN_BLOCK.artistAlpha, "meta"],
  ["column times", COLUMN_BLOCK.progress.timeAlpha, "meta"],
  ["side by side artist", WIDE_COVER.artistAlpha, "meta"],
  ["progress times", PROGRESS.timeAlpha, "meta"],
  ["sync pill text", whiteAlpha(PILL.text), "meta"],
  ["karaoke word not sung yet", WORD_TONE_ALPHAS.upcoming, "meta"],
  ["list section heading", LIST.sectionAlpha, "meta"],
  ["list detail", LIST.detailAlpha, "meta"],
  ["list control", LIST.controlAlpha, "control"],
  ["list disabled control", LIST.disabledAlpha, "inactive"],
  ["played row title", LIST.playedAlpha, "meta"],
  ["played row detail", LIST.playedAlpha * LIST.detailAlpha, "inactive"],
  ["played row control", LIST.playedAlpha * LIST.controlAlpha, "inactive"],
  ["played row disabled control", LIST.playedAlpha * disabledInk(LIST.playedAlpha), "inactive"],
  ["no-lyrics status", NO_LYRICS.statusAlpha, "meta"],
  ["an action while it runs", BUSY_ACTION_ALPHA, "inactive"],
  ["idle detail", IDLE.detailAlpha, "meta"],
  ["idle link", IDLE.linkAlpha, "meta"],
  ["bar's next lyric line", DOCK.nextAlpha, "inactive"],
  ["a locked skip", TRANSPORT_METRICS.skipDisabledOpacity, "inactive"],
];

const WHITE: RGB = { r: 1, g: 1, b: 1 };
const unit = (c: { r: number; g: number; b: number }): RGB => ({ r: c.r / 255, g: c.g / 255, b: c.b / 255 });
const ratio = (ink: RGB, alpha: number, bg: RGB) => contrastRatio(relativeLuminance(over(ink, alpha, bg)), relativeLuminance(bg));
/** White 10%, the lit row's highlight (`LIST.highlight`), read from its CSS. */
const HIGHLIGHT = whiteAlpha(LIST.highlight);

/** Every grey backdrop on which a look's white floors hold bare: what the veil guarantees. */
function heldGreys(floors: (typeof BACKDROP_LOOKS)[keyof typeof BACKDROP_LOOKS]["floors"]): RGB[] {
  const out: RGB[] = [];
  for (let step = 0; step <= 200; step++) {
    const bg: RGB = { r: step / 200, g: step / 200, b: step / 200 };
    if (Object.values(floors).every(({ alpha, min }) => ratio(WHITE, alpha, bg) >= min)) out.push(bg);
  }
  return out;
}

describe("floors", () => {
  test("every_alpha_shipped_with_a_role_is_at_or_above_its_floor_on_every_backdrop", () => {
    for (const [name, alpha, role] of SHIPPED) {
      expect(Number.isFinite(alpha), name).toBe(true);
      for (const look of Object.values(BACKDROP_LOOKS)) expect(alpha, `${name} (${role})`).toBeGreaterThanOrEqual(look.floors[role].alpha - 1e-9);
    }
  });

  test("every_lyric_line_is_at_or_above_its_floor_on_its_backdrop", () => {
    for (const backdrop of Object.keys(LINE_LADDERS) as (keyof typeof LINE_LADDERS)[]) {
      const floors = BACKDROP_LOOKS[backdrop].floors;
      for (const synced of [true, false]) {
        for (let index = 0; index < 12; index++) {
          const look = lineLook(index, 5, synced, backdrop);
          expect(look.opacity, `${backdrop} line ${index}`).toBeGreaterThanOrEqual(floors[look.role].alpha - 1e-9);
        }
      }
    }
  });

  test("the_inactive_floor_is_the_least_inactive_line", () => {
    // The distant line of the blurred ladder; the column's lines all recede less.
    const least = Math.min(...Object.values(LINE_LADDERS).flatMap((ladder) => [...ladder.above, ...ladder.below]));
    expect(least).toBe(INACTIVE_FLOOR);
    expect(INACTIVE_FLOOR).toBe(0.28);
  });

  test("an_aux_line_is_three_quarters_of_its_line_with_no_clamp", () => {
    // Under its floor in alpha by design: it is measured by its own derived floor (`aux-<role>`), never the veil's.
    expect(auxLook(lineLook(0, 5, true)).opacity).toBeCloseTo(0.21, 9);
    expect(auxLook(lineLook(0, 5, true)).opacity).toBeLessThan(INACTIVE_FLOOR);
  });

  test("a_lit_row_keeps_the_drawn_inks_and_each_holds_its_roles_floor_ink_over_the_highlight", () => {
    // A lit row is measured by a floor derived from its role's (`LitRole`): the floor's ink over the
    // highlight on the brightest held grey. Every ink a lit row draws, on every held grey, keeps at least
    // what the floor's own ink keeps there, so the derived floor holds wherever the role's floor does.
    expect(HIGHLIGHT).toBe(LIST.highlightAlpha);
    const inks: [string, RGB, number, "meta" | "control" | "inactive"][] = [
      ["title", WHITE, 1, "meta"],
      ["detail", WHITE, LIST.detailAlpha, "meta"],
      ["control", WHITE, LIST.controlAlpha, "control"],
      ["disabled control", WHITE, disabledInk(1), "inactive"],
      ["played title", WHITE, LIST.playedAlpha, "meta"],
      ["played detail", WHITE, LIST.playedAlpha * LIST.detailAlpha, "inactive"],
      ["played control", WHITE, LIST.playedAlpha * LIST.controlAlpha, "inactive"],
      ["played disabled control", WHITE, LIST.playedAlpha * disabledInk(LIST.playedAlpha), "inactive"],
      ["reason", unit(REASON_INK), 1, "meta"],
      ["played reason", unit(REASON_INK), LIST.playedAlpha, "inactive"],
    ];
    for (const look of Object.values(BACKDROP_LOOKS)) {
      for (const bare of heldGreys(look.floors)) {
        const lit = over(WHITE, HIGHLIGHT, bare);
        for (const [name, ink, alpha, role] of inks) {
          const floor = look.floors[role];
          expect(ratio(ink, alpha, lit), `lit ${name}`).toBeGreaterThanOrEqual(ratio(WHITE, floor.alpha, lit) - 1e-9);
          // Unlit, the same ink holds its role's floor bare, as white at the floor's alpha does.
          expect(ratio(ink, alpha, bare), name).toBeGreaterThanOrEqual(ratio(WHITE, floor.alpha, bare) - 1e-9);
        }
      }
    }
  });
});
