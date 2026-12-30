// View model for the floating window, derived from the `linea://state` event (Rust `AppState`).
// One source of truth: the old multi-event contract (session, lyrics document, prepared lines)
// does not come back.
import { type AuxLines, auxLines } from "./auxLines";
import type { LyricLine } from "./instrumental";
import type { PlayheadInput } from "./playhead";

export type LyricsStatus = "idle" | "loading" | "found" | "not-found" | "retrying";
export type ArtworkStatus = "idle" | "loading" | "found" | "none";
/** The audio sync of the shown lyrics (Rust `SyncStatus`). */
export type SyncStatus =
  | { status: "finding-audio" }
  | { status: "downloading-audio" }
  | { status: "preparing"; percent: number }
  | { status: "transcribing" }
  | { status: "corrected" }
  | { status: "unavailable"; reason: string };

export interface WireNowPlaying {
  /** Who tells it: `linea:…` is Linea's own player, anything else another one. */
  source: string;
  title: string;
  artist: string;
  album?: string | null;
  durationMs?: number | null;
  positionMs?: number;
  positionAtMs?: number;
  playing?: boolean;
  /** The YouTube video: Linea's own player says it, and the browser's extension for a browser's track. */
  videoId?: string | null;
  /** The playback rate in thousandths (Linea's own player); absent is 1×. */
  ratePermille?: number | null;
}

export interface WireDocument {
  lines: LyricLine[];
  synced?: boolean;
  calibrationOffsetMs?: number;
}

/** Rust `ItemSource`: a search's item, or one only the player filled. */
export type ItemSource = "innertube" | "player";
/** Rust `Unplayable`: why a song cannot play. */
export type Unplayable = "invalid" | "html5" | "not-found" | "embed-blocked";

/** Rust `QueueItem`: the metadata is optional (an item may know only its id until the player fills it). */
export interface QueueItem {
  videoId: string;
  title?: string | null;
  channel?: string | null;
  durationMs?: number | null;
  thumbnailUrl?: string | null;
  unplayable?: Unplayable | null;
  from: ItemSource;
  /** Its other recording: a song's clip, or a clip's song (absent otherwise). */
  pair?: Pair;
}

/** Rust `Pair`. `segments`: the stretches both have, where each starts in the two (absent when nothing says it). */
export interface Pair {
  videoId: string;
  kind: ResultKind;
  durationMs?: number | null;
  thumbnailUrl?: string | null;
  segments?: { ownMs: number; pairMs: number; lengthMs: number }[];
}

/** Rust `ResultKind`: what YouTube Music says a result is. */
export type ResultKind = "song" | "video";

/** Rust `SearchResult`: one playable song or video from `player_search`, sent back as is to
 *  `player_add` and `player_choose`. A song's picture is its album art, square. */
export interface SearchResult {
  videoId: string;
  title: string;
  channel: string;
  durationMs: number;
  thumbnailUrl: string | null;
  kind: ResultKind;
}

/** Rust `QueueOp`, the changes the page sends to `player_queue`. Adding goes through `player_add`
 *  with the `SearchResult` itself: only Rust (`SearchResult::into_item`) builds a queue item. */
export type QueueOp =
  | { op: "remove"; index: number }
  | { op: "move"; from: number; to: number }
  | { op: "play"; index: number }
  | { op: "clear" };

/** Rust `PlayerStatus`. */
export type PlayerStatus =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "playing" }
  | { status: "paused" }
  | { status: "buffering" }
  | { status: "ended" }
  | { status: "failed"; reason: string };

/** Rust `RadioStatus`: the search for songs similar to the one the queue ends with. */
export type RadioStatus = "idle" | "loading" | "empty" | "failed";

/** Rust `Rating`. */
export type Rating = "none" | "liked" | "disliked";
/** Rust `RatingButton`: the same one again takes it back. */
export type RatingButton = "like" | "dislike";

