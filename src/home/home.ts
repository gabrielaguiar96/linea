// The Home's rules: what Rust sends (`ytmusic/home.rs`), how many shelves and covers fit, and where the arrows go.
import { TOP_BAR, TRANSPORT } from "../lib/look";
import type { StringKey } from "../lib/i18n";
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
  error: "network" | "changed" | "consent" | null;
  /** The person signed out, and the account did not go. */
  stillIn: boolean;
  /** What shows is half a day old, and there is a newer one, which takes its place now if nobody did anything to it. */
  outdated: boolean;
}
/** Rust `HomeNews`. */
export type HomeNews = HomeState & { seq: number };
/** What the event and the answers to `music_home` say, each by a way of its own: one that comes after a newer one is let go. */
export function newest(takes: (home: HomeState) => void): (news: HomeNews) => void {
  let last = 0;
  return (news) => {
    if (news.seq <= last) return;
    last = news.seq;
    takes(news);
  };
}

/** The window as it opens, and the least it may be there. */
export const HOME_SIZE = { width: 712, height: 470 } as const;
export const HOME_MIN = { width: 360, height: 320 } as const;

export const HOME = {
  sideX: 24,
  coverRadius: 9,
  /** The song's bar at the bottom, while there is one. */
  bar: 64,
  /** What is said at the bottom while it is true, as a new version or what failed, and the room around it. */
  said: 76,
  /** An ad, over the shelves in the corner above that bar: 16:9, this wide, and this far from the edges. */
  ad: { width: 320, margin: 16 },
  /** Within this much of the end, the next shelves are asked for. */
  near: 600,
} as const;

/** The song's bar across a Home `width` wide, with what is `between` the transport's buttons: a narrow one keeps its room for the words. */
export const songBar = (width: number) => (width < 440 ? { left: 10, gap: 8, between: 18, right: 10 } : { left: 12, gap: 16, between: TRANSPORT.compact.gap, right: 20 });
/** Its cover, how far the words are from it, and how far under the bar's top edge, which has the progress, its row begins. */
export const SONG = { cover: 44, radius: 7, apart: 11, inset: 4, artistAlpha: 0.68, fill: "rgba(0,0,0,0.28)" } as const;

/** How long after the Home failed for the `failures`th time in a row it is asked for again: a page or two open for each
 *  ask, so a computer long without a network is left alone, for a minute at most. */
export const retryAfterMs = (failures: number): number => Math.min(5_000 * 2 ** (failures - 1), 60_000);

/** What is under the shelves, each in a room of its own: the song's bar, and over it what is said while it is (`HOME.said`). */
export const footOf = (song: boolean, said: boolean): number => (song ? HOME.bar : 0) + (said ? HOME.said : 0);

/** Where an ad goes in a Home of this size, over what is under its shelves. */
export function adBox(of: { width: number; height: number }, foot: number = HOME.bar) {
  const { width: most, margin } = HOME.ad;
  // Under the window's bar too, in one some system made lower than `HOME_MIN`.
  const tall = of.height - TOP_BAR.height - foot - 2 * margin;
  const width = Math.max(0, Math.min(most, of.width - 2 * margin, (tall * 16) / 9));
  const height = (width * 9) / 16;
  return { x: of.width - margin - width, y: of.height - foot - margin - height, width, height };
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
 * place, or the eyes (the search, the queue, what failed).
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
  /** The gallery's, which asks the app for nothing, with the menu open. */
  given?: { menu: AppMenu | null };
  /** The menu is open, or no longer. */
  onOpen?: (open: boolean) => void;
  onSignIn: () => void;
  onSignOut: () => void;
}

/** Rust `AppMenu` (`window.rs`): what only the tray has, on a desktop that shows none. `null`: the tray has it. */
export type AppMenu = { romanize: boolean; checkUpdates: boolean | null };
/** An item of it, by the name Rust's `press` knows. `on`: a switch, and whether it is on. */
export type AppItem = { item: "romanize" | "check-updates" | "logs" | "quit"; text: StringKey; on?: boolean };
/** Its items, in the tray's order: the settings over the account's own, and the app itself under it. */
export const appItems = ({ romanize, checkUpdates }: AppMenu): { settings: AppItem[]; app: AppItem[] } => ({
  settings: [{ item: "romanize", text: "romanization", on: romanize }, ...(checkUpdates === null ? [] : [{ item: "check-updates", text: "checkUpdates", on: checkUpdates } as const])],
  app: [{ item: "logs", text: "openLogs" }, { item: "quit", text: "quit" }],
});

/** Rust `SIGN_IN_EVENT`: where the sheet of Google's pages is, `company` when the account signs in on a site of its own, and
 *  what it is for: signing in, or YouTube's question of consent. */
export type SignIn = "closed" | "opening" | "open" | "failed" | "company";
export type SheetOf = "account" | "consent";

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

