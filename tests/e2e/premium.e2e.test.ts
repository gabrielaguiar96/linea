// YouTube Premium in Linea's player, end to end (docs/plans/2026-12-17-youtube-premium-login.md), through
// the tray's own path: the control route `tray` runs the tray's handler (`window::on_tray_item`) on the
// main thread, as the menu's event does, so a handler that blocks it (WebView2 deadlocks building a
// webview from an event handler) never answers. What it covers:
//   - the lever that lets YouTube's frame keep its cookies, read back;
//   - the tray's sign-in: one window, which listens to its loads before it goes to the sign-in (it
//     opens on about:blank), a remote page that gets every `invoke` refused by the ACL and whose load
//     is interrupted (`location.replace` before its slow image loads), closed by itself at the end, the
//     mark, the player framed again with the new cookies; and once more with a "Google session"
//     already in the store, which the fake answers at once with redirects only (the fast case: no
//     page, nothing waits);
//   - a sign-out right after a sign-in, before its window is up: no window survives it, nothing marked;
//     and the same held where it was dangerous, deterministically: the construction held right after
//     `build()` returned (`premium sign-in-test --hold-built`), the window built, hidden and not handed
//     over; a sign-out leaves it to its construction (Tauri's `build()` panics on a window destroyed
//     under it) and a second sign-in neither shows nor focuses it; let go, it destroys itself, unseen;
//   - a window the webview never takes to the sign-in (`--skip-navigate`: Tauri's `navigate` answers Ok
//     even when the webview refuses the URL) closes by itself after `START_LIMIT` (10 s), nothing marked;
//   - a sign-out right after the mode closes (a leave, a hide of the window): it waits for the page's DOM
//     to have no frame, the window hidden too;
//   - the tray's sign-out: the player's frame down before the data goes (no request from it while the
//     data is removed), the cookies and the storage (local storage, IndexedDB) gone, the mark gone, the
//     player framed again.
// Without the real YouTube or Google: a local fake (`startAccountsFake`, 127.0.0.1:47915) is both the
// account pages the sign-in window opens (`premium fakes` points the tray's sign-in at them) and the
// "echo", an iframe the player's frame page puts beside the (fake) player (`premium echo`, control
// builds only), in the same chain as YouTube's frame: the app's page → http://localhost (the frame page)
// → the echo, a third party.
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
const TEST_LIMIT = 6 * HANG;
const FAKE_PORT = 47915;
/** The "YouTube" of the fake (the echo's host, where the sign-in sets its cookie) and its "Google"
 *  (the account page): two origins, as accounts.google.com and www.youtube.com are. */
const FAKE = `http://127.0.0.1:${FAKE_PORT}`;
const ACCOUNTS = `http://localhost:${FAKE_PORT}`;
/** `premium::LEVER_NAME` on each system. */
const LEVERS: Record<string, string> = { darwin: "itp-off", linux: "accept-always", win32: "tracking-basic" };
/** A request in flight when the page took the frame down may reach the fake a moment after. */
const IN_FLIGHT_MS = 50;

type Lever = { lever: string; applied: boolean | null; detail: string | null };
type SignOut = { count: number; removedSites: number | null; error: string | null; frame: string; frameGoneAtMs: number | null; removedAtMs: number };
type SignIn = { listenedBeforeStart: boolean | null; loads: string[]; closed: string | null };
type Premium = {
  signedIn: boolean;
  lever: Lever;
  signInOpen: boolean;
  signInVisible: boolean | null;
  signInOpening: boolean;
  signIn: SignIn | null;
  signOut: SignOut | null;
};
type State = { player: { shown: boolean; frameReady: boolean; session: number; framed: boolean } | null; control: { windows: number } };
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

/** One request to the fake: when, its path and query, and the names (never the values) of its cookies. */
type Visit = { at: number; path: string; query: URLSearchParams; cookies: string[] };

const GIF = Buffer.from("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7", "base64");

