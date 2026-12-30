// A Chrome for Testing (scripts/extension/chrome-for-testing.sh, in `CHROME`) with an extension loaded, on a local YouTube
// (watch-fake.ts) under YouTube's own name, or on the real one. Driven by CDP alone: nothing is clicked.
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { connect, launchChrome, type Browser, type ChromeOptions, type Session } from "../media/cdp";
import type { WatchFake } from "./watch-fake";

export interface ExtBrowser {
  page: Browser;
  /** The extension's service worker. */
  worker: Session;
  close: () => Promise<void>;
}

interface Target {
  id: string;
  type: string;
  url: string;
  webSocketDebuggerUrl: string;
}

/** `CHROME` is a Chrome of the brand, the one people have (LINEA_CHROME_BRANDED=1; not on Windows). */
const BRANDED = process.env.LINEA_CHROME_BRANDED === "1";
/** A worker is started by the first event it gets, which may come a while after the page opens. */
const WORKER_MS = 30_000;

/** The id Chrome gives the extension of `dir`, by its manifest's key: the key's sha256, its first 32 hex digits written `a` to `p`. */
export function idOf(dir: string): string {
  const { key } = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8")) as { key: string };
  const digest = createHash("sha256").update(Buffer.from(key, "base64")).digest("hex");
  return [...digest.slice(0, 32)].map((digit) => String.fromCharCode(97 + Number.parseInt(digit, 16))).join("");
}

/** YouTube's names go to `fake`, and its certificate alone is taken. Nothing given: the real ones. */
function toFake(fake: Pick<WatchFake, "port" | "spki"> | undefined): string[] {
  if (!fake) return [];
  const rules = ["www", "music"].map((host) => `MAP ${host}.youtube.com 127.0.0.1:${fake.port}`).join(", ");
  return [`--host-resolver-rules=${rules}`, `--ignore-certificate-errors-spki-list=${fake.spki}`];
}

export interface ExtOptions extends Pick<ChromeOptions, "size" | "args" | "preferences"> {
  /** The local YouTube, or the real one when there is none. */
  fake?: Pick<WatchFake, "port" | "spki">;
  /** The folders of other extensions, beside the one under test. */
  beside?: readonly string[];
  /** `false`: the page that asks for the person's consent stays open, with no answer. */
  agrees?: boolean;
}

/** The targets of a browser's, as it lists them. */
export const targetsOf = async (address: string) => (await (await fetch(`http://${address}/json/list`)).json()) as Target[];

/** The extension's own page: what it asks, and its switches. */
export const pageOf = (dir: string) => `chrome-extension://${idOf(dir)}/options.html`;

/** The page the extension opens as it is installed, once it asks. */
export async function askingPage(address: string, dir: string): Promise<Session & { id: string }> {
  const deadline = Date.now() + WORKER_MS;
  let last = "it never opened";
  for (; Date.now() < deadline; await Bun.sleep(50)) {
    const target = (await targetsOf(address)).find(({ type, url }) => type === "page" && url === pageOf(dir));
    if (!target) continue;
    const session = await connect(target.webSocketDebuggerUrl);
    last = String(await session.evaluate("document.getElementById('ask')?.hidden"));
    if (last === "false") return { ...session, id: target.id };
    session.close();
  }
  throw new Error(`the extension's page asked nothing in ${WORKER_MS} ms: ${last}`);
}

/** As the person does it: by the button of the page that opened by itself, which then goes. */
async function agree(page: Browser, worker: Session, dir: string): Promise<void> {
  const asking = await askingPage(page.address, dir);
  await asking.evaluate("(document.getElementById('agree').click(), true)", true);
  const deadline = Date.now() + 10_000;
  while (!(await worker.evaluate<boolean>("settling.then(() => chrome.scripting.getRegisteredContentScripts()).then((there) => there.length > 0)"))) {
    if (Date.now() > deadline) throw new Error("the person agreed, and the extension did not start");
    await Bun.sleep(50);
  }
  asking.close();
  await fetch(`http://${page.address}/json/close/${asking.id}`);
  await page.send("Page.bringToFront");
}

/** An extension whose one thing is a panel at the page's side. */
export const PANEL = join(import.meta.dir, "panel-ext");

