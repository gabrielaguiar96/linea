// YouTube Premium in Linea's player, end to end (docs/plans/2026-12-17-youtube-premium-login.md): the
// lever that lets YouTube's frame keep its cookies, read back; the tray's sign-in window; the mark; the
// player framing again with the new cookies; the tray's sign-out. Without the real YouTube or Google:
// a local fake (`startAccountsFake`, 127.0.0.1:47915) is both the account pages the sign-in window
// opens and the "echo", an iframe the player's frame page puts beside the (fake) player
// (`premium echo`, control builds only), in the same chain as YouTube's frame: the app's page →
// http://localhost (the frame page) → the echo, a third party.
//   - the echo reads the cookie the sign-in set first-party (what a Premium session is to the embed);
//   - the cookie the echo's script sets, a third party's, comes back on its image (the embed's own
//     writes: its session renewals).
// Without the lever, the Mac (ITP) fails both and Linux (NO_THIRD_PARTY) the second. On the Mac the
// second is checked signed in only: there a third party writes once its site holds a cookie.
//
// Its own app instance; LINEA_E2E_PREMIUM=1 selects it, and then a missing piece fails it:
//   LINEA_E2E=1 LINEA_E2E_PREMIUM=1 LINEA_YT_FAKE=1 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/premium.e2e.test.ts"
// On macOS and Windows, through `bun scripts/run-app.ts` (it opens windows: CI only).
// It signs the app's web store out of YouTube (the tray's sign-out removes Google's and YouTube's data),
// so it runs only where that store is the test's own: a CI machine (CI=true).
// Lines starting with `MEASURE` are the per-OS readings the plan records.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 47900);
const ctl = (...argv: string[]) => run(argv, { port });

/** Every wait below is for a state or an event; this limit only stops a hang, it is not a budget. */
const HANG = 60_000;
const TEST_LIMIT = 4 * HANG;
const FAKE_PORT = 47915;
/** The "YouTube" of the fake (the echo's host, where the sign-in sets its cookie) and its "Google"
 *  (the account page): two origins, as accounts.google.com and www.youtube.com are. */
const FAKE = `http://127.0.0.1:${FAKE_PORT}`;
const ACCOUNTS = `http://localhost:${FAKE_PORT}`;
/** `premium::LEVER_NAME` on each system. */
const LEVERS: Record<string, string> = { darwin: "itp-off", linux: "accept-always", win32: "tracking-basic" };

type Lever = { lever: string; applied: boolean | null; detail: string | null };
type Premium = { signedIn: boolean; lever: Lever; signInOpen: boolean };
type State = { player: { shown: boolean; frameReady: boolean; session: number } | null; control: { windows: number } };
const premium = async () => (await ctl("premium", "state")).output as Premium;
const state = async () => (await ctl("state")).output as State;

async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}

/** One request to the fake: its path and query, and the names (never the values) of its cookies. */
type Visit = { path: string; query: string; cookies: string[] };

const GIF = Buffer.from("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7", "base64");

/**
 * The account page and the echo, on one server (127.0.0.1, which `localhost` also reaches):
 *   /ServiceLogin  the sign-in window's first page, on `localhost` (a remote origin to Tauri, as
 *                  Google's is); after 1 s (time for a second `premium signin`) it goes on to
 *                  127.0.0.1's /signin, telling it whether the page had Tauri's bootstrap and what an
 *                  `invoke` of an app command and of a core plugin's command got
 *   /signin        sets LINEA_SESSION first-party and redirects to /, the home that ends the sign-in
 *   /echo          the iframe in the player's frame page: its script sets LINEA_THIRD and loads
 *                  /echo-back. From the script, as the embed writes its cookies: WebKitGTK's
 *                  NO_THIRD_PARTY refuses a third-party frame's `document.cookie` but takes the cookies
 *                  of the frame's own response (measured), so only the script's tells the lever apart
 * The cookies' attributes are each engine's way to a cross-site cookie over http: Chromium (WebView2)
 * takes one with no SameSite as Lax, so it gets `SameSite=None; Secure` (Secure is allowed on
 * 127.0.0.1); WebKitGTK's libsoup refuses `SameSite=None` without Secure, and Secure over http, so
 * WebKit's go with no SameSite (measured on WebKitGTK 2.52 with libsoup 3.4).
 */
