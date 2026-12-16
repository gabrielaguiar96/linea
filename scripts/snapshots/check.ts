// The measurement the gallery runs on each shot. Pure: the browser side (`measure.ts`) only reads boxes
// and pixels; the verdicts live here, in CSS pixels and 0-255 channels, and are tested without a browser.
// Imports only `src/lib/contrast.ts` (never the lens), so the lens can go without touching this.
import { type RGB, contrastRatio, over, relativeLuminance } from "../../src/lib/contrast";
import { STRINGS } from "../../src/lib/i18n";

export type Role = "current" | "meta" | "control" | "inactive";

/** The least contrast each role of text or icon may have against its worst background pixel. */
export const ROLE_MIN: Record<Role, number> = { current: 4.5, meta: 3, control: 3, inactive: 1.6 };

export type Box = {
  label: string;
  role: Role;
  x: number;
  y: number;
  width: number;
  height: number;
  color: { r: number; g: number; b: number; a: number };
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

/** A box's verdict from the lightest and darkest pixel behind it; `null` pixels (off the canvas) mean unmeasured, which fails. */
export function boxVerdict(box: Box, extremes: { light: Pixel; dark: Pixel } | null): Verdict {
  const min = ROLE_MIN[box.role];
  if (!extremes) return { label: box.label, role: box.role, ratio: null, min, pass: false, measured: false };
  const ratio = contrastOf(box.color, [extremes.light, extremes.dark]);
  return { label: box.label, role: box.role, ratio: Math.round(ratio * 100) / 100, min, pass: ratio >= min, measured: true };
}

type Size = { width: number; height: number };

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
      corners.some((c) => c.inX(x) && c.inY(y) && Math.hypot(x - c.cx, y - c.cy) > radius),
    );
    if (cut) out.push(`${box.label}: in a rounded corner (radius ${radius})`);
  }
  return out;
}

export const MARGIN_RULES: Record<string, { left?: number; right?: number; bottom?: number }> = {
  "bottom-block": { left: 20, right: 20, bottom: 18 },
  "top-bar": { left: 10, right: 10 },
};
const MARGIN_TOLERANCE = 1;

export function marginFailures(
  groups: { name: string; x: number; y: number; width: number; height: number }[],
  size: Size,
): string[] {
  const out: string[] = [];
  for (const group of groups) {
    const rule = MARGIN_RULES[group.name];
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
