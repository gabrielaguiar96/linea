// The measurement the gallery runs on each shot. Pure: the browser side (`measure.ts`) only reads boxes
// and pixels; the verdicts live here, in CSS pixels and 0-255 channels, and are tested without a browser.
// Imports only `src/lib/contrast.ts` (never the lens), so the lens can go without touching this.
import { type RGB, contrastRatio, over, relativeLuminance } from "../../src/lib/contrast";
import { STRINGS } from "../../src/lib/i18n";
import { AUX, type AuxRole, BACKDROP_LOOKS, type BackdropLookName, type ContrastRole, type Floor, FADED_OUT, LIST, LYRICS, type LitRole, NEXT_SLACK, fadeAlpha } from "../../src/lib/look";

export type Role = ContrastRole | AuxRole | LitRole;

const WHITE: RGB = { r: 1, g: 1, b: 1 };
const grey = (v: number): RGB => ({ r: v, g: v, b: v });
const ratioOver = (alpha: number, bg: RGB) => contrastRatio(relativeLuminance(over(WHITE, alpha, bg)), relativeLuminance(bg));
const hundredths = (ratio: number) => Math.floor(ratio * 100) / 100;

/** The brightest grey on which a floor holds exactly: white at the floor's alpha keeps its minimum there. */
function heldGrey(floor: Floor): RGB {
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 40; i++) {
    const mid = (lo + hi) / 2;
    if (ratioOver(floor.alpha, grey(mid)) >= floor.min) lo = mid;
    else hi = mid;
  }
  return grey(lo);
}

/**
 * An auxiliary line's floor, from its line's: white at three quarters of the floor's alpha (`AUX`), over the
 * brightest grey on which its line's floor holds exactly, rounded down to a hundredth. It holds wherever its
 * line's floor does, so it asks the veil for nothing.
 */
export function auxMin(floor: Floor): number {
  return hundredths(ratioOver(floor.alpha * AUX.opacityRatio, heldGrey(floor)));
}

/**
 * A lit row's floor (`LitRole`), from its role's: white at the floor's alpha over the row's highlight
 * (`LIST.highlightAlpha`) laid on the brightest grey on which the role's floor holds exactly, rounded down
 * to a hundredth. It holds wherever the role's floor does, so a lit row asks the veil for nothing.
 */
export function litMin(floor: Floor): number {
  return hundredths(ratioOver(floor.alpha, over(WHITE, LIST.highlightAlpha, heldGrey(floor))));
}

/**
 * The least contrast a role of text or icon may have against its worst background pixel, over the backdrop
 * it is drawn on (`data-floors`: the look's `floors`; the blurred look's where nothing says). An auxiliary
 * line's is derived from its line's (`auxMin`), a lit row's from its role's (`litMin`).
 */
export function roleMin(role: Role, floors: BackdropLookName = "blurred"): number {
  const look = BACKDROP_LOOKS[floors].floors;
  if (role === "aux-current" || role === "aux-meta" || role === "aux-inactive") return auxMin(look[role.slice(4) as ContrastRole]);
  if (role === "lit-meta" || role === "lit-control" || role === "lit-inactive") return litMin(look[role.slice(4) as ContrastRole]);
  return look[role].min;
}

export type Box = {
  label: string;
  role: Role;
  /** The backdrop's floors it is measured by (`data-floors` on an ancestor); absent, the blurred look's. */
  floors?: BackdropLookName;
  x: number;
  y: number;
  width: number;
  height: number;
  color: { r: number; g: number; b: number; a: number };
  /** The soft edges of the scroller this box lives in (its rect and the two fade lengths in px), when it has them. */
  fade?: { y: number; height: number; top: number; bottom: number; clear: number; power: number; /** The bottom's own shape, the top's unless given. */ end?: { clear: number; power: number } };
};

type Pixel = { r: number; g: number; b: number };
const unit = (p: Pixel): RGB => ({ r: p.r / 255, g: p.g / 255, b: p.b / 255 });

/** The color composed over each background pixel (normal alpha, in sRGB): the lowest ratio of them all. */
export function contrastOf(color: Box["color"], background: Pixel[]): number {
  const ink = unit(color);
  let worst = Number.POSITIVE_INFINITY;
  for (const pixel of background) {
    const bg = unit(pixel);
    const ratio = contrastRatio(relativeLuminance(over(ink, color.a, bg)), relativeLuminance(bg));
    if (ratio < worst) worst = ratio;
  }
  return worst;
}

export type Verdict = { label: string; role: Role; ratio: number | null; min: number; pass: boolean; measured: boolean };

/** The roles the scroller's fade is measured on. A lyric line that recedes (`inactive`) is meant to melt away. */
const MASKED_ROLES: ReadonlySet<Role> = new Set(["current", "meta", "control", "lit-meta", "lit-control"]);

/**
 * The mask's alpha over a box (already cut to its visible part): the least over the part drawn, which is at
 * its end nearest each edge since the fade only rises inward. 1 for a box with no fade, or whose role recedes.
 */