/** A text's size, weight and line, in px. */
export interface Type {
  px: number;
  weight: number;
  line: number;
}
/** The type of a shelf's title: one too long for a line has two, smaller. */
export const HEAD = { one: { px: 15, weight: 650, line: 20 }, two: { px: 12.5, weight: 650, line: 13 } } as const satisfies Record<string, Type>;
/** The type of a card's title and names: smaller under a small cover, where a line is short. */
export const WORDS = {
  regular: { title: { px: 13.5, weight: 600, line: 18 }, detail: { px: 12.5, weight: 400, line: 17 } },
  small: { title: { px: 12.5, weight: 600, line: 16 }, detail: { px: 11.5, weight: 400, line: 15 } },
} as const satisfies Record<string, { title: Type; detail: Type }>;
export type WordsType = keyof typeof WORDS;
/** A cover narrower than this is a small one. */
const SMALL = 116;

/**
 * A shelf, from its title down: `above`, the title (`head`), the room its covers grow in under the pointer (`lift`), a
 * cover, `under`, the words, and `below`. A card's title and names together are never over `lines`.
 */
export const SHELF = { above: 4, head: 24, lift: 6, under: 8, lines: 4, below: 8 } as const;
/** What a shelf has besides its covers, with its words at their tallest. */
function around(words: Grid["words"]): number {
  const bare = SHELF.above + SHELF.head + SHELF.lift + SHELF.below;
  if (words === "none") return bare;
  const { title, detail } = WORDS[words];
  return bare + SHELF.under + Math.max(2 * title.line + 2 * detail.line, 3 * title.line + detail.line);
}

/** The cover it goes for, and the least one. The gaps between covers are never under `gap`. */
const COVER = { best: 165, least: 88, gap: 14 } as const;

/** Whole shelves of whole covers. */
export interface Grid {
  /** How many shelves the window shows, and how many covers each. */
  shelves: number;
  covers: number;
  /** A cover's side, and the room to the next one. */
  side: number;
  gap: number;
  /** From a shelf to the next: `shelves` of them are the height there is, less `left` over. */
  pitch: number;
  left: number;
  /** Over a shelf's title. */
  above: number;
  /** `none`: the covers alone. In the lowest windows, what is said at the bottom leaves no room for a cover and its words. */
  words: WordsType | "none";
}

/**
 * The grid of a window's Home with this much under its shelves (`footOf`): a whole number of shelves is its height, and a whole
 * number of covers, from margin to margin, its width. Of those there are, the one whose covers are nearest to `COVER.best`
 * with the least room to spare. It depends on the window alone, never on what the shelves have: more of them, or their
 * words, move nothing.
 */
export function gridOf(of: { width: number; height: number }, foot = 0): Grid {
  const wide = of.width - 2 * HOME.sideX;
  const tall = of.height - TOP_BAR.height - foot;
  const sideFor = (covers: number) => Math.floor((wide - (covers - 1) * COVER.gap) / covers);
  let best: (Grid & { cost: number }) | null = null;
  for (const words of ["regular", "small", "none"] as const) {
    if (words === "none" && best !== null) break;
    const rest = around(words);
    const least = words === "regular" ? SMALL : COVER.least;
    for (let shelves = 1; shelves * (rest + least) <= tall; shelves += 1) {
      const pitch = Math.floor(tall / shelves);
      for (let covers = 2; sideFor(covers) >= least; covers += 1) {
        const side = Math.min(sideFor(covers), pitch - rest, words === "small" ? SMALL - 1 : Infinity);
        const gap = (wide - covers * side) / (covers - 1);
        const spare = pitch - rest - side;
        const cost = 2 * Math.abs(Math.log(side / COVER.best)) + Math.max(0, gap - 18) / 20 + Math.max(0, spare - 14) / 40;
        if (best === null || cost < best.cost) best = { shelves, covers, side, gap, pitch, left: tall - shelves * pitch, above: SHELF.above + Math.round(Math.min(12, spare / 3)), words, cost };
      }
    }
  }
  if (best !== null) {
    const { cost: _, ...grid } = best;
    return grid;
  }
  // Lower or narrower than Linea lets a window be, as some system may make it: the least covers, and it scrolls.
  const covers = Math.max(2, Math.floor((wide + COVER.gap) / (COVER.least + COVER.gap)));
  const side = Math.max(1, sideFor(covers));
  return { shelves: 1, covers, side, gap: COVER.gap, pitch: around("small") + side, left: 0, above: SHELF.above, words: "small" };
}

/** The width of `covers` of them, with the gaps between. */
export const spanOf = (grid: Pick<Grid, "side" | "gap">, covers: number): number => covers * (grid.side + grid.gap) - grid.gap;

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
 * The rows the shelves are in, each as the shelves it has (`sizes`: how many covers wide each is), for `covers` in a row: the ones that fill the width first, in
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

/**
 * Those rows where the song's bar, or what is said, leaves another number of covers in a row: the shelves are in the same
 * order, and only the ones that no longer fit side by side come one under the other.
 */
export function rowsOver(rows: readonly (readonly number[])[], sizes: readonly number[], covers: number): number[][] {
  return rows.flatMap((row) => {
    const shared: number[][] = [];
    let room = 0;
    for (const shelf of row) {
      if (sizes[shelf] > room || shared.length === 0) [room] = [covers, shared.push([])];
      shared[shared.length - 1].push(shelf);
      room -= sizes[shelf];
    }
    return shared;
  });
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
