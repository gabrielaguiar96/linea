// The page's side of the frame protocol (plan 5): the player's commands go down to the frame by
// `postMessage`, and the frame's `ready` and snapshots come up as `player_frame_ready` and
// `player_report`. Every message is `{ linea: 1, … }`; the page takes them only from the frame's own
// window and only from the frame's origin (`http://localhost:<port>`).
import { type FrameSnapshot, toReport } from "./report";

/** Rust `PLAYER_COMMAND_EVENT`. */
export const PLAYER_COMMAND_EVENT = "linea://player-command";

/** Rust `PlayerConfig`. */
export interface PlayerConfig {
  frameUrl: string;
  frameOrigin: string;
  fake: boolean;
}

/**
 * The frame's iframe attributes, in one place. No `allow-top-navigation` (not even by gesture):
 * neither the frame nor YouTube's iframe inside it can take the `main` window away from the app.
 * No Referer to the frame (owner's decision 7): on Windows the page's `http://tauri.localhost/` became
 * the frame's `document.referrer`, and YouTube's IFrame API sent it in place of the frame's own
 * `widget_referrer`.
 */
export function frameAttributes(): { sandbox: string; allow: string; referrerpolicy: "no-referrer" } {
  return {
    sandbox: "allow-scripts allow-same-origin allow-popups allow-presentation",
    allow: "autoplay; encrypted-media; fullscreen; picture-in-picture",
    referrerpolicy: "no-referrer",
  };
}

type MessageLike = { source: unknown; origin: string; data: unknown };

export interface BridgeDeps {
  frameOrigin: string;
  /** The stay in the mode the frame was framed for (Rust `PlayerState::session`): its `ready` says it. */
  session: number;
  /** The frame's `contentWindow`, read at each message (it is `null` until the iframe exists). */
  target: () => { postMessage(message: unknown, targetOrigin: string): void } | null;
  window: {
    addEventListener(type: "message", listener: (event: MessageEvent) => void): void;
    removeEventListener(type: "message", listener: (event: MessageEvent) => void): void;
  };
  invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
  listen: <T>(event: string, handler: (event: { payload: T }) => void) => Promise<() => void>;
}

function isSnapshot(value: unknown): value is FrameSnapshot {
  if (typeof value !== "object" || value === null) return false;
  const snap = value as Record<string, unknown>;
  return typeof snap.videoId === "string" && snap.videoId !== "" && typeof snap.state === "number" && typeof snap.currentTimeS === "number" && typeof snap.nowMs === "number";
}

/**
 * Connects the page to the frame and returns the disconnect. It resolves once the commands are
 * being listened to: the page sets the iframe's `src` only then, so the `Load` that answers the
 * frame's `ready` always finds a listener.
 */
export async function connectFrame(deps: BridgeDeps): Promise<() => void> {
  const onMessage = (event: MessageLike) => {
    const target = deps.target();
    if (target === null || event.source !== target || event.origin !== deps.frameOrigin) return;
    const data = event.data as { linea?: unknown; ready?: unknown; snapshot?: unknown } | null;
    if (typeof data !== "object" || data === null || data.linea !== 1) return;
    if (data.ready === true) {
      void deps.invoke("player_frame_ready", { session: deps.session }).catch(() => {});
    } else if (isSnapshot(data.snapshot)) {
      void deps.invoke("player_report", { report: toReport(data.snapshot) }).catch(() => {});
    }
  };
  const listener = onMessage as (event: MessageEvent) => void;
  deps.window.addEventListener("message", listener);
  let unlisten: () => void;
  try {
    unlisten = await deps.listen<unknown>(PLAYER_COMMAND_EVENT, (event) => {
      // Each command carries the stay it was decided in (Rust `SessionCommand`): only this stay's
      // frame takes it, so a command for a frame that is going (a sign-in or sign-out of YouTube
      // frames a new player) never reaches the next one, however late it arrives.
      const sent = event.payload as { session?: unknown } | null;
      if (typeof sent !== "object" || sent === null || sent.session !== deps.session) return;
      const { session: _stay, ...command } = sent;
      deps.target()?.postMessage({ linea: 1, command }, deps.frameOrigin);
    });
  } catch (error) {
    deps.window.removeEventListener("message", listener);
    throw error;
  }
  return () => {
    deps.window.removeEventListener("message", listener);
    unlisten();
  };
}
