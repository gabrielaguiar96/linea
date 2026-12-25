// The gate of plan 7 (docs/plans/2026-12-14-fase1-extensao.md, Task 1): what the extension's road depends on, measured with
// a probe extension on a local YouTube. Runs only with LINEA_EXTENSION_GATE=1, on a Chrome for Testing in `CHROME`:
//   LINEA_HEADLESS_WM=1 sh scripts/headless/run-media-linux.sh \
//     "LINEA_EXTENSION_GATE=1 CHROME=<path> bun test tests/extension/gate.e2e.test.ts"
// Each measure is a line of LINEA_GATE_OUT.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { connect } from "../media/cdp";
import { PROBE_DIR, record, startGateServer, type GateServer } from "./gate-server";
import { idOf, inFront, launchWithExtension, type ExtBrowser } from "./harness";
import { startWatchFake, type WatchFake } from "./watch-fake";

describe.if(process.env.LINEA_EXTENSION_GATE === "1")("the extension's gate", () => {
  let fake: WatchFake;
  let gate: GateServer;
  let browser: ExtBrowser;

  beforeAll(async () => {
    fake = startWatchFake();
    gate = startGateServer();
    browser = await launchWithExtension(PROBE_DIR, fake.url("lineaext001"), { fake });
  }, 90_000);
  afterAll(async () => {
    await browser?.close();
    gate?.stop();
    fake?.stop();
  });

  test("harness_loads_the_extension_on_the_fake_youtube", async () => {
    const report = await gate.until("the video plays", (r) => r.video?.playing === true && r.page !== null);
    expect(report.path).toStartWith("/watch?v=lineaext001");
    expect(report.page?.session).toEqual({ title: "the cure", artist: "Olivia Rodrigo" });
    // The extension's own world reads the page's session too.
    expect(report.session).toEqual(report.page!.session);
    expect(report.geometry.video).toEqual({ x: 24, y: 56, width: 640, height: 360 });
    // The report came: its `Origin`, which Chrome writes, is the id the rule gives for the manifest's key.
    const chromes = await browser.worker.evaluate<string>("chrome.runtime.id");
    expect(chromes).toBe(idOf(PROBE_DIR));
    record("harness", { id: chromes, version: await browser.worker.evaluate<string>("navigator.userAgent") });
  }, 30_000);

  test("the_workers_fetch_reaches_the_local_port_with_no_permission_asked", async () => {
    await gate.until("anything", () => true);
    const state = (name: string) => browser.worker.evaluate<string>(`navigator.permissions.query({ name: "${name}" }).then((p) => p.state, (e) => String(e))`);
    const permissions = Object.fromEntries(await Promise.all(["local-network-access", "loopback-network", "local-network"].map(async (name) => [name, await state(name)])));
    const preflights = gate.asked.filter((asked) => asked.method === "OPTIONS");
    record("local-network", { permissions, posts: gate.asked.length - preflights.length, preflights: preflights.length, privateNetwork: preflights[0]?.privateNetwork ?? null });
    expect(await browser.worker.evaluate("globalThis.lastError")).toBeNull();
  }, 30_000);

  test("a_pages_own_fetch_is_refused", async () => {
    const before = gate.asked.length;
    const said = await browser.page.evaluate<string>(
      `fetch("http://127.0.0.1:17930/v1/report", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" }).then((r) => "answered " + r.status, String)`,
    );
    const fromPage = gate.asked.slice(before).filter((asked) => asked.origin === "https://www.youtube.com");
    record("page-fetch", { said, asked: fromPage });
    expect(said).toContain("Failed to fetch");
    // Its preflight is refused, so the report itself never leaves.
    expect(fromPage.filter((asked) => asked.method !== "OPTIONS")).toEqual([]);
  }, 30_000);

  test("the_page_knows_whether_its_window_is_in_front", async () => {
    await inFront(browser.page, (ms) => gate.until("the page is in front", (r) => r.focused, ms));
    const { webSocketDebuggerUrl } = (await (await fetch(`http://${browser.page.address}/json/version`)).json()) as { webSocketDebuggerUrl: string };
    const whole = await connect(webSocketDebuggerUrl);
    const { targetId } = await whole.send<{ targetId: string }>("Target.createTarget", { url: "about:blank", newWindow: true });
    await gate.until("another window is in front", (r) => !r.focused);
    await whole.send("Target.closeTarget", { targetId });
    whole.close();
    await browser.page.send("Page.bringToFront");
    await gate.until("it is in front again", (r) => r.focused);
    record("focus", { ok: true });
  }, 45_000);
});
