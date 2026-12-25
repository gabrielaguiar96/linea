// The script a person runs on their Mac (scripts/extension/owner-mac.ts), on the CI's: whole, stopped halfway, and killed, it
// leaves no process, no folder and no window behind, and a browser of the same program with another profile never notices. The part on the real YouTube is not for the CI's machines.
//   LINEA_OWNER_MAC_GATE=<gate-bin-macos.tgz> CHROME=<path> bun test tests/extension/owner-mac.e2e.test.ts
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { ofRun, processes, Run } from "../../scripts/extension/leftovers";
import { launchChrome, type Browser } from "../media/cdp";

const gate = process.env.LINEA_OWNER_MAC_GATE;
/** What the home has, two folders deep in its Library, whoever wrote it: looked at apart from what the script itself looks at. */
function there(): string[] {
  const inside = (folder: string) => {
    try {
      return readdirSync(join(homedir(), folder)).map((name) => join(folder, name));
    } catch {
      // A file, or one macOS keeps to itself.
      return [];
    }
  };
  const library = inside("Library");
  return [...inside(""), ...library, ...library.flatMap(inside), ...["Application Support", "Caches"].flatMap((name) => inside(join("Library", name, "Google"))), ...inside(join(".bun", "install", "cache"))];
}
const script = (...args: string[]) =>
  Bun.spawn(["bun", "scripts/extension/owner-mac.ts", ...args], { cwd: resolve(import.meta.dir, "../.."), env: { ...process.env, LINEA_ALLOW_WINDOWS: "1", LINEA_EXTENSION_GATE: "", LINEA_GATE_OUT: "" }, stdin: "ignore", stdout: "pipe", stderr: "inherit" });
const running = () => processes().filter(({ command }) => command.includes("/tmp/linea-mac-"));
/** The browser it opened is there, with the strip's window beside it. */
async function halfway(): Promise<void> {
  for (const from = Date.now(); !["linea-chrome-", "attach_gate"].every((name) => running().some(({ command }) => command.includes(name))); await Bun.sleep(100)) {
    if (Date.now() - from > 60_000) throw new Error(`it opened nothing: ${JSON.stringify(running())}`);
  }
  await Bun.sleep(1_000);
}

describe.if(!!gate)("the script for a person's Mac", () => {
  const out = mkdtempSync(join(tmpdir(), "owner-mac-out-"));
  process.on("exit", () => rmSync(out, { recursive: true, force: true }));
  let beside: Browser;
  beforeAll(async () => {
    beside = await launchChrome("about:blank", { headless: true });
    await beside.evaluate("(window.since = 'before', true)");
  }, 60_000);
  afterAll(() => beside?.close());

  const nothing = async (before: string[], its: number[] = []) => {
    const left = () => processes().filter(({ pid, command }) => its.includes(pid) || command.includes("/tmp/linea-mac-"));
    expect(left()).toEqual([]);
    // Nor does any of it come back.
    await Bun.sleep(3_000);
    expect(left()).toEqual([]);
    expect(await beside.evaluate("window.since")).toBe("before");
    expect(Run.left()).toEqual([]);
    const fresh = there().filter((name) => !before.includes(name));
    console.log(`new in the home, by anyone: ${JSON.stringify(fresh)}`);
    expect(fresh.filter((name) => /chrome|linea|attach_gate|probe|puppeteer/i.test(name))).toEqual([]);
  };

  test("whole_it_measures_and_leaves_nothing", async () => {
    const before = there();
    const going = script(gate!, "--screen-only", "--out", out);
    const said = await new Response(going.stdout).text();
    console.log(said);
    expect(await going.exited).toBe(0);
    expect(existsSync(join(out, "gate.jsonl")) && readFileSync(join(out, "gate.jsonl"), "utf8")).toContain("coordinates-worst");
    await nothing(before);
  }, 240_000);

  test("stopped_halfway_it_leaves_nothing", async () => {
    const before = there();
    const going = script(gate!, "--screen-only", "--out", out);
    await halfway();
    const since = Date.now();
    going.kill("SIGINT");
    expect(await going.exited).toBe(130);
    console.log(`stopped: all of it gone in ${Date.now() - since} ms`);
    await nothing(before);
  }, 120_000);

  test("killed_it_is_undone_later", async () => {
    const before = there();
    const going = script(gate!, "--screen-only", "--out", out);
    await halfway();
    // All it started, whatever each is called: `bun test` has no name of the run's.
    const its = ofRun(processes(), [going.pid], "/nowhere").filter((pid) => pid !== going.pid);
    going.kill("SIGKILL");
    await going.exited;
    expect(its.length).toBeGreaterThan(2);
    expect(running().length).toBeGreaterThan(0);
    // Another run would meet it.
    expect(await script(gate!, "--screen-only", "--out", out).exited).toBe(2);
    expect(await script("--undo").exited).toBe(0);
    await nothing(before, its);
  }, 120_000);
});