export function maskAlpha(box: Pick<Box, "role" | "y" | "height" | "fade">): number {
  const fade = box.fade;
  if (!fade || !MASKED_ROLES.has(box.role)) return 1;
  const fromTop = box.y - fade.y;
  const fromBottom = fade.y + fade.height - (box.y + box.height);
  return Math.min(fadeAlpha(fromTop, fade.top, fade), fadeAlpha(fromBottom, fade.bottom, fade.end ?? fade));
}

/** A box's verdict from the lightest and darkest pixel behind it; `null` pixels (off the canvas) mean unmeasured, which fails. */
export function boxVerdict(box: Box, extremes: { light: Pixel; dark: Pixel } | null): Verdict {
  const min = roleMin(box.role, box.floors);
  if (!extremes) return { label: box.label, role: box.role, ratio: null, min, pass: false, measured: false };
  const ratio = contrastOf({ ...box.color, a: box.color.a * maskAlpha(box) }, [extremes.light, extremes.dark]);
  return { label: box.label, role: box.role, ratio: Math.round(ratio * 100) / 100, min, pass: ratio >= min, measured: true };
}

type Size = { width: number; height: number };
type Rect = { x: number; y: number; width: number; height: number };

/**
 * How far a row may overhang an edge and not be across it, and how far into the ramp it may show: the
 * text's rect and the layout disagree by up to a pixel (measured: a column's first line, whole at the top
 * of its scroller, reads 0.7 px over it).
 */
const CUT_TOLERANCE = 1;

/**
 * The rows a lyrics scroller cuts hard. A row across an edge (its whole rect, `rows`, one per row of text,
 * not cut to the scroller) is drawn up to where the scroller ends; if any of what shows inside is past the
 * fade's fully clear zone, the mask is above 0 right where the glyphs are cut, a sharp edge. A row that
 * shows only inside the clear zone is not drawn at all, and a whole row is never cut, even in the fade.
 * An edge with no fade cuts any row across it.
 */
export function hardCuts(boxes: { label: string; fade?: Box["fade"]; rows?: Rect[] }[]): string[] {
  const out: string[] = [];
  for (const { label, fade, rows } of boxes) {
    if (!fade || !rows) continue;
    const top = fade.y;
    const bottom = fade.y + fade.height;
    for (const row of rows) {
      const end = row.y + row.height;
      if (row.y < top - CUT_TOLERANCE && end > top + CUT_TOLERANCE) {
        const inside = end - top;
        if (fadeAlpha(inside - CUT_TOLERANCE, fade.top, fade) > 0) {
          out.push(`${label}: cut hard at the top edge (${round(inside)} px inside, clear for ${round(fade.top * fade.clear)})`);
        }
      }
      if (row.y < bottom - CUT_TOLERANCE && end > bottom + CUT_TOLERANCE) {
        const inside = bottom - row.y;
        if (fadeAlpha(inside - CUT_TOLERANCE, fade.bottom, fade.end ?? fade) > 0) {
          out.push(`${label}: cut hard at the bottom edge (${round(inside)} px inside, clear for ${round(fade.bottom * (fade.end ?? fade).clear)})`);
        }
      }
    }
  }
  return out;
}

/**
 * What the column's next line must show (`Shot.next`, spec 5.2(1)): `{ aux }`, its text and its first `aux`
 * aux lines whole above the bottom fade (its other aux lines not drawn); `"gone"`, nothing of it (a current
 * line so tall that the next one cannot end above the scroller).
 */
export type NextLine = { aux: number } | "gone";

/**
 * Where the column's next line breaks `want`, one line each. `boxes` are the marked boxes in the page's
 * order (`MARKED_BOXES`: the hidden ones left out), each line's text box (its rows, whole, the visible aux
 * text included) followed by its aux lines' boxes; the next line is the first line after the current one.
 * A row ends above the fade when it ends no lower than where the bottom fade starts, give or take
 * `NEXT_SLACK` and the text rect's pixel (`CUT_TOLERANCE`). And whatever `want` says, every line after
 * the next one that shows anything inside the scroller shows whole above the fade: never in part.
 */