function startAccountsFake() {
  const visits: Visit[] = [];
  const attributes = `Path=/; Max-Age=3600${process.platform === "win32" ? "; SameSite=None; Secure" : ""}`;
  const page = (body: string, headers: Record<string, string> = {}) =>
    new Response(`<!doctype html><meta charset="utf-8"><body>${body}</body>`, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "no-store", ...headers } });
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: FAKE_PORT,
    fetch(request) {
      const url = new URL(request.url);
      const cookies = (request.headers.get("cookie") ?? "")
        .split(";")
        .map((pair) => pair.split("=")[0].trim())
        .filter(Boolean);
      visits.push({ path: url.pathname, query: url.search, cookies });
      switch (url.pathname) {
        case "/ServiceLogin":
          return page(`<p>accounts</p><script>
            const internals = window.__TAURI_INTERNALS__;
            const settle = (call) => Promise.race([Promise.resolve().then(call).then(() => "resolved", () => "rejected"), new Promise((done) => setTimeout(() => done("timeout"), 3000))]);
            const ask = (command) => (internals ? settle(() => internals.invoke(command, {})) : Promise.resolve("absent"));
            Promise.all([ask("get_settings"), ask("plugin:app|version"), new Promise((done) => setTimeout(done, 1000))]).then(([app, plugin]) =>
              location.replace("${FAKE}/signin?tauri=" + typeof internals + "&app=" + app + "&plugin=" + plugin));
          </script>`);
        case "/signin":
          return new Response(null, { status: 302, headers: { location: "/", "set-cookie": `LINEA_SESSION=1; ${attributes}`, "cache-control": "no-store" } });
        case "/":
          return page("<p>home</p>");
        case "/echo":
          return page(`<script>document.cookie = "LINEA_THIRD=1; ${attributes}"; const image = new Image(); image.src = "/echo-back?at=" + Date.now(); document.body.append(image);</script>`);
        case "/echo-back":
          return new Response(GIF, { headers: { "content-type": "image/gif", "cache-control": "no-store" } });
        default:
          return new Response("not found", { status: 404 });
      }
    },
  });
  return { visits, stop: () => server.stop(true) };
}