/**
 * The account page and the echo, on one server (127.0.0.1, which `localhost` also reaches):
 *   /ServiceLogin  the sign-in window's first page, on `localhost` (a remote origin to Tauri, as
 *                  Google's is). It sets LINEA_GOOGLE there (the "Google session"). With that cookie
 *                  already sent, it answers with a redirect to 127.0.0.1's /signin at once, as Google
 *                  does for a session it knows. Without it, a page that waits 1 s (time for a second
 *                  `tray sign-in`) and goes on to /signin with `location.replace` while its image
 *                  (/slow, 3 s) still loads, so its load is interrupted, telling /signin whether the
 *                  page had Tauri's bootstrap and what an `invoke` of an app command and of a core
 *                  plugin's command got (resolved, or rejected with the reason)
 *   /signin        sets LINEA_SESSION first-party and redirects to /, the home that ends the sign-in
 *   /echo          the iframe in the player's frame page, numbered (`n`): its script reports what it
 *                  finds in its storage (`had`: local storage, IndexedDB), writes both (`wrote`: the
 *                  writes its engine took; `refused`: the others, with the error), sets
 *                  LINEA_THIRD and loads /echo-back, then pings /echo-ping every 100 ms while it
 *                  lives. From the script, as the embed writes its cookies: WebKitGTK's NO_THIRD_PARTY
 *                  refuses a third-party frame's `document.cookie` but takes the cookies of the frame's
 *                  own response (measured), so only the script's tells the lever apart
 * The cookies' attributes are each engine's way to a cross-site cookie over http: Chromium (WebView2)
 * takes one with no SameSite as Lax, so it gets `SameSite=None; Secure` (Secure is allowed on
 * 127.0.0.1); WebKitGTK's libsoup refuses `SameSite=None` without Secure, and Secure over http, so
 * WebKit's go with no SameSite (measured on WebKitGTK 2.52 with libsoup 3.4).
 */
function startAccountsFake() {
  const visits: Visit[] = [];
  let echoes = 0;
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
      visits.push({ at: Date.now(), path: url.pathname, query: url.searchParams, cookies });
      switch (url.pathname) {
        case "/ServiceLogin": {
          const google = { "set-cookie": "LINEA_GOOGLE=1; Path=/; Max-Age=3600", "cache-control": "no-store" };
          if (cookies.includes("LINEA_GOOGLE")) return new Response(null, { status: 302, headers: { location: `${FAKE}/signin?redirected=1`, ...google } });
          return page(
            `<p>accounts</p><img src="/slow"><script>
            const internals = window.__TAURI_INTERNALS__;
            const settle = (call) => Promise.race([
              Promise.resolve().then(call).then(() => "resolved", (error) => "rejected: " + String(error)),
              new Promise((done) => setTimeout(() => done("timeout"), 3000)),
            ]);
            const ask = (command) => (internals ? settle(() => internals.invoke(command, {})) : Promise.resolve("absent"));
            Promise.all([ask("get_settings"), ask("plugin:app|version"), new Promise((done) => setTimeout(done, 1000))]).then(([app, plugin]) =>
              location.replace("${FAKE}/signin?tauri=" + typeof internals + "&app=" + encodeURIComponent(app) + "&plugin=" + encodeURIComponent(plugin)));
          </script>`,
            google,
          );
        }
        case "/slow":
          return new Promise((done) => setTimeout(() => done(new Response(GIF, { headers: { "content-type": "image/gif", "cache-control": "no-store" } })), 3_000));
        case "/signin":
          return new Response(null, { status: 302, headers: { location: "/", "set-cookie": `LINEA_SESSION=1; ${attributes}`, "cache-control": "no-store" } });
        case "/":
          return page("<p>home</p>");
        case "/echo": {
          echoes += 1;
          return page(`<script>
            const n = ${echoes};
            const send = (path) => { const image = new Image(); image.src = path + (path.includes("?") ? "&" : "?") + "n=" + n + "&at=" + Date.now(); document.body.append(image); };
            (async () => {
              const had = [];
              const wrote = [];
              const refused = [];
              try { if (localStorage.getItem("LINEA_LS")) had.push("ls"); localStorage.setItem("LINEA_LS", "1"); wrote.push("ls"); } catch (error) { refused.push("ls:" + error.name); }
              try {
                // Opened with no version: a database that is not there is made (version 1, an upgrade from
                // 0, where its store is created); one that is there opens as it is, with its store.
                await new Promise((done) => {
                  const open = indexedDB.open("LINEA_IDB");
                  let made = false;
                  open.onupgradeneeded = (event) => { made = event.oldVersion === 0; open.result.createObjectStore("s"); };
                  open.onsuccess = () => {
                    const db = open.result;
                    if (!made && db.objectStoreNames.contains("s")) had.push("idb");
                    db.close();
                    wrote.push("idb");
                    done();
                  };
                  open.onerror = () => { refused.push("idb:" + (open.error ? open.error.name : "error")); done(); };
                });
              } catch (error) { refused.push("idb:" + error.name); }
              document.cookie = "LINEA_THIRD=1; ${attributes}";
              send("/echo-back?had=" + had.join(",") + "&wrote=" + wrote.join(",") + "&refused=" + encodeURIComponent(refused.join(",")));
              setInterval(() => send("/echo-ping"), 100);
            })();
          </script>`);
        }
        case "/echo-back":
        case "/echo-ping":
          return new Response(GIF, { headers: { "content-type": "image/gif", "cache-control": "no-store" } });
        default:
          return new Response("not found", { status: 404 });
      }
    },
  });
  return { visits, stop: () => server.stop(true) };
}

