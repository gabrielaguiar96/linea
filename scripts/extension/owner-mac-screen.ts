// What owner-mac.ts looks at before it opens anything on a person's Mac. It only reads, and macOS asks the person nothing.
import { dlopen, FFIType } from "bun:ffi";

export interface ScreenNow {
  /** The leave to record the screen, which the programs this one starts have with it. */
  records: boolean;
  locked: boolean;
  /** Who has a window on the screen, and how high: over 0 is above every usual one. */
  windows: { owner: string; layer: number }[];
}

const SCRIPT = `ObjC.import("CoreGraphics");
const unwrap = (ref) => ObjC.deepUnwrap(ObjC.castRefToObject(ref));
const windows = unwrap($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements, 0));
const session = unwrap($.CGSessionCopyCurrentDictionary()) || {};
JSON.stringify({ locked: Boolean(session.CGSSessionScreenIsLocked), windows: windows.map((w) => ({ owner: String(w.kCGWindowOwnerName), layer: w.kCGWindowLayer })) });`;

export function screenNow(): ScreenNow {
  const { symbols, close } = dlopen("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics", { CGPreflightScreenCaptureAccess: { args: [], returns: FFIType.bool } });
  const records = symbols.CGPreflightScreenCaptureAccess();
  close();
  const said = Bun.spawnSync(["osascript", "-l", "JavaScript", "-e", SCRIPT]);
  if (said.exitCode !== 0) throw new Error(`the windows on the screen could not be read: ${said.stderr}`);
  return { records, ...(JSON.parse(said.stdout.toString()) as Omit<ScreenNow, "records">) };
}

/** The player that plays, by the last line of `probe watch`. One that ends before the system answered says nothing of it. */
export function playingBy(said: string): string | null {
  const last = JSON.parse(said.trim().split("\n").at(-1) || "{}") as { answered?: boolean; nowPlaying?: { source: string; playing: boolean } | null };
  if (!last.answered) throw new Error("the system did not say what plays");
  return last.nowPlaying?.playing ? last.nowPlaying.source : null;
}

const free = (port: number) => {
  try {
    Bun.listen({ hostname: "127.0.0.1", port, socket: { data() {} } }).stop(true);
    return true;
  } catch {
    return false;
  }
};

/** What the person has to do first, each in a line. */
export async function inTheWay({ records, locked, windows }: ScreenNow, playing: () => Promise<string | null>, ports: readonly number[]): Promise<string[]> {
  const player = await playing();
  return [
    ...(records ? [] : ["Give the program this runs in the leave to record the screen (System Settings, Privacy & Security, Screen & System Audio Recording) and open it again: without it a capture has no window, and nothing is measured."]),
    ...(locked ? ["Unlock the screen."] : []),
    ...(windows.some(({ owner, layer }) => /^linea$/i.test(owner) && layer > 0) ? ["Hide Linea's window: it is above all others, and would cover what is measured."] : []),
    ...(player ? [`Pause what plays (${player}): the measure reads what the system says plays, and the music would be taken for it.`] : []),
    ...ports.filter((port) => !free(port)).map((port) => `Close what uses the port ${port} of this Mac.`),
  ];
}
