// The window's forms, for any player: one column, two columns and the bar. The window's size is the form (and the
// bar's lock): the buttons only size the window, and dragging the border past 640 px changes it by itself. But for one:
// with the lyrics on the clip one column is as wide as the clip, and only its buttons leave it (`formOf`, which alone
// says the form). What the two tall forms show, for Linea's player, is the recording that plays: the song's cover or the
// clip. A form plays, pauses and loads nothing: the music does not know which one it is in.
import { columnClipSize, columnWithoutAd, fitColumnClip } from "../player/columnClip";
import { type Size, fitPlayer } from "../player/fit";
import { type AdRoom, IMMERSIVE, fitImmersive, immersiveSize, withoutAd } from "../player/immersive";
import { pictureKind } from "../player/thumb";
import { PLAYER_DEFAULT_SIZE, PLAYER_MIN_SIZE } from "../player/layout";
import { WIDE_SIZE, WIDTH_TWO_COLUMN_MIN } from "./design";
import { isDockSurface } from "./dock";
import { HOLD_SCANS } from "./hold";
import type { QueueItem } from "./state";

export type Form = "one" | "two" | "bar";
export type TallForm = Exclude<Form, "bar">;
/** A recording of a song in Linea's player: the song itself, with its cover, or its clip. */
export type PlayerView = "music" | "video";
/** The picture in a tall form: the song's cover, or its clip (the surfaces of `isClip`). */
export type Picture = "cover" | "clip";

/** What the window keeps across launches (Rust `Settings`). */
export interface WindowSettings {
  dockLocked: boolean;
  /** The form the bar expands to, and the one Linea opens in. */
  twoColumns: boolean;
  /** The recording the next song starts with, when it has both: the last one asked for. */
  playerView: PlayerView;
  /** Each form's size, as the person left it. */
  lastColumnSize: [number, number] | null;
  lastWideSize: [number, number] | null;
  lastPlayerSize: [number, number] | null;
  /** One column with the clip and the lyrics under it; until it has one, it comes from `lastColumnSize`. */
  lastColumnClipSize: [number, number] | null;
  /** And with the lyrics on it. */
  lastImmersiveSize: [number, number] | null;
  /** In one column the lyrics are on the clip, and not under it. */
  lyricsOnVideo: boolean;
  /** The first opening was seen (`onboarding/`): Linea opens on its own screens from then on. */
  onboarded: boolean;
}

export const FIRST_SETTINGS: WindowSettings = {
  dockLocked: false,
  twoColumns: false,
  playerView: "music",
  lastColumnSize: null,
  lastWideSize: null,
  lastPlayerSize: null,
  lastColumnClipSize: null,
  lastImmersiveSize: null,
  lyricsOnVideo: true,
  onboarded: false,
};

/** The one column's first size: the window's own (`tauri.conf.json`). */
export const COLUMN_SIZE: Size = { width: 600, height: 600 };

/** The form of a window with this `size` that shows `picture`. With the lyrics on the clip the width says nothing: it is one
 *  column until it is asked to be two. */
export function formOf(size: Size, settings: Pick<WindowSettings, "dockLocked" | "twoColumns" | "lyricsOnVideo">, picture: Picture): Form {
  if (isDockSurface(size.height, settings.dockLocked)) return "bar";
  if (picture === "clip" && settings.lyricsOnVideo && !settings.twoColumns) return "one";
  return size.width >= WIDTH_TWO_COLUMN_MIN ? "two" : "one";
}

/**
 * The recording that plays of the item: a song with its album's cover, or a clip. With both, it is the other one than its
 * pair; alone, what the page says of it (`WirePlayer.clip`), and until it does the shape of its picture (`pictureKind`).
 */
export function recordingOf(item: QueueItem, clip: boolean | undefined): PlayerView {
  if (item.pair) return item.pair.kind === "song" ? "video" : "music";
  return (clip ?? pictureKind(item.thumbnailUrl) === "video") ? "video" : "music";
}

/** The still of the song's clip, whichever of its recordings plays; `null`, it has none. */
export function clipPicture(item: QueueItem): string | null {
  const clip = recordingOf(item, undefined) === "video" ? item : item.pair;
  return clip?.thumbnailUrl ?? null;
}

/** The other recording, asked for: the player turns to it in a moment, or once its ad is over. */
export interface Turning {
  /** The song asked it of, by the ids of its two recordings: the item has the one that plays. */
  ids: readonly string[];
  view: PlayerView;
  /** Pressed again before the state had what was pressed first: it shows the one asked for, or will on the way, and may
   *  still show the other before the player is back in it. This many more states are given to that. */
  mayPass: number;
}

