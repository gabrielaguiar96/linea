// Drive a real Chrome over the DevTools protocol: open a page, read and steer its <audio>.
// Origin: lyric-overlay-plus spikes/sync-gate/clock/cdp_reference.mjs.
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const DEFAULT_CHROME: Record<string, string> = {
  linux: "google-chrome",
  darwin: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  win32: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
};

/** A busy machine takes its time; past this the browser is gone, and that is what the test says. */
const ANSWER_MS = 15_000;

export interface MediaReading {
  wallMs: number;
  positionMs: number;
  paused: boolean;
}

export interface Browser {
  /** With the person's gesture when `gesture`, as an app's `eval` on its webview counts. */
  evaluate: <T>(expression: string, gesture?: boolean) => Promise<T | null>;
  /** The page's <audio> clock, stamped at the middle of the round trip. */
  media: () => Promise<MediaReading | null>;
  close: () => Promise<void>;
}

export interface ChromeOptions {
  /** No window. */
  headless?: boolean;
  /** Runs at the start of every document, before the page's own. */
  script?: string;
  size?: [number, number];
}

/** Start Chrome on `url`. On Linux it gets no audio output (spec 7.4: the owner's speakers stay silent).
 *  With a `script` or not, `url` is what the page shows when this returns, or is about to. */
export async function launchChrome(url: string, { headless = false, script, size = [800, 600] }: ChromeOptions = {}): Promise<Browser> {
  const port = 9300 + Math.floor(Math.random() * 500);
  const profile = mkdtempSync(join(tmpdir(), "linea-chrome-"));
  const args = [
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${profile}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required",
    `--window-size=${size.join(",")}`,
    ...(headless ? ["--headless=new"] : []),
    // No keyring prompts: a private D-Bus session can make Chrome wait for the secret service.
    ...(process.platform === "linux" ? ["--disable-audio-output", "--password-store=basic"] : []),
    ...(process.platform === "darwin" ? ["--use-mock-keychain"] : []),
    "about:blank",
  ];
  const chrome = Bun.spawn([process.env.CHROME ?? DEFAULT_CHROME[process.platform] ?? "google-chrome", ...args], { stdout: "ignore", stderr: "ignore" });
  let target: { webSocketDebuggerUrl: string } | null = null;
  for (let attempt = 0; attempt < 60 && !target; attempt += 1) {
    try {
      // The target URL goes encoded: a raw `&` would cut its own query string short.
      target = await (await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(script ? "about:blank" : url)}`, { method: "PUT" })).json();
    } catch {
      await Bun.sleep(500);
    }
  }
  const quit = async () => {
    chrome.kill();
    await chrome.exited;
    rmSync(profile, { recursive: true, force: true });
  };
  if (!target) {
    await quit();
    throw new Error("chrome debugging port never opened");
  }
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  try {
    await new Promise((resolve, reject) => {
      ws.addEventListener("open", resolve, { once: true });
      ws.addEventListener("error", () => reject(new Error("chrome debugging socket failed")), { once: true });
    });
  } catch (error) {
    await quit();
    throw error;
  }
  let nextId = 1;
  const pending = new Map<number, (value: unknown) => void>();
  ws.addEventListener("message", (event) => {
    const msg = JSON.parse(String(event.data));
    pending.get(msg.id)?.(msg.result?.result?.value ?? null);
    pending.delete(msg.id);
  });
  const send = <T>(method: string, params: object) =>
    new Promise<T | null>((resolve, reject) => {
      const id = nextId++;
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`the browser did not answer in ${ANSWER_MS} ms: ${method}`));
      }, ANSWER_MS);
      pending.set(id, (value) => {
        clearTimeout(timer);
        resolve(value as T | null);
      });
      ws.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = <T>(expression: string, gesture = false) => send<T>("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true, userGesture: gesture });
  if (script) {
    await send("Page.enable", {});
    await send("Page.addScriptToEvaluateOnNewDocument", { source: script });
    await send("Page.navigate", { url });
  }
  const media = async () => {
    const t0 = Date.now();
    const value = await evaluate<[number, boolean]>("(a => a ? [a.currentTime, a.paused] : null)(document.querySelector('audio'))");
    const t1 = Date.now();
    return value ? { wallMs: (t0 + t1) / 2, positionMs: value[0] * 1000, paused: value[1] } : null;
  };
  return {
    evaluate,
    media,
    close: async () => {
      ws.close();
      await quit();
    },
  };
}
