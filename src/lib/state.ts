// View model for the floating window, derived from the `linea://state` event (Rust `AppState`).
// One source of truth: the old multi-event contract (session, lyrics document, prepared lines)
// does not come back.
import type { LyricLine } from "./instrumental";
import type { PlayheadInput } from "./playhead";

export type LyricsStatus = "idle" | "loading" | "found" | "not-found" | "retrying";
export type ArtworkStatus = "idle" | "loading" | "found" | "none";
/** The audio sync of the shown lyrics (Rust `SyncStatus`). */
export type SyncStatus =
  | { status: "finding-audio" }
  | { status: "preparing"; percent: number }
  | { status: "transcribing" }
  | { status: "corrected" }
  | { status: "unavailable"; reason: string };

export interface WireNowPlaying {
  title: string;
  artist: string;
  album?: string | null;
  durationMs?: number | null;
  positionMs?: number;
  positionAtMs?: number;
  playing?: boolean;
}

export interface WireDocument {
  lines: LyricLine[];
  synced?: boolean;
  calibrationOffsetMs?: number;
}

export interface WireState {
  nowPlaying: WireNowPlaying | null;
  positionMs: number | null;
  /** `sync` is absent or null while no sync session runs for this track. */
  lyrics: { status: LyricsStatus; origin: string | null; document: WireDocument | null; sync?: SyncStatus | null };
  activeLine: number | null;
  artwork?: { status: ArtworkStatus; url: string | null };
}

/** Where the track was (`positionMs`) at `atMs` (unix ms), and whether it moves. */
export interface Clock {
  positionMs: number;
  atMs: number;
  playing: boolean;
  durationMs: number;
}

export interface ViewState {
  status: LyricsStatus;
  title: string | null;
  artist: string | null;
  album: string | null;
  lines: LyricLine[];
  activeIndex: number | null;
  synced: boolean;
  calibrationOffsetMs: number;
  clock: Clock | null;
  artwork: { status: ArtworkStatus; url: string | null };
  sync: SyncStatus | null;
}

export const initialView: ViewState = {
  status: "idle",
  title: null,
  artist: null,
  album: null,
  lines: [],
  activeIndex: null,
  synced: false,
  calibrationOffsetMs: 0,
  clock: null,
  artwork: { status: "idle", url: null },
  sync: null,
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
  return { positionMs: np.positionMs, atMs: np.positionAtMs, playing: np.playing ?? false, durationMs: np.durationMs ?? 0 };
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
    // Unsynced lyrics never have an active line, whatever the core sent.
    activeIndex: (document?.synced ?? false) && active !== null && active >= 0 && active < lines.length ? active : null,
    synced: document?.synced ?? false,
    calibrationOffsetMs: document?.calibrationOffsetMs ?? 0,
    clock: clockFrom(next.nowPlaying),
    artwork: prev.artwork.status === artwork.status && prev.artwork.url === artwork.url ? prev.artwork : artwork,
    sync: next.lyrics.sync ?? null,
  };
}

/** The view's clock in the shape the ported playhead reads. */
export function clockInput(clock: Clock): PlayheadInput {
  return {
    positionMs: clock.positionMs,
    lastUpdatedAt: clock.atMs,
    playbackState: clock.playing ? "playing" : "paused",
    durationMs: clock.durationMs,
  };
}

/** Which track the view shows: changes with the track, never with the clock. */
export function trackKey(view: ViewState): string {
  return `${view.title ?? ""}\u0000${view.artist ?? ""}`;
}