/** Rust `PlayerState`: Linea's YouTube player. */
export interface WirePlayer {
  queue: QueueItem[];
  current: number | null;
  status: PlayerStatus;
  /** The YouTube mode is open. */
  shown: boolean;
  visible: boolean;
  frameReady: boolean;
  /** Which stay in the mode this is (Rust `PlayerState::session`). */
  session: number;
  /** While `loading`, the load plays once it can (a play asked for, not a cue). `false` outside `loading`. */
  loadingPlays: boolean;
  /** The queue goes on with similar songs when it is about to end. */
  autoplay: boolean;
  /** How many of the last items of `queue` are automatic (similar songs, not chosen by the person). */
  automatic: number;
  radio: RadioStatus;
  /** An ad plays in the place of the current song, whose clock waits. */
  ad: boolean;
  /** The page says whether the current item has a clip, or only its art; absent until it does. */
  clip?: boolean;
  /** The width and the height of its picture; absent until the page has it. */
  picture?: [number, number];
  /** What the account thinks of the recording that plays, changed by `player_rate`; absent with no account, or not known yet. */
  rating?: Rating;
  /** It can be liked and disliked, from before `rating` is known (absent: an app from before there was any). */
  rates?: boolean;
  /** It was just disliked, and in a moment this item of `queue` takes its place, unless the person takes that back. */
  leavingTo?: number;
}

/** 0 (mute) to 100, or "unasked": it can be changed, and the system tells it once the person, using it, lets it. */
export type WireVolume = number | "unasked";

export interface WireState {
  nowPlaying: WireNowPlaying | null;
  positionMs: number | null;
  /** `sync` is absent or null while no sync session runs for this track; `romanization`, how each line reads by its id,
   *  when no line needs it or the person has it off; `language`, when nothing says it. */
  lyrics: { status: LyricsStatus; origin: string | null; document: WireDocument | null; sync?: SyncStatus | null; romanization?: Record<string, string> | null; language?: string | null };
  activeLine: number | null;
  artwork?: { status: ArtworkStatus; url: string | null };
  /** Absent or null when the app has no player of its own. */
  player?: WirePlayer | null;
  /** How loud whoever plays is; absent or null when there is no volume of theirs to change. */
  volume?: WireVolume | null;
}

/** Where the track was (`positionMs`) at `atMs` (unix ms), whether it moves, and how fast. */
export interface Clock {
  positionMs: number;
  atMs: number;
  playing: boolean;
  durationMs: number;
  /** The playback rate (1 is normal speed). */
  rate: number;
}

export interface ViewState {
  status: LyricsStatus;
  title: string | null;
  artist: string | null;
  album: string | null;
  lines: LyricLine[];
  /** What goes under each line, by its id. */
  aux: AuxLines | null;
  /** The lyrics' language (`ja`), when it is known. */
  language: string | null;
  activeIndex: number | null;
  synced: boolean;
  calibrationOffsetMs: number;
  clock: Clock | null;
  artwork: { status: ArtworkStatus; url: string | null };
  sync: SyncStatus | null;
  /** The video playing in Linea's own player; `null` for any other source, whose video, when the browser's extension
   *  tells it, says nothing of the player. */
  videoId: string | null;
  player: WirePlayer | null;
}

export const initialView: ViewState = {
  status: "idle",
  title: null,
  artist: null,
  album: null,
  lines: [],
  aux: null,
  language: null,
  activeIndex: null,
  synced: false,
  calibrationOffsetMs: 0,
  clock: null,
  artwork: { status: "idle", url: null },
  sync: null,
  videoId: null,
  player: null,
};

const sameLines = (a: LyricLine[], b: LyricLine[]) =>
  a.length === b.length &&
  a.every(
    (line, i) =>
      line.id === b[i].id &&
      line.text === b[i].text &&
      line.timestampMs === b[i].timestampMs &&
      (line.words?.length ?? 0) === (b[i].words?.length ?? 0) &&
      (line.isInstrumental ?? false) === (b[i].isInstrumental ?? false),
  );