export function nextLineFailures(boxes: { label: string; role: string; fade?: Box["fade"]; rows?: Rect[] }[], want: NextLine): string[] {
  const lyric = boxes.filter((box) => box.fade && box.rows && ["current", "inactive", "aux-current", "aux-inactive"].includes(box.role));
  const at = lyric.findIndex((box) => box.role === "current");
  if (at < 0) return ["next line: no current line in a scroller"];
  const fade = lyric[at].fade!;
  const shown = (row: Rect) => row.y < fade.y + fade.height && row.y + row.height > fade.y;
  const whole = (row: Rect) => row.y + row.height <= fade.y + fade.height - fade.bottom + NEXT_SLACK + CUT_TOLERANCE;
  // The lines after the current one: each a text box and its aux boxes, only the ones drawn in the scroller.
  const after: { text: (typeof lyric)[number]; aux: typeof lyric }[] = [];
  for (const box of lyric.slice(at + 1)) {
    if (box.role === "inactive") after.push({ text: box, aux: [] });
    else if (box.role === "aux-inactive" && after.length > 0) after[after.length - 1].aux.push(box);
  }
  const drawn = after.filter((line) => line.text.rows!.some(shown));
  const out: string[] = [];
  if (want === "gone") {
    for (const line of drawn) out.push(`next line: ${line.text.label} shows, but the next line and those after it must be gone`);
    return out;
  }
  const [next, ...rest] = drawn;
  if (!next) return ["next line: not drawn"];
  for (const box of [next.text, ...next.aux]) {
    for (const row of box.rows!) {
      if (!whole(row)) out.push(`next line: ${box.label} has a row ending ${round(row.y + row.height - (fade.y + fade.height - fade.bottom))} px into the bottom fade`);
    }
  }
  if (next.aux.length !== want.aux) out.push(`next line: ${next.aux.length} aux lines shown (want ${want.aux})`);
  for (const line of rest) {
    if (!line.text.rows!.every(whole)) out.push(`next line: ${line.text.label}, after the next line, shows in part`);
  }
  return out;
}

/** The lyrics' scroller and its lines, as `LYRICS_READ` reads them (window coordinates). */
export type LyricsRead = {
  /** The top of the lyrics' area: the panel's, or the pill's foot while it shows. */
  top: number;
  scroller: { y: number; height: number; fadeTop: number; clear: number; power: number; clearTop: number; anchorAt: number; edge: string };
  lines: {
    id: string;
    active: boolean;
    drawn: boolean;
    clip: number | null;
    y: number;
    height: number;
    rows: { y: number; height: number }[];
    auxRows?: { y: number; height: number }[];
  }[];
} | null;

/**
 * The line above the current one never vanishes (spec 5.1; the owner's, 2026-12-17), on every lyrics
 * scroller with a current line and a line before it: every row of it (its own text's and its aux rows, its
 * last ones) that lies whole between the scroller's top and the current line is drawn (the line not hidden,
 * the row not under its clip), and the first of them starts clear of the top fade drawn (within `NEXT_SLACK`
 * and the text rect's pixel), so its ink shows at its ladder's alpha. A row across the scroller's top is
 * `hardCuts`' to judge (clipped, or melted inside the clear zone). With `rows`, the line above's own text
 * must wrap to that many rows (the fixture's case: one, two or three), and some of it must show. Nothing to
 * say without a scroller or a line above, unless `rows` asks for one.
 */
export function aboveLineFailures(read: LyricsRead, rows?: number): string[] {
  const want = rows === undefined ? [] : [`line above: none to read (want one on ${rows} rows)`];
  if (!read) return want;
  const at = read.lines.findIndex((line) => line.active);
  if (at <= 0) return want;
  const { scroller } = read;
  const above = read.lines[at - 1];
  const current = read.lines[at];
  const out: string[] = [];
  if (rows !== undefined && above.rows.length !== rows) out.push(`line above: ${above.rows.length} rows (want ${rows})`);
  const all = [...above.rows, ...(above.auxRows ?? [])].sort((a, b) => a.y - b.y);
  const fits = all.filter((row) => row.y >= scroller.y - CUT_TOLERANCE && row.y + row.height <= current.y + CUT_TOLERANCE);
  if (fits.length === 0) return rows === undefined ? out : [...out, "line above: no row of it fits above the current line"];
  if (!above.drawn) return [...out, `line above: hidden whole, though ${fits.length} of its rows fit above the current line`];
  const shown = fits.filter((row) => above.clip === null || row.y >= above.clip - CUT_TOLERANCE);
  if (shown.length < fits.length) out.push(`line above: ${fits.length - shown.length} of its rows that fit are clipped`);
  const first = shown[0];
  if (first !== undefined && first.y - scroller.y + NEXT_SLACK + CUT_TOLERANCE < scroller.fadeTop) {
    out.push(`line above: its first row starts ${round(scroller.fadeTop - (first.y - scroller.y))} px inside the top fade (want it clear)`);
  }
  return out;
}

/**
 * No hole over the lyrics (spec 10.4; the owner's, 2026-12-23), side by side and in the YouTube mode: with a line
 * before the ones that show, the first ink (a row the mask draws at `FADED_OUT` or more, the current line's
 * included) starts within a row and a gap of the top of the lyrics' area, which is all a row cut by the edge, and so
 * not drawn, can leave.
 */
