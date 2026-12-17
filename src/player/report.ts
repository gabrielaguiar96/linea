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
  /** On an error, the `loadId` of the load it belongs to (yt-frame.js); `null` otherwise. */
  loadId?: number | null;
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
  /** On an error, the load it belongs to; the Rust player drops an error of an earlier load. */
  loadId: number | null;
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

/**
 * - the state by the IFrame API's numbers (an undocumented one reads `unstarted`, never playing);
 * - the position is `round(currentTimeS × 1000)`, at `nowMs`;
 * - `durationMs` is `null` when `durationS ≤ 0`;
 * - `errorCode` passes as a short string (the Rust anti-bot rule reads it), anything else is `null`;
 * - `ratePermille` is `round(rate × 1000)` for a finite rate above 0 (YouTube offers 0.25× to 2×), else
 *   `null` (1×);
 * - `loadId` passes as a whole number ≥ 0 (the Rust `u64`), anything else is `null` (untagged);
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
    loadId: Number.isSafeInteger(snap.loadId) && (snap.loadId as number) >= 0 ? (snap.loadId as number) : null,
    title: snap.title || null,
    author: snap.author || null,
  };
}
