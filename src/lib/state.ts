// View model for the lyrics view, derived from the `linea://state` event (Rust `AppState`).

export type LyricsStatus = "idle" | "loading" | "found" | "not-found" | "retrying";

export interface WireLine {
  id: string;
  text: string;
}

export interface WireState {
  nowPlaying: { title: string; artist: string } | null;
  positionMs: number | null;
  lyrics: { status: LyricsStatus; origin: string | null; document: { lines: WireLine[] } | null };
  activeLine: number | null;
}

export interface ViewState {
  status: LyricsStatus;
  title: string | null;
  artist: string | null;
  lines: WireLine[];
  activeIndex: number | null;
}

export const initialView: ViewState = { status: "idle", title: null, artist: null, lines: [], activeIndex: null };

const sameLines = (a: WireLine[], b: WireLine[]) => a.length === b.length && a.every((line, i) => line.id === b[i].id && line.text === b[i].text);

export function applyState(prev: ViewState, next: WireState): ViewState {
  const incoming = next.lyrics.status === "found" ? (next.lyrics.document?.lines ?? []) : [];
  // Keep the array identity when the document did not change, so the list does not re-render each tick.
  const lines = sameLines(prev.lines, incoming) ? prev.lines : incoming;
  const active = next.activeLine;
  return {
    status: next.lyrics.status,
    title: next.nowPlaying?.title ?? null,
    artist: next.nowPlaying?.artist ?? null,
    lines,
    activeIndex: active !== null && active >= 0 && active < lines.length ? active : null,
  };
}
