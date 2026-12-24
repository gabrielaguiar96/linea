// Where a window is on its screen, in the desktop's own units: what tao calls "physical" of a window and of a
// screen are two spaces when their scales differ (`desktop_unit`, src-tauri/src/window_size.rs).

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
