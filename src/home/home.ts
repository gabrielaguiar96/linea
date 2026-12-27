// The Home's rules: what Rust sends (`ytmusic/home.rs`), how many covers fit, and where the arrows go.
import { TOP_BAR } from "../lib/look";
import type { SearchView } from "../player/search";
import { type ResultKind, transportPlaying, type ViewState } from "../lib/state";

/** Rust `Opens`: a song or a video, or an album, a playlist or a mix. */
export type Opens = { type: "video"; videoId: string; kind: ResultKind } | { type: "collection"; id: string };
/** Rust `HomeItem`, sent back as it came to `music_open`. */
export interface HomeItem {
  opens: Opens;
  title: string;
  detail: string;
  thumbnailUrl: string | null;
}
export interface HomeShelf {
  title: string;
  items: HomeItem[];
}
/** Rust `HomeState`. */
export interface HomeState {
  shelves: HomeShelf[];
  /** How many of them came at each time (`rowsOf`). */
  parts: number[];
  signedIn: boolean;
  fresh: boolean;
  more: boolean;
  error: "network" | "changed" | null;
  /** The person signed out, and the account did not go. */
  stillIn: boolean;
  /** What shows is half a day old, and there is a newer one, which takes its place now if nobody did anything to it. */
  outdated: boolean;
}

/** The window as it opens, and the least it may be there. */
export const HOME_SIZE = { width: 712, height: 470 } as const;
export const HOME_MIN = { width: 360, height: 320 } as const;

export const HOME = {
  sideX: 24,
  top: 6,
  gap: 16,
  coverRadius: 9,
  shelfPx: 15,
  /** The song's bar at the bottom, while there is one. */
  bar: 64,
  /** An ad, over the shelves in the corner above that bar: 16:9, this wide, and this far from the edges. */
  ad: { width: 320, margin: 16 },
  /** Within this much of the end, the next shelves are asked for. */
  near: 600,
} as const;

/** How long after the Home failed for the `failures`th time in a row it is asked for again: a page or two open for each
 *  ask, so a computer long without a network is left alone, for a minute at most. */
export const retryAfterMs = (failures: number): number => Math.min(5_000 * 2 ** (failures - 1), 60_000);

/** Where an ad goes in a Home of this size. */
export function adBox(of: { width: number; height: number }) {
  const { width: most, margin } = HOME.ad;
  // Under the window's bar too, in one some system made lower than `HOME_MIN`.
  const tall = of.height - TOP_BAR.height - HOME.bar - 2 * margin;
  const width = Math.max(0, Math.min(most, of.width - 2 * margin, (tall * 16) / 9));
  const height = (width * 9) / 16;
  return { x: of.width - margin - width, y: of.height - HOME.bar - margin - height, width, height };
}

/** The search's field in the window's bar, as drawn; under `short` it says less, and under `least` there is no room for it. */
export const FIELD = { width: 320, height: 32, gap: 8, short: 230, least: 64, fill: "rgba(255,255,255,0.11)" } as const;

/**
 * Where the field is, given the room between the bar's own buttons (its spacer; they come and go with the song): in the
 * middle of the window, and as near it as they leave where the middle has no room.
 */
export function fieldAt(width: number, room: { left: number; right: number }): { left: number; width: number } | null {
  const [from, to] = [room.left + FIELD.gap, room.right - FIELD.gap];
  const wide = Math.min(FIELD.width, to - from);
  return wide < FIELD.least ? null : { left: Math.max(from, Math.min((width - wide) / 2, to - wide)), width: wide };
}

/** Rust `Notice` (`update/notice.rs`): a new version to open the page of, or one that waits for Linea to end. */
export type UpdateNotice = { kind: "available" | "ready"; version: string };

/**
 * What the pill at the bottom says: a new version, which is rare and gone once taken. `busy`: something else has the
 * place, or the eyes (an ad, the search, what failed).
 */
export function invitation(home: HomeState | null, update: UpdateNotice | null, busy: boolean): UpdateNotice["kind"] | null {
  return busy || home?.stillIn ? null : (update?.kind ?? null);
}

/** Whose Home it is, for the account's button in the window's bar: `unknown` is nobody's as far as is kept, until
 *  YouTube Music says so, or does not open: signing in may be what it wants. */
export type Account = "in" | "out" | "unknown";
export const accountOf = (home: HomeState): Account => (home.signedIn ? "in" : home.fresh || home.error ? "out" : "unknown");
/** That button: nothing in its place until the Home says whose it is. */
export interface AccountButton {
  account: Account | null;
  onSignIn: () => void;
  onSignOut: () => void;
}

/** Rust `SIGN_IN_EVENT`: where the sheet of Google's sign-in is. */
export type SignIn = "closed" | "opening" | "open" | "failed";

