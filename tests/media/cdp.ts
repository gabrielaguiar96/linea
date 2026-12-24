// Drive a real Chrome over the DevTools protocol: open a page, read and steer its <audio>.
// Origin: lyric-overlay-plus spikes/sync-gate/clock/cdp_reference.mjs.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const DEFAULT_CHROME: Record<string, string> = {
  linux: "google-chrome",
  darwin: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  win32: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
};

/** A busy machine takes its time; past this the browser is gone, and that is what the test says. */
const ANSWER_MS = 15_000;
/** What it reads from the disk to open is what takes time (measured): 0.1 to 0.4 s when the system still has it in memory,
 *  1 s when it does not, 8 s with the disk busy too. One that ends says so at once, so this is only for one that hangs. */
export const OPENS_MS = 60_000;
const ENDS = ["SIGINT", "SIGTERM", "SIGHUP"] as const;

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
  /** Any other method of the page's: its whole result. */
  send: <T>(method: string, params?: object) => Promise<T>;
  /** Where it listens (`host:port`), for whoever needs its other targets (an extension's service worker). */
  address: string;
  close: () => Promise<void>;
}

/** One target's own connection. */
export interface Session {
  send: <T>(method: string, params?: object, limitMs?: number) => Promise<T>;
  evaluate: Browser["evaluate"];
  close: () => void;
}

export interface ChromeOptions {
  /** No window. */
  headless?: boolean;
  /** Runs at the start of every document, before the page's own. */
  script?: string;
  size?: [number, number];
  /** More of Chrome's flags. */
  args?: readonly string[];
  /** The profile's own settings, as its `Preferences` file has them. */
  preferences?: object;
}

/** Start Chrome on `url`. On Linux it gets no audio output (spec 7.4: the owner's speakers stay silent).
 *  With a `script` or not, `url` is what the page shows when this returns, or is about to. */
export async function launchChrome(url: string, { headless = false, script, size = [800, 600], args: more = [], preferences }: ChromeOptions = {}): Promise<Browser> {
  const profile = mkdtempSync(join(tmpdir(), "linea-chrome-"));
  if (preferences) {
    mkdirSync(join(profile, "Default"));
    writeFileSync(join(profile, "Default", "Preferences"), JSON.stringify(preferences));
  }
  const args = [
    // The system's own choice: on a port already taken Chrome listens on [::1] alone, and whoever has it on 127.0.0.1,
    // another Chrome even, would answer in its place (measured).
    "--remote-debugging-port=0",
    `--user-data-dir=${profile}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required",
    `--window-size=${size.join(",")}`,
    ...(headless ? ["--headless=new"] : []),
    // No keyring prompts: a private D-Bus session can make Chrome wait for the secret service.
    ...(process.platform === "linux" ? ["--disable-audio-output", "--password-store=basic"] : []),
    ...(process.platform === "darwin" ? ["--use-mock-keychain"] : []),
    ...more,
    "about:blank",
  ];
  const chrome = Bun.spawn([process.env.CHROME ?? DEFAULT_CHROME[process.platform] ?? "google-chrome", ...args], { stdout: "ignore", stderr: "pipe" });
  // Whatever goes wrong from here on, no Chrome is left behind: nor when the tests end, or are ended, with it open.
  const kill = () => chrome.kill();
  const ended = () => process.exit(1);
  process.on("exit", kill);
  for (const signal of ENDS) process.on(signal, ended);
  const quit = async () => {
    kill();
    await chrome.exited;
    process.off("exit", kill);
    for (const signal of ENDS) process.off(signal, ended);
    // Its own processes may still be writing there for a moment.
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  };
  try {
    return await driven(await listening(chrome), url, script, quit);
  } catch (error) {
    await quit();
    throw error;
  }
}

/** The address Chrome says it listens on, by its own word; what else it said, when it does not. */
async function listening(chrome: Bun.Subprocess<"ignore", "ignore", "pipe">): Promise<string> {
  const said = { text: "" };
  const told = Promise.withResolvers<string>();
  void (async () => {
    const decoder = new TextDecoder();
    // Read to the end: a full pipe would stop it.
    for await (const chunk of chrome.stderr) {
      said.text = (said.text + decoder.decode(chunk, { stream: true })).slice(-4_000);
      const address = /DevTools listening on ws:\/\/([^/\s]+)\//.exec(said.text)?.[1];
      if (address) told.resolve(address);
    }
    told.reject(new Error(`Chrome ended (${await chrome.exited}) before it listened: ${said.text}`));
  })().catch(told.reject);
  const late = setTimeout(() => told.reject(new Error(`Chrome did not listen in ${OPENS_MS} ms: ${said.text}`)), OPENS_MS);
  return told.promise.finally(() => clearTimeout(late));
}

/** The browser answered, and it was no. */
class Refused extends Error {}

/** Connect to a target by the address the browser gives it. An error of the browser's is the call's. */
export async function connect(webSocketDebuggerUrl: string): Promise<Session> {
  const ws = new WebSocket(webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve, { once: true });
    ws.addEventListener("error", () => reject(new Error("chrome debugging socket failed")), { once: true });
  });
  type Answer = { result?: unknown; error?: { message: string } };
  let nextId = 1;
  const pending = new Map<number, (answer: Answer) => void>();
  ws.addEventListener("message", (event) => {
    const msg = JSON.parse(String(event.data));
    pending.get(msg.id)?.(msg);
    pending.delete(msg.id);
  });
  const send = <T>(method: string, params: object = {}, limitMs = ANSWER_MS) =>
    new Promise<T>((resolve, reject) => {
      const id = nextId++;
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`the browser did not answer in ${limitMs} ms: ${method}`));
      }, limitMs);
      pending.set(id, ({ result, error }) => {
        clearTimeout(timer);
        if (error) reject(new Refused(`${method}: ${error.message}`));
        else resolve(result as T);
      });
      ws.send(JSON.stringify({ id, method, params }));
    });
  // A page that goes away under an expression answers nothing: whoever waits for one asks again.
  const evaluate = async <T>(expression: string, gesture = false) => {
    const asked = send<{ result?: { value?: T } }>("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true, userGesture: gesture });
    const answer = await asked.catch((error) => {
      if (error instanceof Refused) return null;
      throw error;
    });
    return answer?.result?.value ?? null;
  };
  return { send, evaluate, close: () => ws.close() };
}

async function driven(address: string, url: string, script: string | undefined, quit: () => Promise<void>): Promise<Browser> {
  // The target URL goes encoded: a raw `&` would cut its own query string short.
  const asked = await fetch(`http://${address}/json/new?${encodeURIComponent(script ? "about:blank" : url)}`, { method: "PUT", signal: AbortSignal.timeout(OPENS_MS) });
  const target = (await asked.json()) as { webSocketDebuggerUrl: string };
  const page = await connect(target.webSocketDebuggerUrl);
  const { send, evaluate } = page;
  if (script) {
    await send("Page.enable", {}, OPENS_MS);
    await send("Page.addScriptToEvaluateOnNewDocument", { source: script }, OPENS_MS);
    await send("Page.navigate", { url }, OPENS_MS);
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
    send,
    address,
    close: async () => {
      page.close();
      await quit();
    },
  };
}
