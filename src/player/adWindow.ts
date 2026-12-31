// The window's size as an ad comes, changes its room (a panel opens beside it) and goes, with the clip in one column.
import { type Size, near } from "./fit";
import type { AdRoom } from "./immersive";

/** The size the window had before the ad, and the last one it was given for it. */
export interface BeforeAd {
  size: Size;
  given: Size;
}

/**
 * From `at`, with the room of `had`, to that of `ad`: `asked` is the clip's own size with it, and `hugs` says that `at` is the
 * clip's own with `had`. A window whose size is not the clip's (maximized, or on Wayland, where none is fitted) only grows.
 * Only one seen with no ad is the size of before it: a form come to in the ad has none, and goes to the clip's own.
 */
export function windowForAd({ at, hugs, asked, had, ad, before }: { at: Size; hugs: boolean; asked: Size; had: AdRoom | null; ad: AdRoom | null; before: BeforeAd | null }): { to: Size; before: BeforeAd | null } {
  const size = had === null ? { width: at.width, height: at.height } : before !== null && near(before.given, at, 1) ? before.size : null;
  if (ad === null) return { to: size ?? (hugs ? asked : { width: at.width, height: at.height }), before: null };
  const to = hugs ? asked : { width: at.width, height: Math.max(at.height, asked.height) };
  return { to, before: size && { size, given: to } };
}
