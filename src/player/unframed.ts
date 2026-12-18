// The page's answer to Rust's sign-out of YouTube (`player_unframed`, `player::premium::sign_out`).
import type { WirePlayer } from "../lib/state";

/**
 * The stay the page answers for once its DOM has no YouTube frame, or `null` when there is nothing to
 * answer. While signing out holds the frame down (Rust `PlayerState::framed` is `false`), every state
 * the page renders has no frame: the mode open shows an empty box in the video's place, the mode closed
 * has no YouTube surface at all. So the page answers the state's stay after each such render (App's
 * effect runs after the DOM update); Rust takes that stay or a later one (the mode closed and opened
 * again meanwhile, still unframed).
 */
export function unframedStay(player: Pick<WirePlayer, "framed" | "session"> | null): number | null {
  return player !== null && !player.framed ? player.session : null;
}
