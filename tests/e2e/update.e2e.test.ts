// New versions, end to end: the installed 0.0.1 is offered 0.0.2 by a server of this machine
// (scripts/release/build-update-fixture.sh writes both; LINEA_UPDATE_FIXTURE says where).
//   Linux: LINEA_HEADLESS_ONLY=1 LINEA_E2E_UPDATE=1 LINEA_UPDATE_FIXTURE=<dir> \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/update.e2e.test.ts"
//   macOS and Windows, on a CI machine: LINEA_ALLOW_WINDOWS=1 LINEA_E2E_UPDATE=1 LINEA_UPDATE_FIXTURE=<dir> bun test ...
import { afterAll, afterEach, beforeAll, describe, expect, test } from "bun:test";
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { AppUnderTest, ctl, until } from "../release/app-under-test";
import { startUpdateServer, type UpdateServer } from "../release/update-server";

type Update = { current: string; policy: string; status: string; version?: string; percent?: number | null; reason?: string };
type State = { positionMs: number | null; browser: { bridge: string }; control: { pid: number; windows: number; openedUrls: string[] } };
const update = async () => (await ctl("update")) as Update;
const state = async () => (await ctl("state")) as State;
/** The pill of the Home (src/home/Invite.svelte), pressed once it says this: a version that waits, on Windows and Linux. */
const press = async (action: string, text: RegExp) => {
  const said = await until(`the Home's ${action}`, async () => ((await ctl("eval", "document.querySelector('[data-home-invite=update]')?.innerText ?? ''")) as { value: string }).value, 20_000);
  expect(said.replace(/\s+/g, " ")).toMatch(text);
  // Once this is answered: on Windows the app is gone as soon as the press is heard, with no answer.
  await ctl("eval", `setTimeout(() => document.querySelector("[data-action=${action}]").click()), true`);
};
const becomes = (status: string) => until(status, async () => { const now = await update(); return now.status === status && now; }, 60_000);

const LIMIT = 240_000;
const FIXTURE = process.env.LINEA_UPDATE_FIXTURE ?? "";

