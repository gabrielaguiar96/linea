// A Chrome that does not open well: the test says why, and nothing of it stays on the computer.
import { afterEach, beforeEach, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launchChrome } from "./cdp";

const here = { dir: "", chrome: process.env.CHROME, tmp: process.env.TMPDIR };

/** A stand-in for Chrome: says its number and its profile, then does what the test asks of it. */
function chromeThat(does: string): void {
  const path = join(here.dir, "chrome");
  writeFileSync(path, `#!/bin/sh\necho $$ > "${here.dir}/pid"\n${does}\n`);
  chmodSync(path, 0o755);
  process.env.CHROME = path;
}
const pid = () => Number(readFileSync(join(here.dir, "pid"), "utf8"));
const alive = (id: number) => {
  try {
    return process.kill(id, 0);
  } catch {
    return false;
  }
};
const profiles = () => readdirSync(here.dir).filter((name) => name.startsWith("linea-chrome-"));

beforeEach(() => {
  here.dir = mkdtempSync(join(tmpdir(), "linea-cdp-"));
  process.env.TMPDIR = here.dir;
});
afterEach(() => {
  for (const [name, value] of [["CHROME", here.chrome], ["TMPDIR", here.tmp]] as const) {
    if (value === undefined) delete process.env[name];
    else process.env[name] = value;
  }
  rmSync(here.dir, { recursive: true, force: true });
});

// The stand-in is a shell script.
const onUnix = test.skipIf(process.platform === "win32");

onUnix("a_chrome_that_ends_at_once_says_why", async () => {
  chromeThat("echo 'no room for me' >&2; exit 7");
  await expect(launchChrome("about:blank")).rejects.toThrow(/Chrome ended \(7\)[^]*no room for me/);
  expect(profiles()).toEqual([]);
});

onUnix("a_chrome_that_opens_and_then_fails_is_not_left_running", async () => {
  using nobody = Bun.serve({ port: 0, hostname: "127.0.0.1", fetch: () => new Response("busy", { status: 500 }) });
  chromeThat(`echo 'DevTools listening on ws://127.0.0.1:${nobody.port}/devtools/browser/x' >&2; exec sleep 60`);
  await expect(launchChrome("about:blank")).rejects.toThrow();
  expect(alive(pid())).toBe(false);
  expect(profiles()).toEqual([]);
});

for (const [how, signal] of [["end", null], ["are_ended", "SIGTERM"]] as const) {
  onUnix(`a_chrome_does_not_outlive_the_tests_that_${how}_with_it_open`, async () => {
    chromeThat("exec sleep 60");
    const script = join(here.dir, "leaves.ts");
    writeFileSync(script, `import { launchChrome } from ${JSON.stringify(join(import.meta.dir, "cdp.ts"))};
      launchChrome("about:blank").catch(() => {});
      setTimeout(() => ${signal ? "{}" : "process.exit(0)"}, 500); setTimeout(() => {}, 20_000);`);
    const tests = Bun.spawn(["bun", script], { env: { ...process.env }, stdout: "ignore", stderr: "ignore" });
    const until = Date.now() + 10_000;
    while (!existsSync(join(here.dir, "pid")) && Date.now() < until) await Bun.sleep(20);
    await Bun.sleep(100);
    if (signal) tests.kill(signal);
    await tests.exited;
    await Bun.sleep(200);
    expect(alive(pid())).toBe(false);
  });
}
