// The whole screen as it is, in physical pixels, and where a flat color is on it.
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Rect } from "./gate-server";

export interface Screen {
  width: number;
  height: number;
  /** `[red, green, blue]`. */
  at: (x: number, y: number) => [number, number, number];
}

const POWERSHELL = (file: string) => `
Add-Type -AssemblyName System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public class U { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i); }'
[void][U]::SetProcessDPIAware()
$b = New-Object System.Drawing.Bitmap ([U]::GetSystemMetrics(0)), ([U]::GetSystemMetrics(1))
$g = [System.Drawing.Graphics]::FromImage($b)
$g.CopyFromScreen(0, 0, 0, 0, $b.Size)
$b.Save('${file}', [System.Drawing.Imaging.ImageFormat]::${file.endsWith(".png") ? "Png" : "Bmp"})`;

function run(...command: string[]): void {
  const done = Bun.spawnSync(command, { stdout: "pipe", stderr: "pipe" });
  if (done.exitCode !== 0) throw new Error(`${command[0]} (${done.exitCode}): ${done.stderr.toString().slice(-600)}`);
}

/** The whole screen into a PNG; into a BMP too, but on a Mac. */
export function shoot(file: string): void {
  if (process.platform === "darwin") run("screencapture", "-x", "-m", file);
  else if (process.platform === "win32") run("powershell", "-NoProfile", "-NonInteractive", "-Command", POWERSHELL(file));
  else run("ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-i", process.env.DISPLAY!, "-frames:v", "1", file);
}

export function capture(): Screen {
  const dir = mkdtempSync(join(tmpdir(), "linea-screen-"));
  const bmp = join(dir, "screen.bmp");
  try {
    if (process.platform === "darwin") {
      const png = join(dir, "screen.png");
      shoot(png);
      run("sips", "-s", "format", "bmp", png, "--out", bmp);
    } else shoot(bmp);
    return readBmp(readFileSync(bmp));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export function readBmp(file: Buffer): Screen {
  const [start, width, signed, bits] = [file.readUInt32LE(10), file.readInt32LE(18), file.readInt32LE(22), file.readUInt16LE(28)];
  if (file.toString("latin1", 0, 2) !== "BM" || (bits !== 24 && bits !== 32)) throw new Error(`not a 24 or 32 bit BMP (${bits})`);
  const height = Math.abs(signed);
  const stride = Math.ceil((width * bits) / 32) * 4;
  return {
    width,
    height,
    at: (x, y) => {
      // Upside down, unless its height is negative.
      const i = start + (signed > 0 ? height - 1 - y : y) * stride + (x * bits) / 8;
      return [file[i + 2], file[i + 1], file[i]];
    },
  };
}

/** What `look` finds on the screen, by the first capture that has all of it, and how many were taken: a browser says its page's
 *  size before the system has drawn its window. Past `limitMs`, what the last one had. */
export async function painted<K extends string>(look: (screen: Screen) => Record<K, Rect | null>, limitMs = 10_000, take = capture): Promise<{ boxes: Record<K, Rect | null>; captures: number }> {
  const deadline = Date.now() + limitMs;
  for (let captures = 1; ; captures += 1) {
    const boxes = look(take());
    if (Object.values(boxes).every((box) => box !== null) || Date.now() > deadline) return { boxes, captures };
    await Bun.sleep(50);
  }
}

type Color = (rgb: [number, number, number]) => boolean;
// Wide: a screen's color profile moves them.
export const magenta: Color = ([r, g, b]) => r > 180 && g < 120 && b > 180;
export const green: Color = ([r, g, b]) => g > 180 && r < 150 && b < 150;

function lastOf(counts: Uint32Array, least: number): number {
  let last = counts.length - 1;
  while (last >= 0 && counts[last] < least) last -= 1;
  return last;
}

/** The box of a color: the rows and the columns with at least `least` pixels of it, so that no stray one counts. Looked for
 *  `within` a part of the screen: the Mac's Dock has icons of any color. */
export function boxOf(screen: Screen, color: Color, least: number, within: Rect = { x: 0, y: 0, width: screen.width, height: screen.height }): Rect | null {
  const [fromX, fromY] = [Math.max(0, Math.floor(within.x)), Math.max(0, Math.floor(within.y))];
  const [toX, toY] = [Math.min(screen.width, Math.ceil(within.x + within.width)), Math.min(screen.height, Math.ceil(within.y + within.height))];
  const rows = new Uint32Array(screen.height);
  const columns = new Uint32Array(screen.width);
  for (let y = fromY; y < toY; y += 1) {
    for (let x = fromX; x < toX; x += 1) {
      if (!color(screen.at(x, y))) continue;
      rows[y] += 1;
      columns[x] += 1;
    }
  }
  const span = (counts: Uint32Array) => [counts.findIndex((n) => n >= least), lastOf(counts, least)];
  const [[top, bottom], [left, right]] = [span(rows), span(columns)];
  return top < 0 || left < 0 ? null : { x: left, y: top, width: right - left + 1, height: bottom - top + 1 };
}