export function topGapFailures(read: LyricsRead): string[] {
  if (!read) return [];
  const { scroller, top, lines } = read;
  const at = lines.findIndex((line) => line.active);
  const first = lines[0]?.rows[0];
  if (at <= 0 || first === undefined || first.y >= top - CUT_TOLERANCE) return [];
  const ink = (row: { y: number; height: number }) => fadeAlpha(row.y + row.height - scroller.y, scroller.fadeTop, scroller) >= FADED_OUT;
  const shown = lines
    .slice(0, at + 1)
    .filter((line) => line.drawn)
    .flatMap((line) => line.rows.filter((row) => (line.clip === null || row.y >= line.clip - CUT_TOLERANCE) && row.y >= scroller.y - CUT_TOLERANCE && ink(row)));
  const gap = Math.min(...shown.map((row) => row.y)) - top;
  const most = (first.height * (LYRICS.lineHeight + LYRICS.gapEm)) / LYRICS.lineHeight + CUT_TOLERANCE;
  return gap > most ? [`lines above: ${round(gap)} px empty over the first one that shows (at most ${round(most)})`] : [];
}

/**
 * How a shot's first line starts (`firstLineFailures`): in the slot above the anchor, the second line at it
 * (`"slot"`); or, too tall for the slot, held at the top fade's end, the second line under the anchor until
 * the follow scrolls it there (`"held"`).
 */
export type FirstLine = "slot" | "held";

/**
 * The start of timed lyrics (spec 5.1; the owner's, 2026-12-17), on a shot whose first line is current: the
 * first line fully clear of the top fade (the default one, `clearTop`, and the one drawn), and the start the
 * shot is made for (`want`): in the slot, the second line at the anchor (its top or its middle, by `edge`),
 * within a pixel; held, the first line's top at the fade's end and the second line under the anchor. A shot
 * made for the slot never passes as held, nor the other way.
 */
export function firstLineFailures(read: LyricsRead, want: FirstLine): string[] {
  if (!read) return ["first line: no lyrics scroller"];
  const [first, second] = read.lines;
  if (first === undefined || second === undefined) return ["first line: fewer than two lines"];
  if (!first.active) return [`first line: ${first.id} is not the current line`];
  const { scroller } = read;
  const top = first.y - scroller.y;
  const out: string[] = [];
  if (top < scroller.clearTop - CUT_TOLERANCE) out.push(`first line: its top ${round(top)} px under the scroller's, inside the top fade (${scroller.clearTop})`);
  if (top < scroller.fadeTop - CUT_TOLERANCE) out.push(`first line: its top ${round(top)} px under the scroller's, inside the fade drawn (${scroller.fadeTop})`);
  const rests = second.y - scroller.y + (scroller.edge === "middle" ? second.height / 2 : 0);
  if (want === "slot") {
    if (Math.abs(rests - scroller.anchorAt) > CUT_TOLERANCE) {
      out.push(`first line: the second line's ${scroller.edge} at ${round(rests)} px (want the anchor, ${round(scroller.anchorAt)})`);
    }
    return out;
  }
  const end = Math.ceil(scroller.clearTop);
  if (Math.abs(top - end) > CUT_TOLERANCE) out.push(`first line: its top at ${round(top)} px (want it held at the top fade's end, ${end})`);
  if (rests <= scroller.anchorAt + CUT_TOLERANCE) {
    out.push(`first line: the second line's ${scroller.edge} at ${round(rests)} px (want it under the anchor, ${round(scroller.anchorAt)}: the first fits the slot)`);
  }
  return out;
}

/**
 * The YouTube mode or the regular window side by side, as `PLAYER_BOXES` reads it (window coordinates). `top`
 * is the video or the cover, `foot` what ends the block under it (the strip; the title, the progress and the
 * transport), `panel` the lyrics' rectangle.
 */
export type PlayerBoxes = {
  layout: "beside" | "below" | "wide";
  width: number;
  height: number;
  header: Rect | null;
  top: Rect | null;
  foot: Rect | null;
  panel: Rect | null;
  scroller: Rect | null;
  pill: Rect | null;
} | null;

/** How far apart two edges the layout puts together may read: subpixel layout. */
const EDGE_TOLERANCE = 0.5;
/** The tallest empty band over or under the content, as a share of the window's height (spec 10.3). */
export const EMPTY_BAND_SHARE = 0.1;
/** The widest empty band at each side of the video, below it (spec 10.3). */
export const EMPTY_SIDE = 16;

/**
 * No big empty band (spec 10.3; the owner's, 2026-12-23: "tem muito espaço vazio ainda", with the leftover
 * split evenly, which the gate before this one asked for): between the top bar and the video (or the side by
 * side's cover), and under what ends its block, at most 10% of the window's height; at each side of the video, at
 * most 16 px (beside it, up to the panel). Below, the video starts at the bar's foot and the panel ends at the
 * window's. In the YouTube mode beside the video the lyrics take the whole height at its
 * right, from the bar to the window's foot, and the sync pill, when shown, sits `pillTop` under the bar.
 * Nothing to say on another surface.
 */
