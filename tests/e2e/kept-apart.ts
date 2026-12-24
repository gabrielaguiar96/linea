// Where the YouTube Music page of the app under test keeps its things, as the webview itself says (`player page`,
// src-tauri/src/ytmusic/storage.rs). A suite that reached the person's would be in their account, on their computer.
import { realpathSync } from "node:fs";
import { sep } from "node:path";

export type Kept = "nowhere" | "store" | { in: string | null } | null;

/** Nowhere, in the config the script made for this run, or (macOS) in a store with an id. */
export function keptApart(kept: Kept, config: string | undefined): boolean {
  if (kept === "nowhere" || kept === "store") return true;
  if (!kept?.in || !config) return false;
  const [folder, own] = [kept.in, config].map((path) => realpathSync.native(path).toLowerCase());
  return folder.startsWith(own + sep);
}