/** `before`: what was still to come as this was pressed. */
export function turnTo(item: QueueItem, view: PlayerView, before: Turning | null): Turning {
  const ids = [item.videoId, ...(item.pair ? [item.pair.videoId] : [])];
  const again = before !== null && before.ids.includes(item.videoId);
  return { ids, view, mayPass: again || recordingOf(item, undefined) === view ? HOLD_SCANS : 0 };
}

/** What is still to come at the next state: nothing once the item plays in the recording asked for, is another song or has
 *  no other recording (the same clip, played alone right after), nor once the player has none or another player has the
 *  window. `item` is `null` for a moment between two songs too, which ends nothing. */
export function stillTurning(turning: Turning, now: { item: QueueItem | null; current: number | null; hasTrack: boolean }): Turning | null {
  if (now.item === null) return now.current !== null && !now.hasTrack ? turning : null;
  if (now.item.pair === undefined || !turning.ids.includes(now.item.videoId)) return null;
  if (recordingOf(now.item, undefined) !== turning.view) return { ...turning, mayPass: 0 };
  return turning.mayPass > 0 ? { ...turning, mayPass: turning.mayPass - 1 } : null;
}

export type FormButton = "one" | "two" | "bar" | "expand" | "music" | "video";

/** Where a button takes the window. The clip is asked for to be seen: a bar, which has no room for it, opens. */
export function press(button: FormButton, at: { form: Form; twoColumns: boolean }): Form {
  switch (button) {
    case "video":
      if (at.form !== "bar") return at.form;
    // falls through
    case "expand":
      return at.twoColumns ? "two" : "one";
    case "music":
      return at.form;
    default:
      return button;
  }
}

/** The top bar's buttons for the forms, and what a press does. */
export interface FormButtons {
  /** The form the window is in, lit; none at Home, which is no form of the song's. */
  at: Form | null;
  /** The ones there are here. */
  shown: readonly Form[];
  /** The lit half of "Music | Video", the recording that plays; `null` where the song has only that one. */
  view: PlayerView | null;
  onPress: (button: FormButton) => void;
}

const whole = (size: Size): [number, number] => [Math.round(size.width), Math.round(size.height)];

/** The settings with the tall window's `size` remembered as its `form`'s, never with what an ad added; the bar has none to
 *  keep. */
export function kept(settings: WindowSettings, size: Size, form: Form, picture: Picture, ad: AdRoom | null = null): WindowSettings {
  if (form === "bar") return settings;
  if (form === "two") return { ...settings, twoColumns: true, [picture === "clip" ? "lastPlayerSize" : "lastWideSize"]: whole(size) };
  const one = { ...settings, twoColumns: false };
  if (picture === "cover") return { ...one, lastColumnSize: whole(size) };
  if (!settings.lyricsOnVideo) return { ...one, lastColumnClipSize: whole(columnWithoutAd(size, ad !== null)) };
  const plain = withoutAd(size, ad);
  return plain === null ? one : { ...one, lastImmersiveSize: whole(plain) };
}

/** The size the window takes in a form: the person's last one there, no bigger than the screen it is on. The clip's hugs its
 *  content, and in one column has room for an `ad`. */
export function sizeOf(form: TallForm, picture: Picture, settings: WindowSettings, room: Size, ad: AdRoom | null = null): Size {
  const saved = (size: [number, number] | null, first: Size) => (size === null ? { ...first } : { width: size[0], height: size[1] });
  const inside = ({ width, height }: Size) => ({ width: Math.min(width, Math.floor(room.width)), height: Math.min(height, Math.floor(room.height)) });
  if (form === "one") {
    if (picture === "cover") return inside(saved(settings.lastColumnSize, COLUMN_SIZE));
    if (settings.lyricsOnVideo) return immersiveSize(saved(settings.lastImmersiveSize, { width: IMMERSIVE.width, height: 0 }), room, ad);
    return columnClipSize(saved(settings.lastColumnClipSize ?? settings.lastColumnSize, COLUMN_SIZE), room, ad !== null);
  }
  if (picture === "cover") return inside(saved(settings.lastWideSize, WIDE_SIZE));
  const { width, height } = saved(settings.lastPlayerSize, PLAYER_DEFAULT_SIZE);
  const size = { width: Math.max(WIDTH_TWO_COLUMN_MIN, width), height: Math.max(PLAYER_MIN_SIZE.height, height) };
  return fitPlayer(size, size, room);
}

/** The size the clip's window takes after a drag of its border from `from` to `to`: that of the form it was let go in, and a bar
 *  has nothing to hug. */
export function fitClip(from: Size, to: Size, room: Size, settings: WindowSettings, ad: AdRoom | null): Size {
  const form = formOf(to, settings, "clip");
  if (form === "bar") return to;
  if (form === "two") return fitPlayer(from, to, room);
  return settings.lyricsOnVideo ? fitImmersive(from, to, room, ad) : fitColumnClip(to, room, ad !== null);
}