function clockFrom(np: WireNowPlaying | null): Clock | null {
  if (!np || np.positionMs === undefined || np.positionAtMs === undefined) return null;
  const rate = typeof np.ratePermille === "number" && np.ratePermille > 0 ? np.ratePermille / 1000 : 1;
  return { positionMs: np.positionMs, atMs: np.positionAtMs, playing: np.playing ?? false, durationMs: np.durationMs ?? 0, rate };
}

export function applyState(prev: ViewState, next: WireState): ViewState {
  const found = next.lyrics.status === "found";
  const document = found ? next.lyrics.document : null;
  const incoming = document?.lines ?? [];
  // Keep the array identity when the document did not change, so the list does not re-render each tick.
  const lines = sameLines(prev.lines, incoming) ? prev.lines : incoming;
  const active = next.activeLine;
  const artwork = next.artwork ?? initialView.artwork;
  return {
    status: next.lyrics.status,
    title: next.nowPlaying?.title ?? null,
    artist: next.nowPlaying?.artist ?? null,
    album: next.nowPlaying?.album ?? null,
    lines,
    aux: auxLines(prev.aux, found ? next.lyrics.romanization : null),
    language: (found && next.lyrics.language) || null,
    // Unsynced lyrics never have an active line, whatever the core sent.
    activeIndex: (document?.synced ?? false) && active !== null && active >= 0 && active < lines.length ? active : null,
    synced: document?.synced ?? false,
    calibrationOffsetMs: document?.calibrationOffsetMs ?? 0,
    clock: clockFrom(next.nowPlaying),
    artwork: prev.artwork.status === artwork.status && prev.artwork.url === artwork.url ? prev.artwork : artwork,
    sync: next.lyrics.sync ?? null,
    videoId: next.nowPlaying?.source.startsWith("linea:") ? (next.nowPlaying.videoId ?? null) : null,
    // The same player keeps its identity between ticks, so the queue does not re-render at 4 Hz.
    player: samePlayer(prev.player, next.player ?? null) ? prev.player : (next.player ?? null),
  };
}

function samePlayer(a: WirePlayer | null, b: WirePlayer | null): boolean {
  return a === b || (a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b));
}

/** The view's clock in the shape the ported playhead reads. */
export function clockInput(clock: Clock): PlayheadInput {
  return {
    positionMs: clock.positionMs,
    lastUpdatedAt: clock.atMs,
    playbackState: clock.playing ? "playing" : "paused",
    playbackRate: clock.rate,
    durationMs: clock.durationMs,
  };
}

/** Which track the view shows: changes with the track, never with the clock. Two videos with the
 *  same title and channel are two tracks. */
export function trackKey(view: ViewState): string {
  return `${view.title ?? ""}\u0000${view.artist ?? ""}\u0000${view.videoId ?? ""}`;
}

/** Whether the play/pause button shows "pause" (and a press pauses). The one owner of that rule:
 *  - Linea's own player is the source (`videoId` set, a player present): the player's status, since
 *    its clock may hold while it plays (an ad that reports PLAYING with the content's time standing
 *    still). Playing and buffering are on their way to sound, so they show "pause"; loading shows it
 *    only when the load will play (`loadingPlays`), as YouTube and Apple Music do while a play
 *    buffers, and "play" while it only cues the item.
 *  - Any other source: its clock. A player kept around while the system plays something else is
 *    not what the button drives. */
export function transportPlaying(view: Pick<ViewState, "videoId" | "player" | "clock">): boolean {
  if (view.videoId !== null && view.player !== null) {
    const status = view.player.status.status;
    return status === "playing" || status === "buffering" || (status === "loading" && view.player.loadingPlays);
  }
  return view.clock?.playing ?? false;
}
