// The frame's snapshot of the YouTube player, as the Rust `PlayerReport` (`player_report`).

/** What the frame reads from the IFrame API at `nowMs` (`Date.now()` in the frame). */
export interface FrameSnapshot {
  /** `getVideoData().video_id`. */
  videoId: string;
  /** `getPlayerState()`: -1 unstarted, 0 ended, 1 playing, 2 paused, 3 buffering, 5 cued. */
  state: number;
  /** `getCurrentTime()`. */
  currentTimeS: number;
  /** `getDuration()`; 0 before the video's metadata. */
  durationS: number;
  nowMs: number;
  /** The `onError` code, on the snapshot taken for it. */
  error: number | null;
  /** `getVideoData().errorCode` (`"auth"` on YouTube's anti-bot screen). */
  errorCode?: string | null;
  /** `getPlaybackRate()`. */
  rate?: number | null;
  /** The `loadId` of the load the reading belongs to (yt-frame.js). */
  loadId?: number | null;
  /** How many times that load came to its end. */
  ends?: number | null;
  title: string | null;
  author: string | null;
}

/** Rust `ReportedState`: only `playing` counts as playing. */
export type ReportedState = "unstarted" | "ended" | "playing" | "paused" | "buffering" | "cued";

/** Rust `PlayerReport` (camelCase). */
export interface PlayerReport {
  videoId: string;
  state: ReportedState;
  positionMs: number;
  positionAtMs: number;
  durationMs: number | null;
  error: number | null;
  errorCode: string | null;
  /** The playback rate in thousandths; `null` is 1×. */
  ratePermille: number | null;
  /** The load it belongs to; the Rust player drops a report of any other than the current one. */
  loadId: number;
  /** How many times that load came to its end: the same number again is the same end. */
  ends: number;
  title: string | null;
  author: string | null;
}

const STATES: Record<number, ReportedState> = {
  [-1]: "unstarted",
  0: "ended",
  1: "playing",
  2: "paused",
  3: "buffering",
  5: "cued",
};

/** Whole, non-negative milliseconds: the Rust side reads `u64`, and a NaN would drop the report. */
const ms = (seconds: number) => (Number.isFinite(seconds) && seconds > 0 ? Math.round(seconds * 1000) : 0);

const count = (value: number | null | undefined) => (typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : 0);

/**
 * - the state by the IFrame API's numbers (an undocumented one reads `unstarted`, never playing);
 * - the position is `round(currentTimeS × 1000)`, at `nowMs`;
 * - `durationMs` is `null` when `durationS ≤ 0`;
 * - `errorCode` passes as a short string (the Rust anti-bot rule reads it), anything else is `null`;
 * - `ratePermille` is `round(rate × 1000)` for a finite rate above 0 (YouTube offers 0.25× to 2×), else
 *   `null` (1×);
 * - `loadId` and `ends` pass as whole numbers ≥ 0 (the Rust `u64`), anything else is 0 (of no load, no end);
 * - no ad rule: none was measured (embed.md, "Anúncio"), so the content's own reading passes.
 */
export function toReport(snap: FrameSnapshot): PlayerReport {
  const error = Number.isInteger(snap.error) && (snap.error as number) >= 0 && (snap.error as number) <= 0xffff ? snap.error : null;
  return {
    videoId: snap.videoId,
    state: STATES[snap.state] ?? "unstarted",
    positionMs: ms(snap.currentTimeS),
    positionAtMs: Number.isFinite(snap.nowMs) && snap.nowMs > 0 ? Math.round(snap.nowMs) : 0,
    durationMs: snap.durationS > 0 ? ms(snap.durationS) : null,
    error,
    errorCode: typeof snap.errorCode === "string" && snap.errorCode.length > 0 && snap.errorCode.length <= 64 ? snap.errorCode : null,
    ratePermille: typeof snap.rate === "number" && Number.isFinite(snap.rate) && snap.rate > 0 ? Math.round(snap.rate * 1000) : null,
    loadId: count(snap.loadId),
    ends: count(snap.ends),
    title: snap.title || null,
    author: snap.author || null,
  };
}
