// Where a window is on its screen, in the desktop's own units: what tao calls "physical" of a window and of a
// screen are two spaces when their scales differ (`desktop_unit`, src-tauri/src/window_size.rs).
import { columnClipSize, fitColumnClip } from "../../src/player/columnClip";
import type { Size } from "../../src/player/fit";
import { type AdRoom, IMMERSIVE, immersiveSize } from "../../src/player/immersive";

export interface Placed {
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
}

/** Windows lays its screens out in real pixels; macOS and GTK in points, which tao multiplied by the scale. */
const unit = (scale: number, platform: string) => (platform === "win32" ? 1 : scale);
const inDesktop = ({ x, y, width, height, scale }: Placed, platform: string) => {
  const by = unit(scale, platform);
  return { x: x / by, y: y / by, width: width / by, height: height / by };
};

/** How far each side of the window is inside the work area (negative: past it). */
export function insets(window: Placed, area: Placed, platform: string): { left: number; top: number; right: number; bottom: number } {
  const [w, a] = [inDesktop(window, platform), inDesktop(area, platform)];
  return { left: w.x - a.x, top: w.y - a.y, right: a.x + a.width - w.x - w.width, bottom: a.y + a.height - w.y - w.height };
}

/** Where the window goes to stand in the work area's bottom right corner, as `window --at` takes it: logical, by
 *  the window's own scale. A Dock or a taskbar at the left or at the top moves the area's start. */
export function cornerAt(window: Placed, area: Placed, platform: string): { x: number; y: number } {
  const [w, a] = [inDesktop(window, platform), inDesktop(area, platform)];
  const logical = platform === "win32" ? window.scale : 1;
  return { x: Math.floor((a.x + a.width - w.width) / logical), y: Math.floor((a.y + a.height - w.height) / logical) };
}

type Evaluate = (expression: string) => Promise<string>;

/** What the app answers a command of its own, through the page (`invoke`). */
export async function invoked<T>(evaluate: Evaluate, command: string, args: Record<string, unknown> = {}): Promise<T> {
  await evaluate(`(() => { window.__lineaAnswer = ''; window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)}).then((value) => { window.__lineaAnswer = JSON.stringify({ value }); }, (error) => { window.__lineaAnswer = JSON.stringify({ error: String(error) }); }); return 'asked'; })()`);
  const deadline = Date.now() + 20_000;
  let said = "";
  while ((said = await evaluate("window.__lineaAnswer")) === "") {
    if (Date.now() > deadline) throw new Error(`${command}: no answer`);
    await Bun.sleep(20);
  }
  const answer = JSON.parse(said) as { value?: T; error?: string };
  if (answer.error !== undefined) throw new Error(`${command}: ${answer.error}`);
  return answer.value as T;
}

/** The window and its screen's work area, each as tao gives it, with its own scale. */
export async function placedOnScreen(evaluate: Evaluate): Promise<{ window: Placed; area: Placed }> {
  const label = { label: "main" };
  const at = await invoked<{ x: number; y: number }>(evaluate, "plugin:window|outer_position", label);
  const size = await invoked<{ width: number; height: number }>(evaluate, "plugin:window|outer_size", label);
  const scale = await invoked<number>(evaluate, "plugin:window|scale_factor", label);
  const monitor = await invoked<{ scaleFactor: number; workArea: { position: { x: number; y: number }; size: { width: number; height: number } } }>(evaluate, "plugin:window|current_monitor", label);
  return { window: { ...at, ...size, scale }, area: { ...monitor.workArea.position, ...monitor.workArea.size, scale: monitor.scaleFactor } };
}

/** The biggest window the screen holds, in whole pixels of the page. */
export async function screenRoom(evaluate: Evaluate): Promise<Size> {
  const { window, area } = await placedOnScreen(evaluate);
  // Windows lays its screens out in real pixels, over the window's own scale in the page.
  const scale = process.platform === "win32" ? window.scale : area.scale;
  return { width: Math.floor(area.width / scale), height: Math.floor(area.height / scale) };
}

/** The size one column has with the clip and the lyrics on it, from the one it was left at: 800 × 450 at first, or less on a
 *  screen that does not hold it, as those of some of GitHub's machines. `ad`: with the room of one. */
export const immersiveSizeOn = async (evaluate: Evaluate, ad: AdRoom | null = null, asked: Size = { width: IMMERSIVE.width, height: 0 }): Promise<Size> => immersiveSize(asked, await screenRoom(evaluate), ad);

/** And with the lyrics under it, from the one it is asked for (at first, a cover's): 600 × 716, or less. */
export const clipColumnSize = async (evaluate: Evaluate, asked: Size = { width: 600, height: 600 }, ad = false): Promise<Size> => {
  const room = await screenRoom(evaluate);
  return ad ? columnClipSize(asked, room, true) : fitColumnClip(asked, room);
};
