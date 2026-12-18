// The page's answer to Rust's sign-out of YouTube (`player_unframed`, `player::premium::sign_out`).
import type { WirePlayer } from "../lib/state";

/**
 * The request the page answers once its DOM has no YouTube frame, or `null` when there is nothing to
 * answer. While signing out holds the frame down (Rust `PlayerState::framed` is `false`), every state
 * the page renders has no frame: the mode open shows an empty box in the video's place, the mode closed
 * has no YouTube surface at all. So the page answers the state's request (`unframes`) after each such
 * render (App's effect runs after the DOM update); Rust takes that request or a later one.
 *
 * A number, never an object: App's effect re-runs only when it changes, not at every state tick. And the
 * request, not the stay: each sign-out is a request of its own, so two sign-outs in a row with the mode
 * closed (the same stay, `framed` false in both states the page sees) still give two answers.
 */
export function unframedRequest(player: Pick<WirePlayer, "framed" | "unframes"> | null): number | null {
  return player !== null && !player.framed ? player.unframes : null;
}