/** Opens it, for a browser launched with `PANEL` beside the extension: from a tab with a page of its own, which goes again. */
export async function openPanel({ page }: ExtBrowser): Promise<void> {
  const own = `chrome-extension://${idOf(PANEL)}/panel.html`;
  const opened = (await (await fetch(`http://${page.address}/json/new?${encodeURIComponent(own)}`, { method: "PUT" })).json()) as Target;
  const tab = await connect(opened.webSocketDebuggerUrl);
  const deadline = Date.now() + 5_000;
  // A new tab has an empty document first, complete too, and what is asked of it ends without an answer as the page comes.
  while (!(await tab.evaluate<boolean>(`location.href === ${JSON.stringify(own)} && document.readyState === "complete"`)) && Date.now() < deadline) await Bun.sleep(50);
  const said = await tab.evaluate<string>("chrome.windows.getCurrent().then(({ id }) => chrome.sidePanel.open({ windowId: id })).then(() => 'open', String)", true);
  tab.close();
  await fetch(`http://${page.address}/json/close/${opened.id}`);
  if (said !== "open") throw new Error(`the panel did not open: ${said}`);
  await page.send("Page.bringToFront");
}

/** The page's window is in front, as `front` has it. A new one may open behind what the system put there (Edge's own balloon and
 *  first screens, on GitHub's Windows), so it is asked for until it is. */
export async function inFront<T>(page: Browser, front: (timeoutMs: number) => Promise<T>): Promise<T> {
  for (let time = 1; ; time++) {
    try {
      return await front(3_000);
    } catch (error) {
      if (time === 5) throw error;
      await page.send("Page.bringToFront");
    }
  }
}

/** Whether a window may open here: a CI machine, the Linux runners' own display, or a person who said so. */
export function mayOpen(env: Record<string, string | undefined> = process.env, platform: string = process.platform): boolean {
  const ownDisplay = platform === "linux" && env.LINEA_HEADLESS === "1" && !!env.DISPLAY && env.XVFB_DISPLAY === env.DISPLAY;
  return ownDisplay || env.CI === "true" || env.LINEA_ALLOW_WINDOWS === "1";
}

/** The same browser with no extension: who follows Linea without it. */
export async function launchWithout(url: string, { fake, size = [1100, 720], args = [], preferences }: ExtOptions = {}): Promise<Browser> {
  allowed();
  return launchChrome(url, { size, preferences, args: [...toFake(fake), ...args] });
}

function allowed(): void {
  if (!mayOpen()) throw new Error("it opens a browser's window: under scripts/headless's runners, or with LINEA_ALLOW_WINDOWS=1");
}

export async function launchWithExtension(dir: string, url: string, { fake, size = [1100, 720], args = [], preferences, beside = [], agrees = true }: ExtOptions = {}): Promise<ExtBrowser> {
  allowed();
  const all = [dir, ...beside].join(",");
  const page = await launchChrome(url, { size, preferences, ...(BRANDED ? { unpacked: dir } : {}), args: [...(BRANDED ? [] : [`--load-extension=${all}`, `--disable-extensions-except=${all}`]), ...toFake(fake), ...args] });
  try {
    const target = await workerOf(page.address, idOf(dir));
    const worker = await connect(target.webSocketDebuggerUrl);
    // Another extension of the tests' asks nothing.
    if (agrees && existsSync(join(dir, "consent.js"))) await agree(page, worker, dir);
    return {
      page,
      worker,
      close: async () => {
        worker.close();
        await page.close();
      },
    };
  } catch (error) {
    await page.close();
    throw new Error(`${error instanceof Error ? error.message : String(error)}\nChrome said: ${page.chromeSaid() || "nothing"}`, { cause: error });
  }
}

async function workerOf(address: string, id: string): Promise<Target> {
  // By its id: Chrome has extensions of its own, with workers too.
  const deadline = Date.now() + WORKER_MS;
  for (;;) {
    const targets = await targetsOf(address);
    const worker = targets.find((target) => target.type === "service_worker" && new URL(target.url).host === id);
    if (worker) return worker;
    if (Date.now() > deadline) throw new Error(`no extension's service worker in ${WORKER_MS} ms: ${targets.map((target) => `${target.type} ${target.url}`).join("; ")}`);
    await Bun.sleep(100);
  }
}
