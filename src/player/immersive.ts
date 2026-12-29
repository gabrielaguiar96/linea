// The clip in one column with the lyrics on it (approved on 2026-12-29): the clip is the window, 16:9 from edge to edge,
// and all of the cover's column is over it, each piece where that one has it. In an ad nothing is: the window grows over and
// under the video, which stays, and the pieces go there; with the queue or the search open they are beside a smaller one.
// One place says all of it, for the window's size (`forms.ts`) and for what is drawn in it (`places.ts`).
import { BOTTOM_BLOCK, TOP_BAR, bottomBlockHeight } from "../lib/look";
import type { Size } from "./fit";
import type { Rect } from "./layout";

/** The room the window makes for an ad: around the video, or with a panel open beside it. */
export interface AdRoom {
  panel: boolean;
}

/** The title's block, with its margin. */
const BLOCK = BOTTOM_BLOCK.marginBottom + bottomBlockHeight();

export const IMMERSIVE = {
  /** As much window as the cover's column, 600 × 600, in 16:9. */
  width: 800,
  /** What a drag of the border leaves it at the least. */
  least: 640,
  /** In an ad, from the video to the title's block. */
  adGap: 14,
  /** The ad with a panel beside it, and the gap between the two. */
  adPanel: { x: 20, width: 480, height: 270, gap: 8 },
  /** From the lyrics to the title. */
  captionGap: 14,
  /** The artist and the times, clearer than over the cover (0.65): what is behind them is the clip. */
  detail: 0.9,
  /** The black over the clip, only under what is at its top and at its foot: how much, up to where, and where it is gone. */
  top: { black: 0.55, flat: 40, end: 100 },
  foot: { black: 0.68, block: 0.57, flat: BLOCK, end: BLOCK + 118 },
  /** Over all of it, under the queue and the search. */
  panel: 0.79,
} as const;

/** What an ad's window has over and under the video. */
const AROUND = TOP_BAR.height + IMMERSIVE.adGap + BLOCK;

const tall = (width: number) => Math.round((width * 9) / 16);
/** The widest 16:9 window on a screen with this much `room`. */
const widest = (room: Size) => Math.floor(Math.min(room.width, (Math.floor(room.height) * 16) / 9));

/** The window without an ad, as wide as asked for: 16:9, never under 640 × 360 nor over the screen. */
export function fitWidth(width: number, room: Size): Size {
  const wide = Math.min(widest(room), Math.max(IMMERSIVE.least, Math.round(width)));
  return { width: wide, height: Math.min(tall(wide), Math.floor(room.height)) };
}

/** The window the clip has at `size`, a window's own with no ad, and with one: taller, never past the screen. */
export function immersiveSize(size: Size, room: Size, ad: AdRoom | null = null): Size {
  const plain = fitWidth(size.width, room);
  if (ad === null) return plain;
  const width = ad.panel ? Math.min(Math.max(plain.width, IMMERSIVE.width), Math.floor(room.width)) : plain.width;
  return { width, height: Math.min((ad.panel ? IMMERSIVE.adPanel.height : plain.height) + AROUND, Math.floor(room.height)) };
}

/** `size` with what the ad added taken off it: the one to remember. `null` beside a panel, whose video says nothing of it. */
export function withoutAd(size: Size, ad: AdRoom | null): Size | null {
  if (ad === null) return size;
  return ad.panel ? null : { width: size.width, height: Math.max(0, size.height - AROUND) };
}

/** After a drag of the border from `from` to `to`: the measure the person changed says the other; both, the width. */
export function fitImmersive(from: Size, to: Size, room: Size, ad: AdRoom | null = null): Size {
  const [was, is] = [withoutAd(from, ad), withoutAd(to, ad)];
  if (was === null || is === null) return immersiveSize(to, room, ad);
  // As tall as the screen in an ad, the height is the screen's and says nothing.
  const onlyHeight = Math.abs(is.width - was.width) <= 1 && Math.abs(is.height - was.height) > 1 && (ad === null || to.height < Math.floor(room.height));
  // A width already as this height has it stays: a fixed point.
  const width = onlyHeight && tall(is.width) !== Math.round(is.height) ? (is.height * 16) / 9 : is.width;
  return immersiveSize({ width, height: is.height }, room, ad);
}

export interface ImmersiveClip {
  /** The picture itself, whole and in the middle of its place: around one that is not 16:9 the window's background shows. */
  clip: Rect;
  /** Where a panel goes beside the ad; `null`, where the column has it. */
  beside: Rect | null;
  /** How far down the video is: the top bar's height, with that over it. */
  up: number;
}

/** The video in a window of any size, also one the border is being dragged to. `ratio`: the clip's own width by height. */
export function immersiveClip(width: number, height: number, ad: AdRoom | null, ratio = 16 / 9): ImmersiveClip {
  const { adPanel } = IMMERSIVE;
  const up = ad === null ? 0 : Math.min(TOP_BAR.height, height);
  // In a window dragged low the gap goes before the video does.
  const under = Math.max(0, height - TOP_BAR.height - BLOCK);
  const free = ad === null ? height : under - Math.min(IMMERSIVE.adGap, Math.max(0, under - 40));
  const box = ad?.panel ? { x: adPanel.x, y: up, width: Math.min(adPanel.width, Math.max(0, width - 2 * adPanel.x)), height: Math.min(adPanel.height, free) } : { x: 0, y: up, width, height: free };
  const shape = ad === null ? shapeOf(ratio) : 16 / 9;
  const wide = Math.min(box.width, box.height * shape);
  const high = Math.min(box.height, box.width / shape);
  // A panel's ad stays at its left: what is beside it starts where it ends.
  const clip = { x: box.x + (ad?.panel ? 0 : (box.width - wide) / 2), y: box.y + (box.height - high) / 2, width: wide, height: high };
  const x = box.x + box.width + adPanel.gap;
  return { clip, up, beside: ad?.panel ? { x, y: up, width: Math.max(0, width - x - adPanel.gap), height: Math.max(0, height - BLOCK - up) } : null };
}

/** Encoders round a 16:9 picture's sides to whole blocks (1920 × 1088): this near it is one, and has no edges to show. */
const NEAR = 0.01;
const shapeOf = (ratio: number) => (Math.abs(ratio / (16 / 9) - 1) < NEAR ? 16 / 9 : ratio);

/** From `black` to nothing on a cosine, so that neither end is a line. */
const falls = (black: number, start: number, end: number) =>
  Array.from({ length: 9 }, (_, i) => `rgba(0,0,0,${((black * (1 + Math.cos((Math.PI * i) / 8))) / 2).toFixed(3)}) ${(start + ((end - start) * i) / 8).toFixed(1)}px`).join(",");
export const TOP_SHADE = `linear-gradient(to bottom, ${falls(IMMERSIVE.top.black, IMMERSIVE.top.flat, IMMERSIVE.top.end)})`;
export const FOOT_SHADE = `linear-gradient(to top, rgba(0,0,0,${IMMERSIVE.foot.black}) 0px, ${falls(IMMERSIVE.foot.block, IMMERSIVE.foot.flat, IMMERSIVE.foot.end)})`;