export function emptyBandFailures(boxes: PlayerBoxes, pillTop: number): string[] {
  if (!boxes) return [];
  const { layout, header, top, foot, panel, scroller, pill } = boxes;
  if (!header || !top || !foot || !panel) return ["empty band: the bar, the video or cover, the block under it or the panel is missing"];
  const out: string[] = [];
  const bar = header.y + header.height;
  const most = EMPTY_BAND_SHARE * boxes.height;
  const band = (where: string, px: number, limit: number) => {
    if (px > limit + EDGE_TOLERANCE) out.push(`empty band: ${round(px)} px ${where} (at most ${round(limit)})`);
  };
  band("over the content", top.y - bar, most);
  /** Its foot at the window's. */
  const toTheFoot = (name: string, box: Rect | null) => {
    if (box && Math.abs(box.y + box.height - boxes.height) > EDGE_TOLERANCE) out.push(`empty band: ${name} at ${round(box.y + box.height)} (want the window's foot, ${boxes.height})`);
  };
  if (layout !== "wide") band("at the video's left", top.x, EMPTY_SIDE);
  if (layout === "below") {
    if (Math.abs(top.y - bar) > EDGE_TOLERANCE) out.push(`empty band: the video starts at ${round(top.y)} (want the bar's foot, ${round(bar)})`);
    band("at the video's right", boxes.width - top.x - top.width, EMPTY_SIDE);
    band("under the strip", panel.y - foot.y - foot.height, most);
    toTheFoot("the panel ends", panel);
    return out;
  }
  if (layout === "beside") band("between the video and the panel", panel.x - top.x - top.width, EMPTY_SIDE);
  band("under the content", boxes.height - foot.y - foot.height, most);
  if (layout === "wide") return out;
  if (Math.abs(panel.y - bar) > EDGE_TOLERANCE) out.push(`empty band: the panel starts at ${round(panel.y)} (want the bar's foot, ${round(bar)})`);
  toTheFoot("the panel ends", panel);
  toTheFoot("the lyrics end", scroller);
  if (pill && Math.abs(pill.y - bar - pillTop) > EDGE_TOLERANCE) out.push(`empty band: the pill ${round(pill.y - bar)} px under the bar (want ${pillTop})`);
  return out;
}

/**
 * The part of a box that is drawn: the box cut by every clipping ancestor's rect (`clips`, the elements
 * whose overflow is not `visible`) and by the window. `null` when nothing of it is drawn (a lyric line
 * scrolled out of its scroller, a box off the window). Only the drawn part is measured: a line's hidden
 * second row under the bottom block is not text anyone sees over the block.
 */
export function visiblePart<B extends Rect>(box: B, clips: Rect[], size: Size): B | null {
  return cutBy(box, [...clips, { x: 0, y: 0, width: size.width, height: size.height }]);
}

/** A clipping ancestor's rect; `scrollsX` / `scrollsY` when its overflow on that axis is `auto` or `scroll`. */
export type Clip = Rect & { scrollsX: boolean; scrollsY: boolean };

/** The roles that are what a screen is for: never hidden by a scroll, so a hidden one is a defect. */
const NEVER_SCROLLED: ReadonlySet<Role> = new Set(["current", "control", "lit-control"]);

/**
 * Whether `rect` reaches into the fade of either end (its whole length: the clear zone, where nothing is drawn,
 * and the ramp, where the ink rises). A row melting out of a list there is being scrolled away: it is judged
 * where it rests, between the fades, and `hardCuts` judges what the edge cuts.
 */
function inFade(rect: Rect, fade: NonNullable<Box["fade"]>): boolean {
  const slack = 0.5;
  return (fade.top > 0 && rect.y < fade.y + fade.top - slack) || (fade.bottom > 0 && rect.y + rect.height > fade.y + fade.height - fade.bottom + slack);
}

/** Whether the mask draws nothing of `rect`: what shows of it is all in a fade's fully clear zone (its end nearest the middle, where the mask is at its most). */
function undrawn(rect: Rect, fade: NonNullable<Box["fade"]>): boolean {
  return Math.min(fadeAlpha(rect.y + rect.height - fade.y, fade.top, fade), fadeAlpha(fade.y + fade.height - rect.y, fade.bottom, fade.end ?? fade)) <= 0;
}

/**
 * What a box is measured by. Drawn, even in part: its visible part. Missed whole by a scroller along an
 * axis it scrolls (a lyric line scrolled out above or below), or a line that recedes (`inactive`) with
 * nothing of it past the fade's clear zone (`undrawn`): `"scrolled"`, not measured and listed as clipped. Anything else that hides it whole (off the window; past the side of a list that only scrolls
 * up and down; a frame that does not scroll) leaves the whole box, as before, whose pixels are not on the
 * canvas, so it fails as unmeasured. A `current` or `control` box is never scrolled: hidden, it fails.
 *
 * The one exception is the lists' (`inList`: the queue's and the search's scrollers, marked `data-list`),
 * whose rows are many and scroll: there a `control` or `meta` box counts as scrolled out when it is hidden
 * whole along the scroll axis, or reaches into the fade of either end (clear zone or ramp), where it is
 * melting out of the list. A
 * `current` box keeps the never-scrolled rule everywhere. A row the list's edge cuts hard is still
 * `hardCuts`' to fail.
 */