describe.if(process.env.LINEA_E2E_UPDATE === "1")("a new version", () => {
  let server: UpdateServer;
  let app: AppUnderTest | null = null;
  beforeAll(() => {
    if (!FIXTURE) throw new Error("LINEA_UPDATE_FIXTURE is where build-update-fixture.sh wrote");
    server = startUpdateServer(17920, join(FIXTURE, "good"), 3_000);
  });
  afterAll(() => server?.stop());
  afterEach(async () => {
    const done = app;
    app = null;
    if (done) {
      console.log(done.log().split("\n").slice(-25).join("\n"));
      await done.teardown();
    }
  }, 60_000);

  async function installed(folder: "good" | "bad" = "good", given: Record<string, string> = {}): Promise<AppUnderTest> {
    server.serve(join(FIXTURE, folder));
    app = AppUnderTest.install(join(FIXTURE, "old"));
    await app.launch({ LINEA_UPDATER_POLICY: "self", LINEA_UPDATER_URL: server.url, ...given });
    expect(await update()).toMatchObject({ current: "0.0.1", status: "idle" });
    return app;
  }

  async function ready(): Promise<AppUnderTest> {
    const own = await installed();
    await ctl("update", "check");
    expect(await becomes("ready")).toMatchObject({ current: "0.0.1", version: "0.0.2" });
    return own;
  }

  test("an_update_downloads_without_interrupting", async () => {
    const own = await installed();
    const asked = server.packages();
    await ctl("fake", "--title", "T", "--artist", "A", "--duration", "300000", "--position", "10000");
    const { pid } = (await state()).control;
    await ctl("update", "check");
    const seen = new Set<string>();
    let position = 0;
    await until("ready", async () => {
      const [now, playing] = [await update(), await state()];
      seen.add(now.status);
      expect(now.current).toBe("0.0.1");
      expect(playing.control).toMatchObject({ pid, windows: 1 });
      expect(playing.positionMs!).toBeGreaterThanOrEqual(position);
      position = playing.positionMs!;
      return now.status === "ready";
    }, 60_000);
    expect([...seen]).toContain("downloading");
    expect(position).toBeGreaterThan(11_000);
    expect(server.packages() - asked).toBe(1);
    expect(own.packages.length).toBe(1);
  }, LIMIT);

  test("quitting_applies_the_update", async () => {
    const own = await ready();
    const before = own.sha256();
    const from = Date.now();
    await ctl("quit");
    await own.gone();
    console.log(`quit to gone, installed: ${Date.now() - from} ms`);
    // On Windows the installer comes after the app: its end is the new program in place.
    await until("the new version in its place", async () => own.sha256() !== before, 60_000);
    // It does not come back by itself.
    for (let look = 0; look < 15; look += 1) {
      expect(own.running()).toEqual([]);
      await Bun.sleep(1_000);
    }
    expect(own.packages).toEqual([]);
    if (process.platform === "darwin") expect(execFileSync("xattr", [join(own.folder, "app/Linea.app")], { encoding: "utf8" })).not.toContain("com.apple.quarantine");
    await own.launch({ LINEA_UPDATER_POLICY: "self", LINEA_UPDATER_URL: server.url });
    expect((await update()).current).toBe("0.0.2");
  }, LIMIT);

  test("restart_now_relaunches_on_the_new_version", async () => {
    const own = await ready();
    const { pid } = (await state()).control;
    await ctl("update", "restart");
    const next = await own.answers(pid);
    expect((await update()).current).toBe("0.0.2");
    // It took the one place there is for a Linea, which the one before had: another start leaves it to this one.
    expect(await own.startedAgain()).toBe(0);
    // And the port the browser's extension knows is its own (src-tauri/src/port.rs).
    expect(await state()).toMatchObject({ control: { pid: next }, browser: { bridge: "on" } });
  }, LIMIT);

  test.if(process.platform !== "darwin")("the_home_restarts_on_the_new_version", async () => {
    const own = await ready();
    const { pid } = (await state()).control;
    await press("updateRestart", /0\.0\.2/);
    await own.answers(pid);
    expect((await update()).current).toBe("0.0.2");
  }, LIMIT);

  // A run there has no tray: closing the window ends the app, and the version goes in.
  test.if(process.platform === "linux")("closing_the_window_with_no_tray_applies_the_update", async () => {
    const own = await ready();
    await ctl("click", "[data-action=hideWindow]");
    await own.gone();
    await own.launch({ LINEA_UPDATER_POLICY: "self", LINEA_UPDATER_URL: server.url });
    expect((await update()).current).toBe("0.0.2");
  }, LIMIT);

  // The browser's extension knows one port (src-tauri/src/bridge/server.rs).
  test("a_port_that_was_taken_is_the_apps_once_free", async () => {
    const other = Bun.serve({ port: 17931, hostname: "127.0.0.1", fetch: () => new Response("another program") });
    try {
      await installed();
      expect((await state()).browser.bridge).toBe("port-busy");
    } finally {
      await other.stop(true);
    }
    await until("the port", async () => (await state()).browser.bridge === "on", 15_000);
  }, LIMIT);

  test("a_bad_signature_installs_nothing_and_retries", async () => {
    const own = await installed("bad");
    const before = own.sha256();
    await ctl("update", "check");
    expect(await becomes("failed")).toMatchObject({ reason: "signature" });
    expect(own.packages).toEqual([]);
    await ctl("quit");
    await own.gone();
    expect(own.sha256()).toBe(before);
    server.serve(join(FIXTURE, "good"));
    await own.launch({ LINEA_UPDATER_POLICY: "self", LINEA_UPDATER_URL: server.url });
    await ctl("update", "check");
    expect(await becomes("ready")).toMatchObject({ version: "0.0.2" });
  }, LIMIT);

  test("an_unreachable_endpoint_is_a_quiet_failure", async () => {
    await installed("good", { LINEA_UPDATER_URL: "http://127.0.0.1:17998/latest.json" });
    await ctl("update", "check");
    expect(await becomes("failed")).toMatchObject({ reason: "network" });
    expect((await state()).control.windows).toBe(1);
  }, LIMIT);

  test("notify_only_never_downloads", async () => {
    const own = await installed("good", { LINEA_UPDATER_POLICY: "notify" });
    const [asked, before] = [server.packages(), own.sha256()];
    await ctl("update", "check");
    expect(await becomes("available")).toMatchObject({ policy: "notifyOnly", version: "0.0.2" });
    if (process.platform === "linux") await press("updateNews", /0\.0\.2/);
    else await ctl("update", "open");
    await until("the version's page", async () => (await state()).control.openedUrls.length > 0, 5_000);
    expect((await state()).control.openedUrls).toEqual(["https://github.com/gabrielaguiar96/linea/releases/tag/v0.0.2"]);
    await ctl("quit");
    await own.gone();
    expect([server.packages(), own.sha256()]).toEqual([asked, before]);
  }, LIMIT);

  // Cmd-Q, the Dock, the end of the session.
  test.if(process.platform === "darwin")("system_quit_applies_the_update", async () => {
    const own = await ready();
    await ctl("quit", "--as-system");
    await own.gone();
    await own.launch({ LINEA_UPDATER_POLICY: "self", LINEA_UPDATER_URL: server.url });
    expect((await update()).current).toBe("0.0.2");
  }, LIMIT);

  // The end of the session, where writing the AppImage could be cut in the middle.
  test.if(process.platform === "linux")("sigterm_installs_nothing_and_the_next_run_does_not_download_it_again", async () => {
    const own = await ready();
    const before = own.sha256();
    process.kill((await state()).control.pid, "SIGTERM");
    await own.gone();
    expect([own.exitCode, own.sha256(), own.packages.length]).toEqual([143, before, 1]);
    const asked = server.packages();
    await own.launch({ LINEA_UPDATER_POLICY: "self", LINEA_UPDATER_URL: server.url });
    await ctl("update", "check");
    expect(await becomes("ready")).toMatchObject({ current: "0.0.1", version: "0.0.2" });
    expect([server.packages(), own.packages.length]).toEqual([asked, 1]);
    await ctl("quit");
    await own.gone();
    expect([own.sha256() === before, own.packages]).toEqual([false, []]);
  }, LIMIT);
});