/** The sheet: Google's page has at least 420 px of height, for its button to be there without scrolling, and ends before the
 *  sheet does, whose corners are round. `window`: the least the window may be while the sheet is there. */
export const SHEET = { head: 46, foot: 20, radius: 20, maxWidth: 400, maxHeight: 620, side: 16, above: 26, window: { width: 360, height: 538 } } as const;

/** Where the sheet is in the window, and where Google's page is: at most `SHEET_AWAY` of `ytmusic/account.rs`. */
export function sheetBox(of: { width: number; height: number }) {
  const width = Math.min(SHEET.maxWidth, of.width - 2 * SHEET.side);
  const height = Math.min(SHEET.maxHeight, of.height - 2 * SHEET.above);
  const [x, y] = [Math.round((of.width - width) / 2), Math.round((of.height - height) / 2)];
  return { x, y, width, height, page: { x, y: y + SHEET.head, width, height: height - SHEET.head - SHEET.foot } };
}

/**
 * Whether there is music in the window: a track that played since it came (`began`), or Linea's own. One that was there
 * paused as the app opened, as a video left in a browser's tab, is nothing playing: Linea opens at Home, says nothing of
 * it there, and leaves Home once it plays. The same as Rust's `at_home` (`opening.rs`).
 */
export const begins = (began: boolean, view: Pick<ViewState, "title" | "videoId" | "player" | "clock">): boolean =>
  view.title !== null && (began || view.videoId !== null || transportPlaying(view));

/** The search has the shelves' place: from its first run until it is cleared. */
export const isSearch = (view: SearchView): boolean => view.searching || view.results !== null || view.error !== null;

/** What the screen shows under its title. */
export function homeShows(home: HomeState | null): "shelves" | "failed" | "loading" {
  if (home !== null && home.shelves.length > 0) return "shelves";
  return home?.error ? "failed" : "loading";
}

/** Covers in a row: 4, 3 under 600 px and 2 under 440. */
export function coversIn(width: number): number {
  return width < 440 ? 2 : width < 600 ? 3 : 4;
}

/** How wide each of them is, in a shelf that scrolls: it shows as much of the next one as the margin. */
export const coverSide = (width: number): number => (width - 4 * HOME.sideX - (coversIn(width) - 1) * HOME.gap) / coversIn(width);

/** Which of `short` fill `room` columns best, in their order. */
function fill(room: number, short: readonly number[], size: (shelf: number) => number): number[] {
  const width = (of: number[]) => of.reduce((sum, shelf) => sum + size(shelf), 0);
  let best: number[] = [];
  short.forEach((shelf, at) => {
    if (size(shelf) > room) return;
    const taken = [shelf, ...fill(room - size(shelf), short.slice(at + 1), size)];
    if (width(taken) > width(best)) best = taken;
  });
  return best;
}

/**
 * The rows the shelves are in, each as the shelves it has, for `covers` in a row: the ones that fill the width first, in
 * YouTube Music's order, and after them the short ones, side by side where they fit and the fullest row first. Each part
 * goes after the one before it, or in the room left beside a short shelf: what is on the screen never moves.
 */
export function rowsOf(sizes: readonly number[], parts: readonly number[], covers: number): number[][] {
  const size = (shelf: number) => sizes[shelf];
  const width = (row: number[]) => row.reduce((sum, shelf) => sum + size(shelf), 0);
  const rows: number[][] = [];
  let from = 0;
  for (const count of [...parts, sizes.length]) {
    const part = sizes.slice(from, from + count).map((_, at) => from + at);
    from += part.length;
    let short = part.filter((shelf) => size(shelf) < covers);
    const share = (row: number[]) => {
      const beside = fill(covers - width(row), short, size);
      short = short.filter((shelf) => !beside.includes(shelf));
      row.push(...beside);
      return row;
    };
    for (const row of rows) if (width(row) < covers) share(row);
    rows.push(...part.filter((shelf) => size(shelf) >= covers).map((shelf) => [shelf]));
    const shared: number[][] = [];
    while (short.length > 0) shared.push(share([short.shift()!]));
    rows.push(...shared.sort((a, b) => width(b) - width(a)));
  }
  return rows;
}

export const keyOf = (item: HomeItem): string => (item.opens.type === "video" ? item.opens.videoId : item.opens.id);

export type At = { shelf: number; item: number };
/** Where an arrow goes from a cover, with these many in each shelf; `null`: nowhere, and the key is the page's. */
export function arrowTo(at: At, key: string, counts: readonly number[]): At | null {
  const [down, right] = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [-1, 0], ArrowDown: [1, 0] }[key] ?? [0, 0];
  const shelf = at.shelf + down;
  const count = counts[shelf];
  if ((down === 0 && right === 0) || count === undefined || count === 0) return null;
  const item = down === 0 ? at.item + right : Math.min(at.item, count - 1);
  return item >= 0 && item < count ? { shelf, item } : null;
}
