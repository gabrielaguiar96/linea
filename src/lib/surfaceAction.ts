// What a surface asks for, typed (the pattern of lyric-overlay-plus 3e474418): the surface says
// what the person did, one function says what the player gets.

export type SurfaceAction =
  | { kind: "playPause" }
  | { kind: "play" }
  | { kind: "next" }
  | { kind: "previous" }
  | { kind: "seek"; positionMs: number };

export interface ControlRequest {
  action: "play" | "pause" | "next" | "previous" | "seek";
  positionMs?: number;
}

/** The `control_media` request for an action, given whether the player is playing now. */
export function toControl(action: SurfaceAction, playing: boolean): ControlRequest {
  switch (action.kind) {
    case "playPause":
      return { action: playing ? "pause" : "play" };
    case "play":
      return { action: "play" };
    case "next":
      return { action: "next" };
    case "previous":
      return { action: "previous" };
    case "seek":
      return { action: "seek", positionMs: Math.max(0, Math.round(action.positionMs)) };
  }
}
