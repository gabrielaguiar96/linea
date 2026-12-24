// The window's forms, for any player: one column, two columns and the bar. The window's size is the form (and the
// bar's lock): the buttons only size the window, and dragging the border past 640 px changes it by itself. What two
// columns show, for Linea's player, is the person's choice between the song's cover and its clip. Nothing here plays,
// pauses or loads anything: the music does not know which form it is in. (The choice is also which recording plays of a
// song that has both, which the player reads from the saved settings: Rust `set_settings`.)
import { type Size, fitPlayer } from "../player/fit";
import { PLAYER_DEFAULT_SIZE, PLAYER_MIN_SIZE } from "../player/layout";
import { WIDTH_TWO_COLUMN_MIN, WINDOW_PRESETS } from "./design";
import { isDockSurface } from "./dock";
import type { QueueItem } from "./state";

export type Form = "one" | "two" | "bar";
export type TallForm = Exclude<Form, "bar">;
/** What the person last chose for Linea's player: the cover or the clip. */
export type PlayerView = "music" | "video";
/** What two columns are: the cover beside the lyrics, or the clip (the `youtube` surface). */
export type TwoColumns = "cover" | "clip";

/** What the window keeps across launches (Rust `Settings`). */
export interface WindowSettings {
  dockLocked: boolean;
  /** The form the bar expands to, and the one Linea opens in. */
  twoColumns: boolean;
  playerView: PlayerView;
  /** Each form's size, as the person left it. */
  lastColumnSize: [number, number] | null;
  lastWideSize: [number, number] | null;
  lastPlayerSize: [number, number] | null;
}

export const FIRST_SETTINGS: WindowSettings = {
  dockLocked: false,
  twoColumns: false,
  playerView: "music",
  lastColumnSize: null,
  lastWideSize: null,
  lastPlayerSize: null,
};

/** The one column's first size: the window's own (`tauri.conf.json`). */
export const COLUMN_SIZE: Size = { width: 600, height: 600 };

export function formOf(size: Size, dockLocked: boolean): Form {
  if (isDockSurface(size.height, dockLocked)) return "bar";
  return size.width >= WIDTH_TWO_COLUMN_MIN ? "two" : "one";
}

/** Whether the item has a clip to show, its own or its pair's. A song's picture is its album's square art (`…=w544-h544-l90-rj`); a video's is a still. */
export const hasClip = (item: QueueItem | null): boolean => item !== null && (item.pair !== undefined || !/=w\d+-h\d+/.test(item.thumbnailUrl ?? ""));

/** What two columns show of the current track: `item` is Linea's player's, `null` when another player's track is on. */
export const twoColumnsOf = (item: QueueItem | null, view: PlayerView): TwoColumns => (view === "video" && hasClip(item) ? "clip" : "cover");

/**
 * The half of "Music | Video" that is lit, `null` with nothing to choose. A song with both recordings plays the one
 * chosen, in any form; one whose only recording is a clip is what the screen shows of it.
 */
export const viewLit = (item: QueueItem | null, view: PlayerView, clipShown: boolean): PlayerView | null =>
  !hasClip(item) ? null : item?.pair !== undefined ? view : clipShown ? "video" : "music";

export type FormButton = "one" | "two" | "bar" | "expand" | "music" | "video";

/** Where a button takes the window. The choice between cover and clip stays through every form. */
export function press(button: FormButton, at: { form: Form; view: PlayerView; twoColumns: boolean }): { form: Form; view: PlayerView } {
  switch (button) {
    case "expand":
      return { form: at.twoColumns ? "two" : "one", view: at.view };
    case "music":
      return { form: at.form, view: "music" };
    case "video":
      return { form: "two", view: "video" };
    default:
      return { form: button, view: at.view };
  }
}

/** The top bar's buttons for the forms, and what a press does. */
export interface FormButtons {
  /** The form the window is in, lit; at Home, the one it goes back to. */
  at: Form;
  /** The ones there are here. */
  shown: readonly Form[];
  /** The lit half of "Music | Video"; `null` where the song has no clip to choose. */
  view: PlayerView | null;
  onPress: (button: FormButton) => void;
}

const whole = (size: Size): [number, number] => [Math.round(size.width), Math.round(size.height)];

/** The settings with the tall window's `size` remembered as its form's; the bar has none to keep. */
export function kept(settings: WindowSettings, size: Size, two: TwoColumns): WindowSettings {
  switch (formOf(size, settings.dockLocked)) {
    case "bar":
      return settings;
    case "one":
      return { ...settings, twoColumns: false, lastColumnSize: whole(size) };
    case "two":
      return { ...settings, twoColumns: true, [two === "clip" ? "lastPlayerSize" : "lastWideSize"]: whole(size) };
  }
}

/** The size the window takes in a form: the person's last one there. The clip's hugs its content and is whole on the screen. */
export function sizeOf(form: TallForm, two: TwoColumns, settings: WindowSettings, room: Size): Size {
  const saved = (size: [number, number] | null, first: Size) => (size === null ? { ...first } : { width: size[0], height: size[1] });
  if (form === "one") return saved(settings.lastColumnSize, COLUMN_SIZE);
  if (two === "cover") return saved(settings.lastWideSize, WINDOW_PRESETS.twoColumn);
  const { width, height } = saved(settings.lastPlayerSize, PLAYER_DEFAULT_SIZE);
  const size = { width: Math.max(WIDTH_TWO_COLUMN_MIN, width), height: Math.max(PLAYER_MIN_SIZE.height, height) };
  return fitPlayer(size, size, room);
}
