// What Rust tells of the state (`linea://state`, `Told` in `playback/told.rs`): only what changed, each message with the
// next number, and nothing while nothing does. Here it is put together again. Who misses one, or has just come, asks for
// the whole (`state_now`); what did not change keeps its object, so nothing of it is drawn again.
import type { QueueItem, SyncStatus, LyricsStatus, WireDocument, WireNowPlaying, WirePlayer, WireState, WireVolume } from "./state";

/** Rust `StateNews`: a part that is absent is as it was, and `null` is there being none. */
export interface StateNews {
  seq: number;
  nowPlaying?: WireNowPlaying | null;
  volume?: WireVolume | null;
  lyrics?: { status: LyricsStatus; origin: string | null; sync: SyncStatus | null };
  text?: { document: WireDocument | null; romanization: Record<string, string> | null; language: string | null };
  artwork?: WireState["artwork"];
  /** Its queue is always empty: it goes apart. */
  player?: WirePlayer | null;
  queue?: QueueItem[];
}

const NOTHING: WireState = {
  nowPlaying: null,
  lyrics: { status: "idle", origin: null, document: null, sync: null, romanization: null, language: null },
  artwork: { status: "idle", url: null },
  player: null,
  volume: null,
};

const kept = <T>(prev: T, next: T | undefined): T => (next === undefined || JSON.stringify(prev) === JSON.stringify(next) ? prev : next);

export function merged(prev: WireState, news: StateNews): WireState {
  const was = prev.player ?? null;
  const queue = kept(was?.queue ?? [], news.queue);
  const player = news.player === undefined ? was : news.player;
  const samePlayer = news.player === undefined && queue === (was?.queue ?? queue);
  return {
    nowPlaying: kept(prev.nowPlaying, news.nowPlaying),
    lyrics: {
      ...prev.lyrics,
      ...news.lyrics,
      ...news.text,
      document: kept(prev.lyrics.document, news.text?.document),
      romanization: kept(prev.lyrics.romanization, news.text?.romanization),
    },
    artwork: kept(prev.artwork, news.artwork),
    player: samePlayer ? was : player && kept(was, { ...player, queue }),
    volume: news.volume === undefined ? prev.volume : news.volume,
  };
}

export class StateFeed {
  /** The last message that `#state` takes in, and the last one there was. */
  #seq = 0;
  #latest = 0;
  #state = NOTHING;
  #asking = false;
  /** The last one, while nobody takes them (`hold`). */
  #held: WireState | null = null;
  #holds = false;

  constructor(
    /** `null`: nothing was told yet. */
    private readonly whole: () => Promise<StateNews | null>,
    private readonly hears: (state: WireState) => void,
  ) {}

  /** From now on the states wait: `take` gives the last one that came, and with `flow` each goes straight again. */
  hold(): void {
    this.#holds = true;
  }

  take(): void {
    const last = this.#held;
    this.#held = null;
    if (last !== null) this.hears(last);
  }

  flow(): void {
    this.#holds = false;
    this.take();
  }

  /** A message. */
  news(news: StateNews): void {
    this.#latest = Math.max(this.#latest, news.seq);
    if (news.seq === this.#seq + 1) this.#takes(news);
    else if (news.seq > this.#seq) void this.ask();
  }

  /** All of it, as an answer brought it. Gives the state there is, which may be newer. */
  all(news: StateNews): WireState {
    this.#latest = Math.max(this.#latest, news.seq);
    if (news.seq > this.#seq) this.#takes(news);
    return this.#state;
  }

  /** For who may have missed some. */
  async ask(): Promise<void> {
    if (this.#asking) return;
    this.#asking = true;
    const news = await this.whole().catch(() => null);
    this.#asking = false;
    if (news === null) return;
    this.all(news);
    // One came after that answer was made, and was not the next.
    if (this.#seq < this.#latest) void this.ask();
  }

  #takes(news: StateNews): void {
    this.#seq = news.seq;
    this.#state = merged(this.#state, news);
    if (this.#holds) this.#held = this.#state;
    else this.hears(this.#state);
  }
}
