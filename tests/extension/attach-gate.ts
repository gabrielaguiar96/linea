// The window of the attach gate (src-tauri/examples/attach_gate.rs), told where to go.
import { dlopen, FFIType, ptr, toArrayBuffer } from "bun:ffi";
import { join } from "node:path";
import type { Rect } from "./gate-server";

export interface Placed extends Rect {
  kind: "placed";
  scale: number;
  clickThrough: boolean | null;
}

/** Who has the focus, by the system's word: on Windows alone. */
export interface Foreground {
  class: string;
  title: string;
  pid: number;
}

export interface AttachGate {
  foreground: () => Promise<Foreground | null>;
  place: (at: Rect) => Promise<Placed>;
  /** No press and no focus, or as any window: changed on the way, as the app does. */
  passive: (on: boolean) => Promise<unknown>;
  overFullscreen: () => Promise<boolean>;
  close: () => Promise<void>;
}

const BINARY = process.env.LINEA_ATTACH_GATE ?? join(import.meta.dir, "../../target/debug/examples", process.platform === "win32" ? "attach_gate.exe" : "attach_gate");
const ANSWERS_MS = 30_000;

export function startAttachGate(): AttachGate {
  const gate = Bun.spawn([BINARY], {
    stdin: "pipe",
    stdout: "pipe",
    stderr: "inherit",
    // As run-linux.sh gives the app: an Xvfb has no GPU to compose with.
    env: { ...process.env, WEBKIT_DISABLE_DMABUF_RENDERER: "1", WEBKIT_DISABLE_COMPOSITING_MODE: "1", LIBGL_ALWAYS_SOFTWARE: "1" },
  });
  const lines = (async function* () {
    const decoder = new TextDecoder();
    let buffer = "";
    for await (const chunk of gate.stdout) {
      buffer += decoder.decode(chunk, { stream: true });
      const rows = buffer.split("\n");
      buffer = rows.pop()!;
      yield* rows;
    }
  })();
  const ask = async <T>(order: string): Promise<T> => {
    gate.stdin.write(`${order}\n`);
    await gate.stdin.flush();
    const line = await Promise.race([lines.next(), Bun.sleep(ANSWERS_MS).then(() => null)]);
    if (!line || line.done) throw new Error(`the attach gate gave no answer to: ${order}`);
    const answer = JSON.parse(line.value) as T & { kind: string; error?: string };
    if (answer.kind === "error") throw new Error(`${order}: ${answer.error}`);
    return answer;
  };
  return {
    place: async ({ x, y, width, height }) => {
      const placed = await ask<Placed>(`place ${x} ${y} ${width} ${height}`);
      return process.platform === "linux" ? { ...placed, clickThrough: noInput("linea-attach-gate") } : placed;
    },
    foreground: async () => (await ask<{ window: Foreground | null }>("foreground")).window,
    passive: (on) => ask(`passive ${on}`),
    overFullscreen: async () => (await ask<{ asked: boolean }>("over-fullscreen")).asked,
    close: async () => {
      void gate.stdin.end();
      if ((await Promise.race([gate.exited, Bun.sleep(5_000).then(() => null)])) === null) {
        gate.kill();
        await gate.exited;
      }
    },
  };
}

/** Whether the window of that title takes no press, as the X server has it: its input region is tao's one pixel, or none. */
function noInput(title: string): boolean | null {
  const [id] = Bun.spawnSync(["xdotool", "search", "--onlyvisible", "--name", title]).stdout.toString().trim().split("\n");
  if (!id) return null;
  const x11 = dlopen("libX11.so.6", { XOpenDisplay: { args: [FFIType.ptr], returns: FFIType.ptr }, XCloseDisplay: { args: [FFIType.ptr], returns: FFIType.int }, XFree: { args: [FFIType.ptr], returns: FFIType.int } });
  const xext = dlopen("libXext.so.6", { XShapeGetRectangles: { args: [FFIType.ptr, FFIType.u64, FFIType.int, FFIType.ptr, FFIType.ptr], returns: FFIType.ptr } });
  const display = x11.symbols.XOpenDisplay(null);
  if (!display) return null;
  const count = new Int32Array(1);
  const ordering = new Int32Array(1);
  const SHAPE_INPUT = 2;
  const boxes = xext.symbols.XShapeGetRectangles(display, BigInt(id), SHAPE_INPUT, ptr(count), ptr(ordering));
  // XRectangle: x, y, width and height, 16 bits each.
  const only = boxes && count[0] === 1 ? new Uint16Array(toArrayBuffer(boxes, 0, 8).slice(0)) : null;
  if (boxes) x11.symbols.XFree(boxes);
  x11.symbols.XCloseDisplay(display);
  return count[0] === 0 || (only !== null && only[2] <= 1 && only[3] <= 1);
}
