// The wide mode's glass panel takes its colour from the cover's edge; on a light cover (or a sky)
// that colour is light, and white lyrics on it fall under the lens contract (4.5:1 current, 3:1
// others). The owner ruled (2026-12-07): darken the panel only as much as the contract needs, the
// same rule the one-column lens follows. A dark cover's panel stays untouched.
import { type HSB, SURFACE_SATURATE_BOOST, brightnessScaled, hsbToRgb, saturate } from "./coverTint";
import { type RGB, lensTintAlpha } from "./lyricLens";

/** The glass paints the cover tint at this opacity (`PANEL_COVER_OPACITY` in PlayingTwoCol). */
const GLASS_TINT_OPACITY = 0.62;
/** Under the tint, the glass has a light base (`.ptc__glass` background-color). */
const GLASS_BASE_WHITE = 0.34;
/**
 * The window is transparent: behind the glass is the desktop, which cannot be read. A mid grey
 * stands for a typical wallpaper; a very bright one leaves the panel a little short of the contract.
 */
const ASSUMED_DESKTOP = 0.5;

/** The panel's colour where it is brightest (the top of its gradient), as the eye sees it. */
export function panelBackdrop(panel: HSB, baseWhite = GLASS_BASE_WHITE): RGB {
  const top = hsbToRgb(brightnessScaled(saturate(panel, SURFACE_SATURATE_BOOST), 1.2));
  const under = baseWhite + (1 - baseWhite) * ASSUMED_DESKTOP;
  const mix = (channel: number) => GLASS_TINT_OPACITY * (channel / 255) + (1 - GLASS_TINT_OPACITY) * under;
  return { r: mix(top.r), g: mix(top.g), b: mix(top.b) };
}

/**
 * How dark (0..0.85) a black layer over the panel must be for white lyrics to keep the contract.
 * `baseWhite`: the light base under the tint (the wide panel has one; the bar's glass does not).
 */
export function panelTintAlpha(panel: HSB, baseWhite = GLASS_BASE_WHITE): number {
  return lensTintAlpha([panelBackdrop(panel, baseWhite)]);
}