export function measuredPart<B extends Rect & { role: Role; inList?: boolean; fade?: Box["fade"] }>(box: B, clips: Clip[], size: Size): B | "scrolled" {
  const listBox = box.inList === true && box.role !== "current";
  const drawn = visiblePart(box, clips, size);
  if (drawn !== null && box.role === "inactive" && box.fade && undrawn(drawn, box.fade)) return "scrolled";
  if (drawn !== null) return listBox && box.fade && inFade(drawn, box.fade) ? "scrolled" : drawn;
  if (NEVER_SCROLLED.has(box.role) && !listBox) return box;
  const missesY = (clip: Clip) => box.y + box.height <= clip.y || box.y >= clip.y + clip.height;
  const missesX = (clip: Clip) => box.x + box.width <= clip.x || box.x >= clip.x + clip.width;
  if (clips.some((clip) => (clip.scrollsY && missesY(clip)) || (clip.scrollsX && missesX(clip)))) return "scrolled";
  return box;
}

function cutBy<B extends Rect>(box: B, rects: Rect[]): B | null {
  let x0 = box.x;
  let y0 = box.y;
  let x1 = box.x + box.width;
  let y1 = box.y + box.height;
  for (const clip of rects) {
    x0 = Math.max(x0, clip.x);
    y0 = Math.max(y0, clip.y);
    x1 = Math.min(x1, clip.x + clip.width);
    y1 = Math.min(y1, clip.y + clip.height);
  }
  if (x1 - x0 <= 0 || y1 - y0 <= 0) return null;
  return { ...box, x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
}

const round = (n: number) => Math.round(n * 10) / 10;

export function opticFailures(
  boxes: Box[],
  size: Size,
  rules: { topBar: number; radius: number; exempt?: string[] },
): string[] {
  const out: string[] = [];
  const exempt = new Set(rules.exempt ?? []);
  const { radius } = rules;
  const corners = [
    { cx: radius, cy: radius, inX: (x: number) => x < radius, inY: (y: number) => y < radius },
    { cx: size.width - radius, cy: radius, inX: (x: number) => x > size.width - radius, inY: (y: number) => y < radius },
    { cx: radius, cy: size.height - radius, inX: (x: number) => x < radius, inY: (y: number) => y > size.height - radius },
    {
      cx: size.width - radius,
      cy: size.height - radius,
      inX: (x: number) => x > size.width - radius,
      inY: (y: number) => y > size.height - radius,
    },
  ];
  for (const box of boxes) {
    if (rules.topBar > 0 && !exempt.has(box.label) && box.y < rules.topBar && box.y + box.height > 0) {
      out.push(`${box.label}: under the top bar (y ${round(box.y)} < ${rules.topBar})`);
    }
    const points = [
      [box.x, box.y],
      [box.x + box.width, box.y],
      [box.x, box.y + box.height],
      [box.x + box.width, box.y + box.height],
    ];
    const cut = points.some(([x, y]) =>
      corners.some((c) => c.inX(x) && c.inY(y) && Math.hypot(x - c.cx, y - c.cy) > radius + CUT_TOLERANCE),
    );
    if (cut) out.push(`${box.label}: in a rounded corner (radius ${radius})`);
  }
  return out;
}

type MarginRule = { left?: number; right?: number; bottom?: number };
export const MARGIN_RULES = {
  "bottom-block": { left: 20, right: 20, bottom: 18 },
  "top-bar": { left: 10, right: 10 },
} satisfies Record<string, MarginRule>;
const marginRule = (name: string): MarginRule | undefined =>
  Object.hasOwn(MARGIN_RULES, name) ? (MARGIN_RULES as Record<string, MarginRule>)[name] : undefined;
const MARGIN_TOLERANCE = 1;

/** An optic group a shot is measured on (`data-optic`): the ones with a margin rule. */
export type OpticGroup = keyof typeof MARGIN_RULES;

/**
 * The groups a shot was declared to have (`Shot.optics`) against the ones measured on it. A missing one
 * fails: `marginFailures` only reads the groups that are there, so a lost `data-optic` mark would report
 * no margin at all and pass. One that is there but not declared fails too, so the declaration stays the
 * truth. A mark with no margin rule is not a group of this check.
 */
export function groupFailures(groups: { name: string }[], expected: readonly string[]): string[] {
  const found = new Set(groups.map((g) => g.name).filter((name) => marginRule(name) !== undefined));
  const want = new Set(expected);
  return [
    ...[...want].filter((name) => !found.has(name)).map((name) => `${name}: the group is missing`),
    ...[...found].filter((name) => !want.has(name)).map((name) => `${name}: a group this shot does not expect`),
  ];
}

/**
 * A fact a shot's DOM must show, which no pixel says (an attribute, an accessible name, an element that must
 * not be there): `count` elements match `selector` (absent: at least one), each with the attributes `attrs`
 * and, when given, the trimmed text `text` and a box `height` CSS px high (within `HEIGHT_TOLERANCE`: a
 * layout no pixel check pins, such as a line that must stay on one row).
 */
export type DomFact = { selector: string; count?: number; attrs?: Record<string, string>; text?: string; height?: number };

/** What the page holds for one fact (`DOM_FACTS`): how many match, and each one's attributes, text and box height. */
export type DomFound = { count: number; attrs: Record<string, string | null>[]; texts: string[]; heights: number[] };

/** A list row's title or detail as drawn, and by how many px it is wider than its room. */
export type RowText = { text: string; over: number };

/** The rows' texts that run past their room: a title or a length must be cut with "…" or fit, never spill. */
export function rowTextFailures(rows: readonly RowText[]): string[] {
  return rows.filter((row) => row.over > 1).map((row) => `row text ${JSON.stringify(row.text)}: ${row.over} px past its room`);
}

/** How far a box's height may be from a fact's `height`: subpixel layout, never a row. */
export const HEIGHT_TOLERANCE = 0.5;

/** The facts a shot's DOM breaks, one line each; `found[i]` is what the page holds for `facts[i]`. */
export function domFailures(facts: readonly DomFact[], found: readonly DomFound[]): string[] {
  const out: string[] = [];
  facts.forEach((fact, i) => {
    const have = found[i] ?? { count: 0, attrs: [], texts: [], heights: [] };
    if (fact.count === undefined ? have.count === 0 : have.count !== fact.count) {
      out.push(`dom ${fact.selector}: ${have.count} found (want ${fact.count ?? "at least 1"})`);
    }
    for (const [index, attrs] of have.attrs.entries()) {
      for (const [name, want] of Object.entries(fact.attrs ?? {})) {
        if (attrs[name] !== want) out.push(`dom ${fact.selector} #${index}: ${name}=${JSON.stringify(attrs[name])} (want ${JSON.stringify(want)})`);
      }
      const text = have.texts[index];
      if (fact.text !== undefined && text !== fact.text) out.push(`dom ${fact.selector} #${index}: text ${JSON.stringify(text)} (want ${JSON.stringify(fact.text)})`);
      const height = have.heights[index];
      if (fact.height !== undefined && !(height !== undefined && Math.abs(height - fact.height) <= HEIGHT_TOLERANCE)) {
        out.push(`dom ${fact.selector} #${index}: height ${height === undefined ? "unknown" : round(height)} (want ${fact.height})`);
      }
    }
  });
  return out;
}

/**
 * One read of the backdrop's layers while its look switches (`LOOK_SAMPLER`): the ms since the reads began,
 * and each `[data-look]` layer from the bottom up, with its computed opacity.
 */
export type LookSample = { t: number; layers: { look: string; opacity: number }[] };

/** How far a layer drawn whole may be from opacity 1. */
const WHOLE_TOLERANCE = 0.01;
/** The fade's steepest pace, in its length per ms: `ease-out` starts at about 1.72 its mean pace. */
const FADE_PACE = 2;
/** What a change may add to the fade's pace: the reads' own rounding, never a snap. */
export const SWITCH_STEP = 0.05;

/**
 * How much of `look` a read shows: a whole layer is all of its look; a fading layer over a whole one shows
 * its opacity of its look and leaves the rest to the one under it. `null` when the read is no such state
 * (no layer, more than two, a single layer not whole, or the under one not whole).
 */
export function lookShare(sample: LookSample, look: string): number | null {
  const [bottom, top, ...rest] = sample.layers;
  if (bottom === undefined || rest.length > 0 || Math.abs(bottom.opacity - 1) > WHOLE_TOLERANCE) return null;
  if (top === undefined) return bottom.look === look ? 1 : 0;
  return (top.look === look ? top.opacity : 0) + (bottom.look === look ? 1 - top.opacity : 0);
}

const layersOf = (sample: LookSample) => sample.layers.map((layer) => `${layer.look}@${round(layer.opacity * 100) / 100}`).join(" under ") || "none";

/**
 * What a switch of the backdrop's look breaks (spec 5.2(3)), read from the start to well after its end:
 * it starts on `from` whole and ends on `to` whole (`back`: on `from` again, changed back mid-fade); in
 * between, each read is one whole layer or a fading one over a whole one; a mix of both looks is drawn; the
 * share of `to` never moves faster than a `ms` fade does, frame to frame (a change back reverses from the
 * mix, never snaps);
 * and the under layer goes within `2 * ms`. With `back`, `to` must not have finished first (the probe's own
 * timing: a change back that came late proves nothing), and a fade from the most of `to` drawn back to
 * `from` must show (a swap at once does not).
 */
export function switchFailures(samples: readonly LookSample[], want: { from: string; to: string; ms: number; back: boolean }): string[] {
  const out: string[] = [];
  const first = samples[0];
  const last = samples.at(-1);
  if (first === undefined || last === undefined) return ["switch: no reads"];
  const end = want.back ? want.from : want.to;
  const whole = (sample: LookSample, look: string) => sample.layers.length === 1 && lookShare(sample, look) === 1;
  if (!whole(first, want.from)) out.push(`switch: starts on ${layersOf(first)} (want ${want.from} whole)`);
  if (!whole(last, end)) out.push(`switch: ends on ${layersOf(last)} (want ${end} whole)`);
  const shares = samples.map((sample) => lookShare(sample, want.to));
  const odd = samples.find((_, i) => shares[i] === null);
  if (odd) out.push(`switch at ${round(odd.t)} ms: ${layersOf(odd)} (want one whole layer, or a fading one over a whole one)`);
  const mixed = shares.filter((share): share is number => share !== null && share > SWITCH_STEP && share < 1 - SWITCH_STEP);
  if (mixed.length === 0) out.push(`switch: no mix of ${want.from} and ${want.to} drawn (want a cross-fade)`);
  // The page draws one value a frame, so the reads see the share change once a frame: a change may cover
  // the time since the last change the reads saw, plus the gap between two reads.
  let changedAt = first.t;
  for (let i = 1; i < samples.length; i++) {
    const [before, after] = [shares[i - 1], shares[i]];
    if (before === null || after === null || after === before) continue;
    const elapsed = samples[i].t - changedAt + (samples[i].t - samples[i - 1].t);
    changedAt = samples[i].t;
    const allowed = (FADE_PACE * elapsed) / want.ms + SWITCH_STEP;
    if (Math.abs(after - before) > allowed) {
      out.push(`switch at ${round(samples[i].t)} ms: ${want.to} jumps from ${round(before * 100)}% to ${round(after * 100)}% (want at most ${round(allowed * 100)}%)`);
      break;
    }
  }
  const two = samples.filter((sample) => sample.layers.length === 2);
  const span = two.length ? two[two.length - 1].t - two[0].t : 0;
  if (span > 2 * want.ms) out.push(`switch: two layers for ${round(span)} ms (want the under one gone within ${2 * want.ms})`);
  if (want.back) {
    // The change back: the most of `to` drawn, then a fade from there back to `from`.
    let at = -1;
    shares.forEach((share, i) => {
      if (samples[i].layers.length === 2 && share !== null && (at < 0 || share > (shares[at] ?? 0))) at = i;
    });
    const peak = at < 0 ? 0 : (shares[at] ?? 0);
    if (peak >= 1 - 2 * SWITCH_STEP) out.push(`switch back: ${want.to} reached ${round(peak * 100)}% before the change back (want it changed back mid-fade)`);
    const fadingBack = shares.slice(at + 1).some((share) => share !== null && share > SWITCH_STEP && share < peak - SWITCH_STEP);
    if (at >= 0 && !fadingBack) out.push(`switch back: no fade from ${round(peak * 100)}% of ${want.to} back to ${want.from} (want the change back to reverse from the mix)`);
  }
  return out;
}

export function marginFailures(
  groups: { name: string; x: number; y: number; width: number; height: number }[],
  size: Size,
): string[] {
  const out: string[] = [];
  for (const group of groups) {
    const rule = marginRule(group.name);
    if (!rule) continue;
    const have = {
      left: group.x,
      right: size.width - (group.x + group.width),
      bottom: size.height - (group.y + group.height),
    };
    for (const side of ["left", "right", "bottom"] as const) {
      const want = rule[side];
      if (want !== undefined && Math.abs(have[side] - want) > MARGIN_TOLERANCE) {
        out.push(`${group.name}: ${side} margin ${round(have[side])} (want ${want})`);
      }
    }
  }
  return out;
}

type Table = { en: Record<string, string>; "pt-BR": Record<string, string> };
const DELIMITERS = [" · ", ": ", "…", " "];
const stripEllipsis = (s: string) => s.replace(/(…|\.\.\.)$/, "");

/**
 * The texts that leak English on a Portuguese system: the whole text, or a piece of it between " · " or
 * ": ", equals an English string that differs from its Portuguese one; or it starts with one followed by
 * a delimiter. A start with no delimiter does not count, so short words ("of", "Play") do not accuse
 * "office" or "Playlist".
 */
export function englishLeaks(texts: string[], strings: Table = STRINGS): string[] {
  const portuguese = new Set(Object.values(strings["pt-BR"]).map(stripEllipsis));
  const english = new Set<string>();
  for (const key of Object.keys(strings.en)) {
    const en = strings.en[key];
    const pt = strings["pt-BR"][key];
    if (en === pt) continue;
    const value = stripEllipsis(en);
    // What is the right Portuguese for another key is not a leak.
    if (value && !portuguese.has(value)) english.add(value);
  }
  const leaks = (text: string): boolean => {
    const pieces = text.split(/ · |: /);
    if (english.has(text) || pieces.some((piece) => english.has(piece))) return true;
    for (const value of english) {
      if (!text.startsWith(value)) continue;
      const rest = text.slice(value.length);
      if (DELIMITERS.some((d) => rest.startsWith(d))) return true;
    }
    return false;
  };
  return texts.filter(leaks);
}