describe.if(process.env.LINEA_E2E_PREMIUM === "1")("YouTube Premium: the frame's cookies, and the tray's sign-in and sign-out", () => {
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
    if (!seen) throw new Error(`no ${path} after visit ${from}: ${JSON.stringify(fake!.visits.slice(from).map((visit) => visit.path))}`);
    return found!;
  }
  const indexFrom = (from: number, path: string) => from + fake!.visits.slice(from).findIndex((visit) => visit.path === path);
  /** The echo's report (`/echo-back`) from the `from`-th visit on: its number, its cookies, the storage
   *  it found (`had`), the storage it then wrote (`wrote`) and the writes its engine refused. */
  async function echoFrom(from: number) {
    const back = await visitFrom(from, "/echo-back");
    const list = (name: string) => (back.query.get(name) ?? "").split(",").filter(Boolean);
    return { n: back.query.get("n"), cookies: back.cookies, had: list("had"), wrote: list("wrote"), refused: list("refused") };
  }

  /** The mode up with a new stay after `session`: the frame came back. */
  const framedAgainAfter = (session: number) =>
    until(async () => {
      const player = (await state()).player;
      return player !== null && player.shown && player.framed && player.frameReady && player.session > session;
    });

  /** The tray's item, run as its menu runs it: on the main thread, answered once its handler returned. */
  async function tray(item: string) {
    const ran = await ctl("tray", item);
    if (ran.code !== 0) throw new Error(`tray ${item}: ${JSON.stringify(ran.output)}`);
  }

  /** The tray's sign-out, to its end: the last sign-out's reading. */
  async function signOut(): Promise<SignOut> {
    const before = (await premium()).signOut?.count ?? 0;
    await tray("sign-out");
    let reading: SignOut | null = null;
    expect(await until(async () => ((reading = (await premium()).signOut) !== null && reading.count > before))).toBe(true);
    return reading!;
  }

  test("the_lever_is_on_and_read_back", async () => {
    expect(await until(async () => (await premium()).lever.applied !== null)).toBe(true);
    const { lever } = await premium();
    console.log(`MEASURE lever ${process.platform}: ${JSON.stringify(lever)}`);
    expect(lever.lever).toBe(LEVERS[process.platform]);
    expect(lever.applied).toBe(true);
  });

  test("the_tray_signs_in_and_out_the_frame_keeps_its_cookies_signed_in_and_loses_its_data_signed_out", async () => {
    const mark = join(process.env.LINEA_CONFIG_DIR!, "youtube-signed-in");
    // The cookie checks are collected, not thrown at once: one run reports every reading.
    const missed: string[] = [];
    const check = (ok: boolean, what: string) => {
      if (!ok) missed.push(what);
    };
    expect((await premium()).signedIn).toBe(false);
    expect(existsSync(mark)).toBe(false);
    const windowsAtStart = (await state()).control.windows;

    // The tray's sign-out right after its sign-in, before the window is up: the window being built sees
    // the sign-out and destroys itself (or the sign-out closes it, once it is up); nothing is marked. Its
    // sign-out removes the fakes' "Google" too, in case the window got that far.
    expect((await ctl("premium", "fakes", "--start", `${ACCOUNTS}/ServiceLogin`, "--home", `${FAKE}/`, "--sites", `${FAKE}/,${ACCOUNTS}/`)).code).toBe(0);
    const racedOut = (await premium()).signOut?.count ?? 0;
    await tray("sign-in");
    await tray("sign-out");
    expect(await until(async () => ((await premium()).signOut?.count ?? 0) > racedOut)).toBe(true);
    expect(await until(async () => {
      const now = await premium();
      return !now.signInOpening && !now.signInOpen;
    })).toBe(true);
    console.log(`MEASURE sign-in raced by a sign-out ${process.platform}: ${JSON.stringify((await premium()).signIn)}`);
    // Nothing of Google's or YouTube's in the store yet: the sign-out has nothing to remove, and says so.
    expect((await premium()).signOut?.error).toBeNull();
    expect((await state()).control.windows).toBe(windowsAtStart);
    expect((await premium()).signedIn).toBe(false);
    expect(existsSync(mark)).toBe(false);

    // The same race held where it was dangerous: the construction stops right after `build()` returned,
    // the window built (registered with Tauri), hidden, not handed over. A second sign-in neither shows
    // nor focuses it; the sign-out leaves it to its construction; let go, the construction sees the
    // sign-out's generation and destroys it, never shown and never navigated.
    expect((await ctl("premium", "sign-in-test", "--hold-built")).code).toBe(0);
    await tray("sign-in");
    expect(await until(async () => {
      const now = await premium();
      return now.signInOpen && now.signInOpening;
    })).toBe(true);
    expect((await premium()).signInVisible).toBe(false);
    await tray("sign-in");
    expect((await premium()).signInVisible).toBe(false);
    expect((await state()).control.windows).toBe(windowsAtStart + 1);
    const heldOut = await signOut();
    expect(heldOut.error).toBeNull();
    const held = await premium();
    expect([held.signInOpen, held.signInOpening, held.signInVisible]).toEqual([true, true, false]);
    expect((await ctl("premium", "sign-in-test")).code).toBe(0);
    expect(await until(async () => {
      const now = await premium();
      return !now.signInOpen && !now.signInOpening;
    })).toBe(true);
    const released = (await premium()).signIn;
    console.log(`MEASURE sign-in held while a sign-out ran ${process.platform}: ${JSON.stringify(released)}`);
    expect(released?.closed).toBe("signed-out-while-built");
    expect(released?.listenedBeforeStart).toBeNull();
    expect(released?.loads).toEqual([]);
    expect((await state()).control.windows).toBe(windowsAtStart);
    expect((await premium()).signedIn).toBe(false);

    // A webview that never takes the window to the sign-in (Tauri's `navigate` answers Ok even when the
    // webview refuses the URL: the runtime only logs it), here the window left on about:blank: shown,
    // it closes by itself once START_LIMIT (10 s) passes with no navigation to the sign-in.
    expect((await ctl("premium", "sign-in-test", "--skip-navigate")).code).toBe(0);
    await tray("sign-in");
    expect(await until(async () => {
      const now = await premium();
      return now.signInOpen && !now.signInOpening;
    })).toBe(true);
    expect((await premium()).signInVisible).toBe(true);
    const shownAt = Date.now();
    expect(await until(async () => !(await premium()).signInOpen)).toBe(true);
    const neverStarted = (await premium()).signIn;
    console.log(`MEASURE sign-in that never starts ${process.platform}: ${JSON.stringify(neverStarted)}, closed ${Date.now() - shownAt} ms after it showed`);
    expect(neverStarted?.closed).toBe("no-start");
    expect(neverStarted?.listenedBeforeStart).toBeNull();
    expect(Date.now() - shownAt).toBeGreaterThan(8_000);
    expect((await state()).control.windows).toBe(windowsAtStart);
    expect((await premium()).signedIn).toBe(false);
    expect((await ctl("premium", "sign-in-test")).code).toBe(0);

    // The tray's sign-in goes to the fake's account page; its sign-out removes the fake "YouTube" too.
    expect((await ctl("premium", "fakes", "--start", `${ACCOUNTS}/ServiceLogin`, "--home", `${FAKE}/`, "--sites", `${FAKE}/`)).code).toBe(0);

    // Signed out: the echo, framed beside the player, has no session; the cookie its script sets as a
    // third party comes back on its image.
    expect((await ctl("premium", "echo", `${FAKE}/echo`)).code).toBe(0);
    const opened = fake!.visits.length;
    expect((await ctl("player", "open")).code).toBe(0);
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    const signedOutEcho = await visitFrom(opened, "/echo");
    const signedOutBack = await echoFrom(opened);
    console.log(`MEASURE echo signed out ${process.platform}: ${JSON.stringify([signedOutEcho.cookies, signedOutBack])}`);
    check(!signedOutEcho.cookies.includes("LINEA_SESSION"), "signed out, the echo has no session");
    // On the Mac, a third party writes only once its site holds a cookie: the app's cookie accept policy
    // is `OnlyFromMainDocumentDomain` (read 2 on the CI's macOS 15), apart from ITP. Signed in, its site
    // does, as youtube.com does once the person signs in: that write is checked below.
    if (process.platform !== "darwin") check(signedOutBack.cookies.includes("LINEA_THIRD"), "signed out, the echo's own cookie comes back");

    // The tray's sign-in: one window, at the account page; chosen again while open, the same window
    // comes to the front. Each answered: the main thread ran the handler and returned.
    const windows = (await state()).control.windows;
    const session = (await state()).player!.session;
    const signIn = fake!.visits.length;
    await tray("sign-in");
    expect(await until(async () => (await premium()).signInOpen)).toBe(true);
    await tray("sign-in");
    expect((await state()).control.windows).toBe(windows + 1);
    // Shown once handed over (the account page holds it for a second at least).
    expect(await until(async () => (await premium()).signInVisible === true)).toBe(true);

    // Google's home of YouTube ends it: the window goes, the mark is written (empty: only the fact),
    // and the player frames again, its echo now with the session.
    expect(await until(async () => {
      const now = await premium();
      return now.signedIn && !now.signInOpen;
    })).toBe(true);
    expect(existsSync(mark)).toBe(true);
    expect(readFileSync(mark).length).toBe(0);
    expect((await state()).control.windows).toBe(windows);
    // It listened to its loads before it went to the account page (it opened on about:blank), so no
    // load's end could come first; the account page's load, interrupted, did not end it.
    const firstSignIn = (await premium()).signIn;
    console.log(`MEASURE sign-in loads ${process.platform}: ${JSON.stringify(firstSignIn)}`);
    expect(firstSignIn?.listenedBeforeStart).toBe(true);
    expect(firstSignIn?.closed).toBe("signed-in");
    expect(fake!.visits.slice(signIn).filter((visit) => visit.path === "/ServiceLogin")).toHaveLength(1);
    // Tauri's bootstrap is in every webview's main frame, the sign-in window's too; no capability names
    // that window, so a remote page there gets every command refused by the ACL, the app's and the
    // plugins' (debug: "… not allowed on window …" / "… not allowed. …"; release: "Command … not allowed
    // by ACL").
    const signInPage = (await visitFrom(signIn, "/signin")).query;
    console.log(`MEASURE sign-in page ${process.platform}: ${signInPage.toString()}`);
    expect(signInPage.get("tauri")).toBe("object");
    for (const [asked, command] of [["app", "get_settings"], ["plugin", "version"]] as const) {
      const answer = signInPage.get(asked) ?? "";
      expect(answer.startsWith("rejected: ")).toBe(true);
      expect(answer).toContain("not allowed");
      expect(answer).toContain(command);
    }
    const home = indexFrom(signIn, "/");
    expect(home).toBeGreaterThanOrEqual(signIn);
    expect(await framedAgainAfter(session)).toBe(true);
    const signedInEcho = await visitFrom(home, "/echo");
    const signedInBack = await echoFrom(home);
    console.log(`MEASURE echo signed in ${process.platform}: ${JSON.stringify([signedInEcho.cookies, signedInBack])}`);
    check(signedInEcho.cookies.includes("LINEA_SESSION"), "signed in, the echo has the session");
    check(signedInBack.cookies.includes("LINEA_SESSION") && signedInBack.cookies.includes("LINEA_THIRD"), "signed in, the echo's image has both cookies");
    // The storage the first echo wrote outlives its frame (the sign-in's reframe), so the sign-out below has
    // something to remove: local storage at least, on every system.
    expect(signedInBack.had).toEqual(signedOutBack.wrote);
    expect(signedInBack.had).toContain("ls");

    // The tray's sign-out (and the fake's "YouTube"): the frame goes before the data, nothing of it
    // reaches the fake while the data is removed, the mark goes, the player frames again and the new
    // echo finds no cookie and no storage.
    const reframed = (await state()).player!.session;
    const signOutAt = fake!.visits.length;
    const out = await signOut();
    console.log(`MEASURE sign-out ${process.platform}: ${JSON.stringify(out)}`);
    expect(out.error).toBeNull();
    expect(out.removedSites).toBeGreaterThanOrEqual(1);
    expect(out.frame).toBe("gone");
    expect(out.frameGoneAtMs!).toBeLessThanOrEqual(out.removedAtMs);
    expect((await premium()).signedIn).toBe(false);
    expect(existsSync(mark)).toBe(false);
    expect(await framedAgainAfter(reframed)).toBe(true);
    const during = fake!.visits.slice(signOutAt).filter((visit) => visit.path.startsWith("/echo") && visit.at > out.frameGoneAtMs! + IN_FLIGHT_MS && visit.at <= out.removedAtMs);
    expect(during.map((visit) => `${visit.path}?${visit.query}`)).toEqual([]);
    const oldEcho = signedInBack.n;
    const late = fake!.visits.slice(signOutAt).filter((visit) => visit.query.get("n") === oldEcho && visit.at > out.frameGoneAtMs! + IN_FLIGHT_MS);
    expect(late).toHaveLength(0);
    const afterOut = await visitFrom(signOutAt, "/echo");
    expect(afterOut.at).toBeGreaterThanOrEqual(out.removedAtMs);
    const afterOutBack = await echoFrom(indexFrom(signOutAt, "/echo"));
    console.log(`MEASURE echo after sign-out ${process.platform}: ${JSON.stringify([afterOut.cookies, afterOutBack])}`);
    check(afterOut.cookies.length === 0, "signed out again, the echo has no cookie");
    check(afterOutBack.had.length === 0, `signed out again, the echo's storage is gone (had ${afterOutBack.had.join(",")})`);

    // Signed in to "Google" already (LINEA_GOOGLE on the account page's site, which this sign-out kept):
    // the fake answers the account page with a redirect, as Google does, and the window never reports a
    // load of it; the sign-in still ends at the home.
    const again = fake!.visits.length;
    const sessionAgain = (await state()).player!.session;
    await tray("sign-in");
    expect(await until(async () => {
      const now = await premium();
      return now.signedIn && !now.signInOpen;
    })).toBe(true);
    const redirected = fake!.visits.slice(again);
    console.log(`MEASURE sign-in with a Google session ${process.platform}: ${JSON.stringify(redirected.map((visit) => `${visit.path}?${visit.query}`))}`);
    expect(redirected.find((visit) => visit.path === "/ServiceLogin")?.cookies).toContain("LINEA_GOOGLE");
    expect(redirected.find((visit) => visit.path === "/signin")?.query.get("redirected")).toBe("1");
    const fastSignIn = (await premium()).signIn;
    console.log(`MEASURE sign-in loads with a Google session ${process.platform}: ${JSON.stringify(fastSignIn)}`);
    expect(fastSignIn?.listenedBeforeStart).toBe(true);
    expect(await framedAgainAfter(sessionAgain)).toBe(true);

    // Out again, the "Google" too: nothing of the test stays in the store.
    expect((await ctl("premium", "fakes", "--start", `${ACCOUNTS}/ServiceLogin`, "--home", `${FAKE}/`, "--sites", `${FAKE}/,${ACCOUNTS}/`)).code).toBe(0);
    const last = await signOut();
    expect(last.error).toBeNull();
    expect((await premium()).signedIn).toBe(false);

    // Signing out right after the mode closes (a leave, then a hide of the window, which closes it too):
    // the page may still hold the frame until it renders the closed mode, and the sign-out waits for its
    // DOM to have none, the window hidden too.
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    expect((await ctl("player", "leave")).code).toBe(0);
    const afterLeave = await signOut();
    console.log(`MEASURE sign-out right after a leave ${process.platform}: ${JSON.stringify(afterLeave)}`);
    expect(afterLeave.error).toBeNull();
    expect(afterLeave.frame).toBe("gone");
    expect((await ctl("player", "open")).code).toBe(0);
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    expect((await ctl("window", "--hide")).code).toBe(0);
    const hiddenAt = Date.now();
    const afterHide = await signOut();
    console.log(`MEASURE sign-out right after a hide ${process.platform}: ${JSON.stringify(afterHide)}, the page answered ${afterHide.frameGoneAtMs! - hiddenAt} ms after the hide`);
    expect(afterHide.error).toBeNull();
    expect(afterHide.frame).toBe("gone");
    // The page answers within a state tick or two, hidden too; the sign-out's own limit is 5 s.
    expect(afterHide.frameGoneAtMs! - hiddenAt).toBeLessThan(2_000);
    expect((await ctl("player", "open")).code).toBe(0);
    expect(await until(async () => (await state()).player?.shown === true)).toBe(true);

    expect((await ctl("player", "leave")).code).toBe(0);
    expect(missed).toEqual([]);
  }, TEST_LIMIT);
});