describe.if(process.env.LINEA_E2E_PREMIUM === "1")("YouTube Premium: the frame's cookies and the account", () => {
  let fake: ReturnType<typeof startAccountsFake> | null = null;
  beforeAll(() => {
    if (process.env.CI !== "true") throw new Error("the Premium e2e signs the app's web store out of YouTube: it runs only on a CI machine (CI=true)");
    if (process.env.LINEA_YT_FAKE !== "1") throw new Error("the app must run with LINEA_YT_FAKE=1");
    if (!process.env.LINEA_CONFIG_DIR) throw new Error("the app must run with its own LINEA_CONFIG_DIR (run-linux.sh, run-app.ts)");
    fake = startAccountsFake();
  });
  afterAll(() => fake?.stop());

  /** The first request to `path` from the `from`-th on. */
  async function visitFrom(from: number, path: string): Promise<Visit> {
    let found: Visit | undefined;
    const seen = await until(async () => (found = fake!.visits.slice(from).find((visit) => visit.path === path)) !== undefined);
    if (!seen) throw new Error(`no ${path} after visit ${from}: ${JSON.stringify(fake!.visits.slice(from))}`);
    return found!;
  }
  const indexFrom = (from: number, path: string) => from + fake!.visits.slice(from).findIndex((visit) => visit.path === path);

  /** The mode up with a new stay after `session`: the frame came back. */
  const framedAgainAfter = (session: number) =>
    until(async () => {
      const player = (await state()).player;
      return player !== null && player.shown && player.frameReady && player.session > session;
    });

  test("the_lever_is_on_and_read_back", async () => {
    expect(await until(async () => (await premium()).lever.applied !== null)).toBe(true);
    const { lever } = await premium();
    console.log(`MEASURE lever ${process.platform}: ${JSON.stringify(lever)}`);
    expect(lever.lever).toBe(LEVERS[process.platform]);
    expect(lever.applied).toBe(true);
  });

  test("signed_in_through_the_tray_window_the_frame_keeps_its_cookies_and_signed_out_loses_them", async () => {
    const mark = join(process.env.LINEA_CONFIG_DIR!, "youtube-signed-in");
    // The cookie checks are collected, not thrown at once: one run reports every reading.
    const missed: string[] = [];
    const check = (ok: boolean, what: string) => {
      if (!ok) missed.push(what);
    };
    expect((await premium()).signedIn).toBe(false);
    expect(existsSync(mark)).toBe(false);

    // Signed out: the echo, framed beside the player, has no session; the cookie its script sets as a
    // third party comes back on its image.
    expect((await ctl("premium", "echo", `${FAKE}/echo`)).code).toBe(0);
    const opened = fake!.visits.length;
    expect((await ctl("player", "open")).code).toBe(0);
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    const signedOutEcho = await visitFrom(opened, "/echo");
    const signedOutBack = await visitFrom(opened, "/echo-back");
    console.log(`MEASURE echo signed out ${process.platform}: ${JSON.stringify([signedOutEcho.cookies, signedOutBack.cookies])}`);
    check(!signedOutEcho.cookies.includes("LINEA_SESSION"), "signed out, the echo has no session");
    // On the Mac, a third party writes only once its site holds a cookie: the app's cookie accept policy
    // is `OnlyFromMainDocumentDomain` (read 2 on the CI's macOS 15), apart from ITP. Signed in, its site
    // does, as youtube.com does once the person signs in: that write is checked below.
    if (process.platform !== "darwin") check(signedOutBack.cookies.includes("LINEA_THIRD"), "signed out, the echo's own cookie comes back");

    // The tray's sign-in, on the fake: one window, at the account page; asked again while open, the same
    // window comes to the front.
    const windows = (await state()).control.windows;
    const session = (await state()).player!.session;
    const signIn = fake!.visits.length;
    const ends = ["--start", `${ACCOUNTS}/ServiceLogin`, "--home", `${FAKE}/`];
    expect((await ctl("premium", "signin", ...ends)).code).toBe(0);
    expect((await premium()).signInOpen).toBe(true);
    expect((await ctl("premium", "signin", ...ends)).code).toBe(0);
    expect((await state()).control.windows).toBe(windows + 1);

    // Google's home of YouTube ends it: the window goes, the mark is written (empty: only the fact),
    // and the player frames again, its echo now with the session.
    expect(await until(async () => {
      const now = await premium();
      return now.signedIn && !now.signInOpen;
    })).toBe(true);
    expect(existsSync(mark)).toBe(true);
    expect(readFileSync(mark).length).toBe(0);
    expect((await state()).control.windows).toBe(windows);
    const signedInPaths = fake!.visits.slice(signIn).map((visit) => visit.path);
    expect(signedInPaths.filter((path) => path === "/ServiceLogin")).toHaveLength(1);
    // Tauri's bootstrap is in every webview's main frame, the sign-in window's too; no capability names
    // that window, so a remote page there gets every command refused, the app's and the plugins'.
    const signInPage = new URLSearchParams((await visitFrom(signIn, "/signin")).query);
    console.log(`MEASURE sign-in page ${process.platform}: ${signInPage.toString()}`);
    expect([signInPage.get("app"), signInPage.get("plugin")]).toEqual(["rejected", "rejected"]);
    const home = indexFrom(signIn, "/");
    expect(home).toBeGreaterThanOrEqual(signIn);
    expect(await framedAgainAfter(session)).toBe(true);
    const signedInEcho = await visitFrom(home, "/echo");
    const signedInBack = await visitFrom(home, "/echo-back");
    console.log(`MEASURE echo signed in ${process.platform}: ${JSON.stringify([signedInEcho.cookies, signedInBack.cookies])}`);
    check(signedInEcho.cookies.includes("LINEA_SESSION"), "signed in, the echo has the session");
    check(signedInBack.cookies.includes("LINEA_SESSION") && signedInBack.cookies.includes("LINEA_THIRD"), "signed in, the echo's image has both cookies");

    // The tray's sign-out (and the fake's own data): the mark goes, the player frames again and the
    // echo has no cookie left.
    const reframed = (await state()).player!.session;
    const signOut = fake!.visits.length;
    const out = await ctl("premium", "signout", "--extra", "127.0.0.1");
    console.log(`MEASURE sign-out ${process.platform}: ${JSON.stringify(out.output)}`);
    expect(out.code).toBe(0);
    expect((out.output as { removedSites: number }).removedSites).toBeGreaterThanOrEqual(1);
    expect((await premium()).signedIn).toBe(false);
    expect(existsSync(mark)).toBe(false);
    expect(await framedAgainAfter(reframed)).toBe(true);
    const signedOutAgain = await visitFrom(signOut, "/echo");
    console.log(`MEASURE echo after sign-out ${process.platform}: ${JSON.stringify(signedOutAgain.cookies)}`);
    check(signedOutAgain.cookies.length === 0, "signed out again, the echo has no cookie");

    expect((await ctl("player", "leave")).code).toBe(0);
    expect(missed).toEqual([]);
  }, TEST_LIMIT);
});
